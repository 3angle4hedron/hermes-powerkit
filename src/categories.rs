//! Skill & plugin categorisation: file every loose skill under a category folder
//! (`~/.agents/skills/<category>/<skill>`) and every loose plugin under `<plugins>/<category>/<plugin>`
//! so the libraries stay organised — website building under website-builder, security under security,
//! 3D printing under 3d-printing, and so on.
//!
//! Hermes discovers both recursively: skills by `rglob("SKILL.md")` under every `skills.external_dirs`
//! root, plugins by `scan_directory` which accepts `<root>/<cat>/<name>/plugin.yaml` (manifest key
//! `cat/name`, bare manifest name still accepted by the enable gate). Nothing is ever deleted: a
//! collision archives the losing copy under `<root>/.dupes/<timestamp>/`.

use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Rules in priority order: the first category whose keyword appears in the skill's name (pass 0)
/// or its text (pass 1) wins.
pub const CATEGORIES: &[(&str, &[&str])] = &[
    (
        "cloudflare",
        &[
            "cloudflare",
            "wrangler",
            "workers",
            "durable object",
            "r2 bucket",
            "d1 database",
        ],
    ),
    (
        "huggingface",
        &[
            "huggingface",
            "hf-",
            "hf_",
            "transformers",
            "trl",
            "gradio",
            "zerogpu",
            "sageamker",
            "sagemaker",
        ],
    ),
    ("vercel", &["vercel", "next.js", "nextjs"]),
    ("azure", &["azure"]),
    (
        "data",
        &[
            "cudf",
            "snowflake",
            "data analysis",
            "data pipeline",
            "query engine",
            "anomaly",
            "explore-data",
            "validate-data",
            "dataset",
            "analytics",
        ],
    ),
    ("legal", &["legal", "policy-lookup", "policy lookup"]),
    (
        "security",
        &[
            "security",
            "pentest",
            "vulnerab",
            "exploit",
            "owasp",
            "threat model",
            "malware",
            "siem",
            "detection rule",
            "incident",
            "audit",
            "secret",
            "privilege",
            "fuzzing",
            "auth",
            "tls",
            "cryptograph",
            "nvat",
            "corim",
            "attestation",
        ],
    ),
    (
        "website-builder",
        &[
            "website",
            "landing page",
            "web design",
            "web-design",
            "css",
            "tailwind",
            "frontend",
            "html page",
            "webapp",
            "web app",
            "shopify",
        ],
    ),
    (
        "3d-printing",
        &[
            "3d print",
            "3d-print",
            "stl",
            "slicer",
            "slicer profile",
            "creality",
            "printer",
            "cad model",
            "mesh reverse",
            "overhang",
            "filament",
            "k2 plus",
        ],
    ),
    (
        "gamedev",
        &[
            "godot",
            "unity",
            "game dev",
            "game-dev",
            "shader",
            "sprite",
            "multiplayer game",
            "level design",
            "sm64",
            "melee",
            "vrchat",
            "avatar rig",
            "meta quest",
            "quest 3",
            "openxr",
            "passthrough",
        ],
    ),
    (
        "email",
        &["email", "inbox", "imap", "smtp", "himalaya", "mail"],
    ),
    (
        "finance",
        &[
            "finance",
            "trading",
            "invoice",
            "accounting",
            "tax",
            "pricing",
            "margin",
            "money",
            "stock",
            "market signal",
        ],
    ),
    (
        "research",
        &[
            "arxiv",
            "literature",
            "citation",
            "research",
            "paper",
            "deep-research",
            "survey",
        ],
    ),
    (
        "productivity",
        &[
            "resume",
            "ats",
            "meeting",
            "docx",
            "xlsx",
            "pptx",
            "pdf",
            "calendar",
            "obsidian",
            "weekly review",
            "job search",
            "job-search",
            "cash flow",
        ],
    ),
    (
        "desktop-ops",
        &[
            "desktop",
            "cinnamon",
            "x11",
            "wallpaper",
            "clipboard",
            "electron app",
            "linux session",
            "window manager",
        ],
    ),
    (
        "linux-desktop-apps",
        &[
            "linux",
            "steam",
            "proton",
            "appimage",
            "flatpak",
            "desktop entry",
            "desktop shortcut",
        ],
    ),
    (
        "autonomous-ai-agents",
        &[
            "agent",
            "llm",
            "prompt",
            "claude code",
            "codex",
            "hermes",
            "powerkit",
            "multi-agent",
            "council",
            "skill",
            "mcp",
            "rag",
            "eval",
            "littlebit",
        ],
    ),
    (
        "creative",
        &[
            "design",
            "illustration",
            "art",
            "writing",
            "humanizer",
            "song",
            "music",
            "infographic",
            "poster",
            "story",
            "prose",
            "video",
            "manim",
            "p5.js",
            "ascii",
            "remotion",
        ],
    ),
    (
        "software-development",
        &[
            "rust",
            "python",
            "typescript",
            "api",
            "code review",
            "code-review",
            "test",
            "debug",
            "bug",
            "git",
            "refactor",
            "tdd",
            "ci ",
            "docker",
            "kubernetes",
            "sql",
            "postgres",
            "sqlite",
            "performance",
            "migration",
            "compiler",
            "browser",
            "repro",
            "pull request",
            "split-pr",
            "verification",
        ],
    ),
];

