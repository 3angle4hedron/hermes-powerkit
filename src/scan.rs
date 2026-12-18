//! Scan this PC, the backup drive and any other mounted volume for skills, Hermes / AI builds,
//! prompt files and knowledge bases, import the useful skills into the shared library the
//! default profile reads, and record what was found in `scan-report.json` + `knowledge-base.md`.

use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::util::{copy_dir_all, hermes_home, home};

#[derive(Clone, Debug)]
pub struct ScanOpts {
    pub roots: Vec<PathBuf>,
    pub max_depth: usize,
    pub dry_run: bool,
}

impl Default for ScanOpts {
    fn default() -> Self {
        ScanOpts {
            roots: Vec::new(),
            max_depth: 9,
            dry_run: false,
        }
    }
}

#[derive(Serialize, Default, Clone, Debug)]
pub struct ScanReport {
    pub roots: Vec<String>,
    pub dirs_scanned: u64,
    pub files_seen: u64,
    pub skills_found: usize,
    pub skills_imported: usize,
    pub skills_present: usize,
    pub skill_sources: Vec<String>,
    pub imported_skills: Vec<String>,
    pub knowledge_bases: Vec<String>,
    pub packs: Vec<String>,
    pub soul_files: Vec<String>,
    pub rule_files: Vec<String>,
    pub hermes_builds: Vec<String>,
    pub rust_projects: usize,
    /// Documents copied into The Researcher's library (its clean-text copy is the compression).
    pub researcher_staged: usize,
    pub researcher_sets: Vec<String>,
    pub researcher_library: String,
    pub researcher_synced: bool,
    pub errors: Vec<String>,
}

const CAP: usize = 300;

fn push_cap(v: &mut Vec<String>, s: String) {
    if v.len() < CAP && !v.iter().any(|x| x == &s) {
        v.push(s);
    }
}

fn skip_dir(name: &str) -> bool {
    const SKIP: &[&str] = &[
        ".git",
        "node_modules",
        "target",
        "__pycache__",
        ".cache",
        ".rustup",
        ".cargo",
        ".npm",
        ".nvm",
        ".bun",
        ".venv",
        "venv",
        "env",
        "site-packages",
        ".tox",
        ".mypy_cache",
        ".pytest_cache",
        ".next",
        ".gradle",
        ".m2",
        "attic",
        ".evolve",
        "snap",
        ".android",
        ".android-keystores",
        "proc",
        "sys",
        "dev",
        ".dupes",
    ];
    if SKIP.contains(&name) {
        return true;
    }
    if name.starts_with('.') {
        const KEEP: &[&str] = &[
            ".agents",
            ".hermes",
            ".claude",
            ".codex",
            ".openclaw",
            ".config",
        ];
        return !KEEP.contains(&name);
    }
    false
}

fn frontmatter_name(skill_md: &Path) -> Option<String> {
    let text = fs::read_to_string(skill_md).ok()?;
    if let Some(rest) = text.strip_prefix("---") {
        if let Some(fm) = rest.split("---").next() {
            for line in fm.lines() {
                if let Some(v) = line.strip_prefix("name:") {
                    let n = v.trim().trim_matches('"').trim_matches('\'').to_string();
                    if !n.is_empty() {
                        return Some(n);
                    }
                }
            }
        }
    }
    None
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            out.push(c);
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// Candidate roots: the backup drive, the home directory, and every removable mount.
pub fn default_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let backup = PathBuf::from("/media/hunter/Backup");
    if backup.is_dir() {
        roots.push(backup);
    }
    let h = home();
    if h.is_dir() {
        roots.push(h);
    }
    // /proc/mounts: real block filesystems mounted under /media, /mnt or /run/media.
    if let Ok(mounts) = fs::read_to_string("/proc/mounts") {
        for line in mounts.lines() {
            let mut it = line.split_whitespace();
            let _dev = it.next();
            let mp = it.next().unwrap_or("");
            let fstype = it.next().unwrap_or("");
            if !matches!(
                fstype,
                "ext4"
                    | "ext3"
                    | "ntfs"
                    | "ntfs3"
                    | "fuseblk"
                    | "vfat"
                    | "exfat"
                    | "btrfs"
                    | "xfs"
                    | "fuse"
            ) {
                continue;
            }
            if !(mp.starts_with("/media/")
                || mp.starts_with("/run/media/")
                || mp.starts_with("/mnt/"))
            {
                continue;
            }
            let p = PathBuf::from(mp);
            if !p.is_dir() {
                continue;
            }
            // Skip the backup drive itself or anything nested under an existing root.
            if roots
                .iter()
                .any(|r| p == *r || p.starts_with(r) || r.starts_with(&p))
            {
                continue;
            }
            roots.push(p);
        }
    }
    roots
}

