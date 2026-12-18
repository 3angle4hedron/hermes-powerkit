//! Install the bundled black-purple Hermes theme into profiles without overriding a user's
//! chosen theme.
//!
//! `themes install [--profile NAME | --all] [--dry-run] [--json]` copies the stock skin and
//! dashboard theme into `<profile-home>/skins/` and `<profile-home>/dashboard-themes/`, then
//! sets `display.skin` and `dashboard.theme` to `hermes-purple` only when the value is missing,
//! empty or `default`. Any other value is left alone.

use std::fs;
use std::path::Path;

use serde::Serialize;
use serde_yaml::Value;

use crate::littlebit_wire::target_homes;

pub const THEME_NAME: &str = "hermes-purple";
pub const SKIN_YAML: &str = include_str!("../assets/themes/hermes-purple/skin.yaml");
pub const DASHBOARD_YAML: &str = include_str!("../assets/themes/hermes-purple/dashboard.yaml");

#[derive(Default, Clone, Debug)]
pub struct ThemeOpts {
    pub profile: Option<String>,
    pub all: bool,
    pub dry_run: bool,
}

#[derive(Default, Clone, Debug, Serialize)]
pub struct ThemeProfile {
    pub name: String,
    pub home: String,
    pub skin: String,
    pub dashboard: String,
    pub config: String,
    pub ok: bool,
}

#[derive(Default, Clone, Debug, Serialize)]
pub struct ThemeReport {
    pub dry_run: bool,
    pub profiles: Vec<ThemeProfile>,
    pub errors: Vec<String>,
}

impl ThemeReport {
    pub fn ok(&self) -> bool {
        self.errors.is_empty() && self.profiles.iter().all(|p| p.ok)
    }
}

fn leaf_value(cfg: &Value, section: &str, key: &str) -> Option<String> {
    let sec = cfg.as_mapping()?.get(Value::String(section.to_string()))?;
    let val = sec.as_mapping()?.get(Value::String(key.to_string()))?;
    match val {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(format!("{other:?}")),
    }
}

/// A value may be replaced when it is missing, empty, or the stock word `default`.
fn should_set(existing: Option<&str>) -> bool {
    match existing {
        None => true,
        Some(v) => {
            let t = v.trim();
            t.is_empty() || t.eq_ignore_ascii_case("default")
        }
    }
}

fn is_top_level(line: &str) -> bool {
    !line.is_empty() && !line.starts_with(' ') && !line.starts_with('\t')
}

