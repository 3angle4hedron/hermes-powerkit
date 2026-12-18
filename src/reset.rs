use std::fs;
use std::path::Path;

use crate::setup::{self, SetupOpts};
use crate::util::{archive_path, hermes_home, now_ts, sh_home, which, Step};

pub fn run(install_root: &Path) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let hh = hermes_home();
    let ts = now_ts();
    let attic = install_root.join("attic");
    let backups = install_root.join("backups");
    let _ = fs::create_dir_all(&backups);

    // 1. Full Hermes backup (zip) before touching anything.
    let zip_path = backups.join(format!("hermes-backup-{ts}.zip"));
    let hermes = which("hermes")
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "hermes".to_string());
    let (ok_backup, out_backup) = sh_home(
        &hermes,
        &[
            "backup",
            "--quick",
            "-l",
            "powerkit-reset",
            "-o",
            &zip_path.to_string_lossy(),
            "--keep",
            "5",
        ],
        &hh,
    );
    steps.push(Step::new(
        "reset:backup",
        ok_backup,
        if ok_backup {
            format!("full backup -> {}", zip_path.display())
        } else {
            format!(
                "hermes backup failed: {}",
                out_backup.lines().last().unwrap_or("")
            )
        },
    ));

    // 2. Snapshot config + secrets copies (keys stay untouched in place).
    let snap_dir = attic.join(format!("reset-{ts}"));
    let _ = fs::create_dir_all(&snap_dir);
    for f in ["config.yaml", "SOUL.md", ".env", "auth.json"] {
        let p = hh.join(f);
        if p.is_file() {
            let _ = fs::copy(&p, snap_dir.join(f));
        }
    }

    // 3. Preserve model/providers block from config.yaml.
    let cfg_path = hh.join("config.yaml");
    let old_cfg = fs::read_to_string(&cfg_path).ok();
    let preserved_model: Option<serde_yaml::Value> = old_cfg
        .as_deref()
        .and_then(|s| serde_yaml::from_str::<serde_yaml::Value>(s).ok())
        .and_then(|v| v.get("model").cloned());
    let cfg_version: Option<serde_yaml::Value> = old_cfg
        .as_deref()
        .and_then(|s| serde_yaml::from_str::<serde_yaml::Value>(s).ok())
        .and_then(|v| v.get("_config_version").cloned());

    // 4. Archive the old config surface (settings, skills, plugins). Keep .env, auth.json,
    //    memories, sessions, state.db, cron, profiles.
    let mut archived: Vec<String> = Vec::new();
    if let Ok(rd) = fs::read_dir(&hh) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let p = e.path();
            let is_cfg = name.starts_with("config.yaml");
            let is_target = is_cfg
                || name == "SOUL.md"
                || name == "skills"
                || name == "plugins"
                || name == "lsp";
            if is_target
                && archive_path(&attic, &format!("reset-{ts}"), &p, &name)
                    .ok()
                    .flatten()
                    .is_some()
            {
                archived.push(name);
            }
        }
    }
    steps.push(Step::new(
        "reset:archive",
        true,
        format!(
            "archived to {}: {}",
            attic.join(format!("reset-{ts}")).display(),
            archived.join(", ")
        ),
    ));

    // 5. Write a minimal, clean config: model (providers kept) + config version only.
    let mut new_cfg = serde_yaml::Mapping::new();
    if let Some(v) = cfg_version {
        new_cfg.insert(serde_yaml::Value::String("_config_version".into()), v);
    }
    if let Some(m) = preserved_model.clone() {
        new_cfg.insert(serde_yaml::Value::String("model".into()), m);
    }
    let cfg_text = match serde_yaml::to_string(&serde_yaml::Value::Mapping(new_cfg)) {
        Ok(t) => t,
        Err(e) => {
            steps.push(Step::new("reset:config", false, format!("yaml: {e}")));
            return steps;
        }
    };
    match fs::write(&cfg_path, cfg_text) {
        Ok(_) => steps.push(Step::new(
            "reset:config",
            true,
            "wrote clean config.yaml (model/providers kept)",
        )),
        Err(e) => {
            steps.push(Step::new("reset:config", false, e.to_string()));
            return steps;
        }
    }

    // 6. Re-run setup to rebuild everything else.
    let opts = SetupOpts {
        install_root: install_root.to_path_buf(),
        skip_tools: false,
        skip_network: false,
    };
    steps.extend(setup::run_setup(&opts));

    // 7. Note anything that must be done outside the session.

    steps.push(Step::new(
        "reset:next",
        true,
        "run `hermes gateway restart` from a normal terminal so the gateway picks up the new config",
    ));

    steps
}