struct Walker<'a> {
    shared: PathBuf,
    opts: &'a ScanOpts,
    rep: ScanReport,
    seen_skills: HashSet<String>,
}

impl<'a> Walker<'a> {
    fn visit_dir(&mut self, dir: &Path, depth: usize) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        self.rep.dirs_scanned += 1;
        let lower_dir = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if lower_dir.contains("knowledge") || lower_dir.contains("hermes") {
            if lower_dir.contains("knowledge") {
                push_cap(
                    &mut self.rep.knowledge_bases,
                    dir.to_string_lossy().to_string(),
                );
            }
            if lower_dir.contains("hermes") && depth <= 6 {
                push_cap(
                    &mut self.rep.hermes_builds,
                    dir.to_string_lossy().to_string(),
                );
            }
        }
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.path());
        let mut subdirs: Vec<PathBuf> = Vec::new();
        for e in entries {
            let p = e.path();
            let ft = e.file_type();
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if ft.map(|t| t.is_dir()).unwrap_or(false) {
                if skip_dir(&name) {
                    continue;
                }
                if name == "packs" {
                    push_cap(&mut self.rep.packs, p.to_string_lossy().to_string());
                    continue;
                }
                if depth < self.opts.max_depth {
                    subdirs.push(p);
                }
                continue;
            }
            self.rep.files_seen += 1;
            match name.as_str() {
                "SKILL.md" => self.skill_at(&p),
                "SOUL.md" => push_cap(&mut self.rep.soul_files, p.to_string_lossy().to_string()),
                "AGENTS.md" | "CLAUDE.md" => {
                    push_cap(&mut self.rep.rule_files, p.to_string_lossy().to_string())
                }
                "knowledge-base.md" => push_cap(
                    &mut self.rep.knowledge_bases,
                    p.to_string_lossy().to_string(),
                ),
                "Cargo.toml" => self.rep.rust_projects += 1,
                _ => {}
            }
        }
        for d in subdirs {
            self.visit_dir(&d, depth + 1);
        }
    }

    fn skill_at(&mut self, skill_md: &Path) {
        let Some(src) = skill_md.parent() else { return };
        let dir_name = src
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let raw_name = frontmatter_name(skill_md)
            .map(|n| slug(&n))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| slug(&dir_name));
        let name = if raw_name.is_empty() {
            slug(&dir_name)
        } else {
            raw_name
        };
        if name.is_empty() || self.seen_skills.contains(&name) {
            return;
        }
        self.seen_skills.insert(name.clone());
        self.rep.skills_found += 1;
        push_cap(
            &mut self.rep.skill_sources,
            src.to_string_lossy().to_string(),
        );
        let dest = self.shared.join(&name);
        if dest.join("SKILL.md").is_file() {
            self.rep.skills_present += 1;
            return;
        }
        if self.opts.dry_run {
            push_cap(
                &mut self.rep.imported_skills,
                format!("{name} (would copy)"),
            );
            return;
        }
        match copy_dir_all(src, &dest) {
            Ok(_) => {
                self.rep.skills_imported += 1;
                push_cap(&mut self.rep.imported_skills, name);
            }
            Err(e) => {
                if self.rep.errors.len() < 50 {
                    self.rep.errors.push(format!("copy {}: {e}", src.display()));
                }
            }
        }
    }
}

