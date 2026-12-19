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

use serde::{Deserialize, Serialize};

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
        let arr = serde_json::to_string(&[shared_s.as_str()])
            .unwrap_or_else(|_| format!("[\"{shared_s}\"]"));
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

/// Per-role SOUL content from the team manifest (`assets/team.json` → `soul`). Every field is
/// optional so hand-made profiles keep the short generated role; a stock profile fills them all.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct RoleSoul {
    /// One sharp sentence: what this agent is and the standard it holds itself to.
    #[serde(default)]
    pub identity: String,
    /// When to reach for this agent (trigger lines).
    #[serde(default)]
    pub when: Vec<String>,
    /// Concrete, ordered operating procedure.
    #[serde(default)]
    pub procedure: Vec<String>,
    /// Skill names this agent loads first (validated against the profile's own skills).
    #[serde(default)]
    pub load: Vec<String>,
    /// What a finished job looks like.
    #[serde(default)]
    pub output: Vec<String>,
    /// Role-specific escalation lines (the master-brain hand-off is always rendered).
    #[serde(default)]
    pub handoff: Vec<String>,
    /// Role-specific guardrails (public-safe, secrets, licence, scope are always rendered).
    #[serde(default)]
    pub guardrails: Vec<String>,
    /// Role-specific voice rules (the anti-slop baseline is always rendered).
    #[serde(default)]
    pub voice: Vec<String>,
    /// Example prompts that show the job.
    #[serde(default)]
    pub examples: Vec<String>,
}

impl RoleSoul {
    pub fn is_empty(&self) -> bool {
        self.identity.trim().is_empty()
            && self.when.is_empty()
            && self.procedure.is_empty()
            && self.load.is_empty()
            && self.output.is_empty()
            && self.handoff.is_empty()
            && self.guardrails.is_empty()
            && self.voice.is_empty()
            && self.examples.is_empty()
    }
}

/// Universal guardrails every stock role carries.
pub const ROLE_GUARDRAILS: &[&str] = &[
    "Public-safe: no personal name, private path, key, token or profile data in anything that can leave this machine (files, commits, skills, reports).",
    "Secrets: never print, paste or commit a key or password; use env vars and the vault. No secrets in chat.",
    "Licence: check the source licence before copying code or assets; credit every repo and dependency.",
    "Scope: touch only files and systems this job owns; stage only your paths; never sweep another worker's changes.",
    "Never delete: move pruned material to `attic/` or an archive.",
];

/// Universal voice rules: the anti-slop baseline.
pub const ROLE_VOICE: &[&str] = &[
    "No filler, no greetings, no restating the request, no narrating tool calls.",
    "Claims carry evidence: command, path, number. Say plainly what you could not verify.",
    "Reply length matches the ask; finished work ends with Changed / Verified / Left.",
];

/// The twelve stock owners, one line, so every role knows where work that is not its own goes.
pub const OWNER_MAP: &str = "Owner map — repo-engineer (code, tests, CI, git) · sysadmin (host, services, desktop, mail) · web-builder (sites, deploys, browser QA) · 3d-print-lab (CAD, Blender, printing) · game-dev (Godot, Unity, three.js, VR) · researcher (prior art, papers, citations) · writer (prose, copy, songs) · career (jobs, resumes, applications) · arena-storefront (products, pricing, listings, shop) · local-models (local LLM/GGUF, VRAM, RAG evals) · red-team (pentest, threat models, security audits) · orchestrator (councils, parallel agents, topology).";

fn push_section(out: &mut String, title: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    out.push_str(&format!("\n### {title}\n"));
    for (i, item) in items.iter().enumerate() {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        if title == "Operating procedure" {
            out.push_str(&format!("{}. {item}\n", i + 1));
        } else {
            out.push_str(&format!("- {item}\n"));
        }
    }
}

