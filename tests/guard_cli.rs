//! CLI integration tests for `hermes-powerkit guard` against temp HOME fixtures.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn tmp(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let p = std::env::temp_dir().join(format!("pk-guard-cli-{tag}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&p).unwrap();
    p
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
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

struct Fixture {
    root: PathBuf,
    home: PathBuf,
    hermes: PathBuf,
    repo: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn fixture(tag: &str) -> Fixture {
    let root = tmp(tag);
    let home = root.join("home");
    let hermes = home.join(".hermes");
    let repo = home.join("projects/lobotomy-stack/hermes-powerkit");
    fs::create_dir_all(hermes.join("profiles/alpha")).unwrap();
    fs::create_dir_all(hermes.join("plugins/sidebar/dashboard")).unwrap();
    fs::write(
        hermes.join("plugins/sidebar/plugin.yaml"),
        "name: sidebar\nversion: 0.1.0\n",
    )
    .unwrap();
    fs::write(
        hermes.join("plugins/sidebar/dashboard/manifest.json"),
        r#"{"name":"sidebar","tab":{"path":"/sidebar","hidden":true}}"#,
    )
    .unwrap();
    let skill = home.join(".agents/skills/core/alpha");
    fs::create_dir_all(&skill).unwrap();
    fs::write(skill.join("SKILL.md"), "---\nname: alpha\n---\nbody\n").unwrap();
    copy_dir(
        &repo_root().join("rules/modules"),
        &repo.join("rules/modules"),
    );
    fs::create_dir_all(repo.join("rules/auto")).unwrap();
    if let Ok(rd) = fs::read_dir(repo_root().join("rules/auto")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().map(|x| x == "md").unwrap_or(false) {
                fs::copy(&p, repo.join("rules/auto").join(e.file_name())).unwrap();
            }
        }
    }
    fs::create_dir_all(repo.join("assets")).unwrap();
    fs::copy(
        repo_root().join("assets/SOUL.md"),
        repo.join("assets/SOUL.md"),
    )
    .unwrap();
    let f = Fixture {
        root,
        home,
        hermes,
        repo,
    };
    // Baseline: build assets + deploy root/profiles so the fixture starts in sync.
    let out = run_cli(&f, &["guard", "--json", "--no-stack", "--no-sidebar"]);
    assert!(
        out.status.success(),
        "baseline guard failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    f
}

fn run_cli(f: &Fixture, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hermes-powerkit"))
        .args(args)
        .env("HOME", &f.home)
        .env("HERMES_HOME", &f.hermes)
        .env_remove("HERMES_RULES_REPO")
        .env_remove("HERMES_WEBAPP_PORT")
        .arg("--dest")
        .arg(&f.repo)
        .arg("--yes")
        .arg("--repo")
        .arg(&f.repo)
        .output()
        .unwrap()
}

#[test]
fn in_sync_exits_zero_and_writes_nothing() {
    let f = fixture("insync");
    let assets = f.repo.join("assets/SOUL.md");
    let root_soul = f.hermes.join("SOUL.md");
    let profile = f.hermes.join("profiles/alpha/SOUL.md");
    let before = (
        fs::read_to_string(&assets).unwrap(),
        fs::read_to_string(&root_soul).unwrap(),
        fs::read_to_string(&profile).unwrap(),
    );
    let out = run_cli(&f, &["guard", "--json", "--no-stack", "--no-sidebar"]);
    assert!(out.status.success());
    assert_eq!(before.0, fs::read_to_string(&assets).unwrap());
    assert_eq!(before.1, fs::read_to_string(&root_soul).unwrap());
    assert_eq!(before.2, fs::read_to_string(&profile).unwrap());
    assert!(!f.home.join("attic").exists());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    let names: Vec<&str> = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["rules", "skills", "plugins", "stack"]);
}

#[test]
fn stale_assets_are_rebuilt_and_deployed() {
    let f = fixture("stale");
    let m = f.repo.join("rules/modules/20-process.md");
    let text = fs::read_to_string(&m).unwrap();
    fs::write(
        &m,
        format!(
            "{}\n- guard-cli-stale | Stale assets must be rebuilt.\n",
            text.trim_end()
        ),
    )
    .unwrap();
    let out = run_cli(&f, &["guard", "--json", "--no-stack", "--no-sidebar"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    let rules = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "rules")
        .unwrap();
    assert!(
        rules["detail"].as_str().unwrap().contains("IN SYNC 1/1"),
        "{}",
        rules["detail"]
    );
    assert!(fs::read_to_string(f.repo.join("assets/SOUL.md"))
        .unwrap()
        .contains("Stale assets must be rebuilt"));
    assert!(fs::read_to_string(f.hermes.join("SOUL.md"))
        .unwrap()
        .contains("Stale assets must be rebuilt"));
}

#[test]
fn stale_profile_is_updated_and_missing_skill_note_is_reported() {
    let f = fixture("profile");
    let p = f.hermes.join("profiles/alpha/SOUL.md");
    let mut text = fs::read_to_string(&p).unwrap();
    text.push_str("\nhand edit that drifted\n");
    fs::write(&p, &text).unwrap();
    // A plugin ships a paired skill directory with no SKILL.md: guard notes it, does not fail.
    let bad = f.hermes.join("plugins/pair/skills/broken");
    fs::create_dir_all(&bad).unwrap();
    fs::write(f.hermes.join("plugins/pair/plugin.yaml"), "name: pair\n").unwrap();
    let out = run_cli(&f, &["guard", "--json", "--no-stack", "--no-sidebar"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    let notes = v["notes"].as_array().unwrap();
    assert!(
        notes.iter().any(|n| n
            .as_str()
            .unwrap()
            .contains("paired skill broken missing SKILL.md")),
        "notes: {notes:?}"
    );
    assert!(!fs::read_to_string(&p)
        .unwrap()
        .contains("hand edit that drifted"));
}

#[test]
fn after_lesson_mode_prints_verdict_and_json_has_mode() {
    let f = fixture("after");
    let out = run_cli(
        &f,
        &[
            "guard",
            "--after-lesson",
            "--json",
            "--no-stack",
            "--no-sidebar",
        ],
    );
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["mode"], "after-lesson");
    assert_eq!(v["ok"], true);
}