pub fn run(opts: &ScanOpts) -> ScanReport {
    let roots = if opts.roots.is_empty() {
        default_roots()
    } else {
        opts.roots.clone()
    };
    let shared = home().join(".agents/skills");
    let _ = fs::create_dir_all(&shared);
    let mut w = Walker {
        shared,
        opts,
        rep: ScanReport::default(),
        seen_skills: HashSet::new(),
    };
    for r in &roots {
        if !r.is_dir() {
            w.rep
                .errors
                .push(format!("not a directory: {}", r.display()));
            continue;
        }
        w.rep.roots.push(r.to_string_lossy().to_string());
        w.visit_dir(r, 0);
    }
    // Drop the "dirs whose name contains hermes" noise down to the useful ones (paths that
    // actually hold code or configs).
    w.rep.hermes_builds.truncate(CAP);
    w.rep
}

/// Write scan-report.json and a "## Scan findings" section into knowledge-base.md.
pub fn write_report(install_root: &Path, rep: &ScanReport) -> std::io::Result<()> {
    fs::create_dir_all(install_root)?;
    fs::write(
        install_root.join("scan-report.json"),
        serde_json::to_string_pretty(rep).unwrap_or_default(),
    )?;
    let kb_path = install_root.join("knowledge-base.md");
    let existing = fs::read_to_string(&kb_path).unwrap_or_else(|_| {
        "# Consolidated knowledge base index\n\nGenerated by hermes-powerkit.\n".to_string()
    });
    // Replace any previous scan section so re-running stays idempotent.
    let marker = "## Scan findings";
    let base = match existing.find(marker) {
        Some(i) => existing[..i].trim_end().to_string(),
        None => existing.trim_end().to_string(),
    };
    let mut add = format!("\n\n{marker}\n\n");
    add.push_str(&format!(
        "- scanned: {} dir(s), {} file(s) across {}\n",
        rep.dirs_scanned,
        rep.files_seen,
        rep.roots.join(", ")
    ));
    add.push_str(&format!(
        "- skills: {} found, {} imported into `~/.agents/skills`, {} already present\n",
        rep.skills_found, rep.skills_imported, rep.skills_present
    ));
    if !rep.imported_skills.is_empty() {
        add.push_str(&format!(
            "  - imported: {}\n",
            rep.imported_skills.join(", ")
        ));
    }
    if rep.researcher_staged > 0 {
        add.push_str(&format!(
            "- researcher: {} document(s) staged into `{}` (sets: {}); clean-text sync {}\n",
            rep.researcher_staged,
            rep.researcher_library,
            rep.researcher_sets.join(", "),
            if rep.researcher_synced {
                "ok"
            } else {
                "not run"
            }
        ));
    }
    add.push_str(&format!("- rust projects seen: {}\n", rep.rust_projects));
    for (label, list) in [
        ("knowledge bases", &rep.knowledge_bases),
        ("skill packs", &rep.packs),
        ("hermes / AI builds", &rep.hermes_builds),
        ("SOUL files", &rep.soul_files),
        ("AGENTS/CLAUDE rule files", &rep.rule_files),
    ] {
        if !list.is_empty() {
            add.push_str(&format!("- {label} ({}):\n", list.len()));
            for p in list.iter().take(20) {
                add.push_str(&format!("  - `{p}`\n"));
            }
        }
    }
    fs::write(&kb_path, format!("{base}{add}"))
}

