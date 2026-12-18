use serde::Serialize;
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
    pub profiles_scanned: usize,
    pub errors: Vec<String>,
    pub skills: Vec<String>,
}

fn is_vendor_skill(path: &Path, skills_root: &Path) -> bool {
    const VENDOR: &[&str] = &[
        "openai-plugins", "nvidia", "anthropic-knowledge-work", "microsoft", "awslabs-cao",
        "anthropic-skills", "cloudflare", "huggingface", "vercel",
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
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if name == ".dupes" || name == ".evolve" || name == "__pycache__" || name == "node_modules" {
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
    fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

pub fn run(install_root: &Path) -> Report {
    let mut rep = Report::default();
    let shared = home().join(".agents/skills");
    let _ = fs::create_dir_all(&shared);
    let ts = now_ts();
    let dupes_dir = shared.join(".dupes").join(&ts);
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

    for skill_md in candidates {
        let Some(skill_dir) = skill_md.parent() else { continue };
        let name = skill_dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let shared_dir = shared.join(&name);
        let shared_md = shared_dir.join("SKILL.md");
        if !shared_md.exists() {
            if let Err(e) = copy_dir_all(skill_dir, &shared_dir) {
                rep.errors.push(format!("copy {name}: {e}"));
            } else {
                rep.copied_in += 1;
            }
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

    // Count shared skills
    if let Ok(rd) = fs::read_dir(&shared) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                let n = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                if n.starts_with('.') {
                    continue;
                }
                if p.join("SKILL.md").is_file() {
                    rep.shared_skill_count += 1;
                    rep.skills.push(n);
                }
            }
        }
    }
    rep.skills.sort();

    // Run the consolidator (folds LESSONS.md into SKILL.md bodies).
    let consolidator = shared.join(".evolve/consolidate.py");
    if consolidator.is_file() {
        let (ok, out) = crate::util::sh("python3", &[&consolidator.to_string_lossy(), "--apply"]);
        rep.consolidator_ran = true;
        if !ok {
            rep.errors.push(format!("consolidate.py: {}", out.lines().last().unwrap_or("failed")));
        }
    } else {
        let alt = shared.join("consolidate.py");
        if alt.is_file() {
            let (ok, out) = crate::util::sh("python3", &[&alt.to_string_lossy(), "--apply"]);
            rep.consolidator_ran = true;
            if !ok {
                rep.errors.push(format!("consolidate.py: {}", out.lines().last().unwrap_or("failed")));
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
    let candidates = [
        ("AI collection", PathBuf::from("/media/hunter/Backup/01 Projects/AI")),
        ("ENI Knowledge Base", PathBuf::from("/media/hunter/Backup/01 Projects/AI/Compression & Knowledge Bases/ENI Knowledge Base - Glyph Skills, LSP & MCP Server")),
        ("Master Compression Kit", PathBuf::from("/media/hunter/Backup/01 Projects/AI/Compression & Knowledge Bases/Master Compression Kit (mcomp) - Token Saver for AI Agents")),
        ("Shared skills", home().join(".agents/skills")),
        ("Hermes skills", hermes_home().join("skills")),
        ("Atlas index", home().join(".atlas")),
        ("mcomp", home().join(".mcomp")),
    ];
    for (label, path) in candidates {
        if path.exists() {
            md.push_str(&format!("- **{label}**: `{}`\n", path.display()));
        }
    }
    md.push_str("\nLoad research through The Researcher (`/researcher <set>`); index repos with `squeeze`; search prior art with `atlas find`.\n");
    let _ = fs::write(install_root.join("knowledge-base.md"), md);
}
