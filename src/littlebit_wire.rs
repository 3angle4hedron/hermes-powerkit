//! Wire the LittleBit seat alias and local-seat SOUL section into Hermes profiles.
//!
//! `littlebit-wire [--profile NAME | --all] [--dry-run] [--json]`:
//! - sets `model.aliases.littlebit.{model,provider,base_url,api_key}` via
//!   `hermes config set` (pinned with `HERMES_HOME=<profile dir>`), with a direct YAML fallback
//!   when the Hermes CLI is missing or refuses a key;
//! - appends the `## Local seat — LittleBit` section to each profile's `SOUL.md` when the
//!   marker is absent (idempotent; hand-written SOUL text is never rewritten);
//! - reports per-profile actions (human table or JSON).
//!
//! Public-safe: no personal names, private paths or machine-specific text.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_yaml::{Mapping, Value};

use crate::util::{which, Step};

pub const SECTION_MARKER: &str = "## Local seat — LittleBit";
pub const SECTION_TEXT: &str = "## Local seat — LittleBit (every task)\n- Every task starts from this profile's own verified LittleBit pack (`~/.local/share/littlebit/packs/<profile>`). Run repeat/cheap work on the LittleBit seat alias `model.aliases.littlebit` (first live seat from `littlebit multi status`, base http://127.0.0.1:8081/v1) and keep paid API calls for work the local model cannot do. Audit/test/fix/secure the model before relying on it: `littlebit packs verify && hermes-powerkit verify-models`.\n";

pub const ALIAS_KEYS: [(&str, &str); 4] = [
    ("model.aliases.littlebit.model", "littlebit"),
    ("model.aliases.littlebit.provider", "custom"),
    (
        "model.aliases.littlebit.base_url",
        "http://127.0.0.1:8081/v1",
    ),
    ("model.aliases.littlebit.api_key", "local"),
];

#[derive(Default, Clone, Debug)]
pub struct WireOpts {
    pub profile: Option<String>,
    pub all: bool,
    pub dry_run: bool,
}

#[derive(Default, Clone, Debug, Serialize)]
pub struct WireProfile {
    pub name: String,
    pub home: String,
    pub config: String,
    pub soul: String,
    pub ok: bool,
}

#[derive(Default, Clone, Debug, Serialize)]
pub struct WireReport {
    pub dry_run: bool,
    pub profiles: Vec<WireProfile>,
    pub errors: Vec<String>,
}

impl WireReport {
    pub fn ok(&self) -> bool {
        self.errors.is_empty() && self.profiles.iter().all(|p| p.ok)
    }
}

fn map_get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.as_mapping()?.get(Value::String(key.to_string()))
}

fn alias_values_ok(cfg: &Value) -> bool {
    for (key, want) in ALIAS_KEYS {
        let mut cur = cfg;
        let mut found = true;
        for part in key.split('.') {
            match map_get(cur, part) {
                Some(v) => cur = v,
                None => {
                    found = false;
                    break;
                }
            }
        }
        if !found || cur.as_str() != Some(want) {
            return false;
        }
    }
    true
}

/// True when the config YAML already has all four LittleBit alias keys with the right values.
pub fn alias_matches(config_path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(config_path) else {
        return false;
    };
    let Ok(cfg) = serde_yaml::from_str::<Value>(&text) else {
        return false;
    };
    alias_values_ok(&cfg)
}

/// Direct YAML fallback: set the four alias keys, preserving every other key.
pub fn set_alias_yaml(config_path: &Path) -> Result<(), String> {
    let text = fs::read_to_string(config_path).unwrap_or_default();
    let mut cfg: Value = if text.trim().is_empty() {
        Value::Mapping(Mapping::new())
    } else {
        serde_yaml::from_str::<Value>(&text)
            .map_err(|e| format!("parse {}: {e}", config_path.display()))?
    };
    if !cfg.is_mapping() {
        cfg = Value::Mapping(Mapping::new());
    }
    {
        let root = cfg.as_mapping_mut().unwrap();
        let model = root
            .entry(Value::String("model".into()))
            .or_insert_with(|| Value::Mapping(Mapping::new()));
        if !model.is_mapping() {
            *model = Value::Mapping(Mapping::new());
        }
        let aliases = model
            .as_mapping_mut()
            .unwrap()
            .entry(Value::String("aliases".into()))
            .or_insert_with(|| Value::Mapping(Mapping::new()));
        if !aliases.is_mapping() {
            *aliases = Value::Mapping(Mapping::new());
        }
        let littlebit = aliases
            .as_mapping_mut()
            .unwrap()
            .entry(Value::String("littlebit".into()))
            .or_insert_with(|| Value::Mapping(Mapping::new()));
        if !littlebit.is_mapping() {
            *littlebit = Value::Mapping(Mapping::new());
        }
        let lb = littlebit.as_mapping_mut().unwrap();
        for (key, want) in ALIAS_KEYS {
            let leaf = key.rsplit('.').next().unwrap_or(key);
            lb.insert(
                Value::String(leaf.to_string()),
                Value::String(want.to_string()),
            );
        }
    }
    let out = serde_yaml::to_string(&cfg).map_err(|e| format!("serialize config: {e}"))?;
    if let Some(parent) = config_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(config_path, out).map_err(|e| format!("write {}: {e}", config_path.display()))
}