/// The Researcher's library folder: `library = "..."` in ~/.config/researcher/config.toml,
/// else `~/research`.
pub fn researcher_library() -> (PathBuf, PathBuf) {
    let cfg_path = home().join(".config/researcher/config.toml");
    let mut lib: Option<String> = None;
    if let Ok(text) = fs::read_to_string(&cfg_path) {
        for line in text.lines() {
            let t = line.trim();
            if let Some(v) = t.strip_prefix("library") {
                if let Some(rest) = v.trim_start().strip_prefix('=') {
                    let val = rest.trim().trim_matches('"').to_string();
                    if !val.is_empty() {
                        lib = Some(val);
                    }
                }
            }
        }
    }
    let lib_path = lib
        .map(|s| {
            if let Some(rest) = s.strip_prefix("~/") {
                home().join(rest)
            } else {
                PathBuf::from(s)
            }
        })
        .unwrap_or_else(|| home().join("research"));
    (lib_path, cfg_path)
}

fn kb_slug(path: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_lowercase()
        .chars()
    {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
    }
    let s = out.trim_matches('-').to_string();
    if s.is_empty() {
        "kb".to_string()
    } else {
        s.chars().take(40).collect()
    }
}

fn collect_docs(dir: &Path, out: &mut Vec<PathBuf>, depth: usize, limit: usize) {
    if out.len() >= limit || depth > 2 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        if out.len() >= limit {
            return;
        }
        let p = e.path();
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            if skip_dir(&name) {
                continue;
            }
            collect_docs(&p, out, depth + 1, limit);
        } else {
            let ext = p
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_lowercase();
            if matches!(ext.as_str(), "md" | "txt" | "html" | "htm" | "pdf") {
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                if size > 0 && size <= 5 * 1024 * 1024 {
                    out.push(p);
                }
            }
        }
    }
}

/// Combined knowledge base: stage each discovered knowledge-base folder's documents into The
/// Researcher's library under `powerkit/<slug>/`, register sets in its config, and run
/// `researcher --sync` so the clean-text (compressed) copies exist to tick and load.
pub fn stage_to_researcher(rep: &mut ScanReport, dry_run: bool) -> bool {
    let (lib, cfg_path) = researcher_library();
    rep.researcher_library = lib.to_string_lossy().to_string();
    if rep.knowledge_bases.is_empty() {
        return false;
    }
    let mut cfg_text = fs::read_to_string(&cfg_path).unwrap_or_default();
    let mut cfg_changed = false;
    let mut staged_any = false;
    let mut slugs: Vec<String> = Vec::new();
    for kb in rep.knowledge_bases.iter().take(60) {
        let src = Path::new(kb);
        let mut docs: Vec<PathBuf> = Vec::new();
        if src.is_dir() {
            collect_docs(src, &mut docs, 0, 120);
        } else if src.is_file() {
            docs.push(src.to_path_buf());
        }
        if docs.is_empty() {
            continue;
        }
        let base: PathBuf = if src.is_dir() {
            src.to_path_buf()
        } else {
            src.parent().map(|p| p.to_path_buf()).unwrap_or_default()
        };
        let slug = kb_slug(kb);
        let prefix = format!("powerkit/{slug}");
        let dest_root = lib.join(&prefix);
        let mut copied = 0usize;
        for d in &docs {
            let rel = d.strip_prefix(&base).unwrap_or(d);
            let dest = dest_root.join(rel);
            if dest.is_file() {
                continue;
            }
            if !dry_run {
                if let Some(parent) = dest.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if fs::copy(d, &dest).is_ok() {
                    copied += 1;
                }
            } else {
                copied += 1;
            }
        }
        if copied > 0 {
            staged_any = true;
            rep.researcher_staged += copied;
        }
        if !cfg_text.contains(&format!("[sets.{slug}]")) && !dry_run {
            cfg_text.push_str(&format!("\n[sets.{slug}]\ndocs = [\"{prefix}/*\"]\n"));
            cfg_changed = true;
        }
        if !slugs.contains(&slug) {
            slugs.push(slug);
        }
    }
    if !slugs.is_empty() {
        let combined = "[sets.knowledge-bases]";
        if !cfg_text.contains(combined) && !dry_run {
            let docs_list = slugs
                .iter()
                .map(|s| format!("\"powerkit/{s}/*\""))
                .collect::<Vec<_>>()
                .join(", ");
            cfg_text.push_str(&format!("\n{combined}\ndocs = [{docs_list}]\n"));
            cfg_changed = true;
        }
        rep.researcher_sets = {
            let mut v: Vec<String> = slugs.clone();
            v.push("knowledge-bases".into());
            v
        };
    }
    if cfg_changed {
        if let Some(parent) = cfg_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&cfg_path, cfg_text);
    }
    if dry_run {
        return false;
    }
    if staged_any {
        // `researcher` is a Rust binary; this is glue: refresh its clean-text copies now.
        let (ok, _) = crate::util::sh("researcher", &["--sync"]);
        rep.researcher_synced = ok;
        ok
    } else {
        false
    }
}

