//! Local private profiles rebuilt from a gitignored local manifest.
//!
//! A user may keep extra private profiles — role SOUL plus a local markdown overlay plus the
//! shared skill library — declared in `~/.hermes/powerkit-private/profiles.json`. The folder
//! lives outside the repo (never committed, never printed). `build-private-profiles`:
//!
//! 1. Validates the manifest (names, unique, purposes, overlays, skills selection, no collision
//!    with a team-managed profile).
//! 2. Archives an existing profile's SOUL/config/.env into
//!    `<install_root>/attic/private-<name>-<ts>/` before rewriting anything.
//! 3. Creates missing profiles through `profiles::create_profile`; refreshes existing profiles in
//!    place. Other profiles are never retired and team-managed profiles are never touched.
//! 4. Writes SOUL = default SOUL + role section (from purpose) + `## Local build overlay` +
//!    overlay markdown (idempotent: a rewrite always carries exactly one overlay heading).
//! 5. Copies the shared skill library (`skills: "all"`), focused skills (comma list), or keeps
//!    the cloned default skills (`skills: "default"`).
//! 6. Locks the profile down: dir 700, SOUL/config/.env 600 (SOUL rule 27).
//! 7. Rebuilds the profile's LittleBit pack with `--force` and verifies it.
//!
//! Dry run is the default; `--apply` writes. Private prompt text is never printed by this module.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::util::{hermes_home, home, now_ts, which, Step};

pub const DEFAULT_MANIFEST_REL: &str = "powerkit-private/profiles.json";
pub const OVERLAY_HEADING: &str = "## Local build overlay";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PrivateManifest {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub private_profiles: Vec<PrivateProfile>,
}

fn default_version() -> u32 {
    1
}

fn default_skills() -> String {
    "all".to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PrivateProfile {
    pub name: String,
    #[serde(default)]
    pub purpose: String,
    #[serde(default)]
    pub overlay: Option<String>,
    #[serde(default = "default_skills")]
    pub skills: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkillsSelection {
    All,
    Default,
    Focused(Vec<String>),
}

impl PrivateProfile {
    /// Parse the `skills` field: `"all"`, `"default"` (also `none`/`keep`), or a comma list of
    /// skill names from the shared library.
    pub fn skill_selection(&self) -> Result<SkillsSelection, String> {
        let raw = self.skills.trim();
        if raw.is_empty() {
            return Err("skills is empty — use 'all' or 'default'".into());
        }
        match raw.to_ascii_lowercase().as_str() {
            "all" => Ok(SkillsSelection::All),
            "default" | "none" | "keep" => Ok(SkillsSelection::Default),
            _ => {
                let mut names = Vec::new();
                for part in raw.split(',') {
                    let n = part.trim();
                    if n.is_empty() {
                        return Err(format!("skills list has an empty entry: '{raw}'"));
                    }
                    if !n
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                    {
                        return Err(format!("invalid skill name in skills list: '{n}'"));
                    }
                    names.push(n.to_string());
                }
                Ok(SkillsSelection::Focused(names))
            }
        }
    }
}

/// Default local manifest (`~/.hermes/powerkit-private/profiles.json`).
pub fn default_manifest_path() -> PathBuf {
    hermes_home().join(DEFAULT_MANIFEST_REL)
}

pub fn load_manifest(path: &Path) -> Result<PrivateManifest, String> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "manifest not found: {} — create a local manifest there (optional local folder ~/.hermes/powerkit-private, never committed)",
                path.display()
            ));
        }
        Err(e) => return Err(format!("read {}: {e}", path.display())),
    };
    serde_json::from_str(&text).map_err(|e| format!("manifest parse {}: {e}", path.display()))
}

/// Resolve an overlay filename relative to the manifest directory; reject roots and `..`.
pub fn resolve_overlay_path(manifest_path: &Path, overlay: &str) -> Result<PathBuf, String> {
    if overlay.trim().is_empty() {
        return Err("overlay path is empty".into());
    }
    let rel = Path::new(overlay);
    if rel.is_absolute() {
        return Err(format!(
            "overlay must be relative to the manifest: {overlay}"
        ));
    }
    for c in rel.components() {
        match c {
            Component::Normal(_) => {}
            _ => {
                return Err(format!(
                    "overlay path must not contain '..' or roots: {overlay}"
                ));
            }
        }
    }
    let base = manifest_path.parent().unwrap_or(Path::new("."));
    Ok(base.join(rel))
}

/// Remove an existing `## Local build overlay` section (heading through EOF) from a SOUL.
pub fn strip_overlay(soul: &str) -> String {
    let needle = format!("\n{OVERLAY_HEADING}");
    if let Some(idx) = soul.find(&needle) {
        soul[..idx].trim_end().to_string()
    } else if soul.starts_with(OVERLAY_HEADING) {
        String::new()
    } else {
        soul.trim_end().to_string()
    }
}

