//! Fold `LESSONS.md` bullets into `SKILL.md` — the Rust port of the shared
//! `~/.agents/skills/.evolve/consolidate.py`.
//!
//! Protocol: `<skill>/LESSONS.md` is append-only (one dated bullet per lesson learned); this
//! module appends the bullets not already present under `## Lessons learned` in `SKILL.md`
//! and retires them into `LESSONS.absorbed.md` so they are never applied twice. Idempotent.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::util::{hermes_home, home, sh};

pub const MARKER: &str = "## Lessons learned";

#[derive(Default, Debug, Clone)]
pub struct AbsorbReport {
    pub added: usize,
    pub skipped: usize,
    pub touched: usize,
    pub orphans: Vec<String>,
}

/// Every skill library on this box: shared, the default profile's, every profile's.
pub fn default_roots(home_dir: &Path, hermes_dir: &Path) -> Vec<PathBuf> {
    let mut roots = vec![home_dir.join(".agents/skills"), hermes_dir.join("skills")];
    if let Ok(rd) = fs::read_dir(hermes_dir.join("profiles")) {
        let mut v: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path().join("skills"))
            .collect();
        v.sort();
        roots.extend(v);
    }
    roots.retain(|r| r.is_dir());
    roots
}

fn bullet_of(line: &str) -> Option<String> {
    let t = line.trim_start();
    let rest = t.strip_prefix('-').or_else(|| t.strip_prefix('*'))?;
    let rest = rest.trim();
    if rest.is_empty() {
        None
    } else {
        Some(rest.to_string())
    }
}

/// Bullets in LESSONS.md longer than 12 chars (stray dashes and headings are ignored).
pub fn read_lessons(path: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(bullet_of)
        .filter(|b| b.chars().count() > 12)
        .collect()
}

/// Compare lessons by meaning-ish, not whitespace: lowercase, punctuation stripped.
pub fn norm(text: &str) -> String {
    let low = text.to_lowercase();
    let joined = low.split_whitespace().collect::<Vec<_>>().join(" ");
    joined
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == ' ')
        .collect()
}

fn heading_of(line: &str) -> Option<String> {
    let t = line.trim_start();
    if !t.starts_with('#') {
        return None;
    }
    let rest = t.trim_start_matches('#').trim();
    if rest.is_empty() {
        None
    } else {
        Some(rest.to_string())
    }
}

fn today() -> String {
    let (ok, out) = sh("date", &["+%Y-%m-%d"]);
    if ok && !out.trim().is_empty() {
        out.trim().to_string()
    } else {
        crate::util::now_ts()
    }
}

/// One skill: returns (fresh lessons, skipped count).
pub fn absorb_skill(skill_dir: &Path, lessons: &[String]) -> Result<(Vec<String>, usize), String> {
    let skill_md = skill_dir.join("SKILL.md");
    if !skill_md.is_file() {
        return Err(format!(
            "{}/LESSONS.md has no SKILL.md beside it",
            skill_dir.display()
        ));
    }
    let body = fs::read_to_string(&skill_md).unwrap_or_default();
    let mut have: HashSet<String> = HashSet::new();
    for line in body.lines() {
        if let Some(b) = bullet_of(line) {
            have.insert(norm(&b));
        }
        if let Some(h) = heading_of(line) {
            have.insert(norm(&h));
        }
    }
    let mut fresh = Vec::new();
    let mut skipped = 0usize;
    for lesson in lessons {
        let key = norm(lesson);
        if have.contains(&key) {
            skipped += 1;
            continue;
        }
        have.insert(key);
        fresh.push(lesson.clone());
    }
    Ok((fresh, skipped))
}

fn write_absorbed(skill_dir: &Path, fresh: &[String], date: &str) -> Result<(), String> {
    let skill_md = skill_dir.join("SKILL.md");
    let body = fs::read_to_string(&skill_md).unwrap_or_default();
    let mut out = body.trim_end().to_string();
    if !out.contains(MARKER) {
        out.push_str("\n\n");
        out.push_str(MARKER);
        out.push_str("\n\n");
    }
    let block = fresh
        .iter()
        .map(|x| format!("- {x}"))
        .collect::<Vec<_>>()
        .join("\n");
    out.push_str(&format!("\n<!-- absorbed {date} -->\n{block}\n"));
    fs::write(&skill_md, out).map_err(|e| format!("write {}: {e}", skill_md.display()))?;
    Ok(())
}

