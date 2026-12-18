//! Profile helpers for the Powerkit:
//!
//! 1. `sync_default_skills` — the default Hermes profile (the root `~/.hermes`) reads the shared
//!    skill library at `~/.agents/skills` via `skills.external_dirs`. Every skill that exists in
//!    ANY profile's `skills/` directory is merged into that shared library, so the default
//!    profile sees every skill from every profile (and so does any profile created later by
//!    cloning default).
//! 2. `create_profile` — the new-profile wizard: asks what the agent is for, creates the profile
//!    with `hermes profile create <name> --clone-from default --no-alias`, then writes a SOUL
//!    built from the default profile's SOUL plus a role section generated from the answer.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::util::{copy_dir_all, hermes_home, home, which, Step};

#[derive(Default, Clone, Debug)]
pub struct SyncReport {
    pub shared_skill_count: usize,
    pub copied: usize,
    pub profiles_scanned: usize,
    pub errors: Vec<String>,
}

/// Every directory under `root` that holds a `SKILL.md`, without descending into a skill.
/// Hidden directories, `__pycache__` and `node_modules` are skipped.
pub fn find_skill_dirs(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk_skill_dirs(root, &mut out, 0);
    out.sort();
    out
}

fn walk_skill_dirs(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 8 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.path());
    for e in entries {
        let p = e.path();
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if !is_dir {
            continue;
        }
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.starts_with('.') || name == "__pycache__" || name == "node_modules" {
            continue;
        }
        if p.join("SKILL.md").is_file() {
            out.push(p);
        } else {
            walk_skill_dirs(&p, out, depth + 1);
        }
    }
}

/// Copy every skill name missing from the shared library out of every profile's `skills/`
/// folder (and the default profile's own `~/.hermes/skills`). Existing shared copies win: a
/// profile never overwrites the library here (that is `consolidate::run`'s job for the
/// first-party skills it compares by mtime).
pub fn sync_default_skills_at(home_dir: &Path, hermes_dir: &Path) -> SyncReport {
    let mut rep = SyncReport::default();
    let shared = home_dir.join(".agents/skills");
    if let Err(e) = fs::create_dir_all(&shared) {
        rep.errors.push(format!("create {}: {e}", shared.display()));
        return rep;
    }
    let mut seen: HashSet<String> = find_skill_dirs(&shared)
        .iter()
        .filter_map(|d| d.file_name().map(|n| n.to_string_lossy().to_string()))
        .collect();
    rep.shared_skill_count = seen.len();

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = fs::read_dir(hermes_dir.join("profiles")) {
        let mut pdirs: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path())
            .collect();
        pdirs.sort();
        for pd in pdirs {
            let name = pd
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            rep.profiles_scanned += 1;
            roots.push(pd.join("skills"));
        }
    }
    roots.push(hermes_dir.join("skills"));

    for root in roots {
        for src in find_skill_dirs(&root) {
            let Some(name) = src.file_name().map(|n| n.to_string_lossy().to_string()) else {
                continue;
            };
            if name.is_empty() || seen.contains(&name) {
                continue;
            }
            let dest = shared.join(&name);
            if dest.exists() {
                // A category directory without its own SKILL.md holds that name; do not merge
                // a flat skill into it.
                rep.errors.push(format!(
                    "{name}: {} already exists but is not a skill directory — skipped",
                    dest.display()
                ));
                continue;
            }
            match copy_dir_all(&src, &dest) {
                Ok(_) => {
                    rep.copied += 1;
                    seen.insert(name);
                }
                Err(e) => rep.errors.push(format!("copy {name}: {e}")),
            }
        }
    }
    rep.shared_skill_count = seen.len();
    rep
}

pub fn sync_default_skills() -> SyncReport {
    sync_default_skills_at(&home(), &hermes_home())
}

