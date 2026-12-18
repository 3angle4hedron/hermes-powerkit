use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::util::{copy_dir_all, hermes_home, home, now_ts};

#[derive(Serialize, Default, Clone, Debug)]
pub struct Report {
    pub shared_skill_count: usize,
    pub copied_in: usize,
    pub dupes_archived: usize,
    pub consolidator_ran: bool,
    pub lessons_absorbed: usize,
    pub lessons_touched: usize,
    pub profiles_scanned: usize,
    /// Skills the default profile can see (the shared library after the all-profiles merge).
    pub default_shared_skill_count: usize,
    /// Skills copied into the shared library from other profiles so default has all of them.
    pub default_copied: usize,
    /// Loose skills filed into their category folder this run.
    pub skills_categorized: usize,
    /// Loose plugins filed into their category folder this run.
    pub plugins_categorized: usize,
    /// Profile SOUL files filled/upgraded off the default SOUL this run.
    pub souls_upgraded: usize,
    pub errors: Vec<String>,
    pub skills: Vec<String>,
}

fn is_vendor_skill(path: &Path, skills_root: &Path) -> bool {
    const VENDOR: &[&str] = &[
        "openai-plugins",
        "nvidia",
        "anthropic-knowledge-work",
        "microsoft",
        "awslabs-cao",
        "anthropic-skills",
        "cloudflare",
        "huggingface",
        "vercel",
    ];
    if let Ok(rel) = path.strip_prefix(skills_root) {
        if let Some(first) = rel.components().next() {
            let c = first.as_os_str().to_string_lossy();
            return VENDOR.contains(&c.as_ref());
        }
    }
    false
}

fn find_skill_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let ty = e.file_type().ok();
        if ty.map(|t| t.is_dir()).unwrap_or(false) {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name == ".dupes"
                || name == ".evolve"
                || name == "__pycache__"
                || name == "node_modules"
            {
                continue;
            }
            if p.join("SKILL.md").is_file() {
                out.push(p.join("SKILL.md"));
            } else {
                find_skill_files(&p, out, depth + 1);
            }
        }
    }
}