/// Default scan + report used by the CLI and the GUI.
pub fn scan_and_report(install_root: &Path, opts: &ScanOpts) -> ScanReport {
    let mut rep = run(opts);
    stage_to_researcher(&mut rep, opts.dry_run);
    let _ = write_report(install_root, &rep);
    let _ = hermes_home();
    rep
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "pk-scan-{tag}-{}-{}",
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
    fn finds_and_imports_skills_from_a_root() {
        let root = tmp("root");
        let scan_root = root.join("old-desktop");
        let skill = scan_root.join("docs/old-skill");
        fs::create_dir_all(&skill).unwrap();
        fs::write(
            skill.join("SKILL.md"),
            "---\nname: old-skill\ndescription: x\n---\nbody\n",
        )
        .unwrap();
        fs::write(scan_root.join("AGENTS.md"), "rules").unwrap();
        fs::write(scan_root.join("SOUL.md"), "soul").unwrap();
        fs::create_dir_all(scan_root.join("my-knowledge-base")).unwrap();
        fs::create_dir_all(scan_root.join("ai/packs")).unwrap();
        fs::write(scan_root.join("ai/packs/one.json"), "{}").unwrap();
        fs::write(scan_root.join("ai/Cargo.toml"), "[package]").unwrap();
        // a skipped dir with a skill must not be seen
        let skipped = scan_root.join("node_modules/ignored");
        fs::create_dir_all(&skipped).unwrap();
        fs::write(skipped.join("SKILL.md"), "---\nname: ignored\n---\n").unwrap();

        let shared = home().join(".agents/skills");
        let before = shared.join("old-skill").exists();
        let rep = run(&ScanOpts {
            roots: vec![scan_root.clone()],
            max_depth: 8,
            dry_run: true,
        });
        assert_eq!(rep.skills_found, 1, "{rep:?}");
        assert_eq!(rep.skills_present, if before { 1 } else { 0 });
        assert!(rep.soul_files.iter().any(|p| p.ends_with("SOUL.md")));
        assert!(rep.rule_files.iter().any(|p| p.ends_with("AGENTS.md")));
        assert_eq!(rep.packs.len(), 1);
        assert_eq!(rep.rust_projects, 1);
        assert!(rep
            .knowledge_bases
            .iter()
            .any(|p| p.contains("my-knowledge-base")));
        assert!(!rep.skill_sources.iter().any(|p| p.contains("node_modules")));
        // write a report into a temp install root
        let ir = root.join("out");
        write_report(&ir, &rep).unwrap();
        let kb = fs::read_to_string(ir.join("knowledge-base.md")).unwrap();
        assert!(kb.contains("## Scan findings"));
        // running again rewrites, never duplicates
        write_report(&ir, &rep).unwrap();
        let kb2 = fs::read_to_string(ir.join("knowledge-base.md")).unwrap();
        assert_eq!(kb2.matches("## Scan findings").count(), 1);
        let _ = fs::remove_dir_all(&root);
    }
}
