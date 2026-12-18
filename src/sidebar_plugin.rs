//! Stock asset: the Hermes **Sidebar** plugin — every Hermes screen in the left sidebar
//! (built-in desktop views + installed plugin pages, grouped Workspace / Tools / System).
//!
//! Two halves, installed into two different homes on purpose:
//!
//! * agent half  -> `<home>/plugins/sidebar/` (`plugin.yaml`, `__init__.py`, `dashboard/`
//!   with `GET /api/plugins/sidebar/items`), enabled in `plugins.enabled`;
//! * desktop half -> `<home>/desktop-plugins/sidebar/plugin.js` as a **standalone** desktop
//!   plugin: no `.hermes-package.json` marker and NO `plugins/sidebar/desktop/` copy.
//!
//! Why not the unified-package layout (`plugins/sidebar/desktop/plugin.js`)? The Hermes
//! desktop reconcile pass (`apps/desktop/electron/desktop-plugins-root.ts`) sees a
//! `desktop/plugin.js` under `plugins/<name>/`, copies it into `desktop-plugins/<name>/`
//! and stamps `.hermes-package.json`. `readFolderIdentity()` in
//! `apps/desktop/src/contrib/runtime-loader.ts` maps that marker to `defaultEnabled: false`
//! (a unified package's desktop half ships opt-in), so the sidebar loaded but stayed
//! disabled until the user toggled it in Settings → Capabilities → Plugins. Removing the
//! marker is not enough while the `desktop/` source exists: every reconcile re-stamps it.
//! Installing the desktop half as a standalone plugin keeps it default-enabled.
//!
//! `sidebar install` is idempotent: identical files are left alone, a stale marker and a
//! stale `plugins/sidebar/desktop/` source are archived (never deleted), and `sidebar` is
//! appended to `plugins.enabled` only when missing.

use std::fs;
use std::path::Path;

use serde::Serialize;
use serde_yaml::Value;

use crate::util::Step;

pub const PLUGIN_NAME: &str = "sidebar";
/// Marker Electron writes beside a unified package's desktop half (opt-in posture).
pub const MARKER: &str = ".hermes-package.json";

/// Agent half files, relative to `<home>/plugins/sidebar/`.
pub const AGENT_FILES: &[(&str, &str)] = &[
    ("plugin.yaml", include_str!("../assets/sidebar/plugin.yaml")),
    ("__init__.py", include_str!("../assets/sidebar/__init__.py")),
    (
        "dashboard/manifest.json",
        include_str!("../assets/sidebar/dashboard/manifest.json"),
    ),
    (
        "dashboard/plugin_api.py",
        include_str!("../assets/sidebar/dashboard/plugin_api.py"),
    ),
    (
        "dashboard/test_plugin_api.py",
        include_str!("../assets/sidebar/dashboard/test_plugin_api.py"),
    ),
];

/// Desktop half: one standalone ESM plugin file for `<home>/desktop-plugins/sidebar/plugin.js`.
pub const DESKTOP_JS: &str = include_str!("../assets/sidebar/desktop-plugin.js");

#[derive(Default, Clone, Debug, Serialize)]
pub struct FileReport {
    pub dry_run: bool,
    pub written: Vec<String>,
    pub unchanged: usize,
    pub archived: Vec<String>,
}

#[derive(Default, Clone, Debug, Serialize)]
pub struct ConfigReport {
    pub home: String,
    pub config: String,
    pub state: String,
}

#[derive(Default, Clone, Debug, Serialize)]
pub struct SidebarReport {
    pub dry_run: bool,
    pub files: FileReport,
    pub configs: Vec<ConfigReport>,
    pub errors: Vec<String>,
}

