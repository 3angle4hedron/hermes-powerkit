//! Team of specialized agent profiles built from the shared skill library.
//!
//! `assets/team.json` is the manifest: 12+ named jobs, each with a 1-2 sentence purpose and a set
//! of skill rules (`category`, optional `include`/`exclude` substrings, optional exact `names`).
//! `build-agents --apply`:
//!
//! 1. Archives every existing profile's SOUL.md into `~/.hermes/attic/profiles-souls-<ts>/<name>/`.
//! 2. Retires the listed old profiles (`hermes profile delete --yes`, falling back to moving the
//!    profile dir into `~/.hermes/attic/profiles-removed-<ts>/`). Protected names (`keep_profiles`,
//!    listed in `keep_profiles`) are never touched.
//! 3. Creates each team profile (clone from default via `hermes profile create`), writes
//!    SOUL = default SOUL + role/scope lock, copies its focused skills into the profile's own
//!    `skills/<category>/<skill>/`, strips `~/.agents/skills` from the profile's
//!    `skills.external_dirs`, and sets the profile description.
//! 4. Verifies each profile: SOUL prefix/role/refusal line, skill count > 0, no duplicate skill
//!    names, description set, no shared external dir.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::util::{copy_dir_all, hermes_home, home, now_ts, sh_home, which, Step};

pub const TEAM_MANIFEST: &str = include_str!("../assets/team.json");
pub const REFUSAL_LINE: &str =
    "That is outside this agent's scope — make a new session (or a new profile) for that.";
pub const MIN_SKILLS: usize = 20;
pub const MAX_SKILLS: usize = 150;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TeamManifest {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub retire: Vec<String>,
    #[serde(default)]
    pub keep_profiles: Vec<String>,
    pub profiles: Vec<TeamProfile>,
}