/// Plugin-specific rules first (the manifest text is all `classify` sees); falls back to `classify`.
pub const PLUGIN_CATEGORIES: &[(&str, &[&str])] = &[
    (
        "autonomous-ai-agents",
        &[
            "agent",
            "checkpoint",
            "delegation",
            "kanban",
            "session",
            "skill",
            "llm",
            "prompt",
            "memory",
            "connector",
            "mobile",
        ],
    ),
    (
        "software-development",
        &[
            "docs",
            "drift",
            "documentation",
            "lint",
            "git",
            "code review",
            "test-suite",
        ],
    ),
];

/// Lowercase alphanumeric tokens: `3d-printable-mechanism-design` → `["3d","printable","mechanism","design"]`.
fn tokenize(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_ascii_lowercase())
        .collect()
}

/// True when `kw`'s token sequence appears in `hay_tokens`. Tokens of 3 chars or fewer must match
/// exactly; longer tokens match as a prefix (`vulnerab` → `vulnerability`, `print` → `printable`).
/// Token matching keeps `paper` out of `wallpaper`, `art` out of `start`, `ats` out of `stats`.
fn kwmatch(hay: &[String], kw: &str) -> bool {
    let kt = tokenize(kw);
    if kt.is_empty() || kt.len() > hay.len() {
        return false;
    }
    for i in 0..=hay.len() - kt.len() {
        let ok = kt.iter().zip(&hay[i..i + kt.len()]).all(|(k, h)| {
            if k.len() <= 3 {
                h == k
            } else {
                h.starts_with(k.as_str())
            }
        });
        if ok {
            return true;
        }
    }
    false
}

pub fn classify(name: &str, text: &str) -> String {
    // Pass 0: the name carries the most signal — token/prefix matching on the name.
    let name_toks = tokenize(name);
    for (cat, kws) in CATEGORIES {
        for kw in *kws {
            if kwmatch(&name_toks, kw) {
                return (*cat).to_string();
            }
        }
    }
    // Pass 1: body text, plain substring, short single-word keywords skipped to limit noise.
    let sample: String = text.chars().take(4000).collect::<String>().to_lowercase();
    for (cat, kws) in CATEGORIES {
        for kw in *kws {
            if !kw.contains(' ') && kw.len() < 5 {
                continue;
            }
            if sample.contains(kw) {
                return (*cat).to_string();
            }
        }
    }
    "other".to_string()
}

