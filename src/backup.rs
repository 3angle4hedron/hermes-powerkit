use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

use crate::util::{count_files, home, human_bytes, now_ts, sh, which, Step};

#[derive(Serialize, Clone, Debug)]
pub struct Item {
    pub path: String,
    pub size: u64,
    pub kind: String,
    pub include: bool,
    pub reason: String,
}

const RSYNC_EXCLUDES: &[&str] = &[
    "--exclude=models/",
    "--exclude=runtime/",
    "--exclude=target/",
    "--exclude=node_modules/",
    "--exclude=.venv/",
    "--exclude=venv/",
    "--exclude=.gradle/",
    "--exclude=.cxx/",
    "--exclude=__pycache__/",
    "--exclude=.pytest_cache/",
];

fn is_excluded_dir(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    let reinstallable = [
        "android",
        "unity",
        "go",
        "sysroot",
        "sysroot-gdb",
        "opt",
        "vms",
        "models",
        "applications",
        "apps",
        "cache",
    ];
    if reinstallable.iter().any(|x| lower == *x) || lower.starts_with("sysroot") {
        return Some("reinstallable / toolchain");
    }
    let games = [
        "melee-build",
        "gmod-katamari",
        "games",
        "eni-fox-build",
        "r1build",
    ];
    if games.iter().any(|x| lower == *x) {
        return Some("game build");
    }
    let three_d = ["guts_build", "3d printing", "3d-printing"];
    if three_d.iter().any(|x| lower == *x) {
        return Some("3D print / model");
    }
    let junk = [
        "downloads",
        "videos",
        "pictures",
        "music",
        "public",
        "templates",
        "documents",
    ];
    if junk.iter().any(|x| lower == *x) {
        return Some("user media / not a build");
    }
    if lower == "setup guide in-editor tutorial" {
        return Some("sample/installer content");
    }
    None
}

fn build_roots() -> Vec<(PathBuf, String)> {
    let h = home();
    let mut roots: Vec<(PathBuf, String)> = Vec::new();
    for sub in [
        "projects",
        "Projects",
        "github-publish",
        "sites",
        "Commander",
        "quiet",
        "VR_Jarvis",
        "AI-BACKUPS",
        "ghidra-work",
        "arena-base",
        "research",
        "bin",
        "pc-app-driver",
        "bridge-demo",
    ] {
        let p = h.join(sub);
        if p.is_dir() {
            roots.push((p, "build".to_string()));
        }
    }
    for sub in ["Desktop/silicon-trail", "Desktop/Projects"] {
        let p = h.join(sub);
        if p.is_dir() {
            roots.push((p, "build".to_string()));
        }
    }
    roots
}

const DU_EXCLUDES: &[&str] = &[
    "--exclude=models",
    "--exclude=runtime",
    "--exclude=target",
    "--exclude=node_modules",
    "--exclude=.venv",
    "--exclude=venv",
    "--exclude=.gradle",
    "--exclude=.cxx",
    "--exclude=__pycache__",
    "--exclude=.pytest_cache",
];

/// Fast directory size via `du -sx` with the heavy build/model directories excluded.
fn fast_size(p: &Path) -> u64 {
    let ps = p.to_string_lossy().to_string();
    let mut args: Vec<&str> = vec!["-sx", "-B1"];
    for ex in DU_EXCLUDES {
        args.push(ex);
    }
    args.push(&ps);
    let (ok, out) = sh("du", &args);
    if !ok {
        return 0;
    }
    out.split_whitespace()
        .next()
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0)
}

pub fn scan() -> Vec<Item> {
    let h = home();
    let mut items: Vec<Item> = Vec::new();
    let roots = build_roots();
    let root_paths: Vec<PathBuf> = roots.iter().map(|(p, _)| p.clone()).collect();

    // Explicit build roots: expand one level for projects/github-publish, else keep as one item.
    for (root, kind) in &roots {
        let expand = root
            .file_name()
            .map(|n| n == "projects" || n == "Projects" || n == "github-publish" || n == "sites")
            .unwrap_or(false);
        if expand {
            if let Ok(rd) = fs::read_dir(root) {
                for e in rd.flatten() {
                    let p = e.path();
                    if !p.is_dir() {
                        continue;
                    }
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') || name == "node_modules" || name == "target" {
                        continue;
                    }
                    let size = fast_size(&p);
                    items.push(Item {
                        path: p.display().to_string(),
                        size,
                        kind: kind.clone(),
                        include: true,
                        reason: "build — back up".to_string(),
                    });
                }
            }
        } else {
            let size = fast_size(root);
            items.push(Item {
                path: root.display().to_string(),
                size,
                kind: kind.clone(),
                include: true,
                reason: "build — back up".to_string(),
            });
        }
    }

    // Everything else in home top level: report classification (no walking — keep it fast).
    if let Ok(rd) = fs::read_dir(&h) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            if root_paths.contains(&p) {
                continue;
            }
            if name == "Desktop" {
                continue;
            }
            if let Some(reason) = is_excluded_dir(&name) {
                items.push(Item {
                    path: p.display().to_string(),
                    size: 0,
                    kind: reason.split(' ').next().unwrap_or("skip").to_string(),
                    include: false,
                    reason: reason.to_string(),
                });
            } else {
                items.push(Item {
                    path: p.display().to_string(),
                    size: 0,
                    kind: "unknown".to_string(),
                    include: false,
                    reason: "unclassified — ask before moving".to_string(),
                });
            }
        }
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.size));
    items
}