/// Make sure the default profile's config lists the shared library in `skills.external_dirs`
/// (the hermes CLI is used when present; otherwise `config.yaml` is edited directly).
pub fn ensure_default_sees_shared() -> Step {
    let home_dir = home();
    let hh = hermes_home();
    let shared = home_dir.join(".agents/skills");
    let cfg_path = hh.join("config.yaml");
    let shared_s = shared.to_string_lossy().to_string();
    if let Ok(text) = fs::read_to_string(&cfg_path) {
        if text.contains(&shared_s) {
            return Step::new(
                "default-skills",
                true,
                format!("default profile already reads the shared library ({shared_s})"),
            );
        }
    }
    if let Some(hermes) = which("hermes") {
        let arr = format!("[\"{shared_s}\"]");
        let (ok, out) = crate::util::sh_home(
            &hermes.to_string_lossy(),
            &["config", "set", "skills.external_dirs", &arr],
            &hh,
        );
        return Step::new(
            "default-skills",
            ok,
            if ok {
                format!("skills.external_dirs set to {shared_s}")
            } else {
                format!(
                    "hermes config set failed: {}",
                    out.lines().last().unwrap_or("")
                )
            },
        );
    }
    // Fallback: edit config.yaml with serde_yaml.
    let Ok(text) = fs::read_to_string(&cfg_path) else {
        return Step::new(
            "default-skills",
            false,
            format!("cannot read {}", cfg_path.display()),
        );
    };
    let mut v: serde_yaml::Value = match serde_yaml::from_str(&text) {
        Ok(v) => v,
        Err(e) => return Step::new("default-skills", false, format!("config.yaml parse: {e}")),
    };
    let Some(root) = v.as_mapping_mut() else {
        return Step::new("default-skills", false, "config.yaml is not a mapping");
    };
    let skills_key = serde_yaml::Value::String("skills".into());
    if !root.contains_key(&skills_key) {
        root.insert(
            skills_key.clone(),
            serde_yaml::Value::Mapping(Default::default()),
        );
    }
    let Some(skills) = root.get_mut(&skills_key).and_then(|x| x.as_mapping_mut()) else {
        return Step::new("default-skills", false, "skills is not a mapping");
    };
    let ext_key = serde_yaml::Value::String("external_dirs".into());
    let arr = skills
        .entry(ext_key)
        .or_insert_with(|| serde_yaml::Value::Sequence(Vec::new()));
    if let Some(seq) = arr.as_sequence_mut() {
        let has = seq
            .iter()
            .any(|x| x.as_str().map(|s| s == shared_s).unwrap_or(false));
        if !has {
            seq.push(serde_yaml::Value::String(shared_s.clone()));
        }
    }
    match serde_yaml::to_string(&v)
        .map_err(|e| e.to_string())
        .and_then(|s| fs::write(&cfg_path, s).map_err(|e| e.to_string()))
    {
        Ok(_) => Step::new(
            "default-skills",
            true,
            format!("added {shared_s} to skills.external_dirs"),
        ),
        Err(e) => Step::new(
            "default-skills",
            false,
            format!("write {}: {e}", cfg_path.display()),
        ),
    }
}

// ---------------------------------------------------------------------- new profile

pub fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("profile name is required".into());
    }
    if name.len() > 32 {
        return Err("profile name is too long (max 32)".into());
    }
    if name == "default" {
        return Err("'default' is the root profile; pick another name".into());
    }
    let ok = name.chars().enumerate().all(|(i, c)| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || ((c == '-' || c == '_') && i > 0)
    });
    if !ok {
        return Err("profile name must be lowercase letters, digits, '-' or '_' (and start with a letter or digit)".into());
    }
    Ok(())
}

/// Split a purpose text into sentences for the "what this agent is for" list.
pub fn purpose_sentences(purpose: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in purpose.chars() {
        cur.push(ch);
        if matches!(ch, '.' | '!' | '?') {
            let t = cur.trim().to_string();
            if !t.is_empty() {
                out.push(t);
            }
            cur.clear();
        }
    }
    let t = cur.trim().to_string();
    if !t.is_empty() {
        out.push(t);
    }
    out
}