/// Append the local overlay under a clear heading. Idempotent: an input that already has the
/// heading is stripped first, so the result always carries exactly one heading.
pub fn apply_overlay(soul: &str, overlay_md: &str) -> String {
    let base = strip_overlay(soul);
    let body = overlay_md.trim();
    if body.is_empty() {
        return format!("{base}\n");
    }
    format!("{base}\n\n{OVERLAY_HEADING}\n\n{body}\n")
}

#[cfg(test)]
pub fn overlay_heading_count(text: &str) -> usize {
    text.lines()
        .filter(|l| l.trim_end() == OVERLAY_HEADING)
        .count()
}

/// Names that belong to the shipped team manifest: private profiles must never overwrite them.
pub fn team_managed_names() -> HashSet<String> {
    let mut out = HashSet::new();
    if let Ok(m) = crate::team::manifest() {
        for p in &m.profiles {
            out.insert(p.name.clone());
        }
        for k in &m.keep_profiles {
            out.insert(k.clone());
        }
    }
    out
}

pub fn validate_manifest(
    m: &PrivateManifest,
    manifest_path: &Path,
    shared_skills: &Path,
) -> Result<(), String> {
    if m.version != 1 {
        return Err(format!(
            "unsupported manifest version {} (expected 1)",
            m.version
        ));
    }
    let team_names = team_managed_names();
    let available: Vec<String> = crate::team::find_all_skill_dirs(shared_skills)
        .iter()
        .filter_map(|d| d.file_name().map(|n| n.to_string_lossy().to_string()))
        .collect();
    let mut seen: HashSet<String> = HashSet::new();
    for p in &m.private_profiles {
        crate::profiles::validate_name(&p.name).map_err(|e| format!("{}: {e}", p.name))?;
        if !seen.insert(p.name.clone()) {
            return Err(format!("duplicate private profile name: {}", p.name));
        }
        if team_names.contains(&p.name) {
            return Err(format!(
                "{}: managed by the team manifest — private profiles never touch team profiles",
                p.name
            ));
        }
        if p.purpose.trim().is_empty() {
            return Err(format!("{}: purpose is empty", p.name));
        }
        match p
            .skill_selection()
            .map_err(|e| format!("{}: {e}", p.name))?
        {
            SkillsSelection::Focused(names) => {
                for n in &names {
                    if !available.iter().any(|a| a == n) {
                        return Err(format!(
                            "{}: focused skill '{n}' not found in {}",
                            p.name,
                            shared_skills.display()
                        ));
                    }
                }
            }
            SkillsSelection::All | SkillsSelection::Default => {}
        }
        if let Some(ov) = &p.overlay {
            let op =
                resolve_overlay_path(manifest_path, ov).map_err(|e| format!("{}: {e}", p.name))?;
            if !op.is_file() {
                return Err(format!(
                    "{}: overlay file not found: {}",
                    p.name,
                    op.display()
                ));
            }
        }
    }
    Ok(())
}

#[derive(Default, Clone, Debug)]
pub struct SkillsCopyReport {
    pub skipped: bool,
    pub copied_files: usize,
    pub shared_count: usize,
    pub profile_count: usize,
}

pub fn profile_skills_count(profile_dir: &Path) -> usize {
    crate::team::find_all_skill_dirs(&profile_dir.join("skills")).len()
}

fn ignored_component(name: &str) -> bool {
    name.starts_with('.') || name == "__pycache__" || name == "node_modules"
}

/// Copy files under `src` into `dst`, skipping hidden entries/caches, overwriting only files
/// whose bytes differ (rsync-like). Returns files written.
fn sync_tree(src: &Path, dst: &Path) -> Result<usize, String> {
    fs::create_dir_all(dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))?;
    let rd = fs::read_dir(src).map_err(|e| format!("read {}: {e}", src.display()))?;
    let mut written = 0usize;
    for entry in rd {
        let entry = entry.map_err(|e| format!("read {}: {e}", src.display()))?;
        let name = entry.file_name().to_string_lossy().to_string();
        if ignored_component(&name) {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        if ty.is_dir() {
            written += sync_tree(&from, &to)?;
        } else if ty.is_file() {
            let same = match (fs::read(&from), fs::read(&to)) {
                (Ok(a), Ok(b)) => a == b,
                _ => false,
            };
            if !same {
                fs::copy(&from, &to).map_err(|e| format!("copy {}: {e}", from.display()))?;
                written += 1;
            }
        }
    }
    Ok(written)
}

/// Copy the shared skill library into the profile's `skills/` tree. When the profile already has
/// at least as many skills as the shared library and `force` is false, skip the copy.
pub fn copy_all_shared_skills(
    shared: &Path,
    profile_dir: &Path,
    force: bool,
) -> Result<SkillsCopyReport, String> {
    if !shared.is_dir() {
        return Err(format!(
            "shared skill library missing: {}",
            shared.display()
        ));
    }
    let shared_count = crate::team::find_all_skill_dirs(shared).len();
    let before = profile_skills_count(profile_dir);
    if !force && shared_count > 0 && before >= shared_count {
        return Ok(SkillsCopyReport {
            skipped: true,
            copied_files: 0,
            shared_count,
            profile_count: before,
        });
    }
    let copied_files = sync_tree(shared, &profile_dir.join("skills"))?;
    let profile_count = profile_skills_count(profile_dir);
    Ok(SkillsCopyReport {
        skipped: false,
        copied_files,
        shared_count,
        profile_count,
    })
}

