//! Tests for the rule router: `hermes-rules index` / `route` / deploy core+index wiring.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use hermes_rules::paths::Ctx;
use hermes_rules::route;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> TempDir {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "hermes-rules-route-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        TempDir { path }
    }
    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for e in fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let p = e.path();
        let to = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&p, &to);
        } else {
            fs::copy(&p, &to).unwrap();
        }
    }
}

/// Temp repo with the real canonical modules + auto modules + assets.
fn temp_repo(tmp: &TempDir) -> PathBuf {
    let repo = tmp.path().join("repo");
    copy_dir(
        &repo_root().join("rules/modules"),
        &repo.join("rules/modules"),
    );
    let auto = repo.join("rules/auto");
    fs::create_dir_all(&auto).unwrap();
    if let Ok(rd) = fs::read_dir(repo_root().join("rules/auto")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().map(|x| x == "md").unwrap_or(false) {
                fs::copy(&p, auto.join(e.file_name())).unwrap();
            }
        }
    }
    let assets = repo.join("assets");
    fs::create_dir_all(&assets).unwrap();
    fs::copy(repo_root().join("assets/SOUL.md"), assets.join("SOUL.md")).unwrap();
    repo
}

fn run_cli_env(args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hermes-rules"));
    cmd.args(args)
        .env_remove("HERMES_HOME")
        .env_remove("HERMES_RULES_REPO")
        .env_remove("HERMES_RULES_BUDGET")
        .env_remove("HERMES_RULES_URL")
        .env_remove("HERMES_RULES_MODEL_NAME");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.output().unwrap()
}

fn run_cli(args: &[&str]) -> Output {
    run_cli_env(args, &[])
}