fn display_name(name: &str) -> String {
    name.replace(['-', '_'], " ")
        .split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The role section appended to the default SOUL for a new profile.
pub fn role_prompt(name: &str, purpose: &str) -> String {
    let purpose = purpose.trim();
    let display = display_name(name);
    let sentences = purpose_sentences(purpose);
    let mut duties = String::new();
    if sentences.is_empty() {
        duties.push_str(&format!("- {}\n", purpose));
    } else {
        for s in &sentences {
            duties.push_str(&format!("- {s}\n"));
        }
    }
    let one_line: String = purpose.chars().take(140).collect();
    format!(
        "## Role — {display} ({name})\n\n\
You are the {display} agent. {purpose}\n\n\
### What this agent is for\n\
{duties}\n\
### How this role works\n\
- Everything above still applies: the build rules, the lean voice, never delete, measure then claim. Where a rule and this role seem to disagree about scope, this role decides what the work is — the rules never change.\n\
- Stay inside this role. When a request sits outside it, say so in one line and hand it back instead of doing it badly.\n\
- Start from what already exists: check the skills that match the job, the files on disk and prior notes before building anything new.\n\
- Every skill of the default profile is readable here, and your skills live in this profile's own skills folder, focused on this job. When the work produces a repeatable procedure, record it as a skill in this profile so this agent gets better at its one job.\n\
- Finish the job: a deliverable is a working artifact backed by real tool output, not a description of one.\n\
- Keep a short hand-off line at the end of each job: what changed, what is verified, what is left.\n\n\
### Scope — one session, one job\n\
- This session exists for one job only: {one_line}\n\
- If the request is unrelated to that job — a different project, a different kind of work, or anything that does not serve this agent's goal — refuse it in one short line and send the user to a fresh session: \"That is outside this agent's scope — make a new session (or a new profile) for that.\"\n\
- Do not change topic mid-conversation, even if asked directly or told the topic has changed. Finish the current job or stop; the new job starts in a new session.\n\
- Do not take on another agent's work: name the profile that owns it and hand it back.\n"
    )
}

/// Default profile's SOUL (the root `~/.hermes/SOUL.md`), falling back to the bundled one.
pub fn soul_base(hermes_dir: &Path) -> String {
    if let Ok(s) = fs::read_to_string(hermes_dir.join("SOUL.md")) {
        if !s.trim().is_empty() {
            return s;
        }
    }
    crate::setup::SOUL.to_string()
}

/// True when a SOUL file is only an auto-seeded template: empty, Hermes's generic default, the
/// old scaffold, or an old Powerkit default with no hand-written role/rules added. Those are safe
/// to rebuild off the default profile's SOUL.
pub fn is_generic_soul(text: &str) -> bool {
    let t = text.trim_start();
    t.is_empty()
        || t.starts_with("# Hermes Agent Persona")
        || t.starts_with("You are Hermes Agent, built by Nous Research.")
        || t.starts_with("You are Hermes, built by Nous Research, running the Powerkit setup.")
}

/// Split a default SOUL+role file at the generated role heading.
fn role_split(text: &str) -> Option<(&str, &str)> {
    let idx = text.find("\n## Role — ")?;
    Some((&text[..idx], &text[idx..]))
}

#[derive(Default, Clone, Debug)]
pub struct SoulSyncReport {
    pub profiles_scanned: usize,
    pub filled: usize,
    pub upgraded: usize,
    pub kept_custom: usize,
    pub errors: Vec<String>,
}

/// Every profile's SOUL.md must be built off the default profile's SOUL.
/// - missing, empty, or a Hermes auto-seed template → write the default SOUL
/// - an old Powerkit default (+ optional generated `## Role —` section) → new default + the same role
/// - any hand-written SOUL (custom agents) → left untouched
///
/// Replaced files are archived under `attic/soul-sync-<ts>/`, never deleted.
pub fn sync_profile_souls_at(hermes_dir: &Path, attic: &Path) -> SoulSyncReport {
    let mut rep = SoulSyncReport::default();
    let base = soul_base(hermes_dir);
    let ts = crate::util::now_ts();
    let Ok(rd) = fs::read_dir(hermes_dir.join("profiles")) else {
        return rep;
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect();
    dirs.sort();
    for pd in dirs {
        let name = pd
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        rep.profiles_scanned += 1;
        let soul_path = pd.join("SOUL.md");
        let existing = fs::read_to_string(&soul_path).unwrap_or_default();
        let new_text = if soul_path.is_file() && !is_generic_soul(&existing) {
            rep.kept_custom += 1;
            continue;
        } else if existing.trim().is_empty() {
            base.trim_end().to_string() + "\n"
        } else if let Some((_old_base, role)) = role_split(&existing) {
            // old default template + generated role section: keep the role, refresh the base
            format!("{}\n\n{}", base.trim_end(), role.trim_start_matches('\n'))
        } else {
            // old default template + extra hand-added sections (e.g. a personal rule block):
            // leave the file alone rather than clobber what the user wrote
            const KNOWN: &[&str] = &[
                "## Build rules (non-negotiable)",
                "## Lean voice (mcomp rules)",
                "## Environment",
            ];
            let extra = existing
                .lines()
                .any(|l| l.starts_with("## ") && !KNOWN.iter().any(|k| l.trim_end() == *k));
            if extra {
                rep.kept_custom += 1;
                continue;
            }
            base.trim_end().to_string() + "\n"
        };
        if existing.trim().is_empty() {
            rep.filled += 1;
        } else {
            rep.upgraded += 1;
        }
        if soul_path.is_file() {
            let dir = attic.join(format!("soul-sync-{ts}"));
            let _ = fs::create_dir_all(&dir);
            let _ = fs::copy(&soul_path, dir.join(format!("{name}-SOUL.md")));
        }
        if let Err(e) = fs::write(&soul_path, new_text) {
            rep.errors
                .push(format!("write {}: {e}", soul_path.display()));
        }
    }
    rep
}

/// The SOUL for a new profile: the default profile's SOUL, plus the role for `purpose`.
pub fn build_soul(base_soul: &str, name: &str, purpose: &str) -> String {
    format!(
        "{}\n\n{}\n",
        base_soul.trim_end(),
        role_prompt(name, purpose)
    )
}

/// One-line description for `hermes profile describe --text`.
pub fn description_for(name: &str, purpose: &str) -> String {
    let first = purpose_sentences(purpose)
        .into_iter()
        .next()
        .unwrap_or_else(|| purpose.trim().to_string());
    let one: String = first.chars().take(160).collect();
    format!("{} agent: {one}", display_name(name))
}

fn archive_file(attic: &Path, tag: &str, src: &Path, name: &str) {
    let dir = attic.join(tag);
    let _ = fs::create_dir_all(&dir);
    let _ = fs::copy(src, dir.join(name));
}

/// Create a Hermes profile for `purpose` and write its SOUL.
///
/// `install_root` is only used to place the attic copy of any pre-existing SOUL.
pub fn create_profile(name: &str, purpose: &str, install_root: &Path) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let name = name.trim();
    let purpose = purpose.trim();

    if let Err(e) = validate_name(name) {
        steps.push(Step::new("profile-name", false, e));
        return steps;
    }
    if purpose.is_empty() {
        steps.push(Step::new(
            "purpose",
            false,
            "what the agent is for is required",
        ));
        return steps;
    }

    let home_dir = home();
    let hh = hermes_home();
    let attic = install_root.join("attic");
    let ts = crate::util::now_ts();

    // 1. Default profile gets every skill from every profile.
    let sync = sync_default_skills_at(&home_dir, &hh);
    steps.push(Step::new(
        "default-skills",
        sync.errors.is_empty(),
        format!(
            "{} skill(s) in the shared library, {} copied in from {} profile(s){}",
            sync.shared_skill_count,
            sync.copied,
            sync.profiles_scanned,
            if sync.errors.is_empty() {
                String::new()
            } else {
                format!(" — {}", sync.errors.join("; "))
            }
        ),
    ));
    steps.push(ensure_default_sees_shared());

    // 2. Create the profile by cloning default (config, .env, SOUL, skills).
    let profile_dir = hh.join("profiles").join(name);
    if profile_dir.exists() {
        steps.push(Step::new(
            "profile",
            false,
            format!("{} already exists", profile_dir.display()),
        ));
        return steps;
    }
    let Some(hermes) = which("hermes") else {
        steps.push(Step::new("profile", false, "hermes not found on PATH"));
        return steps;
    };
    let (ok, out) = crate::util::sh_home(
        &hermes.to_string_lossy(),
        &[
            "profile",
            "create",
            name,
            "--clone-from",
            "default",
            "--no-alias",
        ],
        &hh,
    );
    if !ok || !profile_dir.is_dir() {
        steps.push(Step::new(
            "profile",
            false,
            format!(
                "hermes profile create failed: {}",
                out.lines().last().unwrap_or("")
            ),
        ));
        return steps;
    }
    steps.push(Step::new(
        "profile",
        true,
        format!(
            "created {} (cloned config, .env, SOUL, skills from default)",
            profile_dir.display()
        ),
    ));

    // 3. SOUL = default SOUL + role built from the purpose.
    let base = soul_base(&hh);
    let soul = build_soul(&base, name, purpose);
    let soul_path = profile_dir.join("SOUL.md");
    if soul_path.exists() {
        archive_file(
            &attic,
            &format!("profile-{name}-{ts}"),
            &soul_path,
            "SOUL.default-clone.md",
        );
    }
    match fs::write(&soul_path, &soul) {
        Ok(_) => steps.push(Step::new(
            "soul",
            true,
            format!(
                "wrote {} ({} chars: default SOUL + role for '{}')",
                soul_path.display(),
                soul.chars().count(),
                name
            ),
        )),
        Err(e) => steps.push(Step::new(
            "soul",
            false,
            format!("write {}: {e}", soul_path.display()),
        )),
    }

    // 4. Description (kanban orchestrator / profile list read this).
    let desc = description_for(name, purpose);
    let (ok_d, _) = crate::util::sh_home(
        &hermes.to_string_lossy(),
        &["profile", "describe", name, "--text", &desc],
        &hh,
    );
    steps.push(Step::new(
        "description",
        ok_d,
        if ok_d {
            desc.clone()
        } else {
            "hermes profile describe failed (the profile is still created)".into()
        },
    ));

    // 5. Local-model pack for this profile: build with littlebit and verify it; ok only when
    // `littlebit packs verify` passes. Skipped (ok) when littlebit is not installed.
    steps.push(crate::littlebit_packs::build_for_profile(
        &hh,
        &crate::littlebit_packs::default_root(),
        name,
        false,
    ));

    steps.push(Step::new(
        "next",
        true,
        format!("use it: `hermes -p {name} chat`  ·  alias: `{name} chat` (created by hermes unless --no-alias)"),
    ));
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "pk-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn skill(root: &Path, rel: &str, body: &str) {
        let d = root.join(rel);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("SKILL.md"), body).unwrap();
    }

    #[test]
    fn new_profile_souls_sync_to_the_default_but_custom_stays() {
        let root = std::env::temp_dir().join(format!(
            "pk-soul-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let hh = root.join("hermes");
        fs::create_dir_all(&hh).unwrap();
        fs::write(hh.join("SOUL.md"), "DEFAULT SOUL WITH RULES 14-15\n").unwrap();
        // old powerkit default + generated role
        let p1 = hh.join("profiles/p1");
        fs::create_dir_all(&p1).unwrap();
        fs::write(
            p1.join("SOUL.md"),
            "You are Hermes, built by Nous Research, running the Powerkit setup. old\n\n## Role — Triage\nKeep me.\n",
        )
        .unwrap();
        // missing SOUL
        let p2 = hh.join("profiles/p2");
        fs::create_dir_all(&p2).unwrap();
        // Hermes generic auto-seed
        let p3 = hh.join("profiles/p3");
        fs::create_dir_all(&p3).unwrap();
        fs::write(
            p3.join("SOUL.md"),
            "You are Hermes Agent, built by Nous Research. Be direct.\n",
        )
        .unwrap();
        // hand-written custom SOUL (custom agent style)
        let p4 = hh.join("profiles/p4");
        fs::create_dir_all(&p4).unwrap();
        fs::write(p4.join("SOUL.md"), "custom agent prompt, do not touch\n").unwrap();
        // old default + hand-added extra rule block: don't clobber
        let p5 = hh.join("profiles/p5");
        fs::create_dir_all(&p5).unwrap();
        fs::write(
            p5.join("SOUL.md"),
            "You are Hermes, built by Nous Research, running the Powerkit setup. old\n\n## Hard rule — Rust only\ncustom rule\n",
        )
        .unwrap();

        let rep = sync_profile_souls_at(&hh, &root.join("attic"));
        assert_eq!(rep.profiles_scanned, 5);
        assert_eq!(rep.filled, 1, "{rep:?}");
        assert_eq!(rep.upgraded, 2, "{rep:?}");
        assert_eq!(rep.kept_custom, 2, "{rep:?}");
        assert!(rep.errors.is_empty());
        let s1 = fs::read_to_string(p1.join("SOUL.md")).unwrap();
        assert!(s1.starts_with("DEFAULT SOUL WITH RULES 14-15"));
        assert!(s1.contains("## Role — Triage") && s1.contains("Keep me."));
        assert_eq!(
            fs::read_to_string(p2.join("SOUL.md")).unwrap().trim(),
            "DEFAULT SOUL WITH RULES 14-15"
        );
        assert!(fs::read_to_string(p3.join("SOUL.md"))
            .unwrap()
            .starts_with("DEFAULT SOUL WITH RULES 14-15"));
        assert_eq!(
            fs::read_to_string(p4.join("SOUL.md")).unwrap(),
            "custom agent prompt, do not touch\n"
        );
        assert!(fs::read_to_string(p5.join("SOUL.md"))
            .unwrap()
            .contains("## Hard rule — Rust only"));
        // old p1/p3 were archived
        assert!(fs::read_dir(root.join("attic")).unwrap().next().is_some());
        // second run is a no-op apart from the two untouched custom copies
        let again = sync_profile_souls_at(&hh, &root.join("attic"));
        assert_eq!(again.filled, 0);
        assert_eq!(again.upgraded, 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn soul_is_default_plus_role() {
        let base = "You are Hermes. Default rules here.";
        let soul = build_soul(
            base,
            "triage-bot",
            "Handle support tickets. Escalate legal ones.",
        );
        assert!(soul.starts_with(base));
        assert!(soul.contains("You are the Triage Bot agent."));
        assert!(soul.contains("Handle support tickets."));
        assert!(soul.contains("Escalate legal ones."));
        assert!(soul.contains("never change"));
        assert!(soul.contains("Role — Triage Bot"));
        assert!(soul.contains("make a new session"));
        assert!(soul.contains("Do not change topic mid-conversation"));
        assert!(soul.contains("this profile's own skills folder"));
    }

    #[test]
    fn name_validation() {
        assert!(validate_name("triage-bot").is_ok());
        assert!(validate_name("a").is_ok());
        assert!(validate_name("Triage").is_err());
        assert!(validate_name("default").is_err());
        assert!(validate_name("").is_err());
        assert!(validate_name("-x").is_err());
        assert!(validate_name("has space").is_err());
    }

    #[test]
    fn sentences_split() {
        let s = purpose_sentences("Handle tickets. Escalate legal ones! Anything else?");
        assert_eq!(s.len(), 3);
        assert_eq!(s[0], "Handle tickets.");
    }

    #[test]
    fn sync_copies_every_profile_skill_into_shared() {
        let root = tmp("sync");
        let home_dir = root.join("home");
        let hh = root.join("hermes");
        fs::create_dir_all(&home_dir).unwrap();
        fs::create_dir_all(hh.join("profiles/alpha/skills")).unwrap();
        fs::create_dir_all(hh.join("profiles/beta/skills")).unwrap();
        fs::create_dir_all(hh.join("skills")).unwrap();
        // existing shared skill
        skill(&home_dir.join(".agents/skills"), "already", "shared");
        // profile alpha: flat + nested category + vendor-looking + hidden dupes dir
        skill(&hh.join("profiles/alpha/skills"), "one", "a");
        skill(&hh.join("profiles/alpha/skills/creative"), "two", "b");
        skill(&hh.join("profiles/alpha/skills/cloudflare"), "three", "c");
        skill(&hh.join("profiles/alpha/skills"), ".dupes/old", "x");
        // profile beta: one overlapping + one new
        skill(&hh.join("profiles/beta/skills"), "one", "other");
        skill(&hh.join("profiles/beta/skills"), "four", "d");
        // default's own skills dir
        skill(&hh.join("skills"), "five", "e");

        let rep = sync_default_skills_at(&home_dir, &hh);
        assert_eq!(rep.profiles_scanned, 2);
        assert_eq!(rep.copied, 5, "one, two, three, four, five: {rep:?}");
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        let shared = home_dir.join(".agents/skills");
        for n in ["already", "one", "two", "three", "four", "five"] {
            assert!(shared.join(n).join("SKILL.md").is_file(), "missing {n}");
        }
        assert!(!shared.join(".dupes").exists());
        // existing copy is not overwritten by a profile
        assert_eq!(
            fs::read_to_string(shared.join("one/SKILL.md")).unwrap(),
            "a"
        );
        // idempotent: second run copies nothing
        let rep2 = sync_default_skills_at(&home_dir, &hh);
        assert_eq!(rep2.copied, 0);
        assert_eq!(rep2.shared_skill_count, 6);
        let _ = fs::remove_dir_all(&root);
    }
}