/// Append the local-seat section when the marker is missing. Idempotent.
pub fn append_section(soul_path: &Path, dry_run: bool) -> Result<String, String> {
    if !soul_path.is_file() {
        return Ok("no SOUL (skipped)".to_string());
    }
    let text =
        fs::read_to_string(soul_path).map_err(|e| format!("read {}: {e}", soul_path.display()))?;
    if text.contains(SECTION_MARKER) {
        return Ok("section present".to_string());
    }
    if dry_run {
        return Ok("would append section".to_string());
    }
    let mut out = text;
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(SECTION_TEXT);
    fs::write(soul_path, out).map_err(|e| format!("write {}: {e}", soul_path.display()))?;
    Ok("appended section".to_string())
}

/// Resolve target profile homes. `--all` = default + every profile dir; `--profile NAME` = one;
/// neither = default. Returns (name, home) with default first.
pub fn target_homes(
    hermes_root: &Path,
    profile: Option<&str>,
    all: bool,
) -> Result<Vec<(String, PathBuf)>, String> {
    if all {
        let mut out = vec![("default".to_string(), hermes_root.to_path_buf())];
        let profiles_dir = hermes_root.join("profiles");
        let mut dirs: Vec<PathBuf> = fs::read_dir(&profiles_dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                    .map(|e| e.path())
                    .filter(|p| {
                        let name = p
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        !name.starts_with('.')
                            && (p.join("config.yaml").is_file() || p.join("SOUL.md").is_file())
                    })
                    .collect()
            })
            .unwrap_or_default();
        dirs.sort();
        for d in dirs {
            let name = d
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            out.push((name, d));
        }
        return Ok(out);
    }
    match profile {
        None | Some("") | Some("default") => {
            Ok(vec![("default".to_string(), hermes_root.to_path_buf())])
        }
        Some(name) => {
            let home = crate::tokens::profile_home_at(hermes_root, Some(name))?;
            Ok(vec![(name.to_string(), home)])
        }
    }
}

fn set_alias_hermes(hermes: &str, home: &Path) -> Result<bool, String> {
    for (key, val) in ALIAS_KEYS {
        let (ok, out) = crate::util::sh_home(hermes, &["config", "set", key, val], home);
        if !ok {
            return Err(format!("hermes config set {key}: {}", out.trim()));
        }
    }
    Ok(true)
}

fn wire_one(name: &str, home: &Path, dry_run: bool, hermes: Option<&str>) -> WireProfile {
    let mut p = WireProfile {
        name: name.to_string(),
        home: home.display().to_string(),
        config: String::new(),
        soul: String::new(),
        ok: true,
    };
    let config_path = home.join("config.yaml");
    let already = alias_matches(&config_path);
    if already {
        p.config = "ok (4 keys set)".to_string();
    } else if dry_run {
        p.config = "would set 4 keys".to_string();
    } else {
        let hermes_ok = match hermes {
            Some(h) => set_alias_hermes(h, home).is_ok(),
            None => false,
        };
        if hermes_ok && alias_matches(&config_path) {
            p.config = "set 4 keys via hermes config set".to_string();
        } else {
            match set_alias_yaml(&config_path) {
                Ok(_) if alias_matches(&config_path) => {
                    p.config = "set 4 keys in config.yaml".to_string();
                }
                Ok(_) => {
                    p.config = "config write did not verify".to_string();
                    p.ok = false;
                }
                Err(e) => {
                    p.config = format!("failed: {e}");
                    p.ok = false;
                }
            }
        }
    }
    match append_section(&home.join("SOUL.md"), dry_run) {
        Ok(a) => p.soul = a,
        Err(e) => {
            p.soul = format!("failed: {e}");
            p.ok = false;
        }
    }
    p
}