pub fn run(backup_root: &Path, apply: bool, move_originals: bool) -> Vec<Step> {
    let mut steps = Vec::new();
    let items = scan();
    let selected: Vec<&Item> = items.iter().filter(|i| i.include).collect();
    let total: u64 = selected.iter().map(|i| i.size).sum();

    steps.push(Step::new(
        "backup-home:plan",
        true,
        format!(
            "{} build folder(s), {} to back up -> {}",
            selected.len(),
            human_bytes(total),
            backup_root.display()
        ),
    ));

    if !apply {
        for i in &items {
            println!(
                "  {:<52} {:>10}  {:<14} {}",
                i.path,
                human_bytes(i.size),
                i.kind,
                if i.include { "BACKUP" } else { "skip" }
            );
        }
        steps.push(Step::new(
            "backup-home:dry-run",
            true,
            "dry run — pass --apply to copy (copy is verified before any move)",
        ));
        return steps;
    }

    if which("rsync").is_none() {
        steps.push(Step::new("backup-home", false, "rsync not found"));
        return steps;
    }
    let ts = now_ts();
    let dest_root = backup_root.join("00 Home Archive").join(&ts);
    let mut manifest: Vec<serde_json::Value> = Vec::new();
    let mut failed = 0usize;
    for item in &selected {
        let src = PathBuf::from(&item.path);
        let rel = src.strip_prefix(home()).unwrap_or(&src).to_path_buf();
        let dest = dest_root.join(&rel);
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut args: Vec<String> = vec!["-a".into(), "--stats".into()];
        for ex in RSYNC_EXCLUDES {
            args.push(ex.to_string());
        }
        args.push(format!("{}/", src.display()));
        args.push(format!("{}/", dest.display()));
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let (ok, out) = sh("rsync", &arg_refs);
        if !ok {
            failed += 1;
            steps.push(Step::new(
                &format!("backup-home:{}", rel.display()),
                false,
                out.lines().last().unwrap_or("rsync failed").to_string(),
            ));
            continue;
        }
        let src_files = count_files(&src);
        let dest_files = count_files(&dest);
        let verified = dest_files > 0 && dest.exists();
        manifest.push(serde_json::json!({
            "path": item.path,
            "dest": dest.display().to_string(),
            "bytes": item.size,
            "src_files": src_files,
            "dest_files": dest_files,
            "verified": verified,
        }));
        if move_originals && verified {
            // Move originals only after the copy is on the backup drive.
            // Use rsync to delete files that were transferred, then remove empty dirs.
            let mut del_args: Vec<String> = vec!["-a".into(), "--remove-source-files".into()];
            for ex in RSYNC_EXCLUDES {
                del_args.push(ex.to_string());
            }
            del_args.push(format!("{}/", src.display()));
            del_args.push(format!("{}/", dest.display()));
            let del_refs: Vec<&str> = del_args.iter().map(|s| s.as_str()).collect();
            let (ok_del, _) = sh("rsync", &del_refs);
            if ok_del {
                // remove now-empty directories (leave excluded heavy dirs in place)
                let _ = sh(
                    "find",
                    &[&src.to_string_lossy(), "-type", "d", "-empty", "-delete"],
                );
            }
        }
        steps.push(Step::new(
            &format!("backup-home:{}", rel.display()),
            verified,
            format!(
                "{} -> {} ({} files)",
                human_bytes(item.size),
                dest.display(),
                dest_files
            ),
        ));
    }
    let _ = fs::create_dir_all(&dest_root);
    let _ = fs::write(
        dest_root.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap_or_else(|_| "[]".to_string()),
    );
    steps.push(Step::new(
        "backup-home",
        failed == 0,
        format!(
            "{}/{} folder(s) copied to {}; manifest at {}",
            selected.len() - failed,
            selected.len(),
            dest_root.display(),
            dest_root.join("manifest.json").display()
        ),
    ));
    steps
}