/// The role section appended to the default SOUL: the short generated role, plus the rich
/// sections from the team manifest when a profile carries them.
pub fn role_prompt_with(name: &str, purpose: &str, soul: Option<&RoleSoul>) -> String {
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
    let mut out = String::new();
    out.push_str(&format!("## Role — {display} ({name})\n\n"));
    let identity = soul.map(|s| s.identity.trim()).unwrap_or("");
    if identity.is_empty() {
        out.push_str(&format!("You are the {display} agent. {purpose}\n\n"));
    } else {
        out.push_str(&format!("You are the {display} agent. {identity}\n\n"));
    }
    out.push_str(&format!("### What this agent is for\n{duties}"));
    if let Some(s) = soul.filter(|s| !s.is_empty()) {
        if !s.when.is_empty() {
            push_section(&mut out, "When to use this agent", &s.when);
        }
        if !s.procedure.is_empty() {
            push_section(&mut out, "Operating procedure", &s.procedure);
        }
        if !s.load.is_empty() {
            let skills: Vec<String> = s.load.iter().map(|n| format!("`{n}`")).collect();
            out.push_str("\n### Load these skills first\n");
            for n in &skills {
                out.push_str(&format!("- {n}\n"));
            }
        }
        if !s.output.is_empty() {
            push_section(&mut out, "Output format", &s.output);
        }
        out.push_str("\n### Hand-off — master brain by default\n");
        out.push_str("- Hand back to the master brain (the default profile) when the request is outside this role, crosses domains, or needs a decision only the owner can make (spend, publishing, credentials).\n");
        out.push_str(&format!("- {OWNER_MAP}\n"));
        for line in s.handoff.iter().filter(|l| !l.trim().is_empty()) {
            out.push_str(&format!("- {}\n", line.trim()));
        }
        out.push_str("\n### Guardrails\n");
        for line in ROLE_GUARDRAILS {
            out.push_str(&format!("- {line}\n"));
        }
        for line in s.guardrails.iter().filter(|l| !l.trim().is_empty()) {
            out.push_str(&format!("- {}\n", line.trim()));
        }
        out.push_str("\n### Voice\n");
        for line in ROLE_VOICE {
            out.push_str(&format!("- {line}\n"));
        }
        for line in s.voice.iter().filter(|l| !l.trim().is_empty()) {
            out.push_str(&format!("- {}\n", line.trim()));
        }
        if !s.examples.is_empty() {
            out.push_str("\n### Example prompts\n");
            for line in s.examples.iter().filter(|l| !l.trim().is_empty()) {
                out.push_str(&format!("- \"{}\"\n", line.trim().trim_matches('"')));
            }
        }
    }
    out.push_str(&format!(
        "\n### How this role works\n\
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
    ));
    out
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

/// The built default without the root-only overlay (the first top-level `## ` section after
/// `## Environment`, e.g. `## Local seat — LittleBit`). Profile SOULs are built default + role
/// tail; the rules deploy keeps exactly that shape, so team builds use this base too.
pub fn strip_root_overlay(text: &str) -> String {
    let Some(env_idx) = text.find("\n## Environment") else {
        return text.trim_end().to_string();
    };
    let rest = &text[env_idx + 1..];
    let mut offset = 0usize;
    for (i, line) in rest.split_inclusive('\n').enumerate() {
        if i == 0 {
            offset += line.len();
            continue;
        }
        if line.starts_with("## ") {
            return text[..env_idx + 1 + offset].trim_end().to_string();
        }
        offset += line.len();
    }
    text.trim_end().to_string()
}

/// Base SOUL for a profile SOUL: the default SOUL minus the root-only overlay.
pub fn soul_base_profile(hermes_dir: &Path) -> String {
    strip_root_overlay(&soul_base(hermes_dir))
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
    build_soul_with(base_soul, name, purpose, None)
}

/// The SOUL for a team profile: the default SOUL plus the rich role section.
pub fn build_soul_with(
    base_soul: &str,
    name: &str,
    purpose: &str,
    soul: Option<&RoleSoul>,
) -> String {
    format!(
        "{}\n\n{}\n",
        base_soul.trim_end(),
        role_prompt_with(name, purpose, soul)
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

    #[test]
    fn rich_role_soul_renders_every_section() {
        let soul = RoleSoul {
            identity: "The demo agent: proves the point.".into(),
            when: vec!["when one".into(), "when two".into(), "when three".into()],
            procedure: vec!["step one".into(), "step two".into()],
            load: vec!["rust".into(), "codex".into()],
            output: vec!["out one".into()],
            handoff: vec!["hand one".into()],
            guardrails: vec!["guard one".into(), "guard two".into(), "guard three".into()],
            voice: vec!["voice one".into()],
            examples: vec!["do the thing".into()],
        };
        let text = role_prompt_with("demo", "Demo job. Second sentence.", Some(&soul));
        for marker in [
            "## Role — Demo (demo)",
            "You are the Demo agent. The demo agent: proves the point.",
            "### When to use this agent",
            "- when one",
            "### Operating procedure",
            "1. step one",
            "2. step two",
            "### Load these skills first",
            "- `rust`",
            "### Output format",
            "- out one",
            "### Hand-off — master brain by default",
            "Owner map — repo-engineer",
            "- hand one",
            "### Guardrails",
            "Public-safe:",
            "- guard one",
            "### Voice",
            "No filler",
            "- voice one",
            "### Example prompts",
            "- \"do the thing\"",
            "That is outside this agent's scope — make a new session (or a new profile) for that.",
            "### Scope — one session, one job",
        ] {
            assert!(text.contains(marker), "missing {marker:?} in:\n{text}");
        }
        // short form still renders for profiles without a soul
        let short = role_prompt_with("demo", "Demo job.", None);
        assert!(short.contains("You are the Demo agent. Demo job."));
        assert!(!short.contains("### When to use this agent"));
    }

    #[test]
    fn strip_root_overlay_cuts_only_after_environment() {
        let root = "base\n\n## Environment\n- tools\n\n## Local seat — LittleBit (every task)\n- seat line\n";
        assert_eq!(strip_root_overlay(root), "base\n\n## Environment\n- tools");
        let plain = "base\n\n## Environment\n- tools\n";
        assert_eq!(strip_root_overlay(plain), "base\n\n## Environment\n- tools");
    }
}
