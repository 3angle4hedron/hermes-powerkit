use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn tmp(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "pk-private-cli-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn skill(root: &Path, rel: &str) {
    let d = root.join(rel);
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("SKILL.md"), "fixture skill\n").unwrap();
}

fn fixture(tag: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let root = tmp(tag);
    let home = root.join("home");
    let hermes = root.join("hermes");
    let install = root.join("install");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(hermes.join("profiles/example-private")).unwrap();
    fs::write(hermes.join("SOUL.md"), "DEFAULT SOUL RULES\n").unwrap();
    skill(&home.join(".agents/skills"), "security/alpha");
    let pdir = hermes.join("profiles/example-private");
    fs::write(pdir.join("SOUL.md"), "old soul\n").unwrap();
    fs::write(pdir.join("config.yaml"), "model:\n  default: local\n").unwrap();
    let manifest = root.join("profiles.json");
    fs::write(
        &manifest,
        r#"{
          "version": 1,
          "private_profiles": [
            {
              "name": "example-private",
              "purpose": "Harden our own apps. Defensive only.",
              "overlay": "overlay.md",
              "skills": "all"
            }
          ]
        }"#,
    )
    .unwrap();
    fs::write(
        root.join("overlay.md"),
        "# Fixture overlay\nDefensive checks only.\n",
    )
    .unwrap();
    (root, home, hermes, install)
}

fn run_cli(home: &Path, hermes: &Path, install: &Path, args: &[&str]) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hermes-powerkit"));
    cmd.args(args)
        .env("HOME", home)
        .env("HERMES_HOME", hermes)
        .env("HERMES_POWERKIT_ROOT", install)
        .arg("--dest")
        .arg(install)
        .arg("--yes");
    cmd.output().unwrap()
}

#[test]
fn missing_manifest_fails_with_a_clear_error() {
    let (root, home, hermes, install) = fixture("missing");
    let missing = root.join("nope.json");
    let out = run_cli(
        &home,
        &hermes,
        &install,
        &[
            "build-private-profiles",
            "--dry-run",
            "--manifest",
            missing.to_str().unwrap(),
        ],
    );
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("manifest not found"), "{text}");
    assert!(!install.join("attic").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn cli_dry_run_prints_plan_and_writes_nothing() {
    let (root, home, hermes, install) = fixture("dry");
    let manifest = root.join("profiles.json");
    let out = run_cli(
        &home,
        &hermes,
        &install,
        &[
            "build-private-profiles",
            "--dry-run",
            "--manifest",
            manifest.to_str().unwrap(),
        ],
    );
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{text}");
    assert!(text.contains("would refresh"), "{text}");
    assert!(text.contains("overlay overlay.md"), "{text}");
    assert!(
        !text.contains("Harden our own apps"),
        "purpose leaked: {text}"
    );
    let pdir = hermes.join("profiles/example-private");
    assert_eq!(
        fs::read_to_string(pdir.join("SOUL.md")).unwrap(),
        "old soul\n"
    );
    assert!(!pdir.join("skills").exists());
    assert!(!install.join("attic").exists());

    // --json prints the same plan as machine-readable JSON
    let jout = run_cli(
        &home,
        &hermes,
        &install,
        &[
            "build-private-profiles",
            "--dry-run",
            "--json",
            "--manifest",
            manifest.to_str().unwrap(),
        ],
    );
    assert!(
        jout.status.success(),
        "{}",
        String::from_utf8_lossy(&jout.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&jout.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["dry_run"], true);
    assert!(v["steps"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["name"] == "example-private"));
    // still nothing written
    assert_eq!(
        fs::read_to_string(pdir.join("SOUL.md")).unwrap(),
        "old soul\n"
    );
    let _ = fs::remove_dir_all(&root);
}