pub fn classify_plugin(name: &str, text: &str) -> String {
    let name_l = name.to_lowercase();
    let sample: String = text.chars().take(4000).collect::<String>().to_lowercase();
    for pass in 0..2 {
        let hay = if pass == 0 { &name_l } else { &sample };
        for (cat, kws) in PLUGIN_CATEGORIES {
            for kw in *kws {
                if pass == 1 && kw.len() < 5 && !kw.contains(' ') {
                    continue;
                }
                if hay.contains(kw) {
                    return (*cat).to_string();
                }
            }
        }
    }
    classify(name, text)
}

#[derive(Serialize, Default, Clone, Debug)]
pub struct OrganizeReport {
    pub skills_total: usize,
    pub already_filed: usize,
    pub moved: usize,
    pub refiled: usize,
    pub dupes_archived: usize,
    pub unfiled_other: usize,
    pub by_category: BTreeMap<String, usize>,
    pub errors: Vec<String>,
}

fn now_ts() -> String {
    crate::util::now_ts()
}

fn modified(p: &Path) -> SystemTime {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

fn skip_name(name: &str) -> bool {
    name.starts_with('.') || matches!(name, "node_modules" | "__pycache__" | ".dupes" | ".evolve")
}

/// Content equality of two skill dirs: relative paths, sizes and exact bytes.
fn dirs_equal(a: &Path, b: &Path) -> bool {
    fn collect(dir: &Path, base: &Path, out: &mut HashMap<String, Vec<u8>>) -> bool {
        let Ok(rd) = fs::read_dir(dir) else {
            return false;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name == "__pycache__" {
                continue;
            }
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                if !collect(&p, base, out) {
                    return false;
                }
            } else if e.file_type().map(|t| t.is_file()).unwrap_or(false) {
                let rel = p
                    .strip_prefix(base)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .to_string();
                match fs::read(&p) {
                    Ok(bytes) => {
                        out.insert(rel, bytes);
                    }
                    Err(_) => return false,
                }
            }
        }
        true
    }
    let mut ma = HashMap::new();
    let mut mb = HashMap::new();
    if !collect(a, a, &mut ma) || !collect(b, b, &mut mb) {
        return false;
    }
    ma == mb
}

/// Path under `base` that does not exist yet (`name`, `name-2`, `name-3`, …).
fn unique_dest(base: &Path) -> PathBuf {
    if !base.exists() {
        return base.to_path_buf();
    }
    let name = base
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let parent = base.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    for i in 2..10_000 {
        let cand = parent.join(format!("{name}-{i}"));
        if !cand.exists() {
            return cand;
        }
    }
    parent.join(format!("{name}-x{}", std::process::id()))
}

/// Move a directory (rename, cross-device copy+remove fallback: the source is only removed after
/// the copy succeeded).
fn move_dir(src: &Path, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    match fs::rename(src, dest) {
        Ok(_) => Ok(()),
        Err(_) => {
            crate::util::copy_dir_all(src, dest)
                .map_err(|e| format!("copy {}: {e}", src.display()))?;
            fs::remove_dir_all(src).map_err(|e| format!("remove {}: {e}", src.display()))
        }
    }
}

/// Move one colliding directory aside into `.dupes/<ts>/<archive_name>`. Never deletes.
fn archive_dupe(src: &Path, dupes_dir: &Path, archive_name: &str) -> Result<(), String> {
    let dest = unique_dest(&dupes_dir.join(archive_name));
    move_dir(src, &dest)
}

pub struct OrganizeOpts {
    pub apply: bool,
    pub dupes_dir: PathBuf,
    pub classify_plugins: bool,
}

impl OrganizeOpts {
    pub fn skills(apply: bool, root: &Path) -> Self {
        OrganizeOpts {
            apply,
            dupes_dir: root.join(".dupes").join(now_ts()),
            classify_plugins: false,
        }
    }
    pub fn plugins(apply: bool, root: &Path) -> Self {
        OrganizeOpts {
            apply,
            dupes_dir: root.join(".dupes").join(now_ts()),
            classify_plugins: true,
        }
    }
}