fn default_version() -> u32 {
    1
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TeamProfile {
    pub name: String,
    pub purpose: String,
    #[serde(default)]
    pub skills: Vec<SkillRule>,
    #[serde(default)]
    pub plugins: Vec<String>,
    /// Rich role SOUL sections (identity, triggers, procedure, skill shortlist, output,
    /// hand-off, guardrails, voice, examples). Optional so older manifests still load.
    #[serde(default)]
    pub soul: Option<crate::profiles::RoleSoul>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct SkillRule {
    pub category: String,
    #[serde(default)]
    pub include: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub names: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ResolvedSkill {
    pub name: String,
    pub rel: PathBuf,
    pub src: PathBuf,
}

pub fn load_manifest(text: &str) -> Result<TeamManifest, String> {
    serde_json::from_str(text).map_err(|e| format!("assets/team.json parse: {e}"))
}

pub fn manifest() -> Result<TeamManifest, String> {
    load_manifest(TEAM_MANIFEST)
}

/// Every directory holding a `SKILL.md`, descending even through skill dirs (nested skills).
/// Hidden dirs, `__pycache__` and `node_modules` are skipped.
pub fn find_all_skill_dirs(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk_skill_dirs_all(root, &mut out, 0);
    out.sort();
    out
}

fn walk_skill_dirs_all(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 8 || !dir.is_dir() {
        return;
    }
    if dir.join("SKILL.md").is_file() {
        out.push(dir.to_path_buf());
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
        walk_skill_dirs_all(&p, out, depth + 1);
    }
}

/// Skills selected by one manifest profile, in rule order, deduped by skill name.
pub fn resolve_profile_skills(profile: &TeamProfile, shared: &Path) -> Vec<ResolvedSkill> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<ResolvedSkill> = Vec::new();
    for rule in &profile.skills {
        let base = shared.join(&rule.category);
        if !base.is_dir() {
            continue;
        }
        for dir in find_all_skill_dirs(&base) {
            let Some(name) = dir.file_name().map(|n| n.to_string_lossy().to_string()) else {
                continue;
            };
            if seen.contains(&name) {
                continue;
            }
            let wanted = if rule.include.is_empty() && rule.names.is_empty() {
                true
            } else {
                rule.names.iter().any(|n| n == &name)
                    || rule.include.iter().any(|t| name.contains(t.as_str()))
            };
            if !wanted {
                continue;
            }
            if rule.exclude.iter().any(|t| name.contains(t.as_str())) {
                continue;
            }
            let Ok(rel) = dir.strip_prefix(shared) else {
                continue;
            };
            seen.insert(name.clone());
            out.push(ResolvedSkill {
                name,
                rel: rel.to_path_buf(),
                src: dir.clone(),
            });
        }
    }
    out
}

/// Structural checks for the rich role SOUL of one team profile. Every section must be present
/// and substantial enough to change behaviour; skill names are checked against the resolved
/// skills separately in `plan_team`.
fn validate_role_soul(p: &TeamProfile) -> Result<(), String> {
    let Some(s) = &p.soul else {
        return Ok(());
    };
    let name = &p.name;
    if s.identity.trim().is_empty() {
        return Err(format!("{name}: soul.identity is empty"));
    }
    for (field, items, min) in [
        ("when", &s.when, 3usize),
        ("procedure", &s.procedure, 4),
        ("load", &s.load, 5),
        ("output", &s.output, 2),
        ("guardrails", &s.guardrails, 3),
        ("examples", &s.examples, 3),
    ] {
        let filled = items.iter().filter(|x| !x.trim().is_empty()).count();
        if filled < min {
            return Err(format!(
                "{name}: soul.{field} has {filled} item(s), needs at least {min}"
            ));
        }
    }
    Ok(())
}

/// Manifest sanity: unique valid names, non-empty purposes, protected profiles never retired.
pub fn validate_manifest(m: &TeamManifest) -> Result<(), String> {
    if m.profiles.len() < 12 {
        return Err(format!(
            "team manifest needs at least 12 profiles, found {}",
            m.profiles.len()
        ));
    }
    let mut seen = HashSet::new();
    for p in &m.profiles {
        crate::profiles::validate_name(&p.name).map_err(|e| format!("{}: {e}", p.name))?;
        if !seen.insert(p.name.clone()) {
            return Err(format!("duplicate team profile name: {}", p.name));
        }
        if p.purpose.trim().is_empty() {
            return Err(format!("{}: purpose is empty", p.name));
        }
        if p.skills.is_empty() {
            return Err(format!("{}: no skill rules", p.name));
        }
        validate_role_soul(p)?;
        let mut seen_plugins = HashSet::new();
        for plugin in &p.plugins {
            if plugin.trim().is_empty() {
                return Err(format!("{}: empty plugin name", p.name));
            }
            if !seen_plugins.insert(plugin.as_str()) {
                return Err(format!("{}: duplicate plugin '{}'", p.name, plugin));
            }
        }
    }
    for keep in &m.keep_profiles {
        if m.profiles.iter().any(|p| &p.name == keep) {
            return Err(format!("{keep} is both kept and a team profile"));
        }
        if m.retire.iter().any(|r| r == keep) {
            return Err(format!("{keep} is protected and cannot be retired"));
        }
    }
    Ok(())
}

pub fn is_shared_external_entry(entry: &str) -> bool {
    let norm = entry.trim().trim_end_matches('/');
    norm == "~/.agents/skills" || norm == ".agents/skills" || norm.ends_with("/.agents/skills")
}

/// Remove shared-library entries from a profile `config.yaml` `skills.external_dirs`.
/// Returns Ok(true) when the file changed.
pub fn strip_shared_external_dirs(cfg_path: &Path) -> Result<bool, String> {
    let text =
        fs::read_to_string(cfg_path).map_err(|e| format!("read {}: {e}", cfg_path.display()))?;
    let mut v: serde_yaml::Value =
        serde_yaml::from_str(&text).map_err(|e| format!("parse {}: {e}", cfg_path.display()))?;
    let Some(root) = v.as_mapping_mut() else {
        return Err(format!("{} is not a mapping", cfg_path.display()));
    };
    let skills_key = serde_yaml::Value::String("skills".into());
    let Some(skills) = root.get_mut(&skills_key).and_then(|x| x.as_mapping_mut()) else {
        return Ok(false);
    };
    let ext_key = serde_yaml::Value::String("external_dirs".into());
    let Some(seq) = skills.get(&ext_key).and_then(|x| x.as_sequence()) else {
        return Ok(false);
    };
    let before = seq.len();
    let kept: Vec<serde_yaml::Value> = seq
        .iter()
        .filter(|x| {
            x.as_str()
                .map(|s| !is_shared_external_entry(s))
                .unwrap_or(true)
        })
        .cloned()
        .collect();
    if kept.len() == before {
        return Ok(false);
    }
    if kept.is_empty() {
        skills.remove(&ext_key);
    } else {
        skills.insert(ext_key, serde_yaml::Value::Sequence(kept));
    }
    let out = serde_yaml::to_string(&v).map_err(|e| format!("serialize: {e}"))?;
    fs::write(cfg_path, out).map_err(|e| format!("write {}: {e}", cfg_path.display()))?;
    Ok(true)
}

/// Copy a plugin tree, preserving symlinks (and skipping git metadata). `copy_dir_all` follows
/// symlinks to regular files only, while marketplace plugins may ship directory symlinks.
fn copy_plugin_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".git" {
            continue;
        }
        let ty = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(&name);
        if ty.is_symlink() {
            #[cfg(unix)]
            {
                let target = fs::read_link(&from)?;
                std::os::unix::fs::symlink(target, &to)?;
            }
            // Non-unix: skip symlinks rather than failing the whole profile.
        } else if ty.is_dir() {
            copy_plugin_tree(&from, &to)?;
        } else if ty.is_file() {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Copy this profile's marketplace plugins from the default profile, record their provenance
/// and add them to `plugins.enabled` in the profile's `config.yaml`. Existing config entries
/// are kept and existing plugin directories are never overwritten. Never touches other profiles.
pub fn apply_profile_plugins(
    profile_dir: &Path,
    hermes_dir: &Path,
    plugins: &[String],
) -> Result<(usize, usize, usize), String> {
    let mut names: Vec<String> = Vec::new();
    for p in plugins {
        let p = p.trim();
        if p.is_empty() || names.iter().any(|n| n == p) {
            continue;
        }
        names.push(p.to_string());
    }
    if names.is_empty() {
        return Ok((0, 0, 0));
    }
    let src_root = hermes_dir.join("plugins");
    let dst_root = profile_dir.join("plugins");
    fs::create_dir_all(&dst_root).map_err(|e| format!("mkdir {}: {e}", dst_root.display()))?;
    let mut copied = 0usize;
    for name in &names {
        let src = src_root.join(name);
        if !src.is_dir() {
            return Err(format!(
                "plugin '{}' is not installed in the default profile ({})",
                name,
                src.display()
            ));
        }
        let dst = dst_root.join(name);
        if !dst.exists() {
            copy_plugin_tree(&src, &dst).map_err(|e| format!("copy plugin {}: {e}", name))?;
            copied += 1;
        }
    }
    let default_meta = src_root.join(".install-metadata.json");
    if default_meta.is_file() {
        merge_plugin_metadata(
            &default_meta,
            &dst_root.join(".install-metadata.json"),
            &names,
        )?;
    }
    let enabled = enable_profile_plugins(&profile_dir.join("config.yaml"), &names)?;
    Ok((copied, enabled, names.len()))
}

fn merge_plugin_metadata(
    default_meta: &Path,
    profile_meta: &Path,
    plugins: &[String],
) -> Result<usize, String> {
    let dtext = fs::read_to_string(default_meta)
        .map_err(|e| format!("read {}: {e}", default_meta.display()))?;
    let dv: serde_json::Value = serde_json::from_str(&dtext)
        .map_err(|e| format!("parse {}: {e}", default_meta.display()))?;
    let Some(dmap) = dv.as_object() else {
        return Ok(0);
    };
    let mut pv = if profile_meta.is_file() {
        let ptext = fs::read_to_string(profile_meta)
            .map_err(|e| format!("read {}: {e}", profile_meta.display()))?;
        serde_json::from_str(&ptext).unwrap_or_else(|_| serde_json::json!({}))
    } else {
        serde_json::json!({})
    };
    if !pv.is_object() {
        pv = serde_json::json!({});
    }
    let Some(pmap) = pv.as_object_mut() else {
        return Ok(0);
    };
    let mut merged = 0usize;
    for name in plugins {
        if let Some(entry) = dmap.get(name) {
            pmap.insert(name.clone(), entry.clone());
            merged += 1;
        }
    }
    if merged > 0 {
        let out = serde_json::to_string_pretty(&pv).map_err(|e| e.to_string())?;
        fs::write(profile_meta, out + "\n")
            .map_err(|e| format!("write {}: {e}", profile_meta.display()))?;
    }
    Ok(merged)
}

fn plugin_entry_matches(existing: &str, name: &str) -> bool {
    existing == name || existing.ends_with(&format!("/{name}"))
}

fn enable_profile_plugins(cfg_path: &Path, plugins: &[String]) -> Result<usize, String> {
    let text =
        fs::read_to_string(cfg_path).map_err(|e| format!("read {}: {e}", cfg_path.display()))?;
    let mut v: serde_yaml::Value =
        serde_yaml::from_str(&text).map_err(|e| format!("parse {}: {e}", cfg_path.display()))?;
    let Some(root) = v.as_mapping_mut() else {
        return Err(format!("{} is not a mapping", cfg_path.display()));
    };
    let plugins_key = serde_yaml::Value::String("plugins".into());
    if !root.contains_key(&plugins_key) {
        root.insert(
            plugins_key.clone(),
            serde_yaml::Value::Mapping(Default::default()),
        );
    }
    let Some(plugins_map) = root.get_mut(&plugins_key).and_then(|x| x.as_mapping_mut()) else {
        return Err(format!("{}: plugins is not a mapping", cfg_path.display()));
    };
    let enabled_key = serde_yaml::Value::String("enabled".into());
    let mut existing: Vec<String> = plugins_map
        .get(&enabled_key)
        .and_then(|x| x.as_sequence())
        .map(|seq| {
            seq.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let disabled_key = serde_yaml::Value::String("disabled".into());
    let mut disabled: Vec<String> = plugins_map
        .get(&disabled_key)
        .and_then(|x| x.as_sequence())
        .map(|seq| {
            seq.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let mut added = 0usize;
    for name in plugins {
        if !existing.iter().any(|e| plugin_entry_matches(e, name)) {
            existing.push(name.clone());
            added += 1;
        }
        disabled.retain(|d| !plugin_entry_matches(d, name));
    }
    let seq = serde_yaml::Value::Sequence(
        existing
            .into_iter()
            .map(serde_yaml::Value::String)
            .collect(),
    );
    plugins_map.insert(enabled_key, seq);
    if plugins_map.contains_key(&disabled_key) || !disabled.is_empty() {
        let seq = serde_yaml::Value::Sequence(
            disabled
                .into_iter()
                .map(serde_yaml::Value::String)
                .collect(),
        );
        plugins_map.insert(disabled_key, seq);
    }
    let out = serde_yaml::to_string(&v).map_err(|e| format!("serialize: {e}"))?;
    fs::write(cfg_path, out).map_err(|e| format!("write {}: {e}", cfg_path.display()))?;
    Ok(added)
}

/// Copy a skill directory without pulling nested sub-skills or hidden caches along.
pub fn copy_skill_clean(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "__pycache__" || name == "node_modules" {
            continue;
        }
        let ty = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(&name);
        if ty.is_dir() {
            if from.join("SKILL.md").is_file() {
                continue; // nested skill: selected separately by name, never duplicated
            }
            copy_skill_clean(&from, &to)?;
        } else if ty.is_file() {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[derive(Default, Clone, Debug)]
pub struct ProfileSkillStats {
    pub count: usize,
    pub duplicates: Vec<String>,
    pub names: Vec<String>,
}

/// Count skills (dirs holding SKILL.md) in a profile's own `skills/` tree and report duplicate names.
pub fn profile_skill_stats(profile_dir: &Path) -> ProfileSkillStats {
    let skills = profile_dir.join("skills");
    let mut stats = ProfileSkillStats::default();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for dir in find_all_skill_dirs(&skills) {
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        *by_name.entry(name.clone()).or_insert(0) += 1;
        stats.names.push(name);
        stats.count += 1;
    }
    let mut duplicates: Vec<String> = by_name
        .into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(k, _)| k)
        .collect();
    duplicates.sort();
    stats.duplicates = duplicates;
    stats.names.sort();
    stats
}

fn move_to_attic(src: &Path, dest: &Path) -> std::io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::rename(src, dest).is_ok() {
        return Ok(());
    }
    if src.is_dir() {
        copy_dir_all(src, dest)?;
        fs::remove_dir_all(src)?;
    } else {
        fs::copy(src, dest)?;
        fs::remove_file(src)?;
    }
    Ok(())
}

/// Copy every existing profile's SOUL.md into `attic/profiles-souls-<ts>/<name>/SOUL.md`.
/// Never prints SOUL contents. Returns (count archived, profile names).
pub fn archive_all_profile_souls(hermes_dir: &Path, ts: &str) -> (usize, Vec<String>) {
    let mut count = 0usize;
    let mut names = Vec::new();
    let attic = hermes_dir
        .join("attic")
        .join(format!("profiles-souls-{ts}"));
    let Ok(rd) = fs::read_dir(hermes_dir.join("profiles")) else {
        return (0, names);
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
        let soul = pd.join("SOUL.md");
        if soul.is_file() {
            let dest = attic.join(&name).join("SOUL.md");
            if fs::create_dir_all(attic.join(&name)).is_ok() && fs::copy(&soul, &dest).is_ok() {
                count += 1;
                names.push(name);
            }
        }
    }
    (count, names)
}

/// Retire one old profile: delete via `hermes profile delete <name> --yes` (when the CLI is
/// available), else move the profile dir to `attic/profiles-removed-<ts>/<name>/`.
pub fn retire_profile_at(
    hermes_dir: &Path,
    name: &str,
    ts: &str,
    hermes_cli: Option<&Path>,
) -> Step {
    let profile_dir = hermes_dir.join("profiles").join(name);
    if !profile_dir.is_dir() {
        return Step::new(&format!("retire {name}"), true, "not present");
    }
    let mut cli_detail = String::new();
    if let Some(cli) = hermes_cli {
        let (ok, out) = sh_home(
            &cli.to_string_lossy(),
            &["profile", "delete", name, "--yes"],
            hermes_dir,
        );
        if ok && !profile_dir.exists() {
            return Step::new(
                &format!("retire {name}"),
                true,
                "removed with `hermes profile delete --yes`",
            );
        }
        cli_detail = format!(
            "hermes profile delete failed ({}); ",
            out.lines().last().unwrap_or("")
        );
    }
    let dest = hermes_dir
        .join("attic")
        .join(format!("profiles-removed-{ts}"))
        .join(name);
    match move_to_attic(&profile_dir, &dest) {
        Ok(_) if !profile_dir.exists() && dest.is_dir() => Step::new(
            &format!("retire {name}"),
            true,
            format!(
                "{cli_detail}profile dir moved to {} (reversible)",
                dest.display()
            ),
        ),
        Ok(_) => Step::new(
            &format!("retire {name}"),
            false,
            format!("could not confirm removal of {}", profile_dir.display()),
        ),
        Err(e) => Step::new(
            &format!("retire {name}"),
            false,
            format!("archive {} failed: {e}", profile_dir.display()),
        ),
    }
}

/// Write one profile's focused skills into its own `skills/` folder, moving unselected skill dirs
/// to the attic (never deleting), then strip shared external_dirs from its config.
/// Returns (copied, archived_unselected).
pub fn scope_profile_skills(
    profile_dir: &Path,
    selected: &[ResolvedSkill],
    attic: &Path,
    ts: &str,
) -> Result<(usize, usize), String> {
    let skills_root = profile_dir.join("skills");
    fs::create_dir_all(&skills_root)
        .map_err(|e| format!("mkdir {}: {e}", skills_root.display()))?;
    let selected_rels: HashSet<PathBuf> = selected.iter().map(|s| s.rel.clone()).collect();
    let mut copied = 0usize;
    for s in selected {
        let dest = skills_root.join(&s.rel);
        if dest.join("SKILL.md").is_file() {
            continue;
        }
        copy_skill_clean(&s.src, &dest).map_err(|e| format!("copy skill {}: {e}", s.name))?;
        copied += 1;
    }
    // Move skill dirs that this profile no longer selects into the attic (never delete).
    let archive_root = attic.join(format!("team-{ts}"));
    let mut archived = 0usize;
    for dir in find_all_skill_dirs(&skills_root) {
        // Only top-of-skill dirs: skip a dir that sits inside another skill dir.
        let is_nested = dir
            .parent()
            .and_then(|p| p.ancestors().find(|a| a.join("SKILL.md").is_file()))
            .is_some();
        if is_nested {
            continue;
        }
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let rel = dir
            .strip_prefix(&skills_root)
            .unwrap_or(Path::new(&name))
            .to_path_buf();
        if selected_rels.contains(&rel) {
            continue;
        }
        let dest = archive_root
            .join(profile_dir.file_name().unwrap_or_default())
            .join(&rel);
        if move_to_attic(&dir, &dest).is_ok() {
            archived += 1;
        }
    }
    let cfg = profile_dir.join("config.yaml");
    if cfg.is_file() {
        strip_shared_external_dirs(&cfg)?;
    }
    Ok((copied, archived))
}

fn shared_has_external(cfg_path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(cfg_path) else {
        return false;
    };
    let Ok(v) = serde_yaml::from_str::<serde_yaml::Value>(&text) else {
        return false;
    };
    let Some(seq) = v
        .get("skills")
        .and_then(|s| s.get("external_dirs"))
        .and_then(|x| x.as_sequence())
    else {
        return false;
    };
    seq.iter()
        .filter_map(|x| x.as_str())
        .any(is_shared_external_entry)
}

fn check_profile(
    profile_dir: &Path,
    base_soul: &str,
    description_set: bool,
) -> Result<ProfileSkillStats, String> {
    let soul_path = profile_dir.join("SOUL.md");
    let soul =
        fs::read_to_string(&soul_path).map_err(|e| format!("read {}: {e}", soul_path.display()))?;
    if !soul.starts_with(base_soul.trim_end()) {
        return Err("SOUL does not start with the default SOUL".into());
    }
    if !soul.contains("## Role —") {
        return Err("SOUL missing `## Role —`".into());
    }
    if !soul.contains(REFUSAL_LINE) {
        return Err("SOUL missing the scope refusal line".into());
    }
    let stats = profile_skill_stats(profile_dir);
    if stats.count == 0 {
        return Err("profile has no skills in its own skills/ folder".into());
    }
    if !stats.duplicates.is_empty() {
        return Err(format!(
            "duplicate skill names in profile: {}",
            stats.duplicates.join(", ")
        ));
    }
    if shared_has_external(&profile_dir.join("config.yaml")) {
        return Err("config.yaml skills.external_dirs still lists the shared library".into());
    }
    if !description_set {
        return Err("profile description was not set".into());
    }
    Ok(stats)
}

/// Plan for one profile (resolved skills). Validates the focused 20-150 skill window.
pub struct ProfilePlan {
    pub profile: TeamProfile,
    pub skills: Vec<ResolvedSkill>,
}

pub fn plan_team(m: &TeamManifest, shared: &Path) -> Result<Vec<ProfilePlan>, String> {
    validate_manifest(m)?;
    let mut plans = Vec::new();
    for p in &m.profiles {
        let skills = resolve_profile_skills(p, shared);
        if skills.len() < MIN_SKILLS || skills.len() > MAX_SKILLS {
            return Err(format!(
                "{}: {} skill(s) selected — keep each profile focused within {}..{}",
                p.name,
                skills.len(),
                MIN_SKILLS,
                MAX_SKILLS
            ));
        }
        if let Some(soul) = &p.soul {
            for needed in &soul.load {
                let needed = needed.trim();
                if !skills.iter().any(|s| s.name == needed) {
                    return Err(format!(
                        "{}: soul.load names '{needed}', which is not in this profile's skills",
                        p.name
                    ));
                }
            }
        }
        plans.push(ProfilePlan {
            profile: p.clone(),
            skills,
        });
    }
    Ok(plans)
}

/// Refresh only the team profiles' SOUL + description (`build-agents --souls-only`). Leaves each
/// profile's skills and plugins exactly as they are, archiving the old SOUL under
/// `<install_root>/attic/team-<name>-<ts>/` first.
fn run_souls_only(plans: &[ProfilePlan], apply: bool, install_root: &Path) -> Vec<Step> {
    let mut steps = Vec::new();
    let hh = hermes_home();
    let base_soul = crate::profiles::soul_base_profile(&hh);
    let hermes = which("hermes");
    let ts = now_ts();
    let attic = install_root.join("attic");
    if !apply {
        steps.push(Step::new(
            "build-agents",
            true,
            format!(
                "dry run (--souls-only): refresh {} team profile SOUL(s) + description from assets/team.json; skills and plugins untouched",
                plans.len()
            ),
        ));
        for p in plans {
            let soul = crate::profiles::build_soul_with(
                &base_soul,
                &p.profile.name,
                &p.profile.purpose,
                p.profile.soul.as_ref(),
            );
            steps.push(Step::new(
                &p.profile.name,
                true,
                format!(
                    "SOUL {} chars · rich role: {}",
                    soul.trim_end().chars().count(),
                    if p.profile.soul.is_some() {
                        "yes"
                    } else {
                        "no"
                    }
                ),
            ));
        }
        return steps;
    }
    for plan in plans {
        let name = &plan.profile.name;
        let profile_dir = hh.join("profiles").join(name);
        if !profile_dir.is_dir() {
            steps.push(Step::new(
                &format!("team {name}"),
                false,
                "profile dir missing — run build-agents --apply to create it",
            ));
            continue;
        }
        let soul_path = profile_dir.join("SOUL.md");
        let existing = fs::read_to_string(&soul_path).unwrap_or_default();
        if soul_path.is_file() {
            let dir = attic.join(format!("team-{name}-{ts}"));
            let _ = fs::create_dir_all(&dir);
            let _ = fs::copy(&soul_path, dir.join("SOUL.md"));
        }
        let mut soul = crate::profiles::build_soul_with(
            &base_soul,
            name,
            &plan.profile.purpose,
            plan.profile.soul.as_ref(),
        );
        // Keep a machine-local LittleBit seat section that `littlebit-wire` appended after the
        // role — it is not part of the public manifest, so a rebuild must not drop it.
        if let Some(idx) = existing.find("\n## Local seat — LittleBit") {
            let seat = existing[idx..].trim();
            if !soul.contains("## Local seat — LittleBit") {
                soul = format!("{}\n\n{seat}\n", soul.trim_end());
            }
        }
        if let Err(e) = fs::write(&soul_path, &soul) {
            steps.push(Step::new(
                &format!("team {name}"),
                false,
                format!("write SOUL: {e}"),
            ));
            continue;
        }
        let desc = crate::profiles::description_for(name, &plan.profile.purpose);
        let desc_ok = match &hermes {
            Some(h) => {
                let (ok, _) = sh_home(
                    &h.to_string_lossy(),
                    &["profile", "describe", name, "--text", &desc],
                    &hh,
                );
                ok
            }
            None => false,
        };
        let written = fs::read_to_string(&soul_path).unwrap_or_default();
        let ok = written.starts_with(base_soul.trim_end())
            && written.contains("## Role —")
            && written.contains(REFUSAL_LINE)
            && desc_ok;
        steps.push(Step::new(
            &format!("team {name}"),
            ok,
            format!(
                "SOUL refreshed ({} chars, {} role sections) · skills and plugins untouched · description {}",
                written.trim_end().chars().count(),
                if plan.profile.soul.is_some() {
                    "rich"
                } else {
                    "base"
                },
                if desc_ok { "set" } else { "NOT set" }
            ),
        ));
    }
    steps
}

/// Build/refresh the specialized agent team. Dry run (apply=false) prints the plan only.
pub fn run_build_agents(
    apply: bool,
    keep_old: bool,
    souls_only: bool,
    install_root: &Path,
) -> Vec<Step> {
    let mut steps = Vec::new();
    let m = match manifest() {
        Ok(m) => m,
        Err(e) => {
            steps.push(Step::new("team-manifest", false, e));
            return steps;
        }
    };
    let home_dir = home();
    let hh = hermes_home();
    let shared = home_dir.join(".agents/skills");
    if !shared.is_dir() {
        steps.push(Step::new(
            "team-skills",
            false,
            format!("shared skill library missing: {}", shared.display()),
        ));
        return steps;
    }
    let plans = match plan_team(&m, &shared) {
        Ok(p) => p,
        Err(e) => {
            steps.push(Step::new("team-manifest", false, e));
            return steps;
        }
    };
    if souls_only {
        return run_souls_only(&plans, apply, install_root);
    }
    let total_skills: usize = plans.iter().map(|p| p.skills.len()).sum();
    // In apply mode collect every profile/default skill into the shared library first so newly
    // installed marketplace skills are visible to the plan rules without a separate sync step.
    let early_sync = if apply {
        Some(crate::profiles::sync_default_skills_at(&home_dir, &hh))
    } else {
        None
    };

    if !apply {
        steps.push(Step::new(
            "build-agents",
            true,
            format!(
                "dry run: {} team profile(s), {} focused skills total (from {})",
                plans.len(),
                total_skills,
                shared.display()
            ),
        ));
        for p in &plans {
            steps.push(Step::new(
                &p.profile.name,
                true,
                format!(
                    "{} skill(s) -> {}/skills/ · external_dirs scoped · SOUL default+role",
                    p.skills.len(),
                    hh.join("profiles").join(&p.profile.name).display()
                ),
            ));
        }
        if !keep_old && !m.retire.is_empty() {
            steps.push(Step::new(
                "retire",
                true,
                format!(
                    "would archive every profile SOUL, then retire: {} (keeping {})",
                    m.retire.join(", "),
                    m.keep_profiles.join(", ")
                ),
            ));
        }
        return steps;
    }

    let ts = now_ts();
    // 1. One shared-library sync + default sees it.
    let sync =
        early_sync.unwrap_or_else(|| crate::profiles::sync_default_skills_at(&home_dir, &hh));
    steps.push(Step::new(
        "default-skills",
        sync.errors.is_empty(),
        format!(
            "{} skill(s) in shared library, {} copied in from {} profile(s)",
            sync.shared_skill_count, sync.copied, sync.profiles_scanned
        ),
    ));
    if !sync.errors.is_empty() {
        steps.push(Step::new(
            "default-skills-errors",
            false,
            sync.errors.join("; "),
        ));
    }
    steps.push(crate::profiles::ensure_default_sees_shared());

    // 2. Archive every existing profile's SOUL (outside any git repo, never printed).
    let (archived, archived_names) = archive_all_profile_souls(&hh, &ts);
    let soul_archive = hh.join("attic").join(format!("profiles-souls-{ts}"));
    steps.push(Step::new(
        "archive-souls",
        archived == archived_names.len(),
        format!(
            "{} profile SOUL(s) archived to {} (never committed)",
            archived,
            soul_archive.display()
        ),
    ));

    // 3. Retire the old profiles unless --keep-old (protected names are never removed).
    if !keep_old {
        let hermes = which("hermes");
        for name in &m.retire {
            if m.keep_profiles.iter().any(|k| k == name) {
                steps.push(Step::new(
                    &format!("retire {name}"),
                    true,
                    "protected — left in place",
                ));
                continue;
            }
            steps.push(retire_profile_at(&hh, name, &ts, hermes.as_deref()));
        }
    } else {
        steps.push(Step::new(
            "retire",
            true,
            format!(
                "--keep-old: old profiles left in place ({})",
                m.retire.join(", ")
            ),
        ));
    }

    // 4. Build / refresh each team profile (create + SOUL + description). Skill scoping runs in
    // a second pass after a short settle: Hermes's gateway seeds its bundled skill set into a
    // newly created profile asynchronously (~10s), and those generic skills must not stick.
    let base_soul = crate::profiles::soul_base_profile(&hh);
    let attic = install_root.join("attic");
    let hermes = which("hermes");
    let mut failures: Vec<String> = Vec::new();
    let mut built: Vec<(&ProfilePlan, bool, bool)> = Vec::new();
    let mut created_any = false;
    for plan in &plans {
        let name = &plan.profile.name;
        let profile_dir = hh.join("profiles").join(name);
        let existed = profile_dir.is_dir();
        if existed {
            // Archive the old SOUL before replacing it.
            let soul_path = profile_dir.join("SOUL.md");
            if soul_path.is_file() {
                let dir = attic.join(format!("team-{name}-{ts}"));
                let _ = fs::create_dir_all(&dir);
                let _ = fs::copy(&soul_path, dir.join("SOUL.md"));
            }
            let soul = crate::profiles::build_soul_with(
                &base_soul,
                name,
                &plan.profile.purpose,
                plan.profile.soul.as_ref(),
            );
            if let Err(e) = fs::write(profile_dir.join("SOUL.md"), soul) {
                let msg = format!("{name}: write SOUL: {e}");
                failures.push(msg.clone());
                steps.push(Step::new(&format!("team {name}"), false, msg));
                continue;
            }
        } else {
            let csteps = crate::profiles::create_profile(name, &plan.profile.purpose, install_root);
            if let Some(bad) = csteps.iter().find(|s| !s.ok) {
                let msg = format!("{name}: {}: {}", bad.name, bad.detail);
                failures.push(msg.clone());
                steps.push(Step::new(&format!("team {name}"), false, msg));
                continue;
            }
            // The clone carries the short generated role; replace it with the rich role SOUL.
            let soul = crate::profiles::build_soul_with(
                &base_soul,
                name,
                &plan.profile.purpose,
                plan.profile.soul.as_ref(),
            );
            if let Err(e) = fs::write(profile_dir.join("SOUL.md"), soul) {
                let msg = format!("{name}: write rich SOUL: {e}");
                failures.push(msg.clone());
                steps.push(Step::new(&format!("team {name}"), false, msg));
                continue;
            }
            created_any = true;
        }
        // Description (set on create too; refresh on re-run).
        let desc = crate::profiles::description_for(name, &plan.profile.purpose);
        let desc_ok = match &hermes {
            Some(h) => {
                let (ok, _) = sh_home(
                    &h.to_string_lossy(),
                    &["profile", "describe", name, "--text", &desc],
                    &hh,
                );
                ok
            }
            None => false,
        };
        built.push((plan, existed, desc_ok));
    }
    if created_any {
        std::thread::sleep(std::time::Duration::from_secs(13));
    }
    for (plan, existed, desc_ok) in &built {
        let name = &plan.profile.name;
        let profile_dir = hh.join("profiles").join(name);
        match scope_profile_skills(&profile_dir, &plan.skills, &attic, &ts) {
            Ok((copied, archived_unselected)) => {
                match check_profile(&profile_dir, &base_soul, *desc_ok) {
                    Ok(stats) => {
                        steps.push(Step::new(
                            &format!("team {name}"),
                            true,
                            format!(
                                "{} {}: {} focused skill(s) in profile skills/ ({} copied, {} unselected archived), SOUL default+role, external_dirs scoped, description set",
                                if *existed { "refreshed" } else { "created" },
                                name,
                                stats.count,
                                copied,
                                archived_unselected
                            ),
                        ));
                        match apply_profile_plugins(
                            &profile_dir,
                            &hh,
                            &plan.profile.plugins,
                        ) {
                            Ok((pcopied, penabled, ptotal)) if ptotal > 0 => steps.push(Step::new(
                                &format!("plugins {name}"),
                                true,
                                format!(
                                    "{ptotal} plugin(s) available in profile plugins/ ({pcopied} copied), {penabled} newly enabled"
                                ),
                            )),
                            Ok(_) => {}
                            Err(e) => {
                                let msg = format!("{name}: plugins: {e}");
                                failures.push(msg.clone());
                                steps.push(Step::new(&format!("plugins {name}"), false, msg));
                            }
                        }
                        // Newly created profiles got a pack at create time from the cloned
                        // profile; rebuild it now that the focused skills are scoped in.
                        if !*existed && crate::littlebit_packs::available() {
                            steps.push(crate::littlebit_packs::build_for_profile(
                                &hh,
                                &crate::littlebit_packs::default_root(),
                                name,
                                true,
                            ));
                        }
                    }
                    Err(e) => {
                        let msg = format!("{name}: {e}");
                        failures.push(msg.clone());
                        steps.push(Step::new(&format!("team {name}"), false, msg));
                    }
                }
            }
            Err(e) => {
                let msg = format!("{name}: {e}");
                failures.push(msg.clone());
                steps.push(Step::new(&format!("team {name}"), false, msg));
            }
        }
    }

    steps.push(Step::new(
        "build-agents",
        failures.is_empty(),
        format!(
            "{} team profile(s), {} focused skills, {} error(s)",
            plans.len(),
            total_skills,
            failures.len()
        ),
    ));
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "pk-team-{tag}-{}-{}",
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
        fs::write(d.join("SKILL.md"), "---\nname: x\ndescription: y\n---\n").unwrap();
    }

    #[test]
    fn manifest_parses_and_is_valid() {
        let m = manifest().expect("assets/team.json parses");
        validate_manifest(&m).expect("manifest valid");
        assert!(m.profiles.len() >= 12, "{}", m.profiles.len());
        let names: HashSet<_> = m.profiles.iter().map(|p| p.name.as_str()).collect();
        for expected in [
            "local-models",
            "red-team",
            "web-builder",
            "3d-print-lab",
            "game-dev",
            "repo-engineer",
            "researcher",
            "career",
            "writer",
            "sysadmin",
            "orchestrator",
        ] {
            assert!(names.contains(expected), "missing profile {expected}");
        }
    }

    #[test]
    fn resolves_rules_with_dedupe_and_hidden_skips() {
        let root = tmp("resolve");
        let shared = root.join("skills");
        skill(&shared, "cat/alpha");
        skill(&shared, "cat/beta-tool");
        skill(&shared, "cat/nested/deep");
        skill(&shared, "cat/.dupes/old");
        skill(&shared, "other/alpha");
        skill(&shared, "other/gamma");
        let p = TeamProfile {
            name: "demo".into(),
            purpose: "A demo agent.".into(),
            skills: vec![
                SkillRule {
                    category: "cat".into(),
                    include: vec!["alpha".into(), "beta".into(), "deep".into()],
                    exclude: vec![],
                    names: vec![],
                },
                SkillRule {
                    category: "other".into(),
                    include: vec![],
                    exclude: vec!["alpha".into()],
                    names: vec!["alpha".into(), "gamma".into()],
                },
            ],
            plugins: vec![],
            soul: None,
        };
        let got = resolve_profile_skills(&p, &shared);
        let names: Vec<&str> = got.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["alpha", "beta-tool", "deep", "gamma"],
            "{got:?}"
        );
        let alpha = got.iter().find(|s| s.name == "alpha").unwrap();
        assert_eq!(alpha.rel, PathBuf::from("cat/alpha"));
        let deep = got.iter().find(|s| s.name == "deep").unwrap();
        assert_eq!(deep.rel, PathBuf::from("cat/nested/deep"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn strips_shared_external_dirs_and_keeps_others() {
        let root = tmp("config");
        let cfg = root.join("config.yaml");
        fs::write(
            &cfg,
            "skills:\n  external_dirs:\n    - ~/.agents/skills\n    - /home/user/.agents/skills\n    - /opt/extra/skills\nmodel:\n  default: x\n",
        )
        .unwrap();
        assert!(strip_shared_external_dirs(&cfg).unwrap());
        let text = fs::read_to_string(&cfg).unwrap();
        assert!(!text.contains(".agents/skills"), "{text}");
        assert!(text.contains("/opt/extra/skills"), "{text}");
        assert!(text.contains("default: x"), "{text}");
        // idempotent second run
        assert!(!strip_shared_external_dirs(&cfg).unwrap());

        let cfg2 = root.join("config2.yaml");
        fs::write(
            &cfg2,
            "skills:\n  external_dirs:\n    - /home/user/.agents/skills\n",
        )
        .unwrap();
        assert!(strip_shared_external_dirs(&cfg2).unwrap());
        let v: serde_yaml::Value =
            serde_yaml::from_str(&fs::read_to_string(&cfg2).unwrap()).unwrap();
        assert!(v.get("skills").unwrap().get("external_dirs").is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scope_copies_clean_skills_and_archives_unselected() {
        let root = tmp("scope");
        let shared = root.join("skills");
        skill(&shared, "cat/keep");
        // nested skill inside keep must not be copied along
        skill(&shared, "cat/keep/inner");
        fs::write(shared.join("cat/keep/reference.md"), "ref").unwrap();
        skill(&shared, "cat/stale");
        skill(&shared, "other/keep");
        let profile = root.join("profiles/demo");
        skill(&profile, "skills/cat/stale");
        // same skill name in a different category is NOT the selected path: archive it
        skill(&profile, "skills/other/keep");
        fs::write(
            profile.join("config.yaml"),
            "skills:\n  external_dirs:\n    - ~/.agents/skills\n",
        )
        .unwrap();
        let selected = resolve_profile_skills(
            &TeamProfile {
                name: "demo".into(),
                purpose: "demo".into(),
                skills: vec![SkillRule {
                    category: "cat".into(),
                    names: vec!["keep".into()],
                    ..Default::default()
                }],
                plugins: vec![],
                soul: None,
            },
            &shared,
        );
        let attic = root.join("attic");
        let (copied, archived) = scope_profile_skills(&profile, &selected, &attic, "ts").unwrap();
        assert_eq!(copied, 1);
        assert_eq!(archived, 2);
        assert!(profile.join("skills/cat/keep/SKILL.md").is_file());
        assert!(profile.join("skills/cat/keep/reference.md").is_file());
        assert!(!profile.join("skills/cat/keep/inner").exists());
        assert!(!profile.join("skills/cat/stale").exists());
        assert!(!profile.join("skills/other/keep").exists());
        assert!(attic.join("team-ts/demo/cat/stale/SKILL.md").is_file());
        assert!(attic.join("team-ts/demo/other/keep/SKILL.md").is_file());
        assert!(!fs::read_to_string(profile.join("config.yaml"))
            .unwrap()
            .contains(".agents/skills"));
        let stats = profile_skill_stats(&profile);
        assert_eq!(stats.count, 1);
        assert!(stats.duplicates.is_empty());
        // second run: nothing copied or archived, but selected counts and stays clean
        let (copied2, archived2) = scope_profile_skills(&profile, &selected, &attic, "ts").unwrap();
        assert_eq!((copied2, archived2), (0, 0));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn archives_souls_and_retires_old_by_moving_dir() {
        let root = tmp("retire");
        let hh = root.join("hermes");
        fs::create_dir_all(hh.join("profiles/old")).unwrap();
        fs::write(hh.join("profiles/old/SOUL.md"), "old soul").unwrap();
        fs::create_dir_all(hh.join("profiles/keepme")).unwrap();
        fs::write(hh.join("profiles/keepme/SOUL.md"), "keep me").unwrap();
        let (n, names) = archive_all_profile_souls(&hh, "ts");
        assert_eq!(n, 2);
        assert!(names.contains(&"keepme".to_string()));
        assert!(hh.join("attic/profiles-souls-ts/old/SOUL.md").is_file());
        assert!(hh.join("attic/profiles-souls-ts/keepme/SOUL.md").is_file());

        let st = retire_profile_at(&hh, "old", "ts", None);
        assert!(st.ok, "{st:?}");
        assert!(!hh.join("profiles/old").exists());
        assert!(hh.join("attic/profiles-removed-ts/old").is_dir());
        assert!(hh.join("profiles/keepme").is_dir());

        let missing = retire_profile_at(&hh, "nope", "ts", None);
        assert!(missing.ok);
        assert!(missing.detail.contains("not present"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn retire_refuses_nothing_but_protect_is_caller_side() {
        // validate_manifest rejects a manifest that retires a protected name
        let bad = TeamManifest {
            version: 1,
            retire: vec!["keepme".into()],
            keep_profiles: vec!["keepme".into()],
            profiles: (0..12)
                .map(|i| TeamProfile {
                    name: format!("prof-{i}"),
                    purpose: "Demo job. Second sentence.".into(),
                    skills: vec![SkillRule {
                        category: "cat".into(),
                        ..Default::default()
                    }],
                    plugins: vec![],
                    soul: None,
                })
                .collect(),
        };
        assert!(validate_manifest(&bad).is_err());
    }

    #[test]
    fn apply_profile_plugins_copies_and_enables() {
        let root = tmp("plugins");
        let hermes = root.join("hermes");
        let plugin_src = hermes.join("plugins/demo-plugin");
        fs::create_dir_all(&plugin_src).unwrap();
        fs::write(
            plugin_src.join("plugin.yaml"),
            "name: demo-plugin\nversion: 1.0.0\n",
        )
        .unwrap();
        let default_meta = hermes.join("plugins/.install-metadata.json");
        fs::write(
            &default_meta,
            r#"{"demo-plugin":{"catalog":{"name":"demo-plugin"}},"other":{}}"#,
        )
        .unwrap();
        let profile = root.join("profiles/demo");
        fs::create_dir_all(&profile).unwrap();
        fs::write(
            profile.join("config.yaml"),
            "plugins:\n  enabled:\n    - existing\n  disabled:\n    - demo-plugin\n",
        )
        .unwrap();
        let names = vec!["demo-plugin".to_string()];
        let (copied, enabled, total) = apply_profile_plugins(&profile, &hermes, &names).unwrap();
        assert_eq!((copied, enabled, total), (1, 1, 1));
        assert!(profile.join("plugins/demo-plugin/plugin.yaml").is_file());
        let cfg = fs::read_to_string(profile.join("config.yaml")).unwrap();
        assert!(cfg.contains("existing"), "{cfg}");
        assert!(cfg.contains("demo-plugin"), "{cfg}");
        let v: serde_yaml::Value = serde_yaml::from_str(&cfg).unwrap();
        let disabled = v
            .get("plugins")
            .and_then(|p| p.get("disabled"))
            .and_then(|d| d.as_sequence())
            .map(|s| s.is_empty())
            .unwrap_or(true);
        assert!(disabled, "plugin should be removed from plugins.disabled");
        let meta: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(profile.join("plugins/.install-metadata.json")).unwrap(),
        )
        .unwrap();
        assert!(meta.get("demo-plugin").is_some());
        // idempotent: second run copies and enables nothing new, no duplicates
        let (copied2, enabled2, total2) = apply_profile_plugins(&profile, &hermes, &names).unwrap();
        assert_eq!((copied2, enabled2, total2), (0, 0, 1));
        let v2: serde_yaml::Value =
            serde_yaml::from_str(&fs::read_to_string(profile.join("config.yaml")).unwrap())
                .unwrap();
        let entries: Vec<&str> = v2
            .get("plugins")
            .and_then(|p| p.get("enabled"))
            .and_then(|e| e.as_sequence())
            .unwrap()
            .iter()
            .filter_map(|x| x.as_str())
            .collect();
        assert_eq!(entries.iter().filter(|e| **e == "demo-plugin").count(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    fn rich_soul() -> crate::profiles::RoleSoul {
        crate::profiles::RoleSoul {
            identity: "The demo agent: proves the point.".into(),
            when: vec!["a".into(), "b".into(), "c".into()],
            procedure: vec!["1".into(), "2".into(), "3".into(), "4".into()],
            load: vec!["alpha".into()],
            output: vec!["o1".into(), "o2".into()],
            handoff: vec!["h".into()],
            guardrails: vec!["g1".into(), "g2".into(), "g3".into()],
            voice: vec!["v".into()],
            examples: vec!["e1".into(), "e2".into(), "e3".into()],
        }
    }

    fn team_manifest_with(load: &str) -> TeamManifest {
        TeamManifest {
            version: 1,
            retire: vec![],
            keep_profiles: vec![],
            profiles: (0..12)
                .map(|i| {
                    let mut s = rich_soul();
                    s.load = vec![load.to_string(); 5];
                    TeamProfile {
                        name: format!("prof-{i}"),
                        purpose: "Demo job. Second sentence.".into(),
                        skills: vec![SkillRule {
                            category: "cat".into(),
                            ..Default::default()
                        }],
                        plugins: vec![],
                        soul: Some(s),
                    }
                })
                .collect(),
        }
    }

    #[test]
    fn manifest_profiles_carry_rich_role_souls() {
        let m = manifest().expect("assets/team.json parses");
        validate_manifest(&m).expect("manifest valid");
        for p in &m.profiles {
            let s = p
                .soul
                .as_ref()
                .unwrap_or_else(|| panic!("{} has no soul", p.name));
            assert!(!s.identity.trim().is_empty(), "{} identity", p.name);
            assert!(s.load.len() >= 5, "{} load", p.name);
            assert!(s.examples.len() >= 3, "{} examples", p.name);
        }
    }

    #[test]
    fn plan_team_rejects_a_load_skill_the_profile_does_not_have() {
        let root = tmp("loadcheck");
        let shared = root.join("skills");
        for i in 0..20 {
            skill(&shared, &format!("cat/alpha-{i}"));
        }
        let ok = plan_team(&team_manifest_with("alpha-1"), &shared);
        // 12 profiles all select the same 20 skills → valid
        assert!(ok.is_ok(), "{}", ok.err().unwrap_or_default());
        let bad = plan_team(&team_manifest_with("not-installed"), &shared);
        let err = bad.err().expect("unknown load skill must fail");
        assert!(err.contains("not-installed"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }
}