/// Wire the selected profile homes. Uses `hermes config set` when the CLI is on PATH, otherwise
/// (or for profiles the CLI cannot write) the YAML helper.
pub fn run(hermes_root: &Path, opts: &WireOpts) -> WireReport {
    let mut rep = WireReport {
        dry_run: opts.dry_run,
        profiles: Vec::new(),
        errors: Vec::new(),
    };
    let hermes = which("hermes").map(|p| p.to_string_lossy().to_string());
    let targets = match target_homes(hermes_root, opts.profile.as_deref(), opts.all) {
        Ok(t) => t,
        Err(e) => {
            rep.errors.push(e);
            return rep;
        }
    };
    for (name, home) in targets {
        rep.profiles
            .push(wire_one(&name, &home, opts.dry_run, hermes.as_deref()));
    }
    rep
}

pub fn format_report(rep: &WireReport) -> String {
    let mut lines = Vec::new();
    for p in &rep.profiles {
        lines.push(format!(
            "{} {:<20} config: {} · soul: {}",
            if p.ok { "✓" } else { "✗" },
            p.name,
            p.config,
            p.soul
        ));
    }
    let ok_cfg = rep
        .profiles
        .iter()
        .filter(|p| p.config.starts_with("ok"))
        .count();
    let set_cfg = rep
        .profiles
        .iter()
        .filter(|p| p.config.starts_with("set "))
        .count();
    let would_cfg = rep
        .profiles
        .iter()
        .filter(|p| p.config == "would set 4 keys")
        .count();
    let present = rep
        .profiles
        .iter()
        .filter(|p| p.soul == "section present")
        .count();
    let appended = rep
        .profiles
        .iter()
        .filter(|p| p.soul == "appended section")
        .count();
    let would_soul = rep
        .profiles
        .iter()
        .filter(|p| p.soul == "would append section")
        .count();
    lines.push(format!(
        "{} {} profile(s): alias {ok_cfg} ok, {set_cfg} set, {would_cfg} would set; SOUL {present} present, {appended} appended, {would_soul} would append; {} error(s)",
        if rep.ok() { "✓" } else { "✗" },
        rep.profiles.len(),
        rep.errors.len()
    ));
    for e in &rep.errors {
        lines.push(format!("✗ {e}"));
    }
    lines.join("\n")
}