/// Copy named skills from the shared library into the profile's own `skills/` tree.
fn copy_selected_skills(
    shared: &Path,
    profile_dir: &Path,
    names: &[String],
) -> Result<(usize, usize), String> {
    let all = crate::team::find_all_skill_dirs(shared);
    let skills_root = profile_dir.join("skills");
    fs::create_dir_all(&skills_root)
        .map_err(|e| format!("mkdir {}: {e}", skills_root.display()))?;
    let mut copied = 0usize;
    for n in names {
        let Some(dir) = all
            .iter()
            .find(|d| d.file_name().map(|x| x == n.as_str()).unwrap_or(false))
        else {
            return Err(format!("skill '{n}' not found in {}", shared.display()));
        };
        let rel = dir.strip_prefix(shared).unwrap_or(Path::new(n));
        let dest = skills_root.join(rel);
        if !dest.join("SKILL.md").is_file() {
            crate::team::copy_skill_clean(dir, &dest)
                .map_err(|e| format!("copy skill {n}: {e}"))?;
            copied += 1;
        }
    }
    Ok((copied, names.len()))
}

/// Copy an existing profile's SOUL/config/.env into `<install_root>/attic/private-<name>-<ts>/`.
/// Never reads or prints the contents. Returns (files archived, archive dir).
fn archive_profile_files(
    profile_dir: &Path,
    install_root: &Path,
    name: &str,
    ts: &str,
) -> (usize, PathBuf) {
    let dir = install_root
        .join("attic")
        .join(format!("private-{name}-{ts}"));
    let mut count = 0usize;
    if fs::create_dir_all(&dir).is_ok() {
        for f in ["SOUL.md", "config.yaml", ".env"] {
            let src = profile_dir.join(f);
            if src.is_file() && fs::copy(&src, dir.join(f)).is_ok() {
                count += 1;
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
        }
    }
    (count, dir)
}

#[cfg(unix)]
pub fn lock_profile(profile_dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let set = |p: &Path, mode: u32| -> Result<(), String> {
        if p.exists() {
            fs::set_permissions(p, fs::Permissions::from_mode(mode))
                .map_err(|e| format!("chmod {}: {e}", p.display()))?;
        }
        Ok(())
    };
    set(profile_dir, 0o700)?;
    for f in ["SOUL.md", "config.yaml", ".env"] {
        set(&profile_dir.join(f), 0o600)?;
    }
    Ok(())
}

#[cfg(not(unix))]
pub fn lock_profile(_profile_dir: &Path) -> Result<(), String> {
    Ok(())
}

/// Options for one build run. Tests pass temp dirs and disable the Hermes CLI / pack build.
pub struct PrivateOpts {
    pub manifest: PathBuf,
    pub install_root: PathBuf,
    pub home_dir: PathBuf,
    pub hermes_dir: PathBuf,
    pub littlebit_root: PathBuf,
    pub apply: bool,
    pub force: bool,
    pub build_packs: bool,
    pub use_hermes_cli: bool,
}

impl PrivateOpts {
    pub fn real(manifest: Option<PathBuf>, install_root: &Path, apply: bool, force: bool) -> Self {
        PrivateOpts {
            manifest: manifest.unwrap_or_else(default_manifest_path),
            install_root: install_root.to_path_buf(),
            home_dir: home(),
            hermes_dir: hermes_home(),
            littlebit_root: crate::littlebit_packs::default_root(),
            apply,
            force,
            build_packs: true,
            use_hermes_cli: true,
        }
    }
}

fn describe_selection(sel: &SkillsSelection, shared_count: usize) -> String {
    match sel {
        SkillsSelection::All => format!("all ({shared_count} shared skill(s))"),
        SkillsSelection::Default => "default (keep cloned profile skills)".to_string(),
        SkillsSelection::Focused(names) => {
            format!("focused ({})", names.join(", "))
        }
    }
}

/// Build private profiles. Dry run (apply=false) returns plan steps only and writes nothing.
pub fn run(opts: &PrivateOpts) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let m = match load_manifest(&opts.manifest) {
        Ok(m) => m,
        Err(e) => {
            steps.push(Step::new("private-manifest", false, e));
            return steps;
        }
    };
    let shared = opts.home_dir.join(".agents/skills");
    if let Err(e) = validate_manifest(&m, &opts.manifest, &shared) {
        steps.push(Step::new("private-manifest", false, e));
        return steps;
    }

    if !opts.apply {
        let shared_count = crate::team::find_all_skill_dirs(&shared).len();
        steps.push(Step::new(
            "private-manifest",
            true,
            format!(
                "dry run: manifest {} · {} private profile(s) · shared library {} skill(s)",
                opts.manifest.display(),
                m.private_profiles.len(),
                shared_count
            ),
        ));
        for p in &m.private_profiles {
            let profile_dir = opts.hermes_dir.join("profiles").join(&p.name);
            let action = if profile_dir.is_dir() {
                "refresh"
            } else {
                "create"
            };
            let overlay = match &p.overlay {
                Some(rel) => match resolve_overlay_path(&opts.manifest, rel) {
                    Ok(path) => {
                        let len = fs::read_to_string(&path)
                            .map(|s| s.chars().count())
                            .unwrap_or(0);
                        format!(" + overlay {rel} ({len} chars)")
                    }
                    Err(e) => format!(" + overlay error: {e}"),
                },
                None => String::new(),
            };
            let sel = p.skill_selection().unwrap_or(SkillsSelection::Default);
            let sel_desc = describe_selection(&sel, shared_count);
            steps.push(Step::new(
                &p.name,
                true,
                format!(
                    "would {action} {} · SOUL = default SOUL + role (purpose {} chars){overlay} · skills: {sel_desc} · archive existing SOUL/config to {}/attic/private-{}-<ts>/ · lock 700/600 · rebuild + verify LittleBit pack --force{}",
                    profile_dir.display(),
                    p.purpose.chars().count(),
                    opts.install_root.display(),
                    p.name,
                    if opts.force { " · --force copy" } else { "" }
                ),
            ));
        }
        return steps;
    }

    let ts = now_ts();
    let mut failures: Vec<String> = Vec::new();
    let mut rebuilt = 0usize;
    for p in &m.private_profiles {
        let name = &p.name;
        let profile_dir = opts.hermes_dir.join("profiles").join(name);
        let existed = profile_dir.is_dir();
        let mut profile_ok = true;

        if existed {
            let (n, dir) = archive_profile_files(&profile_dir, &opts.install_root, name, &ts);
            steps.push(Step::new(
                &format!("archive {name}"),
                true,
                format!("{n} file(s) archived to {}", dir.display()),
            ));
        } else if !opts.use_hermes_cli {
            let msg = format!(
                "{name}: profile missing at {} and the hermes CLI path is disabled",
                profile_dir.display()
            );
            steps.push(Step::new(&format!("private {name}"), false, msg.clone()));
            failures.push(msg);
            continue;
        } else {
            let csteps = crate::profiles::create_profile(name, &p.purpose, &opts.install_root);
            if !profile_dir.is_dir() {
                let why = csteps
                    .iter()
                    .find(|s| !s.ok)
                    .map(|s| format!("{}: {}", s.name, s.detail))
                    .unwrap_or_else(|| "profile dir missing".to_string());
                let msg = format!("{name}: create failed — {why}");
                steps.push(Step::new(&format!("private {name}"), false, msg.clone()));
                failures.push(msg);
                continue;
            }
            let (n, dir) = archive_profile_files(&profile_dir, &opts.install_root, name, &ts);
            steps.push(Step::new(
                &format!("archive {name}"),
                true,
                format!("created clone; {n} file(s) archived to {}", dir.display()),
            ));
        }

        // SOUL = default SOUL + role + optional local overlay (rebuilt fresh each run).
        let base = crate::profiles::soul_base(&opts.hermes_dir);
        let mut soul = crate::profiles::build_soul(&base, name, &p.purpose);
        let mut overlay_applied = false;
        if let Some(rel) = &p.overlay {
            let read = resolve_overlay_path(&opts.manifest, rel).and_then(|path| {
                fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))
            });
            match read {
                Ok(md) => {
                    soul = apply_overlay(&soul, &md);
                    overlay_applied = true;
                }
                Err(e) => {
                    profile_ok = false;
                    let msg = format!("{name}: overlay: {e}");
                    steps.push(Step::new(&format!("overlay {name}"), false, msg.clone()));
                    failures.push(msg);
                }
            }
        }
        match fs::write(profile_dir.join("SOUL.md"), &soul) {
            Ok(_) => steps.push(Step::new(
                &format!("soul {name}"),
                true,
                format!(
                    "wrote SOUL ({} chars: default SOUL + role{})",
                    soul.chars().count(),
                    if overlay_applied {
                        " + local build overlay"
                    } else {
                        ""
                    }
                ),
            )),
            Err(e) => {
                profile_ok = false;
                let msg = format!("{name}: write SOUL: {e}");
                steps.push(Step::new(&format!("soul {name}"), false, msg.clone()));
                failures.push(msg);
            }
        }

        if existed {
            if opts.use_hermes_cli {
                if let Some(hermes) = which("hermes") {
                    let desc = crate::profiles::description_for(name, &p.purpose);
                    let (ok_d, _) = crate::util::sh_home(
                        &hermes.to_string_lossy(),
                        &["profile", "describe", name, "--text", &desc],
                        &opts.hermes_dir,
                    );
                    steps.push(Step::new(
                        &format!("description {name}"),
                        ok_d,
                        if ok_d {
                            desc
                        } else {
                            "hermes profile describe failed (profile still written)".into()
                        },
                    ));
                } else {
                    steps.push(Step::new(
                        &format!("description {name}"),
                        true,
                        "skipped (hermes not on PATH)",
                    ));
                }
            } else {
                steps.push(Step::new(
                    &format!("description {name}"),
                    true,
                    "skipped (hermes CLI disabled)",
                ));
            }
        }

        // Skills: all shared / focused list / keep cloned default.
        let sel = p.skill_selection().unwrap_or(SkillsSelection::Default);
        match sel {
            SkillsSelection::All => match copy_all_shared_skills(&shared, &profile_dir, opts.force)
            {
                Ok(rep) => {
                    let cfg = profile_dir.join("config.yaml");
                    let stripped = if cfg.is_file() {
                        crate::team::strip_shared_external_dirs(&cfg).unwrap_or(false)
                    } else {
                        false
                    };
                    let detail = if rep.skipped {
                        format!(
                            "kept existing {} skill(s) (shared library has {}; copy skipped)",
                            rep.profile_count, rep.shared_count
                        )
                    } else {
                        format!(
                            "{} shared skill(s) in profile ({} file(s) written); shared external_dirs {}",
                            rep.profile_count,
                            rep.copied_files,
                            if stripped { "stripped" } else { "unchanged" }
                        )
                    };
                    steps.push(Step::new(&format!("skills {name}"), true, detail));
                }
                Err(e) => {
                    profile_ok = false;
                    let msg = format!("{name}: {e}");
                    steps.push(Step::new(&format!("skills {name}"), false, msg.clone()));
                    failures.push(msg);
                }
            },
            SkillsSelection::Default => steps.push(Step::new(
                &format!("skills {name}"),
                true,
                "kept the profile's cloned/default skills (skills=default)",
            )),
            SkillsSelection::Focused(names) => {
                match copy_selected_skills(&shared, &profile_dir, &names) {
                    Ok((copied, total)) => {
                        let cfg = profile_dir.join("config.yaml");
                        let stripped = if cfg.is_file() {
                            crate::team::strip_shared_external_dirs(&cfg).unwrap_or(false)
                        } else {
                            false
                        };
                        steps.push(Step::new(
                        &format!("skills {name}"),
                        true,
                        format!(
                            "{total} focused skill(s) selected, {copied} copied; shared external_dirs {}",
                            if stripped { "stripped" } else { "unchanged" }
                        ),
                    ));
                    }
                    Err(e) => {
                        profile_ok = false;
                        let msg = format!("{name}: {e}");
                        steps.push(Step::new(&format!("skills {name}"), false, msg.clone()));
                        failures.push(msg);
                    }
                }
            }
        }

        match lock_profile(&profile_dir) {
            Ok(_) => steps.push(Step::new(
                &format!("lock {name}"),
                true,
                "profile dir 700, SOUL/config/.env 600",
            )),
            Err(e) => {
                profile_ok = false;
                let msg = format!("{name}: {e}");
                steps.push(Step::new(&format!("lock {name}"), false, msg.clone()));
                failures.push(msg);
            }
        }

        if opts.build_packs {
            let st = crate::littlebit_packs::build_for_profile(
                &opts.hermes_dir,
                &opts.littlebit_root,
                name,
                true,
            );
            if !st.ok {
                profile_ok = false;
                failures.push(format!("{name}: {}", st.detail));
            }
            steps.push(st);
        } else {
            steps.push(Step::new(
                "local-model-pack",
                true,
                format!("{name}: skipped (pack build disabled in this context)"),
            ));
        }

        let detail = format!(
            "{} {name}: {} skill(s), SOUL {} chars{}, lock 700/600, pack {}",
            if existed { "refreshed" } else { "created" },
            profile_skills_count(&profile_dir),
            soul.chars().count(),
            if overlay_applied {
                " incl. local build overlay"
            } else {
                ""
            },
            if opts.build_packs {
                "rebuilt + verified"
            } else {
                "not built"
            }
        );
        steps.push(Step::new(&format!("private {name}"), profile_ok, detail));
        if profile_ok {
            rebuilt += 1;
        }
    }
    steps.push(Step::new(
        "build-private-profiles",
        failures.is_empty(),
        format!(
            "{} private profile(s) rebuilt, {} error(s)",
            rebuilt,
            failures.len()
        ),
    ));
    steps
}