/// Core organiser shared by skills and plugins. `is_item(dir)` tells whether `dir` is a skill
/// (has SKILL.md) or a plugin (has plugin.yaml / plugin.yml / plugin.json). Item text is read from
/// its manifest for classification.
pub fn organize_root(root: &Path, opts: &OrganizeOpts, is_plugin: bool) -> OrganizeReport {
    let mut rep = OrganizeReport::default();
    if !root.is_dir() {
        rep.errors
            .push(format!("not a directory: {}", root.display()));
        return rep;
    }
    let mut items: Vec<PathBuf> = Vec::new();
    let mut already: Vec<(String, String)> = Vec::new();
    let mut category_like: Vec<String> = Vec::new();

    let Ok(rd) = fs::read_dir(root) else {
        rep.errors.push(format!("cannot read {}", root.display()));
        return rep;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.path());
    for e in entries {
        let p = e.path();
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if skip_name(&name) {
            continue;
        }
        if item_manifest(&p, is_plugin).is_some() {
            items.push(p);
        } else {
            category_like.push(name.clone());
            // an existing category folder: count the items nested inside it (up to depth 3)
            let mut nested = Vec::new();
            find_items(&p, &mut nested, 0, is_plugin);
            for n in nested {
                let n_name = n
                    .file_name()
                    .map(|x| x.to_string_lossy().to_string())
                    .unwrap_or_default();
                already.push((name.clone(), n_name));
            }
        }
    }

    for (cat, _n) in already {
        rep.skills_total += 1;
        rep.already_filed += 1;
        *rep.by_category.entry(cat).or_insert(0) += 1;
    }

    for d in items {
        rep.skills_total += 1;
        let name = d
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        // Desktop reconcile (desktop-plugins-root.ts) only scans top-level `plugins/<name>/desktop/plugin.js`
        // and prunes materialized desktop halves whenever that top-level path disappears; `sidebar` is also
        // checked at `plugins/sidebar/plugin.yaml`. Keep those flat at top level.
        if is_plugin
            && (name == "sidebar"
                || d.join("desktop/plugin.js").is_file()
                || d.join("plugin.js").is_file()
                || d.join("dashboard/manifest.json").is_file())
        {
            rep.already_filed += 1;
            continue;
        }
        let text = item_text(&d, is_plugin);
        let cat = if opts.classify_plugins {
            classify_plugin(&name, &text)
        } else {
            classify(&name, &text)
        };
        if cat == "other" {
            rep.unfiled_other += 1;
            *rep.by_category.entry(cat).or_insert(0) += 1;
            continue;
        }
        let dest_dir = root.join(&cat);
        let dest = dest_dir.join(&name);
        if d == dest_dir {
            // The loose skill/plugin shares its category's name, so the category folder is the
            // item itself. Turn it into a real category: the item's own manifest and support files
            // move into `<cat>/<name>/`, sibling skills stay where they are.
            if !opts.apply {
                rep.moved += 1;
                *rep.by_category.entry(cat).or_insert(0) += 1;
                continue;
            }
            let mut ok = true;
            if let Err(e) = fs::create_dir_all(&dest) {
                rep.errors.push(format!("mkdir {}: {e}", dest.display()));
                ok = false;
            }
            if ok {
                let entries: Vec<PathBuf> = match fs::read_dir(&d) {
                    Ok(rd) => rd.flatten().map(|e| e.path()).collect(),
                    Err(e) => {
                        rep.errors.push(format!("read {}: {e}", d.display()));
                        Vec::new()
                    }
                };
                for e in entries {
                    if e == dest {
                        continue;
                    }
                    // Another skill/plugin directory stays a sibling in the category.
                    if e.is_dir() && item_manifest(&e, is_plugin).is_some() {
                        continue;
                    }
                    let rel = e.file_name().unwrap_or_default();
                    let to = dest.join(rel);
                    if let Err(err) = move_dir(&e, &to) {
                        rep.errors
                            .push(format!("move {name}/{}: {err}", rel.to_string_lossy()));
                        ok = false;
                    }
                }
            }
            if ok {
                rep.moved += 1;
                *rep.by_category.entry(cat).or_insert(0) += 1;
            }
            continue;
        }
        if dest.exists() {
            // Collision: same skill/plugin name already filed under this category.
            let src_md = manifest_path(&d, is_plugin);
            let dst_md = manifest_path(&dest, is_plugin);
            let same = dirs_equal(&d, &dest);
            let src_newer = match (src_md, dst_md) {
                (Some(a), Some(b)) => modified(&a) > modified(&b),
                _ => false,
            };
            if !opts.apply {
                rep.moved += 1;
                *rep.by_category.entry(cat).or_insert(0) += 1;
                continue;
            }
            if same || !src_newer {
                // identical duplicate, or an older loose copy: archive the loose copy, keep filed one
                match archive_dupe(&d, &opts.dupes_dir, &name) {
                    Ok(_) => {
                        rep.dupes_archived += 1;
                        *rep.by_category.entry(cat).or_insert(0) += 1;
                    }
                    Err(e) => rep.errors.push(format!("archive duplicate {name}: {e}")),
                }
            } else {
                // loose copy is newer: archive the old filed copy, then move the newer one in
                match archive_dupe(&dest, &opts.dupes_dir, &format!("existing-{cat}-{name}")) {
                    Ok(_) => {
                        rep.dupes_archived += 1;
                        match move_dir(&d, &dest) {
                            Ok(_) => {
                                rep.moved += 1;
                                *rep.by_category.entry(cat).or_insert(0) += 1;
                            }
                            Err(e) => rep.errors.push(format!("move {name}: {e}")),
                        }
                    }
                    Err(e) => rep.errors.push(format!("archive old {name}: {e}")),
                }
            }
            continue;
        }
        if !opts.apply {
            rep.moved += 1;
            *rep.by_category.entry(cat).or_insert(0) += 1;
            continue;
        }
        match move_dir(&d, &dest) {
            Ok(_) => {
                rep.moved += 1;
                *rep.by_category.entry(cat).or_insert(0) += 1;
            }
            Err(e) => rep.errors.push(format!("move {name}: {e}")),
        }
    }
    // Re-file items sitting in a known category that the current rules send elsewhere. Custom
    // categories (apple, note-taking, media, …) are hand-curated and left alone.
    if !opts.classify_plugins {
        for (cat, _) in CATEGORIES {
            let cdir = root.join(cat);
            if !cdir.is_dir() {
                continue;
            }
            let mut items = Vec::new();
            find_items(&cdir, &mut items, 0, false);
            for it in items {
                if it.parent() != Some(cdir.as_path()) {
                    continue;
                }
                let name = it
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let text = item_text(&it, false);
                let newcat = classify(&name, &text);
                if newcat == *cat || newcat == "other" {
                    continue;
                }
                if !CATEGORIES.iter().any(|(c, _)| *c == newcat.as_str()) {
                    continue;
                }
                let dest = root.join(&newcat).join(&name);
                if !opts.apply {
                    rep.refiled += 1;
                    continue;
                }
                if dest.exists() {
                    match archive_dupe(&it, &opts.dupes_dir, &name) {
                        Ok(_) => {
                            rep.dupes_archived += 1;
                        }
                        Err(e) => rep
                            .errors
                            .push(format!("archive refile duplicate {name}: {e}")),
                    }
                } else {
                    match move_dir(&it, &dest) {
                        Ok(_) => {
                            rep.refiled += 1;
                            *rep.by_category.entry(newcat).or_insert(0) += 1;
                        }
                        Err(e) => rep.errors.push(format!("refile {name}: {e}")),
                    }
                }
            }
        }
    }
    // Same skill filed under two categories (e.g. a hand-curated `apple/` copy and an
    // auto-filed `autonomous-ai-agents/` copy): keep one, archive the rest under `.dupes`.
    if !opts.classify_plugins {
        dedupe_across_categories(root, opts, &mut rep);
    }
    rep
}

