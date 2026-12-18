use crate::util::{home, sh_home, which, Step};

pub fn run(install_root: &std::path::Path) -> Vec<Step> {
    let mut steps = Vec::new();

    // tools
    let mut tool_notes: Vec<String> = Vec::new();
    for t in [
        "squeeze",
        "atlas",
        "researcher",
        "noname",
        "mcomp",
        "rtk",
        "claude",
        "codex",
        "fd",
        "bat",
        "tokei",
        "ast-grep",
        "hyperfine",
        "shellcheck",
    ] {
        let found = which(t).is_some();
        tool_notes.push(format!("{t}:{}", if found { "ok" } else { "missing" }));
    }
    let tools_ok = ["squeeze", "atlas", "researcher", "noname"]
        .iter()
        .all(|t| which(t).is_some());
    steps.push(Step::new("doctor:tools", tools_ok, tool_notes.join(" ")));

    // config values
    let hermes = which("hermes")
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "hermes".to_string());
    let hh = crate::util::hermes_home();
    let checks = [
        ("compression.enabled", "true"),
        ("compression.threshold", "0.55"),
        ("lsp.wait_timeout", "25.0"),
        ("skills.external_dirs", ""),
    ];
    let mut cfg_notes = Vec::new();
    let mut cfg_ok = true;
    for (k, want) in checks {
        let (ok, out) = sh_home(&hermes, &["config", "get", k], &hh);
        let val = out.lines().last().unwrap_or("").trim().to_string();
        let good = ok && (want.is_empty() || val == want);
        if !good {
            cfg_ok = false;
        }
        cfg_notes.push(format!(
            "{k}={} ({})",
            if val.is_empty() { "<unset>" } else { &val },
            if good { "ok" } else { "check" }
        ));
    }
    steps.push(Step::new("doctor:config", cfg_ok, cfg_notes.join(" | ")));

    // SOUL + rules present
    let soul = crate::util::hermes_home().join("SOUL.md");
    let agents = home().join("AGENTS.md");
    steps.push(Step::new(
        "doctor:files",
        soul.is_file() && agents.is_file(),
        format!(
            "SOUL.md:{} AGENTS.md:{}",
            if soul.is_file() { "ok" } else { "missing" },
            if agents.is_file() { "ok" } else { "missing" }
        ),
    ));

    // shared skill library count
    let shared = home().join(".agents/skills");
    let count = crate::profiles::find_skill_dirs(&shared).len();
    steps.push(Step::new(
        "doctor:skills",
        count > 0,
        format!("{count} skill(s) in {}", shared.display()),
    ));

    // lsp status (short)
    let (ok, out) = sh_home(&hermes, &["lsp", "status"], &hh);
    let lines: Vec<&str> = out.lines().collect();
    let installed = lines.iter().filter(|l| l.contains('✓')).count();
    steps.push(Step::new(
        "doctor:lsp",
        ok || installed > 0,
        format!("{installed} language server(s) reported installed"),
    ));

    // plugins
    let (ok, out) = sh_home(&hermes, &["plugins", "list", "--plain"], &hh);
    let has_docs = out.contains("docs-drift");
    let has_ckpt = out.contains("agent-checkpoint");
    let has_rtk = out.contains("rtk-rewrite");
    steps.push(Step::new(
        "doctor:plugins",
        ok && has_docs && has_ckpt,
        format!(
            "docs-drift:{} agent-checkpoint:{} rtk-rewrite:{}",
            if has_docs { "ok" } else { "missing" },
            if has_ckpt { "ok" } else { "missing" },
            if has_rtk { "ok" } else { "missing" }
        ),
    ));

    // Sidebar plugin: stock asset — both halves present, no opt-in marker, no unified
    // desktop-half source (it would make Electron re-stamp the marker), enabled in config.
    {
        let pdir = hh.join("plugins").join(crate::sidebar_plugin::PLUGIN_NAME);
        let ddir = hh
            .join("desktop-plugins")
            .join(crate::sidebar_plugin::PLUGIN_NAME);
        let agent_ok =
            pdir.join("plugin.yaml").is_file() && pdir.join("dashboard/plugin_api.py").is_file();
        let desktop_ok = ddir.join("plugin.js").is_file();
        let marker = ddir.join(crate::sidebar_plugin::MARKER).exists();
        let half_source = pdir.join("desktop/plugin.js").exists();
        let enabled = crate::sidebar_plugin::plugin_enabled_in_config(
            &hh.join("config.yaml"),
            crate::sidebar_plugin::PLUGIN_NAME,
        );
        let ok = agent_ok && desktop_ok && !marker && !half_source && enabled;
        steps.push(Step::new(
            "doctor:sidebar",
            ok,
            format!(
                "agent-half:{} desktop-plugin:{} opt-in-marker:{} unified-desktop-half:{} enabled:{} — {}",
                if agent_ok { "ok" } else { "missing" },
                if desktop_ok { "ok" } else { "missing" },
                if marker { "present" } else { "absent" },
                if half_source { "present" } else { "absent" },
                if enabled { "yes" } else { "no" },
                if ok {
                    "ok"
                } else {
                    "run `hermes-powerkit sidebar`"
                }
            ),
        ));
    }

    // consolidation report age
    let rep = install_root.join("consolidation-report.json");
    steps.push(Step::new(
        "doctor:consolidation",
        rep.is_file(),
        if rep.is_file() {
            format!("report present ({})", rep.display())
        } else {
            "no consolidation-report.json — run `hermes-powerkit consolidate`".to_string()
        },
    ));

    // backup drive availability
    let backup = crate::util::backup_root();
    let backup = backup.as_path();
    steps.push(Step::new(
        "doctor:backup-drive",
        backup.exists(),
        format!(
            "{} — {}",
            backup.display(),
            if backup.exists() {
                "mounted"
            } else {
                "not mounted"
            }
        ),
    ));

    // tiny-model status summary (compound packs, seats, pack verify)
    steps.push(crate::littlebit::status_step("doctor:tiny"));

    // whole-stack status (binaries, services, hubs, profiles, packs)
    let st = crate::stack::collect_default();
    steps.push(Step::new("doctor:stack", st.ok, st.summary()));

    steps
}