pub fn report_step(rep: &WireReport) -> Step {
    let ok_cfg = rep
        .profiles
        .iter()
        .filter(|p| p.config.starts_with("ok"))
        .count();
    let set_cfg = rep
        .profiles
        .iter()
        .filter(|p| p.config.starts_with("set "))
        .count();
    let present = rep
        .profiles
        .iter()
        .filter(|p| p.soul == "section present")
        .count();
    let appended = rep
        .profiles
        .iter()
        .filter(|p| p.soul == "appended section")
        .count();
    Step::new(
        "littlebit-wire",
        rep.ok(),
        format!(
            "{} profile(s): alias {} ok / {} set; SOUL section {} present / {} appended{}",
            rep.profiles.len(),
            ok_cfg,
            set_cfg,
            present,
            appended,
            if rep.errors.is_empty() {
                String::new()
            } else {
                format!(" — {}", rep.errors.join("; "))
            }
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "pk-wire-{name}-{}-{}",
            std::process::id(),
            crate::util::now_ts()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn yaml_helper_sets_alias_and_preserves_other_keys() {
        let dir = tmp("yaml");
        let cfg = dir.join("config.yaml");
        fs::write(&cfg, "model:\n  default: x\nplugins:\n  enabled: [a]\n").unwrap();
        assert!(!alias_matches(&cfg));
        set_alias_yaml(&cfg).unwrap();
        assert!(alias_matches(&cfg));
        let text = fs::read_to_string(&cfg).unwrap();
        assert!(text.contains("default: x"));
        assert!(text.contains("enabled"));
        assert!(text.contains("http://127.0.0.1:8081/v1"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn soul_append_is_idempotent_and_leaves_existing_section() {
        let dir = tmp("soul");
        let soul = dir.join("SOUL.md");
        fs::write(&soul, "# Title\nBody without section\n").unwrap();
        assert_eq!(append_section(&soul, true).unwrap(), "would append section");
        assert!(!fs::read_to_string(&soul).unwrap().contains(SECTION_MARKER));
        assert_eq!(append_section(&soul, false).unwrap(), "appended section");
        let once = fs::read_to_string(&soul).unwrap();
        assert_eq!(once.matches(SECTION_MARKER).count(), 1);
        assert_eq!(append_section(&soul, false).unwrap(), "section present");
        assert_eq!(fs::read_to_string(&soul).unwrap(), once);

        // Existing marker (including a custom section body) is left untouched.
        let custom = dir.join("CUSTOM.md");
        let original = format!("# X\n{SECTION_MARKER} custom body\n");
        fs::write(&custom, &original).unwrap();
        assert_eq!(append_section(&custom, false).unwrap(), "section present");
        assert_eq!(fs::read_to_string(&custom).unwrap(), original);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn wires_all_profiles_dry_run_then_real_then_idempotent() {
        let root = tmp("all");
        fs::create_dir_all(root.join("profiles/alpha")).unwrap();
        fs::create_dir_all(root.join("profiles/beta")).unwrap();
        fs::write(
            root.join("config.yaml"),
            "model:\n  default: main\n  aliases: {}\n",
        )
        .unwrap();
        fs::write(root.join("SOUL.md"), "# Root SOUL\n").unwrap();
        fs::write(
            root.join("profiles/alpha/config.yaml"),
            "model:\n  default: a\n",
        )
        .unwrap();
        fs::write(root.join("profiles/alpha/SOUL.md"), "# Alpha\n").unwrap();
        fs::write(
            root.join("profiles/beta/config.yaml"),
            "model:\n  default: b\n  aliases:\n    littlebit:\n      model: littlebit\n      provider: custom\n      base_url: http://127.0.0.1:8081/v1\n      api_key: local\n",
        )
        .unwrap();
        fs::write(
            root.join("profiles/beta/SOUL.md"),
            format!("# Beta\n{SECTION_MARKER} (already here)\n"),
        )
        .unwrap();

        let homes = target_homes(&root, None, true).unwrap();
        let names: Vec<&str> = homes.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["default", "alpha", "beta"]);

        // dry run changes nothing
        let rep = run(
            &root,
            &WireOpts {
                all: true,
                dry_run: true,
                ..Default::default()
            },
        );
        assert!(rep.ok());
        assert_eq!(rep.profiles.len(), 3);
        assert_eq!(rep.profiles[0].config, "would set 4 keys");
        assert_eq!(rep.profiles[0].soul, "would append section");
        assert_eq!(rep.profiles[1].config, "would set 4 keys");
        assert_eq!(rep.profiles[2].config, "ok (4 keys set)");
        assert_eq!(rep.profiles[2].soul, "section present");
        assert!(!fs::read_to_string(root.join("config.yaml"))
            .unwrap()
            .contains("littlebit"));

        // real run with no hermes CLI on this path uses YAML fallback
        let rep = run(
            &root,
            &WireOpts {
                all: true,
                dry_run: false,
                ..Default::default()
            },
        );
        // "(hermes missing)" path is only taken if hermes isn't on PATH; either way all wired.
        assert!(rep.ok(), "{:?}", rep.errors);
        for p in &rep.profiles {
            assert!(p.ok);
            assert!(p.config.starts_with("set 4 keys") || p.config.starts_with("ok"));
            assert!(p.soul == "appended section" || p.soul == "section present");
        }
        for home in [
            &root,
            &root.join("profiles/alpha"),
            &root.join("profiles/beta"),
        ] {
            assert!(alias_matches(&home.join("config.yaml")));
            let soul = fs::read_to_string(home.join("SOUL.md")).unwrap();
            assert_eq!(soul.matches(SECTION_MARKER).count(), 1);
        }

        // second run is fully idempotent
        let rep2 = run(
            &root,
            &WireOpts {
                all: true,
                dry_run: false,
                ..Default::default()
            },
        );
        assert!(rep2.ok());
        for p in &rep2.profiles {
            assert_eq!(p.config, "ok (4 keys set)");
            assert_eq!(p.soul, "section present");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn single_profile_and_errors() {
        let root = tmp("single");
        fs::create_dir_all(root.join("profiles/one")).unwrap();
        fs::write(root.join("config.yaml"), "model: {}\n").unwrap();
        fs::write(root.join("profiles/one/config.yaml"), "model: {}\n").unwrap();
        let rep = run(
            &root,
            &WireOpts {
                profile: Some("one".into()),
                dry_run: true,
                ..Default::default()
            },
        );
        assert_eq!(rep.profiles.len(), 1);
        assert_eq!(rep.profiles[0].name, "one");
        assert_eq!(rep.profiles[0].soul, "no SOUL (skipped)");

        let rep = run(
            &root,
            &WireOpts {
                profile: Some("missing".into()),
                dry_run: true,
                ..Default::default()
            },
        );
        assert!(!rep.ok());
        assert!(!rep.errors.is_empty());

        // default is selected when neither --profile nor --all is given
        let rep = run(&root, &WireOpts::default());
        assert_eq!(rep.profiles.len(), 1);
        assert_eq!(rep.profiles[0].name, "default");
        let _ = fs::remove_dir_all(&root);
    }
}