fn is_known_category(cat: &str) -> bool {
    CATEGORIES.iter().any(|(c, _)| *c == cat)
}

/// One copy per skill name across all category folders. The kept copy is the one in a
/// hand-curated (non-rule) category when there is one; otherwise the newest; otherwise the
/// lexicographically first category. The others move to `.dupes/<timestamp>/` (never deleted).
fn dedupe_across_categories(root: &Path, opts: &OrganizeOpts, rep: &mut OrganizeReport) {
    let mut by_name: HashMap<String, Vec<(String, PathBuf)>> = HashMap::new();
    let Ok(rd) = fs::read_dir(root) else { return };
    let mut cats: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .filter(|p| {
            let n = p
                .file_name()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_default();
            !skip_name(&n) && !p.join("SKILL.md").is_file()
        })
        .collect();
    cats.sort();
    for cdir in cats {
        let cat = cdir
            .file_name()
            .map(|x| x.to_string_lossy().to_string())
            .unwrap_or_default();
        let Ok(rd) = fs::read_dir(&cdir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_dir() || !p.join("SKILL.md").is_file() {
                continue;
            }
            let name = p
                .file_name()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_default();
            by_name.entry(name).or_default().push((cat.clone(), p));
        }
    }
    for (name, mut copies) in by_name {
        if copies.len() < 2 {
            continue;
        }
        copies.sort_by(|a, b| {
            let cur_a = !is_known_category(&a.0);
            let cur_b = !is_known_category(&b.0);
            cur_b
                .cmp(&cur_a) // curated (true) first
                .then_with(|| modified(&b.1.join("SKILL.md")).cmp(&modified(&a.1.join("SKILL.md"))))
                .then_with(|| a.0.cmp(&b.0))
        });
        let _keep = &copies[0];
        for (cat, path) in copies.iter().skip(1) {
            if !opts.apply {
                rep.dupes_archived += 1;
                continue;
            }
            let archive_name = format!("dupe-{cat}-{name}");
            match archive_dupe(path, &opts.dupes_dir, &archive_name) {
                Ok(_) => rep.dupes_archived += 1,
                Err(e) => rep.errors.push(format!("dedupe {name} ({cat}): {e}")),
            }
        }
    }
}