fn ok_json(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "command failed: {}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "bad json ({e}): {}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn ids(v: &serde_json::Value) -> Vec<u64> {
    v["selected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_u64().unwrap())
        .collect()
}

#[test]
fn index_builds_from_modules_with_shape_and_core() {
    let tmp = TempDir::new("index");
    let tmp_repo = temp_repo(&tmp);
    let r = tmp_repo.to_str().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let h = home.to_str().unwrap();
    let rep = ok_json(&run_cli(&["index", "--json", "--repo", r, "--home", h]));
    let total = rep["rules"].as_u64().unwrap();
    let core = rep["core"].as_u64().unwrap();
    assert!(total >= 50, "expected the full rule set, got {total}");
    assert!((10..=20).contains(&core), "core should be ~14, got {core}");
    let path = PathBuf::from(rep["path"].as_str().unwrap());
    assert!(path.is_file(), "index file missing at {}", path.display());

    let index = route::read_index_file(&path).expect("stored index parses");
    assert_eq!(index.rules.len() as u64, total);
    assert!(index.core().count() as u64 == core);
    for (i, rule) in index.rules.iter().enumerate() {
        assert_eq!(rule.id, i + 1, "ids are 1..n sequential");
        assert!(!rule.slug.is_empty());
        assert!(!rule.title.is_empty());
        assert!(!rule.keywords.is_empty(), "{} has no keywords", rule.slug);
        assert!(!rule.tokens.is_empty(), "{} has no tokens", rule.slug);
        assert_eq!(rule.chars, rule.text.chars().count());
    }
    let slugs: Vec<&str> = index.rules.iter().map(|x| x.slug.as_str()).collect();
    assert!(slugs.contains(&"rust-only"));
    for slug in [
        "rust-only",
        "secrets-never-touched",
        "never-delete",
        "yolo-mode",
    ] {
        assert!(
            index.by_slug(slug).map(|x| x.core).unwrap_or(false),
            "{slug} must be core"
        );
    }
}

#[test]
fn route_keeps_core_sorts_ids_and_honours_topk_budget() {
    let tmp = TempDir::new("route");
    let tmp_repo = temp_repo(&tmp);
    let r = tmp_repo.to_str().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let h = home.to_str().unwrap();

    let rep = ok_json(&run_cli(&[
        "route",
        "--task",
        "write a rust cli",
        "--json",
        "--repo",
        r,
        "--home",
        h,
    ]));
    let total = rep["total_rules"].as_u64().unwrap();
    let core_count = rep["core_count"].as_u64().unwrap();
    let routed = rep["routed_count"].as_u64().unwrap();
    assert!(total >= 50);
    assert!(core_count >= 10);
    assert!((1..=12).contains(&routed), "default top-k 12, got {routed}");
    assert!(rep["chars"].as_u64().unwrap() as usize <= 8192);
    assert!(rep["block"].as_str().unwrap().contains("Rust only"));
    assert_eq!(rep["mode"], "keyword");
    let sel = ids(&rep);
    let mut sorted = sel.clone();
    sorted.sort_unstable();
    assert_eq!(sel, sorted, "selected rules are ordered by id");

    let small = ok_json(&run_cli(&[
        "route",
        "--task",
        "write a rust cli",
        "--json",
        "--top-k",
        "2",
        "--max-chars",
        "2000",
        "--no-cache",
        "--repo",
        r,
        "--home",
        h,
    ]));
    assert!(
        small["selected"].as_array().unwrap().len() <= core_count as usize + 2,
        "top-k caps pool rules"
    );
    assert!(
        small["chars"].as_u64().unwrap() as usize <= 2000,
        "max-chars is a hard cap"
    );
}

#[test]
fn no_match_returns_core_only() {
    let tmp = TempDir::new("nomatch");
    let tmp_repo = temp_repo(&tmp);
    let r = tmp_repo.to_str().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let h = home.to_str().unwrap();
    let rep = ok_json(&run_cli(&[
        "route",
        "--task",
        "qzxv wubwub",
        "--json",
        "--repo",
        r,
        "--home",
        h,
    ]));
    assert_eq!(rep["routed_count"].as_u64().unwrap(), 0);
    assert_eq!(
        rep["selected"].as_array().unwrap().len() as u64,
        rep["core_count"].as_u64().unwrap()
    );
    assert_eq!(rep["pool_block"].as_str().unwrap(), "");
    assert!(rep["selected"]
        .as_array()
        .unwrap()
        .iter()
        .all(|x| x["core"] == true));
}

#[test]
fn cache_hits_return_the_identical_block() {
    let tmp = TempDir::new("cache");
    let tmp_repo = temp_repo(&tmp);
    let r = tmp_repo.to_str().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let h = home.to_str().unwrap();
    let args = [
        "route",
        "--task",
        "add a plugin",
        "--json",
        "--repo",
        r,
        "--home",
        h,
    ];
    let first = ok_json(&run_cli(&args));
    let second = ok_json(&run_cli(&args));
    assert_eq!(first["cache_hit"], false);
    assert_eq!(second["cache_hit"], true);
    assert_eq!(first["block"], second["block"]);
    assert_eq!(ids(&first), ids(&second));
    let scored: Vec<(String, i64)> = second["selected"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["core"] == false)
        .map(|x| {
            (
                x["slug"].as_str().unwrap().to_string(),
                x["score"].as_i64().unwrap(),
            )
        })
        .collect();
    assert!(scored.iter().all(|(_, s)| *s >= route::MIN_SCORE));
    let cache = home.join(".local/share/powerkit/rules-route-cache.json");
    assert!(cache.is_file(), "cache file written");
}

#[test]
fn full_loads_every_rule() {
    let tmp = TempDir::new("full");
    let tmp_repo = temp_repo(&tmp);
    let r = tmp_repo.to_str().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let h = home.to_str().unwrap();
    let rep = ok_json(&run_cli(&[
        "route", "--task", "anything", "--full", "--json", "--repo", r, "--home", h,
    ]));
    assert_eq!(rep["mode"], "full");
    assert_eq!(
        rep["selected"].as_array().unwrap().len() as u64,
        rep["total_rules"].as_u64().unwrap()
    );
    assert_eq!(ids(&rep).len() as u64, rep["total_rules"].as_u64().unwrap());
}

#[test]
fn model_down_falls_back_to_keyword_quickly() {
    let tmp = TempDir::new("fallback");
    let tmp_repo = temp_repo(&tmp);
    let r = tmp_repo.to_str().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let h = home.to_str().unwrap();
    let out = run_cli_env(
        &[
            "route",
            "--task",
            "fix a crash",
            "--model",
            "--no-cache",
            "--json",
            "--repo",
            r,
            "--home",
            h,
        ],
        &[("HERMES_RULES_URL", "http://127.0.0.1:1/v1/chat/completions")],
    );
    let rep = ok_json(&out);
    assert_eq!(rep["mode"], "fallback");
    assert!(rep["routed_count"].as_u64().unwrap() >= 1);
    assert!(
        rep["elapsed_ms"].as_f64().unwrap() < 300.0,
        "fallback must stay under 300 ms, got {} ms",
        rep["elapsed_ms"]
    );
}

#[test]
fn deploy_writes_core_md_and_index_and_keeps_full_soul() {
    let tmp = TempDir::new("deploy");
    let tmp_repo = temp_repo(&tmp);
    let r = tmp_repo.to_str().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(home.join(".hermes")).unwrap();
    let h = home.to_str().unwrap();
    let rep = ok_json(&run_cli(&["deploy", "--json", "--repo", r, "--home", h]));
    let core_path = PathBuf::from(rep["core_path"].as_str().unwrap());
    let index_path = PathBuf::from(rep["index_path"].as_str().unwrap());
    assert!(
        core_path.is_file(),
        "core.md missing at {}",
        core_path.display()
    );
    assert!(
        index_path.is_file(),
        "index missing at {}",
        index_path.display()
    );
    let core = fs::read_to_string(&core_path).unwrap();
    assert!(
        core.starts_with("## Rules (core"),
        "{}",
        &core[..40.min(core.len())]
    );
    assert!(core.contains("Rust only"));
    assert_eq!(
        core.lines()
            .filter(|l| l
                .chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false))
            .count() as u64,
        rep["core_rules"].as_u64().unwrap()
    );
    let soul = fs::read_to_string(home.join(".hermes/SOUL.md")).unwrap();
    assert!(soul.contains("## Rules ("));
    assert!(
        soul.contains("money-math"),
        "full SOUL keeps the whole rule set"
    );
    let index = route::read_index_file(&index_path).unwrap();
    assert_eq!(
        index.rules.len() as u64,
        rep["index_rules"].as_u64().unwrap()
    );
    // The core block is shorter than the full rules region.
    let (_, region) = route::soul_stats(&soul);
    assert!(core.chars().count() < region);
}

#[test]
fn ctx_index_paths_are_stable() {
    let tmp = TempDir::new("paths");
    let home = tmp.path().join("home");
    fs::create_dir_all(home.join(".hermes")).unwrap();
    let ctx = Ctx::resolve(Some(&repo_root()), Some(&home)).unwrap();
    assert_eq!(
        ctx.rules_index_path(),
        home.join(".local/share/powerkit/rules-index.json")
    );
    assert_eq!(ctx.core_rules_path(), home.join(".hermes/rules/core.md"));
}
