//! Deploy the built default SOUL to `~/.hermes/SOUL.md` and every profile SOUL, keeping each
//! profile's `## Role —` tail (role, overlays, Local seat) and the root's Local seat section.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::modules;
use crate::paths::Ctx;
use crate::util::{set_mode, ts_compact, write_atomic};

pub const LOCAL_SEAT_HEADING: &str = "## Local seat — LittleBit";
pub const ROLE_MARKER: &str = "\n## Role — ";
pub const RULES_MARKER: &str = "\n## Rules (";
pub const ENV_MARKER: &str = "\n## Environment";

/// What deploy did to one file.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Unchanged,
    Updated,
    Appended,
    Created,
    Failed,
}

impl Action {
    pub fn as_str(&self) -> &'static str {
        match self {
            Action::Unchanged => "unchanged",
            Action::Updated => "updated",
            Action::Appended => "appended",
            Action::Created => "created",
            Action::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TargetReport {
    pub name: String,
    pub path: String,
    pub action: String,
    pub before_chars: usize,
    pub after_chars: usize,
    pub backed_up: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DeployReport {
    pub dry_run: bool,
    pub backup_dir: Option<String>,
    pub root: Option<TargetReport>,
    pub profiles: Vec<TargetReport>,
    pub profiles_scanned: usize,
    pub updated: usize,
    pub appended: usize,
    pub unchanged: usize,
    pub created: usize,
    pub errors: Vec<String>,
    pub built_chars: usize,
    pub rule_count: usize,
    /// Always-on core block path (`<hermes_home>/rules/core.md`).
    pub core_path: Option<String>,
    pub core_chars: usize,
    pub core_rules: usize,
    /// Machine rule index path (`~/.local/share/powerkit/rules-index.json`).
    pub index_path: Option<String>,
    pub index_rules: usize,
}

/// Extract the root overlay: the first top-level `## ` section after `## Environment`
/// (the Local seat section and anything the user appended after it).
fn root_overlay(existing: &str) -> Option<&str> {
    let env_idx = existing.find(ENV_MARKER)?;
    let rest = &existing[env_idx + 1..];
    // skip the Environment heading itself; look for the next top-level heading
    let mut offset = 0usize;
    for (i, line) in rest.split_inclusive('\n').enumerate() {
        if i == 0 {
            offset += line.len();
            continue;
        }
        if line.starts_with("## ") {
            return Some(&existing[env_idx + 1 + offset..]);
        }
        offset += line.len();
    }
    None
}

/// Pure root merge: built default + preserved overlay (Local seat and later sections).
pub fn merge_root(built: &str, existing: &str) -> String {
    match root_overlay(existing) {
        Some(overlay) => format!(
            "{}\n\n{}\n",
            built.trim_end(),
            overlay.trim_start_matches('\n').trim_end()
        ),
        None => built.to_string(),
    }
}

/// Result of merging the built default into one profile SOUL.
#[derive(Debug, Clone)]
pub struct ProfileMerge {
    pub text: String,
    pub action: Action,
}

/// Pure profile merge:
/// - empty/missing → built default;
/// - has `## Role —` → built default + preserved tail from the role heading;
/// - no role heading but a `## Rules (` block → replace that block with the built rules block
///   (keeps persona + anything before it);
/// - otherwise → append the built rules block after the existing text.
pub fn merge_profile(built: &str, existing: &str) -> Result<ProfileMerge> {
    if existing.trim().is_empty() {
        return Ok(ProfileMerge {
            text: built.to_string(),
            action: Action::Created,
        });
    }
    if let Some(idx) = existing.find(ROLE_MARKER) {
        let tail = &existing[idx..];
        let text = format!(
            "{}\n\n{}",
            built.trim_end(),
            tail.trim_start_matches('\n').trim_end()
        ) + "\n";
        let action = if text == existing {
            Action::Unchanged
        } else {
            Action::Updated
        };
        return Ok(ProfileMerge { text, action });
    }
    let block = modules::rules_block(built)?;
    if let Some(idx) = existing.find(RULES_MARKER) {
        // The generated rules block spans `## Rules (` through the `## Environment` section.
        // Keep any top-level sections after Environment (a user's own notes).
        let after = &existing[idx + 1..];
        let mut offset = 0usize;
        let mut seen_headings = 0usize;
        let mut end = existing.len();
        for (i, line) in after.split_inclusive('\n').enumerate() {
            if i == 0 {
                offset += line.len();
                continue;
            }
            if line.starts_with("## ") {
                if seen_headings == 0 && line.starts_with("## Environment") {
                    seen_headings = 1;
                    offset += line.len();
                    continue;
                }
                end = idx + 1 + offset;
                break;
            }
            offset += line.len();
        }
        let head = existing[..idx].trim_end();
        let rest = &existing[end..];
        let mut text = format!("{head}\n\n{}", block.trim_end());
        if !rest.trim().is_empty() {
            text.push('\n');
            text.push_str(rest.trim_start_matches('\n'));
        } else {
            text.push('\n');
        }
        let action = if text == existing {
            Action::Unchanged
        } else {
            Action::Updated
        };
        return Ok(ProfileMerge { text, action });
    }
    let text = format!("{}\n\n{}\n", existing.trim_end(), block.trim_end());
    let action = if text == existing {
        Action::Unchanged
    } else {
        Action::Appended
    };
    Ok(ProfileMerge { text, action })
}

fn profile_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        out.push(p);
    }
    out.sort();
    out
}

/// Backup an existing file to `<attic>/rule-deploy-<ts>/<rel>`.
fn backup(attic: &Path, dir: &Path, src: &Path, rel: &str) -> Result<PathBuf> {
    let dest = dir.join(rel);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(src, &dest).with_context(|| format!("backup {}", src.display()))?;
    let _ = attic;
    Ok(dest)
}

/// Deploy with optional dry-run. Writes 0600; backs up every changed file to the attic.
pub fn deploy(ctx: &Ctx, dry_run: bool, write_backups: bool) -> Result<DeployReport> {
    let (fixed, auto) = modules::load_all(ctx)?;
    let built = modules::render(&fixed, &auto)?;
    let mut rep = DeployReport {
        dry_run,
        built_chars: built.chars(),
        rule_count: built.rule_count,
        ..Default::default()
    };
    let ts = ts_compact(crate::util::now_unix());
    let backup_dir = ctx.attic().join(format!("rule-deploy-{ts}"));
    let mut any_change = false;

    // Root SOUL
    let root_path = ctx.root_soul();
    let root_existing = fs::read_to_string(&root_path).unwrap_or_default();
    let root_new = merge_root(&built.text, &root_existing);
    let root_action = if root_existing.is_empty() {
        Action::Created
    } else if root_new == root_existing {
        Action::Unchanged
    } else {
        Action::Updated
    };
    let mut root_backed = None;
    if root_action != Action::Unchanged && !root_existing.is_empty() && !dry_run && write_backups {
        match backup(&ctx.attic(), &backup_dir, &root_path, "SOUL.md") {
            Ok(p) => root_backed = Some(p.display().to_string()),
            Err(e) => rep.errors.push(format!("backup root SOUL: {e}")),
        }
    }
    if root_action != Action::Unchanged {
        any_change = true;
        if !dry_run {
            match write_atomic(&root_path, &root_new, 0o600) {
                Ok(_) => {}
                Err(e) => {
                    rep.errors
                        .push(format!("write {}: {e}", root_path.display()));
                    rep.root = Some(TargetReport {
                        name: "default".into(),
                        path: root_path.display().to_string(),
                        action: Action::Failed.as_str().into(),
                        before_chars: root_existing.chars().count(),
                        after_chars: root_new.chars().count(),
                        backed_up: root_backed.clone(),
                    });
                }
            }
        }
    }
    if rep.root.is_none() {
        rep.root = Some(TargetReport {
            name: "default".into(),
            path: root_path.display().to_string(),
            action: root_action.as_str().into(),
            before_chars: root_existing.chars().count(),
            after_chars: root_new.chars().count(),
            backed_up: root_backed,
        });
    }

    // Profiles
    let dirs = profile_dirs(&ctx.profiles_dir());
    rep.profiles_scanned = dirs.len();
    for pd in dirs {
        let name = pd
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let soul_path = pd.join("SOUL.md");
        let existing = fs::read_to_string(&soul_path).unwrap_or_default();
        let merge = match merge_profile(&built.text, &existing) {
            Ok(m) => m,
            Err(e) => {
                rep.errors.push(format!("{name}: {e}"));
                continue;
            }
        };
        let mut backed = None;
        if merge.action != Action::Unchanged {
            any_change = true;
            if !dry_run && !existing.is_empty() && write_backups {
                match backup(
                    &ctx.attic(),
                    &backup_dir,
                    &soul_path,
                    &format!("profiles/{name}-SOUL.md"),
                ) {
                    Ok(p) => backed = Some(p.display().to_string()),
                    Err(e) => rep.errors.push(format!("backup {name}: {e}")),
                }
            }
            if !dry_run {
                if let Err(e) = write_atomic(&soul_path, &merge.text, 0o600) {
                    rep.errors
                        .push(format!("write {}: {e}", soul_path.display()));
                    rep.profiles.push(TargetReport {
                        name: name.clone(),
                        path: soul_path.display().to_string(),
                        action: Action::Failed.as_str().into(),
                        before_chars: existing.chars().count(),
                        after_chars: merge.text.chars().count(),
                        backed_up: backed,
                    });
                    continue;
                }
                let _ = set_mode(&soul_path, 0o600);
            }
        }
        match merge.action {
            Action::Unchanged => rep.unchanged += 1,
            Action::Updated => rep.updated += 1,
            Action::Appended => rep.appended += 1,
            Action::Created => rep.created += 1,
            Action::Failed => {}
        }
        rep.profiles.push(TargetReport {
            name,
            path: soul_path.display().to_string(),
            action: merge.action.as_str().into(),
            before_chars: existing.chars().count(),
            after_chars: merge.text.chars().count(),
            backed_up: backed,
        });
    }
    if any_change && !dry_run && write_backups && backup_dir.is_dir() {
        rep.backup_dir = Some(backup_dir.display().to_string());
    }

    // Always-on core block + machine index for the rule router. The full SOUL above stays the
    // source of truth; the router reads these two files.
    match crate::route::build_index(ctx) {
        Ok(index) => {
            let core = crate::route::core_block(&index);
            let core_path = ctx.core_rules_path();
            rep.core_path = Some(core_path.display().to_string());
            rep.core_chars = core.chars().count();
            rep.core_rules = index.core().count();
            rep.index_path = Some(ctx.rules_index_path().display().to_string());
            rep.index_rules = index.rules.len();
            if !dry_run {
                if let Err(e) = write_atomic(&core_path, &(core + "\n"), 0o644) {
                    rep.errors
                        .push(format!("write {}: {e}", core_path.display()));
                }
                let text = match serde_json::to_string_pretty(&index) {
                    Ok(t) => t + "\n",
                    Err(e) => {
                        rep.errors.push(format!("serialize rules index: {e}"));
                        String::new()
                    }
                };
                if !text.is_empty() {
                    let idx_path = ctx.rules_index_path();
                    if let Err(e) = write_atomic(&idx_path, &text, 0o644) {
                        rep.errors
                            .push(format!("write {}: {e}", idx_path.display()));
                    }
                }
            }
        }
        Err(e) => rep.errors.push(format!("rules index: {e}")),
    }
    Ok(rep)
}

/// Drift report for `check`.
#[derive(Debug, Clone, Serialize, Default)]
pub struct CheckReport {
    pub in_sync: bool,
    pub assets: DriftItem,
    pub root: DriftItem,
    pub profiles: Vec<DriftItem>,
    pub profiles_in_sync: usize,
    pub profiles_drifted: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DriftItem {
    pub name: String,
    pub path: String,
    pub in_sync: bool,
    pub detail: String,
}

/// Compare modules → assets → root → every profile SOUL.
pub fn check(ctx: &Ctx) -> Result<CheckReport> {
    let (fixed, auto) = modules::load_all(ctx)?;
    let built = modules::render(&fixed, &auto)?;
    let mut rep = CheckReport::default();
    // assets
    let assets_text = fs::read_to_string(ctx.assets_soul())
        .unwrap_or_default()
        .replace("\r\n", "\n");
    let assets_ok = assets_text == built.text;
    rep.assets = DriftItem {
        name: "assets/SOUL.md".into(),
        path: ctx.assets_soul().display().to_string(),
        in_sync: assets_ok,
        detail: if assets_ok {
            "built from modules".into()
        } else {
            format!(
                "assets {} chars vs modules built {} chars — run `hermes-rules build`",
                assets_text.chars().count(),
                built.chars()
            )
        },
    };
    // root
    let root_path = ctx.root_soul();
    let root_existing = fs::read_to_string(&root_path).unwrap_or_default();
    let root_expected = merge_root(&built.text, &root_existing);
    let root_ok = root_existing == root_expected && !root_existing.is_empty();
    rep.root = DriftItem {
        name: "default".into(),
        path: root_path.display().to_string(),
        in_sync: root_ok,
        detail: if root_ok {
            "in sync".into()
        } else if root_existing.is_empty() {
            "missing SOUL.md — run `hermes-rules deploy`".into()
        } else {
            format!(
                "deployed {} chars, expected {} after merge — run `hermes-rules deploy`",
                root_existing.chars().count(),
                root_expected.chars().count()
            )
        },
    };
    // profiles
    for pd in profile_dirs(&ctx.profiles_dir()) {
        let name = pd
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let soul_path = pd.join("SOUL.md");
        let existing = fs::read_to_string(&soul_path).unwrap_or_default();
        let expected = merge_profile(&built.text, &existing)
            .map(|m| m.text)
            .unwrap_or_default();
        let ok = existing == expected && !existing.is_empty();
        rep.profiles.push(DriftItem {
            name,
            path: soul_path.display().to_string(),
            in_sync: ok,
            detail: if ok {
                "in sync".into()
            } else if existing.is_empty() {
                "missing SOUL.md".into()
            } else {
                "stale — run `hermes-rules deploy`".into()
            },
        });
    }
    rep.profiles_in_sync = rep.profiles.iter().filter(|p| p.in_sync).count();
    rep.profiles_drifted = rep.profiles.len() - rep.profiles_in_sync;
    rep.in_sync = rep.assets.in_sync && rep.root.in_sync && rep.profiles_drifted == 0;
    Ok(rep)
}