fn manifest_path(dir: &Path, is_plugin: bool) -> Option<PathBuf> {
    if is_plugin {
        for f in ["plugin.yaml", "plugin.yml", "plugin.json"] {
            let p = dir.join(f);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    } else {
        let p = dir.join("SKILL.md");
        if p.is_file() {
            Some(p)
        } else {
            None
        }
    }
}

fn item_manifest(dir: &Path, is_plugin: bool) -> Option<PathBuf> {
    manifest_path(dir, is_plugin)
}

fn item_text(dir: &Path, is_plugin: bool) -> String {
    manifest_path(dir, is_plugin)
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default()
}

/// Recursively collect items (skills or plugins) under a category folder.
fn find_items(dir: &Path, out: &mut Vec<PathBuf>, depth: usize, is_plugin: bool) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if skip_name(&name) {
            continue;
        }
        if item_manifest(&p, is_plugin).is_some() {
            out.push(p);
        } else {
            find_items(&p, out, depth + 1, is_plugin);
        }
    }
}

pub fn organize_shared_root(shared_root: &Path, apply: bool) -> OrganizeReport {
    let opts = OrganizeOpts::skills(apply, shared_root);
    organize_root(shared_root, &opts, false)
}

pub fn organize_plugins_root(plugins_root: &Path, apply: bool) -> OrganizeReport {
    let opts = OrganizeOpts::plugins(apply, plugins_root);
    organize_root(plugins_root, &opts, true)
}