/// Replace or insert `<section>.<key>` in a YAML document while keeping the rest of the text
/// (including comments and ordering) intact.
pub fn set_section_scalar(text: &str, section: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    let header = format!("{section}:");
    let header_index = lines.iter().position(|l| {
        is_top_level(l) && {
            let t = l.trim_end();
            t == header || t.starts_with(&format!("{header} "))
        }
    });
    let key_prefix = format!("{key}:");
    let new_line = |indent: &str| format!("{indent}{key}: {value}");

    if let Some(i) = header_index {
        // Section block ends at the next top-level non-blank line (or EOF).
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
        let mut found = None;
        let mut indent = String::from("  ");
        for (j, l) in lines.iter().enumerate().take(end).skip(i + 1) {
            if l.starts_with(' ') || l.starts_with('\t') {
                let lead: String = l.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
                if indent == "  " && !lead.is_empty() {
                    indent = lead.clone();
                }
                let t = l.trim_start();
                if t == key_prefix || t.starts_with(&format!("{key_prefix} ")) {
                    found = Some((j, lead));
                    break;
                }
            }
        }
        if let Some((j, lead)) = found {
            lines[j] = new_line(&lead);
        } else {
            // Insert right after the header so the key sits at the top of the section.
            lines.insert(i + 1, new_line(&indent));
        }
    } else {
        if !lines.is_empty() && lines.last().map(|l| !l.is_empty()).unwrap_or(false) {
            lines.push(String::new());
        }
        lines.push(header);
        lines.push(new_line("  "));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn install_file(src: &str, dest: &Path, dry_run: bool) -> Result<String, String> {
    if dest.is_file() {
        if let Ok(existing) = fs::read_to_string(dest) {
            if existing == src {
                return Ok(format!("{}: present", dest.display()));
            }
        }
    }
    if dry_run {
        return Ok(format!("{}: would write", dest.display()));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    fs::write(dest, src).map_err(|e| format!("write {}: {e}", dest.display()))?;
    Ok(format!("{}: wrote", dest.display()))
}

fn install_config(config_path: &Path, dry_run: bool) -> Result<(String, Vec<String>), String> {
    let original = fs::read_to_string(config_path).unwrap_or_default();
    let cfg: Value = if original.trim().is_empty() {
        Value::Mapping(serde_yaml::Mapping::new())
    } else {
        serde_yaml::from_str(&original)
            .map_err(|e| format!("parse {}: {e}", config_path.display()))?
    };
    let mut text = original.clone();
    let mut actions: Vec<String> = Vec::new();

    for (section, key, dotted) in [
        ("display", "skin", "display.skin"),
        ("dashboard", "theme", "dashboard.theme"),
    ] {
        let existing = leaf_value(&cfg, section, key);
        if !should_set(existing.as_deref()) {
            actions.push(format!("{dotted}: kept {}", existing.unwrap_or_default()));
            continue;
        }
        if existing.as_deref() == Some(THEME_NAME) {
            actions.push(format!("{dotted}: already {THEME_NAME}"));
            continue;
        }
        if dry_run {
            actions.push(format!("{dotted}: would set {THEME_NAME}"));
            continue;
        }
        text = set_section_scalar(&text, section, key, THEME_NAME);
        actions.push(format!("{dotted}: set {THEME_NAME}"));
    }

    if !dry_run && text != original {
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
        fs::write(config_path, &text)
            .map_err(|e| format!("write {}: {e}", config_path.display()))?;
    }
    Ok((
        if dry_run {
            "config planned".to_string()
        } else if text == original {
            "config unchanged".to_string()
        } else {
            "config updated".to_string()
        },
        actions,
    ))
}

/// Run the install across the resolved profile homes.
pub fn run(hermes_root: &Path, opts: &ThemeOpts) -> ThemeReport {
    let mut report = ThemeReport {
        dry_run: opts.dry_run,
        ..Default::default()
    };
    let homes = match target_homes(hermes_root, opts.profile.as_deref(), opts.all) {
        Ok(h) => h,
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    };
    for (name, home) in homes {
        let skin_path = home.join("skins").join(format!("{THEME_NAME}.yaml"));
        let dashboard_path = home
            .join("dashboard-themes")
            .join(format!("{THEME_NAME}.yaml"));
        let config_path = home.join("config.yaml");
        let mut prof = ThemeProfile {
            name: name.clone(),
            home: home.display().to_string(),
            ..Default::default()
        };
        let skin_res = install_file(SKIN_YAML, &skin_path, opts.dry_run);
        let dash_res = install_file(DASHBOARD_YAML, &dashboard_path, opts.dry_run);
        match (skin_res, dash_res) {
            (Ok(s), Ok(d)) => {
                prof.skin = if opts.dry_run {
                    "would write".to_string()
                } else if s.ends_with("present") {
                    "present".to_string()
                } else {
                    "wrote".to_string()
                };
                prof.dashboard = if opts.dry_run {
                    "would write".to_string()
                } else if d.ends_with("present") {
                    "present".to_string()
                } else {
                    "wrote".to_string()
                };
                match install_config(&config_path, opts.dry_run) {
                    Ok((cfg_state, actions)) => {
                        prof.config = format!("{cfg_state} ({})", actions.join("; "));
                        prof.ok = true;
                    }
                    Err(e) => {
                        prof.config = e.clone();
                        report.errors.push(format!("{name}: {e}"));
                    }
                }
            }
            (s, d) => {
                for r in [s, d] {
                    if let Err(e) = r {
                        report.errors.push(format!("{name}: {e}"));
                    }
                }
            }
        }
        report.profiles.push(prof);
    }
    report
}

pub fn format_report(rep: &ThemeReport) -> String {
    let mut lines = vec![format!(
        "themes {} ({})",
        if rep.dry_run { "plan" } else { "installed" },
        if rep.ok() { "ok" } else { "failed" }
    )];
    for p in &rep.profiles {
        lines.push(format!(
            "  {}  skin={}  dashboard={}  {}",
            p.name, p.skin, p.dashboard, p.config
        ));
    }
    for e in &rep.errors {
        lines.push(format!("  error: {e}"));
    }
    lines.join("\n")
}

/// Summary line for the setup step.
pub fn setup_step(rep: &ThemeReport) -> crate::util::Step {
    let detail = rep
        .profiles
        .iter()
        .map(|p| format!("{}: skin={}, dashboard={}", p.name, p.skin, p.dashboard))
        .collect::<Vec<_>>()
        .join("; ");
    crate::util::Step::new("themes", rep.ok(), detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "pk-themes-{tag}-{}-{}",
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
    fn set_section_scalar_preserves_other_keys_and_comments() {
        let text = "# top comment\nmodel:\n  default: x\n\ndisplay:\n  # keep me\n  skin: default\n  other: 1\n\ndashboard:\n  theme: \"\"\n";
        let out = set_section_scalar(text, "display", "skin", "hermes-purple");
        assert!(out.contains("model:\n  default: x"));
        assert!(out.contains("# keep me"));
        assert!(out.contains("skin: hermes-purple"));
        assert!(out.contains("other: 1"));
        let out2 = set_section_scalar(&out, "dashboard", "theme", "hermes-purple");
        assert!(out2.contains("theme: hermes-purple"));
        let parsed: Value = serde_yaml::from_str(&out2).unwrap();
        assert_eq!(
            leaf_value(&parsed, "display", "skin").as_deref(),
            Some("hermes-purple")
        );
        assert_eq!(
            leaf_value(&parsed, "dashboard", "theme").as_deref(),
            Some("hermes-purple")
        );
    }

    #[test]
    fn set_section_scalar_adds_missing_section() {
        let out = set_section_scalar("model:\n  default: x\n", "display", "skin", "hermes-purple");
        let parsed: Value = serde_yaml::from_str(&out).unwrap();
        assert_eq!(
            leaf_value(&parsed, "display", "skin").as_deref(),
            Some("hermes-purple")
        );
    }

    #[test]
    fn install_copies_both_files_and_sets_only_unset_or_default() {
        let root = tmp("install");
        let hermes = root.join("hermes");
        fs::create_dir_all(hermes.join("profiles/custom")).unwrap();
        fs::create_dir_all(hermes.join("profiles/stock")).unwrap();
        fs::write(
            hermes.join("config.yaml"),
            "model:\n  default: x\ndisplay:\n  skin: default\ndashboard:\n  theme:\n",
        )
        .unwrap();
        fs::write(
            hermes.join("profiles/custom/config.yaml"),
            "display:\n  skin: dracula\ndashboard:\n  theme: default\n",
        )
        .unwrap();
        fs::write(
            hermes.join("profiles/stock/config.yaml"),
            "display:\n  skin: \"\"\n",
        )
        .unwrap();
        // A SOUL-only profile still gets treated as a profile target.
        fs::write(hermes.join("profiles/stock/SOUL.md"), "soul\n").unwrap();

        let rep = run(
            &hermes,
            &ThemeOpts {
                profile: None,
                all: true,
                dry_run: false,
            },
        );
        assert!(rep.ok(), "{rep:?}");
        assert_eq!(rep.profiles.len(), 3);
        assert!(hermes.join("skins/hermes-purple.yaml").is_file());
        assert!(hermes.join("dashboard-themes/hermes-purple.yaml").is_file());
        assert_eq!(
            fs::read_to_string(hermes.join("skins/hermes-purple.yaml")).unwrap(),
            SKIN_YAML
        );
        let cfg: Value =
            serde_yaml::from_str(&fs::read_to_string(hermes.join("config.yaml")).unwrap()).unwrap();
        assert_eq!(
            leaf_value(&cfg, "display", "skin").as_deref(),
            Some("hermes-purple")
        );
        assert_eq!(
            leaf_value(&cfg, "dashboard", "theme").as_deref(),
            Some("hermes-purple")
        );

        let custom: Value = serde_yaml::from_str(
            &fs::read_to_string(hermes.join("profiles/custom/config.yaml")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            leaf_value(&custom, "display", "skin").as_deref(),
            Some("dracula")
        );
        assert_eq!(
            leaf_value(&custom, "dashboard", "theme").as_deref(),
            Some("hermes-purple")
        );
        assert!(hermes
            .join("profiles/custom/skins/hermes-purple.yaml")
            .is_file());
        assert!(hermes
            .join("profiles/custom/dashboard-themes/hermes-purple.yaml")
            .is_file());

        let stock: Value = serde_yaml::from_str(
            &fs::read_to_string(hermes.join("profiles/stock/config.yaml")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            leaf_value(&stock, "display", "skin").as_deref(),
            Some("hermes-purple")
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn dry_run_writes_nothing() {
        let root = tmp("dry");
        let hermes = root.join("hermes");
        fs::create_dir_all(&hermes).unwrap();
        fs::write(hermes.join("config.yaml"), "display:\n  skin: default\n").unwrap();
        let rep = run(
            &hermes,
            &ThemeOpts {
                profile: None,
                all: false,
                dry_run: true,
            },
        );
        assert!(rep.ok());
        assert!(!hermes.join("skins").exists());
        assert!(!hermes.join("dashboard-themes").exists());
        let cfg = fs::read_to_string(hermes.join("config.yaml")).unwrap();
        assert!(cfg.contains("skin: default"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn single_profile_target() {
        let root = tmp("one");
        let hermes = root.join("hermes");
        fs::create_dir_all(hermes.join("profiles/beta")).unwrap();
        fs::write(hermes.join("profiles/beta/SOUL.md"), "soul\n").unwrap();
        let rep = run(
            &hermes,
            &ThemeOpts {
                profile: Some("beta".to_string()),
                all: false,
                dry_run: false,
            },
        );
        assert!(rep.ok(), "{rep:?}");
        assert_eq!(rep.profiles.len(), 1);
        assert!(!hermes.join("skins").exists());
        assert!(hermes
            .join("profiles/beta/skins/hermes-purple.yaml")
            .is_file());
        let _ = fs::remove_dir_all(&root);
    }
}
