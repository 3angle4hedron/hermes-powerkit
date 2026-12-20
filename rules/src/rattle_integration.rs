//! Wiring to the Rattle build of the hermes-rules auto-rule decision core.
//!
//! The core is a separate process that speaks the wire format in `rules/WIRE.md` on stdin/stdout
//! (never FFI). Rattle emits static x86-64 Linux only, so on every other target — or when the
//! binary is absent, exits non-zero or answers anything unexpected — the pure-Rust twin in
//! [`crate::rattle_wire`] answers instead.
//!
//! The compiler (`rattle build`) is not the core: this module must never point at
//! `~/.local/share/rattle-toolchain/rattle-main/rattle/build/rattle`. The core binary is looked
//! up at `HERMES_RULES_RATTLE_BIN` when set, then at `rattle/build/hermes-rules-rattle` beside
//! the crate (built by `rattle/build.sh`).

use crate::auto;
use crate::modules;
use crate::rattle_wire;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Result of one core invocation.
#[derive(Debug)]
pub struct RattleResult {
    /// Exit code of the core process.
    pub status: i32,
    /// Captured stdout.
    pub stdout: String,
    /// Captured stderr.
    pub stderr: String,
}

/// True when this build runs on the only target Rattle emits binaries for.
pub fn is_supported_target() -> bool {
    cfg!(all(target_arch = "x86_64", target_os = "linux"))
}

/// Path of the Rattle core binary, or `None` when no binary has been built/installed.
pub fn core_binary() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("HERMES_RULES_RATTLE_BIN") {
        if !path.is_empty() {
            let p = PathBuf::from(path);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../rattle/build/hermes-rules-rattle");
    if p.is_file() {
        return Some(p);
    }
    None
}

/// Run the core process on one wire request. `None` when the binary is missing or cannot spawn.
pub fn run_core(binary: &std::path::Path, request: &str) -> Option<RattleResult> {
    let mut child = Command::new(binary)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    child
        .stdin
        .take()
        .and_then(|mut stdin| stdin.write_all(request.as_bytes()).ok())?;
    let output = child.wait_with_output().ok()?;
    Some(RattleResult {
        status: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Run the core binary and return its response line (LF stripped), or `None` on any failure.
fn ask_core(request: &str) -> Option<String> {
    if !is_supported_target() {
        return None;
    }
    let binary = core_binary()?;
    let res = run_core(&binary, request)?;
    if res.status != 0 {
        return None;
    }
    if !res.stdout.ends_with('\n') {
        return None;
    }
    let line = res.stdout.trim_end_matches('\n').to_string();
    if line.is_empty() || line.starts_with("ERR ") {
        None
    } else {
        Some(line)
    }
}

fn hex_field(line: &str, idx: usize) -> Option<String> {
    let tok = line.split(' ').nth(idx)?;
    rattle_wire::unhex(tok).ok()
}

/// Condense one raw candidate via the Rattle core when available, else via the Rust twin.
pub fn condense(raw: &str, login_user: &str) -> Result<String, String> {
    let req = rattle_wire::encode_condense(raw, login_user);
    if let Some(line) = ask_core(&req) {
        if let Some(text) = hex_field(&line, 1) {
            return Ok(text);
        }
    }
    auto::condense(raw, login_user)
}

/// Near-duplicate decision via the Rattle core when available, else via the Rust twin.
pub fn near_dup(a: &str, b: &str) -> bool {
    let req = rattle_wire::encode_neardup(a, b);
    if let Some(line) = ask_core(&req) {
        if line == "DUP" {
            return true;
        }
        if line == "NO" {
            return false;
        }
    }
    auto::jaccard(a, b) >= auto::NEAR_DUP_THRESHOLD
}

/// Suggested slug via the Rattle core when available, else via the Rust twin.
pub fn suggest_slug(text: &str) -> String {
    let req = rattle_wire::encode_slug(text);
    if let Some(line) = ask_core(&req) {
        if let Some(slug) = hex_field(&line, 1) {
            return slug;
        }
    }
    modules::suggest_slug(text)
}

/// Unique slug via the Rattle core when available, else via the Rust twin.
pub fn unique_slug(base: &str, taken: &[&str]) -> String {
    let req = rattle_wire::encode_unique(base, taken);
    if let Some(line) = ask_core(&req) {
        if let Some(slug) = hex_field(&line, 1) {
            return slug;
        }
    }
    modules::unique_slug(base, taken.iter().copied())
}

/// One admission decision: the condensed rule text plus its unique slug, or the skip reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    /// A new rule text and its unique slug.
    New { text: String, slug: String },
    /// Not admitted; the reason token (`personal-data`, `duplicate:0`, ...).
    Skip(String),
}

/// Decide whether a candidate rule is admitted, using the Rattle core when available and the
/// Rust twin otherwise. Both answer the same wire request.
pub fn admit(
    raw: &str,
    login_user: &str,
    hint: &str,
    existing: &[&str],
    taken: &[&str],
) -> Admission {
    let req = rattle_wire::encode_admit(raw, login_user, hint, existing, taken);
    if let Some(line) = ask_core(&req) {
        let parts: Vec<&str> = line.split(' ').collect();
        if parts.len() == 3 && parts[0] == "NEW" {
            if let (Ok(text), Ok(slug)) =
                (rattle_wire::unhex(parts[1]), rattle_wire::unhex(parts[2]))
            {
                return Admission::New { text, slug };
            }
        } else if parts.len() == 2 && parts[0] == "SKIP" {
            return Admission::Skip(parts[1].to_string());
        }
    }
    admit_twin(raw, login_user, hint, existing, taken)
}

fn admit_twin(
    raw: &str,
    login_user: &str,
    hint: &str,
    existing: &[&str],
    taken: &[&str],
) -> Admission {
    let text = match auto::condense(raw, login_user) {
        Ok(t) => t,
        Err(reason) => return Admission::Skip(reason),
    };
    let norm = auto::normalize_rule_text(&text);
    for (i, ex) in existing.iter().enumerate() {
        if auto::normalize_rule_text(ex) == norm {
            return Admission::Skip(format!("duplicate:{i}"));
        }
        if auto::jaccard(ex, &text) >= auto::NEAR_DUP_THRESHOLD {
            return Admission::Skip(format!("near-duplicate:{i}"));
        }
    }
    let base = if hint.is_empty() {
        modules::suggest_slug(&text)
    } else {
        hint.to_string()
    };
    let slug = modules::unique_slug(&base, taken.iter().copied());
    Admission::New { text, slug }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn condense_always_answers_like_the_twin() {
        let raw = "- 2026-12-01 — Prefer `cargo fmt` over hand wrapping.";
        let got = condense(raw, "hunter");
        let twin = auto::condense(raw, "hunter");
        assert_eq!(got, twin);
    }

    #[test]
    fn core_binary_never_points_at_the_rattle_compiler() {
        if let Some(path) = core_binary() {
            let text = path.to_string_lossy().to_string();
            assert!(
                !text.contains("rattle-toolchain"),
                "core binary must be the built core, not the compiler: {text}"
            );
        }
    }

    #[test]
    fn admission_matches_twin() {
        let got = admit(
            "Always run the tests before claiming done.",
            "hunter",
            "",
            &["Never run the tests before claiming done."],
            &["run-tests"],
        );
        assert!(matches!(got, Admission::Skip(_)));
    }
}