/// Every directory holding skills or plugins: the shared library, `~/.hermes/skills`, every
/// profile's `skills/`, `~/.hermes/plugins` and every profile's `plugins/`. Missing dirs are skipped.
pub fn organize_everything(
    shared: &Path,
    hermes_root: &Path,
    apply: bool,
) -> Vec<(String, OrganizeReport)> {
    let mut out: Vec<(String, OrganizeReport)> = Vec::new();
    out.push((
        format!("skills {}", shared.display()),
        organize_shared_root(shared, apply),
    ));
    let mut skill_roots: Vec<PathBuf> = vec![hermes_root.join("skills")];
    let mut plugin_roots: Vec<PathBuf> = vec![hermes_root.join("plugins")];
    let mut seen_profiles: HashSet<String> = HashSet::new();
    if let Ok(rd) = fs::read_dir(hermes_root.join("profiles")) {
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
            if name.starts_with('.') || !seen_profiles.insert(name) {
                continue;
            }
            skill_roots.push(pd.join("skills"));
            plugin_roots.push(pd.join("plugins"));
        }
    }
    for r in skill_roots {
        if r.is_dir() {
            let label = format!("skills {}", r.display());
            out.push((label, organize_shared_root(&r, apply)));
        }
    }
    for r in plugin_roots {
        if r.is_dir() {
            let label = format!("plugins {}", r.display());
            out.push((label, organize_plugins_root(&r, apply)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_examples() {
        assert_eq!(
            classify(
                "website-builder",
                "build responsive websites and landing pages"
            ),
            "website-builder"
        );
        assert_eq!(
            classify("sec-recon", "security recon and pentest"),
            "security"
        );
        assert_eq!(
            classify("creality-k2-printer-ops", "3d printer camera and ports"),
            "3d-printing"
        );
        assert_eq!(
            classify("cloudflare-workers-best-practices", "workers on cloudflare"),
            "cloudflare"
        );
        assert_eq!(
            classify(
                "huggingface-spaces",
                "deploy gradio apps on huggingface spaces"
            ),
            "huggingface"
        );
        assert_eq!(
            classify("azure-ai-openai-dotnet", "Azure OpenAI SDK for .NET"),
            "azure"
        );
        assert_eq!(classify("totally-unknown", "zzz qqq nothing"), "other");
    }

    #[test]
    fn organizes_flat_skills_and_leaves_filed_ones() {
        let root = std::env::temp_dir().join(format!(
            "pk-cat-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let shared = root.join("skills");
        fs::create_dir_all(shared.join("my-website-skill")).unwrap();
        fs::write(
            shared.join("my-website-skill/SKILL.md"),
            "---\nname: my-website-skill\ndescription: build websites and landing pages\n---\n",
        )
        .unwrap();
        fs::create_dir_all(shared.join("security/already")).unwrap();
        fs::write(
            shared.join("security/already/SKILL.md"),
            "---\nname: already\n---\n",
        )
        .unwrap();
        let dry = organize_shared_root(&shared, false);
        assert_eq!(dry.moved, 1);
        assert!(
            shared.join("my-website-skill").exists(),
            "dry run must not move"
        );
        let rep = organize_shared_root(&shared, true);
        assert_eq!(rep.moved, 1, "{rep:?}");
        assert_eq!(rep.already_filed, 1);
        assert!(shared
            .join("website-builder/my-website-skill/SKILL.md")
            .is_file());
        assert!(!shared.join("my-website-skill").exists());
        assert!(shared.join("security/already/SKILL.md").is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn collision_archives_the_duplicate_never_deletes() {
        let root = std::env::temp_dir().join(format!(
            "pk-cat-coll-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let shared = root.join("skills");
        for (p, body) in [
            (shared.join("web-thing"), "older flat website skill"),
            (
                shared.join("website-builder/web-thing"),
                "existing filed website skill",
            ),
        ] {
            fs::create_dir_all(&p).unwrap();
            fs::write(p.join("SKILL.md"), body).unwrap();
        }
        let rep = organize_shared_root(&shared, true);
        assert_eq!(rep.dupes_archived, 1, "{rep:?}");
        assert!(!shared.join("web-thing").exists());
        // filed copy stays reachable; both versions live somewhere
        assert!(shared.join("website-builder/web-thing/SKILL.md").is_file());
        let dupes: Vec<_> = fs::read_dir(shared.join(".dupes"))
            .unwrap()
            .flatten()
            .collect();
        assert!(!dupes.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn self_named_skill_turns_into_a_clean_category() {
        // A loose skill named `cloudflare` alongside cloudflare-category skills: the folder
        // becomes the category and the skill's own files move into `cloudflare/cloudflare/`.
        let root = std::env::temp_dir().join(format!(
            "pk-cat-self-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let shared = root.join("skills");
        fs::create_dir_all(shared.join("cloudflare/references")).unwrap();
        fs::write(
            shared.join("cloudflare/SKILL.md"),
            "---\nname: cloudflare\ndescription: discover cloudflare products\n---\n",
        )
        .unwrap();
        fs::write(shared.join("cloudflare/references/notes.md"), "ref").unwrap();
        fs::create_dir_all(shared.join("cloudflare-workers-best-practices")).unwrap();
        fs::write(
            shared.join("cloudflare-workers-best-practices/SKILL.md"),
            "---\nname: cloudflare-workers-best-practices\n---\n",
        )
        .unwrap();
        let rep = organize_shared_root(&shared, true);
        assert!(rep.errors.is_empty(), "{rep:?}");
        // the master skill now lives inside the category, beside its sibling skill
        assert!(shared.join("cloudflare/cloudflare/SKILL.md").is_file());
        assert!(shared
            .join("cloudflare/cloudflare/references/notes.md")
            .is_file());
        assert!(shared
            .join("cloudflare/cloudflare-workers-best-practices/SKILL.md")
            .is_file());
        // and the category root itself is no longer a skill
        assert!(!shared.join("cloudflare/SKILL.md").exists());
        let again = organize_shared_root(&shared, false);
        assert_eq!(again.already_filed, 2, "{again:?}");
        assert_eq!(again.moved, 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn same_skill_in_two_categories_keeps_one_and_archives_the_other() {
        let root = std::env::temp_dir().join(format!(
            "pk-cat-dedupe-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let shared = root.join("skills");
        for c in ["apple", "productivity"] {
            fs::create_dir_all(shared.join(c).join("notes")).unwrap();
            fs::write(
                shared.join(c).join("notes/SKILL.md"),
                "---\nname: notes\ndescription: notes\n---\n",
            )
            .unwrap();
        }
        let dry = organize_shared_root(&shared, false);
        assert_eq!(dry.dupes_archived, 1, "{dry:?}");
        assert!(shared.join("apple/notes/SKILL.md").is_file());
        assert!(shared.join("productivity/notes/SKILL.md").is_file());
        let rep = organize_shared_root(&shared, true);
        assert_eq!(rep.dupes_archived, 1, "{rep:?}");
        assert!(
            shared.join("apple/notes/SKILL.md").is_file(),
            "curated category copy is kept"
        );
        assert!(!shared.join("productivity/notes").exists());
        let again = organize_shared_root(&shared, false);
        assert_eq!(again.dupes_archived, 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn organizes_plugins_into_categories() {
        let root = std::env::temp_dir().join(format!(
            "pk-plug-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let plugins = root.join("plugins");
        fs::create_dir_all(plugins.join("agent-checkpoint")).unwrap();
        fs::write(
            plugins.join("agent-checkpoint/plugin.yaml"),
            "name: agent-checkpoint\ndescription: budget checkpoint for agent runs\n",
        )
        .unwrap();
        fs::create_dir_all(plugins.join("docs-drift")).unwrap();
        fs::write(
            plugins.join("docs-drift/plugin.yaml"),
            "name: docs-drift\ndescription: detect drift between docs and code\n",
        )
        .unwrap();
        let rep = organize_plugins_root(&plugins, true);
        assert_eq!(rep.moved, 2, "{rep:?}");
        assert!(plugins
            .join("autonomous-ai-agents/agent-checkpoint/plugin.yaml")
            .is_file());
        assert!(plugins
            .join("software-development/docs-drift/plugin.yaml")
            .is_file());
        // re-run is a no-op except counting already filed
        let again = organize_plugins_root(&plugins, false);
        assert_eq!(again.already_filed, 2);
        assert_eq!(again.moved, 0);
        let _ = fs::remove_dir_all(&root);
    }
}
