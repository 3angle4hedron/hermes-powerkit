//! Local-model packs from Hermes profiles.
//!
//! Every profile kept in the Powerkit setup (the `default` profile and every named profile)
//! becomes a LittleBit business pack: `littlebit --root <root> packs from-profile <name>` reads
//! the profile's SOUL role, description and focused `skills/` tree and writes a verified pack
//! (`<root>/packs/<slug>.json` + `<root>/packs/<slug>/skills/`). The default profile has no
//! directory under `~/.hermes/profiles`, so it is staged from `~/.hermes/SOUL.md`, its
//! description and the shared skill library.

use std::fs;
use std::path::{Path, PathBuf};

use crate::util::{home, Step};

pub const DEFAULT_ROOT_REL: &str = ".local/share/littlebit";

#[derive(Default, Clone, Debug)]
pub struct PacksReport {
    pub built: Vec<String>,
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
    pub verified: bool,
    pub verify_detail: String,
}

/// Directory where LittleBit packs for the saved profiles live.
pub fn default_root() -> PathBuf {
    home().join(DEFAULT_ROOT_REL)
}

/// Profile names to build packs for: the `default` profile plus every directory under the
/// Hermes profiles home (hidden directories skipped).
pub fn profile_names(hermes_dir: &Path) -> Vec<String> {
    let mut names = vec!["default".to_string()];
    if let Ok(rd) = fs::read_dir(hermes_dir.join("profiles")) {
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path())
            .collect();
        dirs.sort();
        for d in dirs {
            let n = d
                .file_name()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_default();
            if !n.is_empty()
                && !n.starts_with('.')
                && !d.join("SOUL.md").exists()
                && !d.join("profile.yaml").exists()
            {
                continue;
            }
            if !n.is_empty() && !n.starts_with('.') {
                names.push(n);
            }
        }
    }
    names
}

/// Stage a fake profile directory for `default` so `packs from-profile default` can read it:
/// SOUL.md from `~/.hermes/SOUL.md`, a profile.yaml description, and `skills` symlinked to the
/// shared library (`~/.agents/skills`).
fn stage_default_profile(hermes_dir: &Path, staging: &Path) -> Result<(), String> {
    let dir = staging.join("default");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    let soul = hermes_dir.join("SOUL.md");
    if soul.is_file() {
        let _ = fs::copy(&soul, dir.join("SOUL.md"));
    }
    let desc = "Default Hermes profile -- every skill in the shared library, full build rules and default SOUL.";
    let _ = fs::write(
        dir.join("profile.yaml"),
        format!("name: default\ndescription: {desc}\n"),
    );
    let shared = home().join(".agents/skills");
    let link = dir.join("skills");
    #[cfg(unix)]
    {
        if shared.is_dir() {
            let _ = std::os::unix::fs::symlink(&shared, &link);
        }
    }
    Ok(())
}

fn which_littlebit() -> Option<PathBuf> {
    crate::util::which("littlebit").or_else(|| {
        let p = home().join(".local/bin/littlebit");
        p.exists().then_some(p)
    })
}

/// Build a pack per profile under `<root>/packs` (default root `~/.local/share/littlebit`).
/// Existing packs are left alone unless `force`; the result is verified with
/// `littlebit --root <root> packs verify`. Never deletes: `--force` lets littlebit archive the old
/// pack under `<root>/attic/`.
pub fn run(hermes_dir: &Path, root: &Path, apply: bool, force: bool) -> Step {
    let packs_dir = root.join("packs");
    let _ = fs::create_dir_all(&packs_dir);
    let names = profile_names(hermes_dir);
    let Some(lb) = which_littlebit() else {
        return Step::new(
            "littlebit-packs",
            false,
            format!(
                "littlebit binary not found ({} profile(s) to pack)",
                names.len()
            ),
        );
    };
    let lb_s = lb.to_string_lossy().to_string();
    let root_s = root.to_string_lossy().to_string();
    let profiles_home = hermes_dir.join("profiles");
    let profiles_home_s = profiles_home.to_string_lossy().to_string();
    let mut rep = PacksReport::default();
    let mut stages: Vec<PathBuf> = Vec::new();
    for name in &names {
        let pack_file = packs_dir.join(format!("{}.json", slug(name)));
        if pack_file.is_file() && !force {
            rep.skipped.push(name.clone());
            continue;
        }
        if !apply {
            rep.built.push(format!("{name} (would build)"));
            continue;
        }
        let (phome, pname) = if name == "default" {
            let staging =
                std::env::temp_dir().join(format!("pk-lb-default-{}", crate::util::now_ts()));
            let _ = fs::create_dir_all(&staging);
            if let Err(e) = stage_default_profile(hermes_dir, &staging) {
                rep.errors.push(e);
                continue;
            }
            stages.push(staging.clone());
            (staging.to_string_lossy().to_string(), "default".to_string())
        } else {
            (profiles_home_s.clone(), name.clone())
        };
        let mut args: Vec<String> = vec![
            "--root".into(),
            root_s.clone(),
            "packs".into(),
            "from-profile".into(),
            pname.clone(),
            "--profile-home".into(),
            phome,
        ];
        if force {
            args.push("--force".into());
        }
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let (ok, out) = crate::util::sh(&lb_s, &arg_refs);
        if ok {
            rep.built.push(name.clone());
        } else {
            rep.errors.push(format!(
                "{name}: {}",
                out.lines()
                    .last()
                    .unwrap_or("littlebit from-profile failed")
            ));
        }
    }
    for st in &stages {
        let _ = fs::remove_dir_all(st);
    }
    if apply && rep.built.iter().any(|b| !b.ends_with("(would build)")) {
        let (ok, out) = crate::util::sh(&lb_s, &["--root", &root_s, "packs", "verify"]);
        rep.verified = ok;
        rep.verify_detail = out.lines().last().unwrap_or("").to_string();
    } else {
        rep.verified = true;
        rep.verify_detail = "not run (nothing built)".into();
    }
    let ok = rep.errors.is_empty() && rep.verified;
    let detail = format!(
        "root {} · {} pack(s) built, {} kept, {} error(s); verify: {}",
        root.display(),
        rep.built.len(),
        rep.skipped.len(),
        rep.errors.len(),
        if rep.verified { "ok" } else { "FAILED" }
    );
    let mut st = Step::new("littlebit-packs", ok, detail);
    if !rep.errors.is_empty() {
        st.detail.push_str(&format!(" — {}", rep.errors.join("; ")));
    }
    st
}

/// Pack slug from a profile name (lowercase alnum + dashes).
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_and_profile_names() {
        assert_eq!(slug("web-builder"), "web-builder");
        assert_eq!(slug("Arena Storefront"), "arena-storefront");
        let root = std::env::temp_dir().join(format!(
            "pk-lbp-{}-{}",
            std::process::id(),
            crate::util::now_ts()
        ));
        let hh = root.join("hermes");
        fs::create_dir_all(hh.join("profiles/web-builder")).unwrap();
        fs::create_dir_all(hh.join("profiles/.hidden")).unwrap();
        fs::write(hh.join("profiles/web-builder/SOUL.md"), "x").unwrap();
        let names = profile_names(&hh);
        assert_eq!(names.first().map(|s| s.as_str()), Some("default"));
        assert!(names.contains(&"web-builder".to_string()));
        assert!(!names.iter().any(|n| n == ".hidden"));
        let _ = fs::remove_dir_all(&root);
    }
}