impl SidebarReport {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

fn write_if_changed(path: &Path, body: &str, dry_run: bool) -> Result<bool, String> {
    if let Ok(existing) = fs::read_to_string(path) {
        if existing == body {
            return Ok(false);
        }
    }
    if dry_run {
        return Ok(true);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    fs::write(path, body).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(true)
}

/// `plugins.enabled` as a list, when `config.yaml` text parses and the key is a sequence.
fn enabled_list(cfg: &Value) -> Result<Option<Vec<String>>, String> {
    let Some(plugins) = cfg.get("plugins") else {
        return Ok(None);
    };
    if plugins.is_null() {
        return Ok(None);
    }
    let Some(map) = plugins.as_mapping() else {
        return Err("`plugins` is not a mapping".to_string());
    };
    let Some(enabled) = map.get(Value::String("enabled".to_string())) else {
        return Ok(None);
    };
    if enabled.is_null() {
        return Ok(None);
    }
    let Some(seq) = enabled.as_sequence() else {
        return Err("`plugins.enabled` is not a list".to_string());
    };
    Ok(Some(
        seq.iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
    ))
}

fn config_has_enabled(cfg: &Value, plugin: &str) -> Result<bool, String> {
    Ok(enabled_list(cfg)?
        .map(|list| list.iter().any(|k| k == plugin))
        .unwrap_or(false))
}

fn leading_ws(line: &str) -> &str {
    let n = line
        .char_indices()
        .take_while(|(_, c)| *c == ' ' || *c == '\t')
        .count();
    &line[..n]
}

/// Append `plugins.enabled: - <plugin>` to a Hermes `config.yaml` body, keeping every other
/// line (comments, order, inline values) intact. `Ok(None)` when already present.
pub fn add_to_enabled_list(text: &str, plugin: &str) -> Result<Option<String>, String> {
    let parsed: Value = serde_yaml::from_str(text).map_err(|e| format!("parse config: {e}"))?;
    if parsed.as_mapping().is_none() && !parsed.is_null() {
        return Err("config.yaml is not a mapping".to_string());
    }
    if config_has_enabled(&parsed, plugin)? {
        return Ok(None);
    }
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    let trailing_newline = text.ends_with('\n') || text.is_empty();

    let header = lines.iter().position(|l| {
        !l.starts_with(' ') && !l.starts_with('\t') && l.trim_end().starts_with("plugins:")
    });

    let updated = match header {
        None => {
            if !lines.is_empty() && !lines.last().map(|l| l.trim().is_empty()).unwrap_or(true) {
                lines.push(String::new());
            }
            lines.push("plugins:".to_string());
            lines.push("  enabled:".to_string());
            lines.push(format!("    - {plugin}"));
            lines.join("\n")
        }
        Some(i) => {
            let rest = lines[i].trim_start().trim_start_matches("plugins:").trim();
            if !rest.is_empty() {
                return Err("`plugins` is a flow/inline mapping; add the entry by hand".to_string());
            }
            // Section block ends at the next top-level non-blank line.
            let mut end = i + 1;
            while end < lines.len() {
                let l = &lines[end];
                if l.trim().is_empty() {
                    end += 1;
                    continue;
                }
                if !l.starts_with(' ') && !l.starts_with('\t') {
                    break;
                }
                end += 1;
            }
            let enabled_idx = (i + 1..end).find(|&j| {
                let t = lines[j].trim_start();
                t == "enabled:" || t.starts_with("enabled: ")
            });
            match enabled_idx {
                Some(j) => {
                    let indent = leading_ws(&lines[j]).to_string();
                    let after = lines[j]
                        .trim_start()
                        .trim_start_matches("enabled:")
                        .trim()
                        .to_string();
                    if after.starts_with('[') {
                        // Flow list (including `enabled: []`): rebuild as a block list.
                        let mut items: Vec<String> = enabled_list(&parsed)?.unwrap_or_default();
                        items.push(plugin.to_string());
                        let item_indent = format!("{indent}  ");
                        let mut block = vec![format!("{indent}enabled:")];
                        for it in &items {
                            block.push(format!("{item_indent}- {it}"));
                        }
                        lines.splice(j..=j, block);
                        lines.join("\n")
                    } else if !after.is_empty() {
                        return Err(format!(
                            "`plugins.enabled` has an inline value ({after}); add `{plugin}` by hand"
                        ));
                    } else {
                        // Block list: find its item run and its indentation style.
                        let mut k = j + 1;
                        let mut last_item: Option<usize> = None;
                        let mut item_indent = format!("{indent}  ");
                        while k < end {
                            let t = lines[k].trim_start();
                            if t.is_empty() {
                                break;
                            }
                            if t == "-" || t.starts_with("- ") {
                                if last_item.is_none() {
                                    item_indent = leading_ws(&lines[k]).to_string();
                                }
                                last_item = Some(k);
                                k += 1;
                                continue;
                            }
                            break;
                        }
                        let at = last_item.map(|x| x + 1).unwrap_or(j + 1);
                        lines.insert(at, format!("{item_indent}- {plugin}"));
                        lines.join("\n")
                    }
                }
                None => {
                    // `plugins:` exists but has no `enabled:` key.
                    let child_indent = (i + 1..end)
                        .map(|j| lines[j].as_str())
                        .find(|l| !l.trim().is_empty())
                        .map(|l| leading_ws(l).to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "  ".to_string());
                    lines.insert(i + 1, format!("{child_indent}enabled:"));
                    lines.insert(i + 2, format!("{child_indent}  - {plugin}"));
                    lines.join("\n")
                }
            }
        }
    };

    let mut out = updated;
    if trailing_newline && !out.ends_with('\n') {
        out.push('\n');
    }
    // Verify the edit against the YAML parser before handing it back.
    let check: Value = serde_yaml::from_str(&out).map_err(|e| format!("edited config: {e}"))?;
    if !config_has_enabled(&check, plugin)? {
        return Err("edited config does not list the plugin".to_string());
    }
    Ok(Some(out))
}

/// Whether `config.yaml` lists `plugins.enabled: - <plugin>`.
pub fn plugin_enabled_in_config(config_path: &Path, plugin: &str) -> bool {
    let Ok(text) = fs::read_to_string(config_path) else {
        return false;
    };
    let Ok(cfg) = serde_yaml::from_str::<Value>(&text) else {
        return false;
    };
    config_has_enabled(&cfg, plugin).unwrap_or(false)
}

/// Install both halves into one Hermes home and archive the opt-in leftovers.
pub fn install_files(
    hermes_home: &Path,
    attic: &Path,
    dry_run: bool,
) -> Result<FileReport, String> {
    let mut rep = FileReport {
        dry_run,
        ..Default::default()
    };
    let plugins_dir = hermes_home.join("plugins").join(PLUGIN_NAME);
    for (rel, body) in AGENT_FILES {
        let path = plugins_dir.join(rel);
        if write_if_changed(&path, body, dry_run)? {
            rep.written.push(path.display().to_string());
        } else {
            rep.unchanged += 1;
        }
    }
    let desktop_dir = hermes_home.join("desktop-plugins").join(PLUGIN_NAME);
    let desktop_path = desktop_dir.join("plugin.js");
    if write_if_changed(&desktop_path, DESKTOP_JS, dry_run)? {
        rep.written.push(desktop_path.display().to_string());
    } else {
        rep.unchanged += 1;
    }

    let ts = crate::util::now_ts();
    // A marker flips the plugin to opt-in (`defaultEnabled: false`). Archive it.
    let marker = desktop_dir.join(MARKER);
    if marker.exists() {
        if dry_run {
            rep.archived
                .push(format!("{} (would archive)", marker.display()));
        } else {
            let dest = crate::util::archive_path(
                attic,
                &format!("sidebar-{ts}"),
                &marker,
                "desktop-half-marker.json",
            )
            .map_err(|e| format!("archive {}: {e}", marker.display()))?;
            let _ = fs::remove_file(&marker);
            rep.archived.push(format!(
                "{} -> {}",
                marker.display(),
                dest.map(|d| d.display().to_string())
                    .unwrap_or_else(|| "archived".to_string())
            ));
        }
    }
    // The unified-package desktop half under `plugins/` is what the desktop reconcile reads
    // and re-stamps: archive it so the standalone plugin stays enabled by default.
    let desktop_half = plugins_dir.join("desktop");
    if desktop_half.exists() {
        if dry_run {
            rep.archived
                .push(format!("{} (would archive)", desktop_half.display()));
        } else {
            let dest = crate::util::archive_path(
                attic,
                &format!("sidebar-{ts}"),
                &desktop_half,
                "plugins-sidebar-desktop",
            )
            .map_err(|e| format!("archive {}: {e}", desktop_half.display()))?;
            rep.archived.push(format!(
                "{} -> {}",
                desktop_half.display(),
                dest.map(|d| d.display().to_string())
                    .unwrap_or_else(|| "archived".to_string())
            ));
        }
    }
    Ok(rep)
}

/// Install both halves + add `sidebar` to `plugins.enabled` in the root config and every
/// profile config that has one. Idempotent.
pub fn run(hermes_root: &Path, attic: &Path, dry_run: bool) -> SidebarReport {
    let mut report = SidebarReport {
        dry_run,
        ..Default::default()
    };
    match install_files(hermes_root, attic, dry_run) {
        Ok(f) => report.files = f,
        Err(e) => report.errors.push(e),
    }
    let homes = match crate::littlebit_wire::target_homes(hermes_root, None, true) {
        Ok(h) => h,
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    };
    for (name, home) in homes {
        let config = home.join("config.yaml");
        let mut cr = ConfigReport {
            home: name,
            config: config.display().to_string(),
            state: String::new(),
        };
        if !config.is_file() {
            cr.state = "no config.yaml (skipped)".to_string();
            report.configs.push(cr);
            continue;
        }
        let text = match fs::read_to_string(&config) {
            Ok(t) => t,
            Err(e) => {
                report.errors.push(format!("{}: {e}", config.display()));
                cr.state = "read failed".to_string();
                report.configs.push(cr);
                continue;
            }
        };
        match add_to_enabled_list(&text, PLUGIN_NAME) {
            Ok(None) => cr.state = "already enabled".to_string(),
            Ok(Some(new_text)) => {
                if !dry_run {
                    if let Err(e) = fs::write(&config, new_text) {
                        report.errors.push(format!("{}: {e}", config.display()));
                        cr.state = "write failed".to_string();
                        report.configs.push(cr);
                        continue;
                    }
                }
                cr.state = if dry_run {
                    "would enable".to_string()
                } else {
                    "enabled".to_string()
                };
            }
            Err(e) => {
                report.errors.push(format!("{}: {e}", config.display()));
                cr.state = format!("failed: {e}");
            }
        }
        report.configs.push(cr);
    }
    report
}

pub fn format_report(rep: &SidebarReport) -> String {
    let mut lines = vec![format!(
        "sidebar {} ({})",
        if rep.dry_run { "plan" } else { "installed" },
        if rep.ok() { "ok" } else { "failed" }
    )];
    lines.push(format!(
        "  files: {} written, {} unchanged",
        rep.files.written.len(),
        rep.files.unchanged
    ));
    for a in &rep.files.archived {
        lines.push(format!("  archived: {a}"));
    }
    for c in &rep.configs {
        lines.push(format!("  {}  {}  {}", c.home, c.state, c.config));
    }
    for e in &rep.errors {
        lines.push(format!("  error: {e}"));
    }
    lines.join("\n")
}

/// Summary line for the setup step.
pub fn setup_step(rep: &SidebarReport) -> Step {
    let mut parts = vec![format!(
        "{} file(s) written, {} unchanged",
        rep.files.written.len(),
        rep.files.unchanged
    )];
    if !rep.files.archived.is_empty() {
        parts.push(format!("{} archived", rep.files.archived.len()));
    }
    let enabled = rep
        .configs
        .iter()
        .filter(|c| c.state == "enabled" || c.state == "would enable")
        .count();
    let already = rep
        .configs
        .iter()
        .filter(|c| c.state == "already enabled")
        .count();
    parts.push(format!(
        "plugins.enabled: {enabled} updated, {already} already enabled"
    ));
    if !rep.errors.is_empty() {
        parts.push(format!("errors: {}", rep.errors.join("; ")));
    }
    Step::new("sidebar", rep.ok(), parts.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "pk-sidebar-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    const ROOT_STYLE: &str = "\
model:
  default: sonnet
plugins:
  enabled:
    - agent-checkpoint
    - rtk-rewrite
  disabled: []
  auto_apply: false
display:
  skin: hermes-purple
";

    const PROFILE_STYLE: &str = "\
plugins:
  enabled:
  - google
  - sidebar
  disabled: []
telemetry:
  shared_metrics:
    enabled: false
";

    #[test]
    fn appends_into_four_space_block_list() {
        let out = add_to_enabled_list(ROOT_STYLE, "sidebar").unwrap().unwrap();
        assert!(out.contains("    - rtk-rewrite\n    - sidebar\n  disabled: []"));
        assert!(out.contains("display:\n  skin: hermes-purple\n"));
        let cfg: Value = serde_yaml::from_str(&out).unwrap();
        assert_eq!(
            enabled_list(&cfg).unwrap().unwrap(),
            vec![
                "agent-checkpoint".to_string(),
                "rtk-rewrite".to_string(),
                "sidebar".to_string()
            ]
        );
    }

    #[test]
    fn appends_into_two_space_block_list() {
        let text = PROFILE_STYLE.replace("  - sidebar\n", "");
        let out = add_to_enabled_list(&text, "sidebar").unwrap().unwrap();
        assert!(out.contains("  enabled:\n  - google\n  - sidebar\n  disabled: []"));
        let cfg: Value = serde_yaml::from_str(&out).unwrap();
        assert!(config_has_enabled(&cfg, "sidebar").unwrap());
    }

    #[test]
    fn already_present_is_a_noop() {
        let out = add_to_enabled_list(PROFILE_STYLE, "sidebar").unwrap();
        assert!(out.is_none());
    }

    #[test]
    fn creates_plugins_section_when_missing() {
        let text = "model:\n  default: sonnet\n";
        let out = add_to_enabled_list(text, "sidebar").unwrap().unwrap();
        let cfg: Value = serde_yaml::from_str(&out).unwrap();
        assert_eq!(
            enabled_list(&cfg).unwrap().unwrap(),
            vec!["sidebar".to_string()]
        );
        assert!(out.contains("model:\n  default: sonnet"));
    }

    #[test]
    fn creates_enabled_under_existing_plugins_section() {
        let text = "plugins:\n  disabled: []\n  auto_apply: false\n";
        let out = add_to_enabled_list(text, "sidebar").unwrap().unwrap();
        let cfg: Value = serde_yaml::from_str(&out).unwrap();
        assert!(config_has_enabled(&cfg, "sidebar").unwrap());
        assert!(out.contains("disabled: []"));
        assert!(out.contains("auto_apply: false"));
    }

    #[test]
    fn expands_flow_empty_list() {
        let text = "plugins:\n  enabled: []\n  disabled: []\n";
        let out = add_to_enabled_list(text, "sidebar").unwrap().unwrap();
        assert!(out.contains("  enabled:\n    - sidebar\n"));
        let cfg: Value = serde_yaml::from_str(&out).unwrap();
        assert!(config_has_enabled(&cfg, "sidebar").unwrap());
    }

    #[test]
    fn expands_nonempty_flow_list_keeping_items() {
        let text = "plugins:\n  enabled: [google, qqbot]\n";
        let out = add_to_enabled_list(text, "sidebar").unwrap().unwrap();
        let cfg: Value = serde_yaml::from_str(&out).unwrap();
        assert_eq!(
            enabled_list(&cfg).unwrap().unwrap(),
            vec![
                "google".to_string(),
                "qqbot".to_string(),
                "sidebar".to_string()
            ]
        );
    }

    #[test]
    fn rejects_non_list_enabled() {
        let text = "plugins:\n  enabled: nope\n";
        assert!(add_to_enabled_list(text, "sidebar").is_err());
    }

    #[test]
    fn install_files_is_idempotent_and_archives_opt_in_leftovers() {
        let root = tmp("install");
        let attic = tmp("attic");
        // Leftovers from the unified-package layout.
        let desktop_dir = root.join("desktop-plugins/sidebar");
        fs::create_dir_all(&desktop_dir).unwrap();
        fs::write(
            desktop_dir.join(MARKER),
            r#"{"package":"sidebar","source":"x"}"#,
        )
        .unwrap();
        let half = root.join("plugins/sidebar/desktop");
        fs::create_dir_all(&half).unwrap();
        fs::write(half.join("plugin.js"), "export default {}").unwrap();

        let first = install_files(&root, &attic, false).unwrap();
        assert_eq!(first.written.len(), AGENT_FILES.len() + 1);
        assert_eq!(first.unchanged, 0);
        assert_eq!(first.archived.len(), 2);
        assert!(root.join("plugins/sidebar/plugin.yaml").is_file());
        assert!(root
            .join("plugins/sidebar/dashboard/plugin_api.py")
            .is_file());
        assert_eq!(
            fs::read_to_string(root.join("desktop-plugins/sidebar/plugin.js")).unwrap(),
            DESKTOP_JS
        );
        // No marker, no unified desktop half: the desktop plugin is default-enabled.
        assert!(!desktop_dir.join(MARKER).exists());
        assert!(!half.exists());
        assert!(!root.join("plugins/sidebar/desktop/plugin.js").exists());
        let _ = fs::remove_dir_all(&attic);

        let second = install_files(&root, &attic, false).unwrap();
        assert!(second.written.is_empty());
        assert_eq!(second.unchanged, AGENT_FILES.len() + 1);
        assert!(second.archived.is_empty());
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&attic);
    }

    #[test]
    fn run_enables_root_and_every_profile_idempotently() {
        let root = tmp("run");
        let attic = tmp("attic-run");
        fs::write(root.join("config.yaml"), ROOT_STYLE).unwrap();
        fs::create_dir_all(root.join("profiles/demo")).unwrap();
        fs::write(
            root.join("profiles/demo/config.yaml"),
            PROFILE_STYLE.replace("  - sidebar\n", ""),
        )
        .unwrap();
        fs::create_dir_all(root.join("profiles/beta")).unwrap();
        fs::write(root.join("profiles/beta/config.yaml"), "model: {}\n").unwrap();

        let rep = run(&root, &attic, false);
        assert!(rep.ok(), "{:?}", rep.errors);
        assert!(plugin_enabled_in_config(
            &root.join("config.yaml"),
            "sidebar"
        ));
        assert!(plugin_enabled_in_config(
            &root.join("profiles/demo/config.yaml"),
            "sidebar"
        ));
        assert!(plugin_enabled_in_config(
            &root.join("profiles/beta/config.yaml"),
            "sidebar"
        ));
        assert!(rep.configs.iter().all(|c| c.state == "enabled"));

        let again = run(&root, &attic, false);
        assert!(again.ok());
        assert!(again.configs.iter().all(|c| c.state == "already enabled"));
        assert!(again.files.written.is_empty());
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&attic);
    }

    #[test]
    fn dry_run_writes_nothing() {
        let root = tmp("dry");
        let attic = tmp("dry-attic");
        fs::write(root.join("config.yaml"), ROOT_STYLE).unwrap();
        let rep = run(&root, &attic, true);
        assert!(rep.ok());
        assert!(!root.join("plugins/sidebar/plugin.yaml").exists());
        assert!(!root.join("desktop-plugins/sidebar/plugin.js").exists());
        assert!(!plugin_enabled_in_config(
            &root.join("config.yaml"),
            "sidebar"
        ));
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&attic);
    }
}