/// Run the fold over `roots` (top-level skill dirs of each root, like the Python).
pub fn absorb_all_in(roots: &[PathBuf], apply: bool) -> AbsorbReport {
    let mut rep = AbsorbReport {
        ..Default::default()
    };
    let date = today();
    for root in roots {
        let Ok(rd) = fs::read_dir(root) else { continue };
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path())
            .collect();
        dirs.sort();
        for skill in dirs {
            let lessons_file = skill.join("LESSONS.md");
            let lessons = read_lessons(&lessons_file);
            if lessons.is_empty() {
                continue;
            }
            let (fresh, skipped) = match absorb_skill(&skill, &lessons) {
                Ok(x) => x,
                Err(_) => {
                    rep.orphans.push(format!(
                        "{}/{}",
                        root.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                        skill.file_name().and_then(|n| n.to_str()).unwrap_or("")
                    ));
                    continue;
                }
            };
            rep.added += fresh.len();
            rep.skipped += skipped;
            if !fresh.is_empty() && apply {
                rep.touched += 1;
                if let Err(e) = write_absorbed(&skill, &fresh, &date) {
                    rep.orphans.push(e);
                    continue;
                }
                // Everything in the file is either absorbed or already present: retire it.
                let absorbed = skill.join("LESSONS.absorbed.md");
                let block = lessons
                    .iter()
                    .map(|x| format!("- {x}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                let mut existing = fs::read_to_string(&absorbed).unwrap_or_default();
                existing.push_str(&format!("\n## absorbed {date}\n{block}\n"));
                let _ = fs::write(&absorbed, existing);
                let _ = fs::write(&lessons_file, "");
            }
        }
    }
    rep
}

/// Folds LESSONS.md into skill bodies for every library on this box.
pub fn absorb_all(apply: bool) -> AbsorbReport {
    let roots = default_roots(&home(), &hermes_home());
    absorb_all_in(&roots, apply)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "pk-lessons-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn folds_once_then_retires() {
        let root = tmp("fold");
        let skill = root.join("my-skill");
        fs::create_dir_all(&skill).unwrap();
        fs::write(skill.join("SKILL.md"), "# My skill\n\nBody.\n").unwrap();
        fs::write(
            skill.join("LESSONS.md"),
            "- 2026-12-18 — always check the file first because it matters a lot\n- short\n",
        )
        .unwrap();
        let rep = absorb_all_in(std::slice::from_ref(&root), true);
        assert_eq!(rep.added, 1, "{rep:?}");
        assert_eq!(rep.touched, 1);
        let body = fs::read_to_string(skill.join("SKILL.md")).unwrap();
        assert!(body.contains("## Lessons learned"));
        assert!(
            body.contains("- 2026-12-18 — always check the file first because it matters a lot")
        );
        assert_eq!(fs::read_to_string(skill.join("LESSONS.md")).unwrap(), "");
        assert!(fs::read_to_string(skill.join("LESSONS.absorbed.md"))
            .unwrap()
            .contains("always check the file"));
        // second run: nothing new, no duplicate bullets.
        let rep2 = absorb_all_in(std::slice::from_ref(&root), true);
        assert_eq!(rep2.added, 0);
        let body2 = fs::read_to_string(skill.join("SKILL.md")).unwrap();
        assert_eq!(body2.matches("always check the file first").count(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn dry_run_writes_nothing() {
        let root = tmp("dry");
        let skill = root.join("s2");
        fs::create_dir_all(&skill).unwrap();
        fs::write(skill.join("SKILL.md"), "# S2\n").unwrap();
        fs::write(
            skill.join("LESSONS.md"),
            "- a lesson that is long enough to count\n",
        )
        .unwrap();
        let rep = absorb_all_in(std::slice::from_ref(&root), false);
        assert_eq!(rep.added, 1);
        assert!(!fs::read_to_string(skill.join("SKILL.md"))
            .unwrap()
            .contains("Lessons learned"));
        assert!(!fs::read_to_string(skill.join("LESSONS.md"))
            .unwrap()
            .is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}