fn modified(p: &Path) -> SystemTime {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

pub fn run(install_root: &Path) -> Report {
    let mut rep = Report::default();
    let shared = home().join(".agents/skills");
    let _ = fs::create_dir_all(&shared);
    let ts = now_ts();
    // Outside `shared`: Hermes scans every folder under it, dot-dirs included, so an archive
    // inside it made each turn parse thousands of archived SKILL.md files.
    let dupes_dir = home().join(".agents/skills-archive/dupes").join(&ts);
    let hh = hermes_home();

    // Collect candidate skill files from every profile's skills dir + root skills dir.
    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut profile_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = fs::read_dir(hh.join("profiles")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                profile_dirs.push(p);
            }
        }
    }
    for pd in &profile_dirs {
        rep.profiles_scanned += 1;
        let skills_dir = pd.join("skills");
        if skills_dir.is_dir() {
            let mut found: Vec<PathBuf> = Vec::new();
            find_skill_files(&skills_dir, &mut found, 0);
            for p in found {
                // Reinstallable vendor bundles (openai-plugins, nvidia, microsoft, …) stay in
                // their profile; only first-party skills merge into the shared library.
                if is_vendor_skill(&p, &skills_dir) {
                    continue;
                }
                candidates.push(p);
            }
        }
    }
    if hh.join("skills").is_dir() {
        find_skill_files(&hh.join("skills"), &mut candidates, 0);
    }
    // Also any nested SKILL.md directly in shared (skip for candidates).
    candidates.sort();
    candidates.dedup();

    // Existing library entries by skill name, wherever they are filed (flat or under a category).
    let mut shared_by_name: HashMap<String, PathBuf> = HashMap::new();
    for d in crate::profiles::find_skill_dirs(&shared) {
        if let Some(n) = d.file_name().map(|x| x.to_string_lossy().to_string()) {
            shared_by_name.insert(n, d);
        }
    }

    for skill_md in candidates {
        let Some(skill_dir) = skill_md.parent() else {
            continue;
        };
        let name = skill_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let shared_dir = match shared_by_name.get(&name) {
            Some(existing) => existing.clone(),
            None => {
                let dest = shared.join(&name);
                if dest.exists() {
                    rep.errors.push(format!(
                        "{name}: {} already exists but is not a skill directory — skipped",
                        dest.display()
                    ));
                    continue;
                }
                if let Err(e) = copy_dir_all(skill_dir, &dest) {
                    rep.errors.push(format!("copy {name}: {e}"));
                } else {
                    rep.copied_in += 1;
                    shared_by_name.insert(name.clone(), dest);
                }
                continue;
            }
        };
        let shared_md = shared_dir.join("SKILL.md");
        if !shared_md.exists() {
            continue;
        }
        let same = fs::read_to_string(&shared_md).ok() == fs::read_to_string(&skill_md).ok();
        if !same && modified(&skill_md) > modified(&shared_md) {
            // profile copy is newer: archive the shared copy, then bring the newer one in.
            let archive = dupes_dir.join(&name);
            if copy_dir_all(&shared_dir, &archive).is_ok() {
                let _ = fs::remove_dir_all(&shared_dir);
                if copy_dir_all(skill_dir, &shared_dir).is_ok() {
                    rep.dupes_archived += 1;
                } else {
                    rep.errors.push(format!("replace {name}: copy failed"));
                }
            }
        } else if !same {
            rep.dupes_archived += 1;
            let _ = copy_dir_all(skill_dir, &dupes_dir.join(&name));
        }
    }

    // Default profile gets every skill from every profile: merge whatever is still missing
    // (vendor bundles included) into the shared library the default profile reads.
    let drep = crate::profiles::sync_default_skills_at(&home(), &hh);
    rep.default_shared_skill_count = drep.shared_skill_count;
    rep.default_copied = drep.copied;
    for e in drep.errors {
        if !rep.errors.contains(&e) {
            rep.errors.push(e);
        }
    }
    // 1. File every loose skill into its category folder (security/, website-builder/, 3d-printing/, …).
    let orep = crate::categories::organize_shared_root(&shared, true);
    rep.skills_categorized = orep.moved;
    rep.dupes_archived += orep.dupes_archived;
    for e in orep.errors {
        if !rep.errors.contains(&e) {
            rep.errors.push(e);
        }
    }
    // 2. Same for plugins: every profile's plugins dir + the root plugins dir.
    let mut plugin_roots: Vec<PathBuf> = vec![hh.join("plugins")];
    for pd in &profile_dirs {
        let pr = pd.join("plugins");
        if pr.is_dir() {
            plugin_roots.push(pr);
        }
    }
    for pr in plugin_roots {
        if !pr.is_dir() {
            continue;
        }
        let prep = crate::categories::organize_plugins_root(&pr, true);
        rep.plugins_categorized += prep.moved;
        rep.dupes_archived += prep.dupes_archived;
        for e in prep.errors {
            if !rep.errors.contains(&e) {
                rep.errors.push(e);
            }
        }
    }

    // Count shared skills (any depth: category folders hold nested skills)
    for p in crate::profiles::find_skill_dirs(&shared) {
        if let Some(n) = p.file_name().map(|x| x.to_string_lossy().to_string()) {
            rep.shared_skill_count += 1;
            rep.skills.push(n);
        }
    }
    rep.skills.sort();

    // Fold every LESSONS.md into its SKILL.md in Rust (port of the shared consolidate.py)
    let rep_lessons = crate::lessons::absorb_all(true);
    rep.lessons_absorbed = rep_lessons.added;
    rep.lessons_touched = rep_lessons.touched;
    rep.consolidator_ran = true;
    for o in &rep_lessons.orphans {
        let msg = format!("lessons: {o}");
        if !rep.errors.contains(&msg) {
            rep.errors.push(msg);
        }
    }

    // Keep every profile's SOUL built off the default SOUL (templates filled, custom kept).
    let srep = crate::profiles::sync_profile_souls_at(&hh, &install_root.join("attic"));
    rep.souls_upgraded = srep.filled + srep.upgraded;
    for e in srep.errors {
        if !rep.errors.contains(&e) {
            rep.errors.push(e);
        }
    }
    // Re-apply the Hermes host patches in case an update restored the stock seeding line.
    if let Some(agent_dir) = crate::hermes_patch::hermes_agent_dir() {
        for st in crate::hermes_patch::ensure_all_at(&agent_dir) {
            if !st.ok && !rep.errors.contains(&st.detail) {
                rep.errors.push(format!("{}: {}", st.name, st.detail));
            }
        }
    }
    // Write report + knowledge index next to the install root.
    let _ = fs::create_dir_all(install_root);
    if let Ok(json) = serde_json::to_string_pretty(&rep) {
        let _ = fs::write(install_root.join("consolidation-report.json"), json);
    }
    write_knowledge_index(install_root);

    rep
}

fn write_knowledge_index(install_root: &Path) {
    let mut md = String::new();
    md.push_str("# Consolidated knowledge base index\n\nGenerated by hermes-powerkit.\n\n");
    let backup = crate::util::backup_root();
    let home_dir = home();
    let candidates = [
        ("AI collection", backup.join("01 Projects/AI")),
        ("Master Compression Kit", backup.join("01 Projects/AI/Compression & Knowledge Bases/Master Compression Kit (mcomp) - Token Saver for AI Agents")),
        ("Shared skills", home_dir.join(".agents/skills")),
        ("Hermes skills", hermes_home().join("skills")),
        ("Atlas index", home_dir.join(".atlas")),
        ("mcomp", home_dir.join(".mcomp")),
    ];
    for (label, path) in candidates {
        if path.exists() {
            md.push_str(&format!(
                "- **{label}**: `{}`\n",
                portable_path(&path, &home_dir, &backup)
            ));
        }
    }
    md.push_str("\nLoad research through The Researcher (`/researcher <set>`); index repos with `squeeze`; search prior art with `atlas find`.\n");
    let _ = fs::write(install_root.join("knowledge-base.md"), md);
}

/// Render an index path without leaking the login name: home-relative becomes `~/...`,
/// backup-relative becomes `<backup>/...`.
fn portable_path(path: &Path, home_dir: &Path, backup: &Path) -> String {
    if let Ok(rel) = path.strip_prefix(home_dir) {
        return format!("~/{}", rel.display());
    }
    if let Ok(rel) = path.strip_prefix(backup) {
        return format!("<backup>/{}", rel.display());
    }
    path.display().to_string()
}
