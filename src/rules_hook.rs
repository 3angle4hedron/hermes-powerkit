//! Best-effort bridge to the `hermes-rules` binary: auto-ingest + build + deploy the SOUL
//! before setup/consolidate overwrite anything, and install the hourly timer + post-commit hook.

use std::fs;
use std::path::{Path, PathBuf};

use crate::util::{archive_path, hermes_home, home, now_ts, sh, which, Step};

pub const SERVICE: &str = include_str!("../assets/systemd/hermes-rules.service");
pub const TIMER: &str = include_str!("../assets/systemd/hermes-rules.timer");
pub const POST_COMMIT: &str = include_str!("../assets/hooks/post-commit");
pub const HOOK_MARKER: &str = "hermes-rules build --check";

/// Locate `hermes-rules`: PATH, `~/.local/bin`, then the local repo build outputs.
pub fn binary_path() -> Option<PathBuf> {
    if let Some(p) = which("hermes-rules") {
        return Some(p);
    }
    [
        home().join(".local/bin/hermes-rules"),
        home().join("projects/hermes-powerkit/target/release/hermes-rules"),
        home().join("projects/hermes-powerkit/target/debug/hermes-rules"),
    ]
    .into_iter()
    .find(|cand| cand.is_file())
}

fn summary_line(out: &str) -> String {
    out.lines()
        .find(|l| l.starts_with("auto (") || l.starts_with("built ") || l.starts_with("deploy ("))
        .unwrap_or("")
        .to_string()
}

/// Run `hermes-rules auto --apply` then `hermes-rules deploy --quiet` for `install_root`.
/// Returns `None` when the binary is not installed (caller falls back to its own SOUL write).
pub fn run_auto_apply(install_root: &Path) -> Option<Step> {
    let bin = binary_path()?;
    let b = bin.to_string_lossy().to_string();
    let root = install_root.to_string_lossy().to_string();
    let (ok_auto, out_auto) = sh(&b, &["auto", "--apply", "--repo", &root]);
    let (ok_deploy, out_deploy) = sh(&b, &["deploy", "--quiet", "--repo", &root]);
    let ok = ok_auto && ok_deploy;
    let auto_sum = summary_line(&out_auto);
    let detail = if ok {
        format!(
            "{}; {}",
            if auto_sum.is_empty() {
                "auto ok".to_string()
            } else {
                auto_sum
            },
            "default + profile SOULs deployed"
        )
    } else {
        let mut parts = Vec::new();
        if !ok_auto {
            parts.push(format!(
                "auto failed: {}",
                out_auto.lines().last().unwrap_or("no output")
            ));
        }
        if !ok_deploy {
            parts.push(format!(
                "deploy failed: {}",
                out_deploy.lines().last().unwrap_or("no output")
            ));
        }
        parts.join("; ")
    };
    Some(Step::new("rules", ok, detail))
}

/// Install the hourly `hermes-rules.timer` user unit (and enable it) best-effort.
pub fn install_timer(attic: &Path) -> Step {
    let unit_dir = home().join(".config/systemd/user");
    if let Err(e) = fs::create_dir_all(&unit_dir) {
        return Step::new(
            "rules-timer",
            false,
            format!("mkdir {}: {e}", unit_dir.display()),
        );
    }
    let ts = now_ts();
    let mut changed = false;
    for (name, body) in [
        ("hermes-rules.service", SERVICE),
        ("hermes-rules.timer", TIMER),
    ] {
        let target = unit_dir.join(name);
        let same = fs::read_to_string(&target)
            .map(|s| s == body)
            .unwrap_or(false);
        if same {
            continue;
        }
        if target.exists() {
            let _ = archive_path(attic, &format!("setup-{ts}"), &target, name);
        }
        if let Err(e) = fs::write(&target, body) {
            return Step::new(
                "rules-timer",
                false,
                format!("write {}: {e}", target.display()),
            );
        }
        changed = true;
    }
    if which("systemctl").is_none() {
        return Step::new(
            "rules-timer",
            true,
            "unit files installed; systemctl missing — enable manually",
        );
    }
    if changed {
        let _ = sh("systemctl", &["--user", "daemon-reload"]);
    }
    let (ok, out) = sh(
        "systemctl",
        &["--user", "enable", "--now", "hermes-rules.timer"],
    );
    if !ok {
        // no user systemd bus (e.g. headless container) is not a setup failure
        let note = out.lines().last().unwrap_or("").to_string();
        return Step::new(
            "rules-timer",
            true,
            format!("unit files installed; enable skipped ({note})"),
        );
    }
    let (_, state) = sh("systemctl", &["--user", "is-active", "hermes-rules.timer"]);
    Step::new(
        "rules-timer",
        true,
        format!(
            "hermes-rules.timer {} (hourly: auto --apply && deploy --quiet){}{}",
            if state.trim() == "active" {
                "active"
            } else {
                "enabled"
            },
            if changed { "; units updated" } else { "" },
            ""
        ),
    )
}

/// Install `assets/hooks/post-commit` into the repo's `.git/hooks` (never clobbers a foreign hook).
pub fn install_hook(install_root: &Path) -> Step {
    let hooks = install_root.join(".git/hooks");
    if !hooks.is_dir() {
        return Step::new("rules-hook", true, "skipped (not a git checkout)");
    }
    let target = hooks.join("post-commit");
    if let Ok(existing) = fs::read_to_string(&target) {
        if existing.contains(HOOK_MARKER) {
            if existing == POST_COMMIT {
                return Step::new("rules-hook", true, "post-commit hook already installed");
            }
            if let Err(e) = fs::write(&target, POST_COMMIT) {
                return Step::new(
                    "rules-hook",
                    false,
                    format!("write {}: {e}", target.display()),
                );
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o755));
            }
            return Step::new("rules-hook", true, "post-commit hook updated");
        }
        return Step::new(
            "rules-hook",
            true,
            "kept existing foreign post-commit hook (see assets/hooks/post-commit)",
        );
    }
    if let Err(e) = fs::write(&target, POST_COMMIT) {
        return Step::new(
            "rules-hook",
            false,
            format!("write {}: {e}", target.display()),
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o755));
    }
    Step::new("rules-hook", true, "installed .git/hooks/post-commit")
}

/// Both repo-side wiring steps (timer + hook). Profile SOULs are already handled by deploy.
pub fn install_wiring(install_root: &Path, attic: &Path) -> Vec<Step> {
    let mut steps = vec![install_timer(attic)];
    steps.push(install_hook(install_root));
    // `hermes_home` is referenced so the bridge stays in sync with the same root util uses.
    let _ = hermes_home();
    steps
}
