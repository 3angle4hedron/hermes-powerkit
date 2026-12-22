//! End-to-end + library tests for hermes-rules. Every test runs against temp dirs; the real
//! repo is only read (for its canonical modules).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use hermes_rules::auto;
use hermes_rules::modules;
use hermes_rules::paths::Ctx;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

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
            "hermes-rules-test-{tag}-{}-{nanos}",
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

/// Temp repo with a copy of the real canonical modules + auto rules + assets.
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

/// Temp repo with only the fixed modules (empty auto dir) and assets rebuilt from them; the
/// baseline is the fixed core, so auto/budget tests see exactly their own auto modules.
fn temp_repo_clean(tmp: &TempDir) -> PathBuf {
    let repo = tmp.path().join("repo");
    copy_dir(
        &repo_root().join("rules/modules"),
        &repo.join("rules/modules"),
    );
    fs::create_dir_all(repo.join("rules/auto")).unwrap();
    fs::create_dir_all(repo.join("assets")).unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let ctx = Ctx::resolve(Some(&repo), Some(&home)).unwrap();
    modules::build(&ctx, false).unwrap();
    repo
}

fn run_cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hermes-rules"))
        .args(args)
        .env_remove("HERMES_HOME")
        .env_remove("HERMES_RULES_REPO")
        .env_remove("HERMES_RULES_BUDGET")
        .output()
        .unwrap()
}

fn ok_json(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "command failed: {}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Parse JSON from stdout regardless of exit status (for expected lint failures).
fn any_json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "bad json ({e}): {}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn ctx_for(repo: &Path, home: &Path) -> Ctx {
    Ctx::resolve(Some(repo), Some(home)).unwrap()
}

fn built_chars(repo: &Path, home: &Path) -> usize {
    let ctx = ctx_for(repo, home);
    let (fixed, autos) = modules::load_all(&ctx).unwrap();
    modules::render(&fixed, &autos).unwrap().chars()
}

// ---------------------------------------------------------------------------
// build / migration
// ---------------------------------------------------------------------------

