//! Hermes Agent host patch owned by the Powerkit.
//!
//! Hermes seeds a brand-new profile's `SOUL.md` from its generic `DEFAULT_SOUL_MD` template
//! (`hermes_cli/profiles_initialization.py`). The Powerkit wants every new SOUL built off the
//! default profile's SOUL (`~/.hermes/SOUL.md`) instead. This module applies that one-line
//! behaviour change in place, idempotently; `setup` and `consolidate` re-apply it so a
//! `hermes update` that restores the stock line gets patched again.

use std::fs;
use std::path::{Path, PathBuf};

use crate::util::{home, Step};

const MARKER: &str = "default_soul = profile_dir.parent.parent / \"SOUL.md\"";

const OLD_LINE: &str = "        _seed_file_if_missing(profile_dir / \"SOUL.md\", DEFAULT_SOUL_MD)";

const NEW_BLOCK: &str = r#"        template = DEFAULT_SOUL_MD
        # Powerkit: every new SOUL is built off the default profile's SOUL (persona + rules),
        # not the generic template. Staging sits beside the final profile dir under profiles/.
        try:
            default_soul = profile_dir.parent.parent / "SOUL.md"
            if default_soul.is_file():
                text = default_soul.read_text(encoding="utf-8")
                if text.strip():
                    template = text
        except OSError:
            pass
        _seed_file_if_missing(profile_dir / "SOUL.md", template)"#;

/// Where the installed Hermes Agent source tree lives.
pub fn hermes_agent_dir() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("HERMES_AGENT_DIR") {
        let p = PathBuf::from(v);
        if p.join("hermes_cli/profiles_initialization.py").is_file() {
            return Some(p);
        }
    }
    let candidates = [
        home().join(".hermes/hermes-agent"),
        PathBuf::from("/opt/hermes/hermes-agent"),
        PathBuf::from("/usr/local/lib/hermes-agent"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("hermes_cli/profiles_initialization.py").is_file())
}

/// Apply the default-SOUL seeding patch. Returns a Step describing what happened.
pub fn ensure_default_soul_seeding() -> Step {
    ensure_default_soul_seeding_at(&home().join(".hermes/hermes-agent"))
}

pub fn ensure_default_soul_seeding_at(agent_dir: &Path) -> Step {
    let path = agent_dir.join("hermes_cli/profiles_initialization.py");
    if !path.is_file() {
        // Try the resolver (env var / other install locations) before giving up.
        if let Some(alt) = hermes_agent_dir() {
            return ensure_file(&alt.join("hermes_cli/profiles_initialization.py"));
        }
        return Step::new(
            "hermes-soul-seed",
            false,
            format!("hermes install not found (no {})", path.display()),
        );
    }
    ensure_file(&path)
}

fn ensure_file(path: &Path) -> Step {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            return Step::new(
                "hermes-soul-seed",
                false,
                format!("read {}: {e}", path.display()),
            )
        }
    };
    if text.contains(MARKER) {
        return Step::new(
            "hermes-soul-seed",
            true,
            "already patched: new profiles seed SOUL from the default profile's SOUL",
        );
    }
    if !text.contains(OLD_LINE) {
        return Step::new(
            "hermes-soul-seed",
            false,
            format!(
                "{} changed shape (seed line not found) - re-check the Hermes update",
                path.display()
            ),
        );
    }
    let updated = text.replacen(OLD_LINE, NEW_BLOCK, 1);
    match fs::write(path, updated) {
        Ok(_) => Step::new(
            "hermes-soul-seed",
            true,
            format!(
                "patched {}: new profiles build SOUL off the default SOUL",
                path.display()
            ),
        ),
        Err(e) => Step::new(
            "hermes-soul-seed",
            false,
            format!("write {}: {e}", path.display()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_stock_file_once_and_is_idempotent() {
        let root = std::env::temp_dir().join(format!(
            "pk-patch-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dir = root.join("hermes-agent/hermes_cli");
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("profiles_initialization.py");
        let stock = format!(
            "def finish_profile_layout():\n    from hermes_cli.default_soul import DEFAULT_SOUL_MD\n{OLD_LINE}\n    return\n"
        );
        fs::write(&f, &stock).unwrap();

        let st = ensure_default_soul_seeding_at(&root.join("hermes-agent"));
        assert!(st.ok, "{st:?}");
        let after = fs::read_to_string(&f).unwrap();
        assert!(after.contains(MARKER));
        assert!(after.contains("_seed_file_if_missing(profile_dir / \"SOUL.md\", template)"));
        assert!(
            !after.contains("_seed_file_if_missing(profile_dir / \"SOUL.md\", DEFAULT_SOUL_MD)")
        );

        // second run: no change, reports already patched
        let st2 = ensure_default_soul_seeding_at(&root.join("hermes-agent"));
        assert!(st2.ok);
        assert!(st2.detail.contains("already patched"), "{st2:?}");
        assert_eq!(fs::read_to_string(&f).unwrap(), after);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unknown_layout_reports_not_ok() {
        let root = std::env::temp_dir().join(format!(
            "pk-patch-x-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dir = root.join("hermes-agent/hermes_cli");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("profiles_initialization.py"), "something else\n").unwrap();
        let st = ensure_default_soul_seeding_at(&root.join("hermes-agent"));
        assert!(!st.ok);
        let _ = fs::remove_dir_all(&root);
    }
}