#[derive(Serialize)]
pub struct StepJson {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Serialize)]
pub struct ReportJson {
    pub ok: bool,
    pub dry_run: bool,
    pub manifest: String,
    pub steps: Vec<StepJson>,
}

pub fn report_json(opts: &PrivateOpts, steps: &[Step]) -> ReportJson {
    ReportJson {
        ok: steps.iter().all(|s| s.ok),
        dry_run: !opts.apply,
        manifest: opts.manifest.to_string_lossy().to_string(),
        steps: steps
            .iter()
            .map(|s| StepJson {
                name: s.name.clone(),
                ok: s.ok,
                detail: s.detail.clone(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "pk-private-{tag}-{}-{}",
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

    struct Fixture {
        root: PathBuf,
        home: PathBuf,
        hermes: PathBuf,
        install: PathBuf,
        manifest: PathBuf,
        overlay: PathBuf,
    }

    impl Fixture {
        fn new(tag: &str) -> Self {
            let root = tmp(tag);
            let home = root.join("home");
            let hermes = root.join("hermes");
            let install = root.join("install");
            let ldir = root.join("local");
            fs::create_dir_all(&home).unwrap();
            fs::create_dir_all(hermes.join("profiles/example-private")).unwrap();
            fs::create_dir_all(&ldir).unwrap();
            fs::write(hermes.join("SOUL.md"), "DEFAULT SOUL RULES\n").unwrap();
            let shared = home.join(".agents/skills");
            skill(&shared, "security/alpha", "alpha skill");
            skill(&shared, "creative/beta", "beta skill");
            skill(&shared, ".dupes/old", "hidden dupe");
            let pdir = hermes.join("profiles/example-private");
            fs::write(pdir.join("SOUL.md"), "old soul\n").unwrap();
            fs::write(
                pdir.join("config.yaml"),
                "model:\n  default: local\nskills:\n  external_dirs:\n    - ~/.agents/skills\n",
            )
            .unwrap();
            fs::write(pdir.join(".env"), "MODEL=local\n").unwrap();
            let manifest = ldir.join("profiles.json");
            let overlay = ldir.join("overlay.md");
            fs::write(
                &overlay,
                "# Fixture overlay\nApply defensive checks only.\n",
            )
            .unwrap();
            fs::write(
                &manifest,
                r#"{
                  "version": 1,
                  "private_profiles": [
                    {
                      "name": "example-private",
                      "purpose": "Harden our own apps. Defensive only.",
                      "overlay": "overlay.md",
                      "skills": "all"
                    }
                  ],
                  "note": "test fixture"
                }"#,
            )
            .unwrap();
            Fixture {
                root,
                home,
                hermes,
                install,
                manifest,
                overlay,
            }
        }

        fn opts(&self, apply: bool) -> PrivateOpts {
            PrivateOpts {
                manifest: self.manifest.clone(),
                install_root: self.install.clone(),
                home_dir: self.home.clone(),
                hermes_dir: self.hermes.clone(),
                littlebit_root: self.root.join("littlebit"),
                apply,
                force: false,
                build_packs: false,
                use_hermes_cli: false,
            }
        }

        fn profile_dir(&self) -> PathBuf {
            self.hermes.join("profiles/example-private")
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn write_manifest(dir: &Path, body: &str) -> PathBuf {
        let p = dir.join("profiles.json");
        fs::write(&p, body).unwrap();
        p
    }

    fn manifest_with(profile: &str) -> String {
        format!(r#"{{"version":1,"private_profiles":[{profile}]}}"#)
    }

    #[test]
    fn manifest_parses_and_validates() {
        let f = Fixture::new("parse");
        let m = load_manifest(&f.manifest).unwrap();
        assert_eq!(m.version, 1);
        assert_eq!(m.private_profiles.len(), 1);
        let p = &m.private_profiles[0];
        assert_eq!(p.name, "example-private");
        assert_eq!(p.overlay.as_deref(), Some("overlay.md"));
        assert_eq!(p.skill_selection().unwrap(), SkillsSelection::All);
        let shared = f.home.join(".agents/skills");
        validate_manifest(&m, &f.manifest, &shared).unwrap();

        let valid = |body: &str| -> Result<(), String> {
            let path = f.root.join("local");
            let p = write_manifest(&path, body);
            let m = load_manifest(&p)?;
            validate_manifest(&m, &p, &shared)
        };
        assert!(valid(&manifest_with(
            r#"{"name":"Example","purpose":"x","skills":"all"}"#
        ))
        .is_err());
        assert!(valid(&manifest_with(
            r#"{"name":"example-private","purpose":"","skills":"all"}"#
        ))
        .is_err());
        assert!(valid(&manifest_with(
            r#"{"name":"example-private","purpose":"x","skills":"bogus!!"}"#
        ))
        .is_err());
        assert!(valid(&manifest_with(
            r#"{"name":"example-private","purpose":"x","skills":"missing-skill"}"#
        ))
        .is_err());
        assert!(valid(&manifest_with(
            r#"{"name":"example-private","purpose":"x","overlay":"../overlay.md","skills":"all"}"#
        ))
        .is_err());
        assert!(valid(&manifest_with(
            r#"{"name":"example-private","purpose":"x","overlay":"nope.md","skills":"all"}"#
        ))
        .is_err());
        assert!(valid(&manifest_with(
            r#"{"name":"web-builder","purpose":"x","skills":"all"}"#
        ))
        .is_err());
        assert!(valid(
            r#"{"version":2,"private_profiles":[{"name":"example-private","purpose":"x","skills":"all"}]}"#
        )
        .is_err());
        assert!(valid(&manifest_with(
            r#"{"name":"example-private","purpose":"x","skills":"all"},{"name":"example-private","purpose":"y","skills":"all"}"#
        ))
        .is_err());
        assert!(valid(&manifest_with(
            r#"{"name":"example-private","purpose":"x","skills":"alpha, beta"}"#
        ))
        .is_ok());
        assert!(load_manifest(&f.root.join("missing.json")).is_err());
        let bad = f.root.join("bad.json");
        fs::write(&bad, "not json").unwrap();
        let err = load_manifest(&bad).unwrap_err();
        assert!(err.contains("manifest parse"), "{err}");
    }

    #[test]
    fn absent_manifest_is_a_clear_error() {
        let f = Fixture::new("absent");
        let mut o = f.opts(true);
        o.manifest = f.root.join("does-not-exist.json");
        let steps = run(&o);
        assert_eq!(steps.len(), 1);
        assert!(!steps[0].ok);
        assert!(steps[0].detail.contains("manifest not found"), "{steps:?}");
        assert!(!f.install.join("attic").exists());
    }

    #[test]
    fn dry_run_plans_without_writing() {
        let f = Fixture::new("dry");
        let old_soul = fs::read_to_string(f.profile_dir().join("SOUL.md")).unwrap();
        let old_cfg = fs::read_to_string(f.profile_dir().join("config.yaml")).unwrap();
        let steps = run(&f.opts(false));
        assert!(steps.iter().all(|s| s.ok), "{steps:?}");
        assert_eq!(steps[0].name, "private-manifest");
        let plan = steps
            .iter()
            .find(|s| s.name == "example-private")
            .expect("plan step");
        assert!(plan.detail.contains("would refresh"), "{plan:?}");
        assert!(plan.detail.contains("overlay overlay.md"), "{plan:?}");
        assert!(
            !plan.detail.contains("Harden our own apps"),
            "purpose text must not be printed: {plan:?}"
        );
        assert_eq!(
            fs::read_to_string(f.profile_dir().join("SOUL.md")).unwrap(),
            old_soul
        );
        assert_eq!(
            fs::read_to_string(f.profile_dir().join("config.yaml")).unwrap(),
            old_cfg
        );
        assert!(!f.install.join("attic").exists());
        assert!(!f.profile_dir().join("skills/security/alpha").exists());
        // missing profile is planned as a create without creating it
        fs::remove_dir_all(f.profile_dir()).unwrap();
        let steps = run(&f.opts(false));
        let plan = steps.iter().find(|s| s.name == "example-private").unwrap();
        assert!(plan.detail.contains("would create"), "{plan:?}");
        assert!(!f.profile_dir().exists());
    }

    #[test]
    fn apply_builds_soul_overlay_skills_archive_and_locks() {
        let f = Fixture::new("apply");
        let steps = run(&f.opts(true));
        assert!(steps.iter().all(|s| s.ok), "{steps:?}");
        assert!(steps
            .iter()
            .any(|s| s.name == "build-private-profiles" && s.ok));

        // archive of the old SOUL/config/.env under install_root/attic/private-<name>-<ts>/
        let attic = f.install.join("attic");
        let entry = fs::read_dir(&attic)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .find(|n| n.starts_with("private-example-private-"))
            .expect("private archive dir");
        let dir = attic.join(&entry);
        assert_eq!(
            fs::read_to_string(dir.join("SOUL.md")).unwrap(),
            "old soul\n"
        );
        assert!(dir.join("config.yaml").is_file());
        assert!(dir.join(".env").is_file());

        // SOUL = default + role + overlay heading once
        let soul = fs::read_to_string(f.profile_dir().join("SOUL.md")).unwrap();
        assert!(soul.starts_with("DEFAULT SOUL RULES"));
        assert!(soul.contains("## Role — Example Private (example-private)"));
        assert!(soul.contains("Harden our own apps. Defensive only."));
        assert!(soul.contains("# Fixture overlay"));
        assert_eq!(overlay_heading_count(&soul), 1);
        assert_eq!(soul.matches("Apply defensive checks only.").count(), 1);

        // shared skills copied, hidden .dupes excluded, external dirs stripped
        let skills = f.profile_dir().join("skills");
        assert!(skills.join("security/alpha/SKILL.md").is_file());
        assert!(skills.join("creative/beta/SKILL.md").is_file());
        assert!(!skills.join(".dupes").exists());
        let cfg = fs::read_to_string(f.profile_dir().join("config.yaml")).unwrap();
        assert!(!cfg.contains(".agents/skills"), "{cfg}");
        assert!(cfg.contains("default: local"), "{cfg}");

        // modes 700 dir / 600 files
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&f.profile_dir()), 0o700);
            assert_eq!(mode(&f.profile_dir().join("SOUL.md")), 0o600);
            assert_eq!(mode(&f.profile_dir().join("config.yaml")), 0o600);
            assert_eq!(mode(&f.profile_dir().join(".env")), 0o600);
        }

        // second run: overlay is not duplicated, skills copy is skipped, everything stays ok
        let steps2 = run(&f.opts(true));
        assert!(steps2.iter().all(|s| s.ok), "{steps2:?}");
        let soul2 = fs::read_to_string(f.profile_dir().join("SOUL.md")).unwrap();
        assert_eq!(soul2, soul);
        assert_eq!(overlay_heading_count(&soul2), 1);
        let sk = steps2
            .iter()
            .find(|s| s.name == "skills example-private")
            .unwrap();
        assert!(sk.detail.contains("copy skipped"), "{sk:?}");
        let ok = steps2
            .iter()
            .find(|s| s.name == "build-private-profiles")
            .unwrap();
        assert!(ok.ok);
        assert!(ok.detail.contains("1 private profile(s) rebuilt"), "{ok:?}");
    }

    #[test]
    fn apply_overlay_is_idempotent() {
        let base = "BASE\n\n## Role — Example Private (example-private)\nrole body";
        let ov = "# Fixture overlay\nApply defensive checks only.";
        let once = apply_overlay(base, ov);
        assert_eq!(overlay_heading_count(&once), 1);
        assert!(once.contains(OVERLAY_HEADING));
        let twice = apply_overlay(&once, ov);
        assert_eq!(once, twice);
        assert_eq!(overlay_heading_count(&twice), 1);
        // empty overlay adds no heading
        let none = apply_overlay(base, "   ");
        assert_eq!(overlay_heading_count(&none), 0);
        assert!(none.starts_with("BASE"));
        assert!(none.contains("## Role — Example Private"));
    }

    #[test]
    fn skip_and_error_cases() {
        let f = Fixture::new("skip");
        let shared = f.home.join(".agents/skills");

        // team-managed name: rejected, profile untouched, no writes
        let team_dir = f.hermes.join("profiles/web-builder");
        fs::create_dir_all(&team_dir).unwrap();
        fs::write(team_dir.join("SOUL.md"), "team soul\n").unwrap();
        let mpath = f.root.join("local/team.json");
        fs::write(
            &mpath,
            manifest_with(r#"{"name":"web-builder","purpose":"x","skills":"all"}"#),
        )
        .unwrap();
        let mut o = f.opts(true);
        o.manifest = mpath;
        let steps = run(&o);
        assert_eq!(steps.len(), 1);
        assert!(!steps[0].ok);
        assert!(steps[0].detail.contains("team manifest"), "{steps:?}");
        assert_eq!(
            fs::read_to_string(team_dir.join("SOUL.md")).unwrap(),
            "team soul\n"
        );
        assert!(!f.install.join("attic").exists());

        // skills=default keeps the profile skills untouched
        let pdir = f.profile_dir();
        fs::write(pdir.join("SOUL.md"), "old\n").unwrap();
        let mpath = f.root.join("local/default.json");
        fs::write(
            &mpath,
            manifest_with(
                r#"{"name":"example-private","purpose":"Keep defaults.","skills":"default"}"#,
            ),
        )
        .unwrap();
        let mut o = f.opts(true);
        o.manifest = mpath.clone();
        let steps = run(&o);
        assert!(steps.iter().all(|s| s.ok), "{steps:?}");
        assert!(!pdir.join("skills").exists());
        let sk = steps
            .iter()
            .find(|s| s.name == "skills example-private")
            .unwrap();
        assert!(sk.detail.contains("skills=default"), "{sk:?}");
        let soul = fs::read_to_string(pdir.join("SOUL.md")).unwrap();
        assert!(!soul.contains(OVERLAY_HEADING));

        // focused list copies only the named skills from the shared library
        let mpath = f.root.join("local/focused.json");
        fs::write(
            &mpath,
            manifest_with(
                r#"{"name":"example-private","purpose":"Focused skills.","skills":"alpha"}"#,
            ),
        )
        .unwrap();
        o.manifest = mpath;
        let steps = run(&o);
        assert!(steps.iter().all(|s| s.ok), "{steps:?}");
        assert!(pdir.join("skills/security/alpha/SKILL.md").is_file());
        assert!(!pdir.join("skills/creative/beta").exists());
        assert_eq!(profile_skills_count(&pdir), 1);

        // --force recopies even when the profile already has the same count
        let mut forced = f.opts(true);
        forced.manifest = f.root.join("local/profiles.json");
        forced.force = true;
        let steps = run(&forced);
        assert!(steps.iter().all(|s| s.ok), "{steps:?}");
        let sk = steps
            .iter()
            .find(|s| s.name == "skills example-private")
            .unwrap();
        assert!(!sk.detail.contains("copy skipped"), "{sk:?}");

        // empty private profile list is a clean no-op
        let mpath = f.root.join("local/empty.json");
        fs::write(&mpath, r#"{"version":1,"private_profiles":[]}"#).unwrap();
        let mut o = f.opts(true);
        o.manifest = mpath;
        o.home_dir = f.root.join("home");
        let steps = run(&o);
        assert!(steps.iter().all(|s| s.ok), "{steps:?}");
        assert!(steps
            .last()
            .unwrap()
            .detail
            .contains("0 private profile(s)"));
        let _ = shared;
        let _ = &f.overlay;
    }
}