#[test]
fn real_modules_build_exactly_the_committed_assets() {
    let repo = repo_root();
    let out = run_cli(&["build", "--check", "--repo", repo.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "assets/SOUL.md is stale vs rules/modules: {}",
        text(&out)
    );
    let ctx = Ctx::resolve(Some(&repo), None).unwrap();
    let (fixed, autos) = modules::load_all(&ctx).unwrap();
    let built = modules::render(&fixed, &autos).unwrap();
    let again = modules::render(&fixed, &autos).unwrap();
    assert_eq!(built.text, again.text, "assembly must be deterministic");
    let on_disk = fs::read_to_string(repo.join("assets/SOUL.md"))
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(built.text, on_disk);
    assert!(built.fixed_rules >= 71);
    assert!(built.text.contains("**Rules build themselves:**"));
    assert!(built.text.contains("**Stack**") && built.text.contains("## Environment"));
}

#[test]
fn build_check_fails_on_stale_assets_then_passes_after_build() {
    let tmp = TempDir::new("build-check");
    let repo = temp_repo(&tmp);
    let r = repo.to_str().unwrap();
    let out = run_cli(&["build", "--check", "--repo", r]);
    assert!(out.status.success(), "{}", text(&out));
    fs::write(repo.join("assets/SOUL.md"), "stale\n").unwrap();
    let out = run_cli(&["build", "--check", "--repo", r]);
    assert!(!out.status.success());
    assert!(text(&out).contains("STALE"));
    let out = run_cli(&["build", "--repo", r]);
    assert!(out.status.success(), "{}", text(&out));
    let out = run_cli(&["build", "--check", "--repo", r]);
    assert!(out.status.success(), "{}", text(&out));
    let assets = fs::read_to_string(repo.join("assets/SOUL.md")).unwrap();
    // sequential numbering 1..N
    let mut expect = 1usize;
    for line in assets.lines() {
        if let Some((head, _)) = line.split_once(". ") {
            if head.chars().all(|c| c.is_ascii_digit()) && !head.is_empty() {
                assert_eq!(head.parse::<usize>().unwrap(), expect);
                expect += 1;
            }
        }
    }
    assert!(expect > 70);
}

// ---------------------------------------------------------------------------
// add
// ---------------------------------------------------------------------------

#[test]
fn add_appends_routes_dedupes_and_dry_runs() {
    let tmp = TempDir::new("add");
    let repo = temp_repo_clean(&tmp);
    let r = repo.to_str().unwrap();
    let before = fs::read_to_string(repo.join("rules/modules/20-process.md")).unwrap();
    // dry run changes nothing
    let out = run_cli(&[
        "add",
        "Keep every hand-off named by its exact test.",
        "--section",
        "process",
        "--slug",
        "handoff-names-test",
        "--source",
        "user",
        "--dry-run",
        "--repo",
        r,
    ]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(
        fs::read_to_string(repo.join("rules/modules/20-process.md")).unwrap(),
        before
    );
    // real add
    let out = run_cli(&[
        "add",
        "Keep every hand-off named by its exact test.",
        "--section",
        "process",
        "--slug",
        "handoff-names-test",
        "--source",
        "user",
        "--repo",
        r,
    ]);
    assert!(out.status.success(), "{}", text(&out));
    let after = fs::read_to_string(repo.join("rules/modules/20-process.md")).unwrap();
    assert!(after.contains(
        "- handoff-names-test | Keep every hand-off named by its exact test. <!-- src: user -->"
    ));
    let assets = fs::read_to_string(repo.join("assets/SOUL.md")).unwrap();
    assert!(
        !assets.contains("handoff-names-test"),
        "slug is not rendered"
    );
    assert!(assets.contains("Keep every hand-off named by its exact test."));
    // same rule again → duplicate refused
    let out = run_cli(&[
        "add",
        "Keep every hand-off named by its exact test.",
        "--section",
        "process",
        "--repo",
        r,
    ]);
    assert!(!out.status.success());
    assert!(text(&out).contains("duplicate"));
    // near-duplicate of an existing rule (rule 12 text) refused
    let out = run_cli(&[
        "add",
        "Read before write: open the file or definition before editing or describing it.",
        "--section",
        "process",
        "--repo",
        r,
    ]);
    assert!(!out.status.success(), "{}", text(&out));
    // unknown section → error
    let out = run_cli(&[
        "add",
        "Some new rule text here.",
        "--section",
        "nope",
        "--repo",
        r,
    ]);
    assert!(!out.status.success());
    assert!(text(&out).contains("no rule module matches section"));
}

// ---------------------------------------------------------------------------
// deploy / check
// ---------------------------------------------------------------------------

fn setup_home(tmp: &TempDir, repo: &Path) -> PathBuf {
    let home = tmp.path().join("home");
    let hh = home.join(".hermes");
    fs::create_dir_all(hh.join("profiles")).unwrap();
    let old = "OLD DEFAULT\n\n## Environment\n- old env\n\n## Local seat — LittleBit (every task)\n- root seat line\n";
    fs::write(hh.join("SOUL.md"), old).unwrap();
    let role = "\n## Role — Writer (writer)\n\nYou are the Writer agent.\n\n### What this agent is for\n- Write.\n\n## Local seat — LittleBit (every task)\n- profile seat line\n";
    fs::create_dir_all(hh.join("profiles/writer")).unwrap();
    fs::write(
        hh.join("profiles/writer/SOUL.md"),
        format!("OLD RULES\n\n## Environment\n- old\n{role}"),
    )
    .unwrap();
    let demo = "Persona line one.\nPersona line two.\n\n## Hard rule — Rust only\n\nBody.\n\n## Local seat — LittleBit (every task)\n- seat\n\n## Powerkit master rules (compressed)\n\n## Rules (non-negotiable — compressed; full sources in docs/RULES.md)\n\n1. old rule\n";
    fs::create_dir_all(hh.join("profiles/demo")).unwrap();
    fs::write(hh.join("profiles/demo/SOUL.md"), demo).unwrap();
    fs::create_dir_all(hh.join("profiles/custom")).unwrap();
    fs::write(hh.join("profiles/custom/SOUL.md"), "Custom persona only.\n").unwrap();
    fs::create_dir_all(hh.join("profiles/newone")).unwrap();
    // an existing writer dir was created via create_dir_all above automatically
    let _ = repo;
    home
}

#[test]
fn deploy_preserves_role_tails_local_seat_and_is_idempotent() {
    let tmp = TempDir::new("deploy");
    let repo = temp_repo(&tmp);
    let home = setup_home(&tmp, &repo);
    let r = repo.to_str().unwrap();
    let h = home.to_str().unwrap();
    let built = fs::read_to_string(repo.join("assets/SOUL.md"))
        .unwrap()
        .replace("\r\n", "\n");

    // dry run writes nothing
    let out = run_cli(&["deploy", "--dry-run", "--json", "--repo", r, "--home", h]);
    let plan = ok_json(&out);
    assert_eq!(plan["dry_run"], true);
    assert_eq!(plan["profiles_scanned"], 4);
    assert!(plan["root"]["action"] == "updated");
    let untouched = fs::read_to_string(home.join(".hermes/SOUL.md")).unwrap();
    assert!(
        untouched.starts_with("OLD DEFAULT\n\n## Environment\n- old env\n\n## Local seat — LittleBit (every task)\n- root seat line\n"),
        "{untouched}"
    );
    assert!(!home.join("attic").exists());

    // real deploy
    let out = run_cli(&["deploy", "--json", "--repo", r, "--home", h]);
    let rep = ok_json(&out);
    assert_eq!(rep["updated"], 2, "{}", rep); // writer + demo
    assert_eq!(rep["appended"], 1); // custom
    assert_eq!(rep["created"], 1); // newone (no SOUL at all)
    assert!(rep["backup_dir"].is_string());
    assert!(PathBuf::from(rep["backup_dir"].as_str().unwrap()).is_dir());
    let backup = PathBuf::from(rep["backup_dir"].as_str().unwrap());
    assert!(backup.join("SOUL.md").is_file());
    assert!(backup.join("profiles/writer-SOUL.md").is_file());

    // root: built head + Local seat kept
    let root = fs::read_to_string(home.join(".hermes/SOUL.md")).unwrap();
    assert!(root.starts_with(built.trim_end()));
    assert!(root.contains("## Local seat — LittleBit (every task)\n- root seat line"));
    assert!(!root.contains("OLD DEFAULT"));

    // writer: built + exact role tail preserved
    let writer = fs::read_to_string(home.join(".hermes/profiles/writer/SOUL.md")).unwrap();
    assert!(writer.starts_with(built.trim_end()));
    assert!(writer.contains("## Role — Writer (writer)"));
    assert!(writer.contains("You are the Writer agent."));
    assert!(writer.contains("## Local seat — LittleBit (every task)\n- profile seat line"));
    assert!(!writer.contains("OLD RULES"));

    // demo: persona kept, rules block replaced (with Environment), Local seat kept
    let demo = fs::read_to_string(home.join(".hermes/profiles/demo/SOUL.md")).unwrap();
    assert!(demo.starts_with("Persona line one.\nPersona line two."));
    assert!(demo.contains("## Hard rule — Rust only"));
    assert!(demo.contains("## Local seat — LittleBit (every task)"));
    assert!(demo.contains("**Rules build themselves:**"));
    assert!(demo.contains("## Environment"));
    assert!(!demo.contains("1. old rule"));
    assert_eq!(demo.matches("## Rules (").count(), 1);
    assert_eq!(demo.matches("## Environment").count(), 1);

    // custom: persona kept + rules block appended
    let custom = fs::read_to_string(home.join(".hermes/profiles/custom/SOUL.md")).unwrap();
    assert!(custom.starts_with("Custom persona only."));
    assert!(custom.contains("**Rules build themselves:**"));
    assert_eq!(custom.matches("## Rules (").count(), 1);
    // newone: full built default
    let newone = fs::read_to_string(home.join(".hermes/profiles/newone/SOUL.md")).unwrap();
    assert_eq!(newone, built);

    // modes 600
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for p in [
            home.join(".hermes/SOUL.md"),
            home.join(".hermes/profiles/writer/SOUL.md"),
            home.join(".hermes/profiles/demo/SOUL.md"),
        ] {
            let mode = fs::metadata(&p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{} mode {:o}", p.display(), mode);
        }
    }

    // second deploy: nothing changes
    let out = run_cli(&["deploy", "--json", "--repo", r, "--home", h]);
    let rep2 = ok_json(&out);
    assert_eq!(rep2["root"]["action"], "unchanged");
    assert_eq!(rep2["updated"], 0);
    assert_eq!(rep2["appended"], 0);
    assert_eq!(rep2["created"], 0);
    assert_eq!(rep2["unchanged"], 4);

    // check now in sync
    let out = run_cli(&["check", "--json", "--repo", r, "--home", h]);
    let chk = ok_json(&out);
    assert_eq!(chk["in_sync"], true, "{}", chk);
    assert_eq!(chk["profiles_in_sync"], 4);

    // drift after editing a profile's head → check fails, deploy fixes it (tail is preserved)
    let wp = home.join(".hermes/profiles/writer/SOUL.md");
    let w = fs::read_to_string(&wp).unwrap();
    fs::write(&wp, format!("DRIFTED HEAD\n{w}")).unwrap();
    let out = run_cli(&["check", "--json", "--repo", r, "--home", h]);
    assert!(!out.status.success());
    let chk = serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap();
    assert_eq!(chk["in_sync"], false);
    assert_eq!(chk["profiles_drifted"], 1);
    let out = run_cli(&["deploy", "--json", "--repo", r, "--home", h]);
    let rep3 = ok_json(&out);
    assert_eq!(rep3["updated"], 1);
    let wp_after = fs::read_to_string(&wp).unwrap();
    assert!(wp_after.contains("## Role — Writer (writer)"));
    assert!(wp_after.contains("## Local seat — LittleBit (every task)"));
    let out = run_cli(&["check", "--repo", r, "--home", h]);
    assert!(out.status.success(), "{}", text(&out));
}

#[test]
fn deploy_quiet_prints_nothing_on_success() {
    let tmp = TempDir::new("deploy-quiet");
    let repo = temp_repo(&tmp);
    let home = setup_home(&tmp, &repo);
    let out = run_cli(&[
        "deploy",
        "--quiet",
        "--repo",
        repo.to_str().unwrap(),
        "--home",
        home.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        out.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

// ---------------------------------------------------------------------------
// auto
// ---------------------------------------------------------------------------

fn write_lesson(home: &Path, rel: &str, body: &str) {
    let p = home.join(".agents/skills").join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
}

fn write_audit_report(home: &Path, json: &str) {
    let dir = home.join(".local/share/audit-agent/reports");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("final-20261218-040000.json"), json).unwrap();
}

fn write_correction(home: &Path, name: &str, body: &str) {
    let dir = home.join(".hermes/rule-candidates");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(name), body).unwrap();
}

#[test]
fn auto_ingests_lessons_audit_and_corrections_with_dedupe() {
    let tmp = TempDir::new("auto");
    let repo = temp_repo_clean(&tmp);
    let home = tmp.path().join("home");
    fs::create_dir_all(home.join(".hermes")).unwrap();
    let r = repo.to_str().unwrap();
    let h = home.to_str().unwrap();

    let existing_rule = "Secrets never touched: never read, print, log, commit `.env`/keys/tokens/passwords; use env vars or 0600 files; mask in UI/docs; rotate on leak.";
    write_lesson(
        &home,
        "tooling/locks/LESSONS.md",
        &format!(
            "# Lessons\n\n- 2026-12-18 — A service that writes its own lockfile must verify the lock hash before trusting it.\n- 2026-12-17 — `some-tool --flag` requires a path argument and prints nothing useful without it.\n- 2026-12-16 — {existing_rule}\n"
        ),
    );
    write_audit_report(
        &home,
        r#"{
          "summary": {"failed": 1},
          "reports": [{
            "name": "demo",
            "categories": [{
              "findings": [
                {"code": "SEC.INJECTION", "severity": "blocker", "message": "prompt injection risk"},
                {"code": "ZZ.UNKNOWN", "severity": "blocker", "message": "unknown blocker"},
                {"code": "BUILD.CLIPPY", "severity": "major", "message": "major only, ignored"}
              ]
            }]
          }]
        }"#,
    );
    write_correction(
        &home,
        "handoff.md",
        "- Always name the exact failing test in the hand-off.\n",
    );

    // dry run: plan only, nothing written
    let out = run_cli(&[
        "auto",
        "--json",
        "--budget-chars",
        "30000",
        "--repo",
        r,
        "--home",
        h,
    ]);
    let rep = ok_json(&out);
    assert_eq!(rep["dry_run"], true);
    assert_eq!(rep["candidates_seen"], 6, "{}", rep["candidates_seen"]);
    assert_eq!(rep["new"].as_array().unwrap().len(), 3);
    let new_slugs: Vec<String> = rep["new"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["slug"].as_str().unwrap().to_string())
        .collect();
    assert!(
        new_slugs.iter().any(|s| s.contains("locks"))
            || new_slugs.iter().any(|s| s.contains("lock"))
    );
    assert!(new_slugs.iter().any(|s| s == "audit-sec-injection"));
    assert!(new_slugs
        .iter()
        .any(|s| s.contains("failing") || s.contains("handoff")));
    assert!(
        !new_slugs.iter().any(|s| s.contains("clippy")),
        "major severity must be ignored"
    );
    let reasons: Vec<String> = rep["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["reason"].as_str().unwrap().to_string())
        .collect();
    assert!(reasons.iter().any(|x| x == "not-directive"), "{reasons:?}");
    assert!(
        reasons
            .iter()
            .any(|x| x.starts_with("duplicate") || x.starts_with("near-duplicate")),
        "{reasons:?}"
    );
    assert!(
        reasons.iter().any(|x| x == "unmapped-audit-code"),
        "{reasons:?}"
    );
    // dry run left no auto files and no state
    assert_eq!(fs::read_dir(repo.join("rules/auto")).unwrap().count(), 0);
    assert!(!home.join(".local/share/hermes-rules/state.json").exists());

    // apply
    let out = run_cli(&[
        "auto",
        "--apply",
        "--json",
        "--budget-chars",
        "30000",
        "--repo",
        r,
        "--home",
        h,
    ]);
    let rep = ok_json(&out);
    assert_eq!(rep["dry_run"], false);
    assert_eq!(rep["new"].as_array().unwrap().len(), 3);
    let auto_files: Vec<String> = fs::read_dir(repo.join("rules/auto"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(auto_files.len(), 3);
    for f in &auto_files {
        let content = fs::read_to_string(repo.join("rules/auto").join(f)).unwrap();
        assert!(content.contains("<!-- source: "), "{f}: {content}");
        assert!(content.contains("<!-- created: "), "{f}: {content}");
        assert!(content.contains("<!-- section: **Auto-built** -->"), "{f}");
    }
    for rule in rep["new"].as_array().unwrap() {
        let text = rule["text"].as_str().unwrap();
        assert!(text.chars().count() <= auto::MAX_RULE_CHARS, "{text}");
        assert!(!text.contains("2026-12-18"), "date stripped: {text}");
    }
    let assets = fs::read_to_string(repo.join("assets/SOUL.md")).unwrap();
    assert!(assets.contains("**Auto-built**"));
    assert!(assets.contains("**Rules build themselves:**"));
    let auto_tail = assets.split("**Auto-built**").nth(1).unwrap_or("");
    assert!(
        auto_tail.contains(". "),
        "auto-built rules must be numbered after the fixed ones"
    );
    let state = fs::read_to_string(home.join(".local/share/hermes-rules/state.json")).unwrap();
    assert!(state.contains("\"last_run\""));
    assert!(home.join(".local/share/hermes-rules/auto.log").is_file());

    // second apply: everything already seen, nothing new, idempotent
    let out = run_cli(&[
        "auto",
        "--apply",
        "--json",
        "--budget-chars",
        "30000",
        "--repo",
        r,
        "--home",
        h,
    ]);
    let rep2 = ok_json(&out);
    assert_eq!(rep2["new"].as_array().unwrap().len(), 0);
    assert_eq!(rep2["candidates_seen"], 0);
    assert_eq!(rep2["chars_before"], rep2["chars_after"]);
    assert_eq!(
        fs::read_to_string(repo.join("assets/SOUL.md")).unwrap(),
        assets
    );

    // status --json reflects auto rules + history
    let out = run_cli(&["status", "--json", "--repo", r, "--home", h]);
    let st = ok_json(&out);
    assert_eq!(st["auto"]["rules"].as_array().unwrap().len(), 3);
    assert_eq!(st["modules"]["rules_auto"], 3);
    assert_eq!(st["auto"]["runs"], 2);
    assert_eq!(st["budget"]["source"], "default");
    assert!(st["timer"]["active"].is_null());
}

#[test]
fn auto_budget_retires_oldest_auto_rule_and_skips_when_core_too_big() {
    let tmp = TempDir::new("budget");
    let repo = temp_repo_clean(&tmp);
    let home = tmp.path().join("home");
    fs::create_dir_all(home.join(".hermes")).unwrap();
    let r = repo.to_str().unwrap();
    let h = home.to_str().unwrap();
    let core = built_chars(&repo, &home);
    // room for roughly one 160-char rule (plus the ~40-char block header)
    let budget = core + 260;

    write_lesson(
        &home,
        "a/first/LESSONS.md",
        "- 2026-12-18 — Keep every migration script reversible and archived under the attic.\n",
    );
    let out = run_cli(&[
        "auto",
        "--apply",
        "--json",
        "--budget-chars",
        &budget.to_string(),
        "--repo",
        r,
        "--home",
        h,
    ]);
    let rep = ok_json(&out);
    assert_eq!(rep["new"].as_array().unwrap().len(), 1, "{}", rep);
    let first_file = fs::read_dir(repo.join("rules/auto"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .file_name()
        .to_string_lossy()
        .to_string();
    let chars_after_first = built_chars(&repo, &home);
    assert!(
        chars_after_first <= budget,
        "{chars_after_first} <= {budget}"
    );

    // second candidate forces the oldest auto rule out to the attic
    write_lesson(
        &home,
        "a/second/LESSONS.md",
        "- 2026-12-18 — Name every temporary directory after the task that owns it.\n",
    );
    let out = run_cli(&[
        "auto",
        "--apply",
        "--json",
        "--budget-chars",
        &(chars_after_first + 60).to_string(),
        "--repo",
        r,
        "--home",
        h,
    ]);
    let rep = ok_json(&out);
    assert_eq!(rep["new"].as_array().unwrap().len(), 1, "{}", rep);
    assert_eq!(rep["retired"].as_array().unwrap().len(), 1, "{}", rep);
    assert_eq!(rep["retired"][0].as_str().unwrap(), first_file);
    assert!(!repo.join("rules/auto").join(&first_file).exists());
    let attic = home.join("attic/rules-retired");
    let mut found = false;
    for e in fs::read_dir(&attic).unwrap() {
        let d = e.unwrap().path();
        if d.join(&first_file).is_file() {
            found = true;
        }
    }
    assert!(
        found,
        "retired auto rule must land in ~/attic/rules-retired/"
    );
    let assets = fs::read_to_string(repo.join("assets/SOUL.md")).unwrap();
    assert!(!assets.contains("migration script reversible"));
    assert!(assets.contains("Name every temporary directory"));
    // auto log records the retirement
    let log = fs::read_to_string(home.join(".local/share/hermes-rules/auto.log")).unwrap();
    assert!(log.contains("retired=1"), "{log}");

    // budget below the fixed core: nothing can be added
    write_lesson(
        &home,
        "a/third/LESSONS.md",
        "- 2026-12-18 — Always wrap docs lines at a readable width.\n",
    );
    let out = run_cli(&[
        "auto",
        "--apply",
        "--json",
        "--budget-chars",
        &(core + 10).to_string(),
        "--repo",
        r,
        "--home",
        h,
    ]);
    let rep = ok_json(&out);
    assert_eq!(rep["new"].as_array().unwrap().len(), 0, "{}", rep);
    assert_eq!(rep["over_budget"], false);
    assert!(rep["chars_after"].as_u64().unwrap() as usize <= core + 10);
    assert!(rep["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["reason"].as_str().unwrap().starts_with("over-budget")));
}

// ---------------------------------------------------------------------------
// lint
// ---------------------------------------------------------------------------

#[test]
fn lint_checks_dupes_sections_numbering_and_budget() {
    let tmp = TempDir::new("lint");
    let repo = temp_repo_clean(&tmp);
    let r = repo.to_str().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(home.join(".hermes")).unwrap();
    let h = home.to_str().unwrap();
    let out = run_cli(&["lint", "--json", "--repo", r, "--home", h]);
    assert!(!out.status.success());
    let rep = any_json(&out);
    // default budget 9500 is below the fixed core → over-budget is an error now
    assert_eq!(rep["ok"], false, "{}", rep);
    assert_eq!(rep["errors"], 1);
    assert_eq!(rep["over_budget"], true);
    assert!(rep["findings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["check"] == "over-budget" && f["severity"] == "error"));
    let out = run_cli(&[
        "lint",
        "--json",
        "--budget-chars",
        "30000",
        "--repo",
        r,
        "--home",
        h,
    ]);
    let rep = ok_json(&out);
    assert_eq!(rep["over_budget"], false);
    assert_eq!(rep["ok"], true, "{}", rep);
    assert_eq!(rep["errors"], 0);

    // duplicate slug + duplicate text
    let p = repo.join("rules/modules/30-security.md");
    let mut s = fs::read_to_string(&p).unwrap();
    s.push_str("- rust-only | A copied rule that duplicates the slug.\n");
    fs::write(&p, s).unwrap();
    let out = run_cli(&["lint", "--json", "--repo", r, "--home", h]);
    assert!(!out.status.success());
    let rep = any_json(&out);
    assert_eq!(rep["ok"], false);
    let msgs: Vec<String> = rep["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["severity"] == "error")
        .map(|f| f["message"].as_str().unwrap().to_string())
        .collect();
    assert!(
        msgs.iter().any(|m| m.contains("duplicate slug")),
        "{msgs:?}"
    );

    // missing module → missing section error and numbering mismatch
    let tmp2 = TempDir::new("lint-missing");
    let repo2 = temp_repo(&tmp2);
    fs::remove_file(repo2.join("rules/modules/50-output.md")).unwrap();
    let out = run_cli(&[
        "lint",
        "--json",
        "--repo",
        repo2.to_str().unwrap(),
        "--budget-chars",
        "20000",
    ]);
    assert!(!out.status.success());
    let rep = any_json(&out);
    let msgs: Vec<String> = rep["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["message"].as_str().unwrap().to_string())
        .collect();
    assert!(
        msgs.iter().any(|m| m.contains("Output/voice section")),
        "{msgs:?}"
    );

    // auto rule over 160 chars
    let tmp3 = TempDir::new("lint-auto");
    let repo3 = temp_repo(&tmp3);
    let long = "x".repeat(170);
    fs::write(
        repo3.join("rules/auto/2026-12-18-long.md"),
        format!(
            "<!-- section: **Auto-built** -->\n<!-- source: lesson -->\n<!-- created: 2026-12-18 -->\n- too-long | Keep this rule short: {long}.\n"
        ),
    )
    .unwrap();
    let out = run_cli(&[
        "lint",
        "--json",
        "--repo",
        repo3.to_str().unwrap(),
        "--budget-chars",
        "20000",
    ]);
    assert!(!out.status.success());
    let rep = any_json(&out);
    let msgs: Vec<String> = rep["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["severity"] == "error")
        .map(|f| f["message"].as_str().unwrap().to_string())
        .collect();
    assert!(
        msgs.iter().any(|m| m.contains("chars (max 160)")),
        "{msgs:?}"
    );
}

// ---------------------------------------------------------------------------
// condense unit behaviour
// ---------------------------------------------------------------------------

#[test]
fn condense_strips_dates_paths_personal_data_and_caps_length() {
    // real-world bullet shape condenses to an imperative rule
    let c = auto::condense(
        "2026-12-18 — A repo that ships a secrets scanner must keep its own source free of the literals it bans: build the regexes from parts (`concat!(\"SEC.\", \"PERSONA\")` examples) because the scanner does not strip strings.",
        "alice",
    )
    .unwrap();
    assert!(c.starts_with("A repo that ships"), "{c}");
    assert!(!c.contains("2026-12-18"));
    assert!(
        c.chars().count() <= auto::MAX_RULE_CHARS,
        "{} chars: {c}",
        c.chars().count()
    );
    assert!(c.ends_with('.'));

    // not a directive
    assert_eq!(
        auto::condense("2026-12-18 — `tool --flag` requires an argument.", "alice").unwrap_err(),
        "not-directive"
    );
    // personal data / host paths rejected
    assert_eq!(
        auto::condense("Add this to /home/user/projects/x files.", "alice").unwrap_err(),
        "personal-path"
    );
    assert_eq!(
        auto::condense("Run the tool on 127.0.0.1 and localhost.", "alice").unwrap_err(),
        "host-specific"
    );
    assert_eq!(
        auto::condense("Keep alice's secrets local.", "alice").unwrap_err(),
        "personal-data"
    );
    assert_eq!(
        auto::condense("Run the script at ~/projects/secret-repo.", "alice").unwrap_err(),
        "personal-path"
    );
    // long directive is truncated at a clause/word boundary within 160 chars
    let long = format!(
        "Always {}",
        "verify the lockfile and the build output ".repeat(8)
    );
    let c = auto::condense(&long, "alice").unwrap();
    assert!(
        c.chars().count() <= auto::MAX_RULE_CHARS,
        "{}",
        c.chars().count()
    );
    assert!(c.ends_with('.'));
    // empty
    assert_eq!(auto::condense("   ", "alice").unwrap_err(), "empty");
}

#[test]
fn jaccard_and_audit_map() {
    assert!((auto::jaccard("keep the build green", "keep the build green") - 1.0).abs() < 1e-9);
    assert!(auto::jaccard("keep the build green", "write the docs first") < 0.2);
    assert!(auto::audit_rule("BUILD.INJECTION").is_some());
    assert!(auto::audit_rule("BUILD.CLIPPY").is_some());
    assert!(auto::audit_rule("NOPE.NOPE").is_none());
    for code in [
        "SEC.INJECTION",
        "BUILD.TEST",
        "GIT.CI",
        "DOC.LONGLINE",
        "LIC.AGPL",
    ] {
        let r = auto::audit_rule(code).unwrap();
        assert!(
            r.chars().count() <= auto::MAX_RULE_CHARS,
            "{code}: {}",
            r.chars().count()
        );
    }
}
