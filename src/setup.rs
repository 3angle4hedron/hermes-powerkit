use std::fs;
use std::path::{Path, PathBuf};

use crate::util::{copy_dir_all, which, Step};

pub const SOUL: &str = include_str!("../assets/SOUL.md");
pub const AGENTS: &str = include_str!("../assets/working-rules.md");

pub const SKILLS: &[(&str, &str)] = &[
    (
        "powerkit-build-rules",
        include_str!("../assets/skills/powerkit-build-rules/SKILL.md"),
    ),
    (
        "powerkit-setup",
        include_str!("../assets/skills/powerkit-setup/SKILL.md"),
    ),
    (
        "prior-art-lookup",
        include_str!("../assets/skills/prior-art-lookup/SKILL.md"),
    ),
    (
        "repo-context-packing",
        include_str!("../assets/skills/repo-context-packing/SKILL.md"),
    ),
    (
        "verified-build-loop",
        include_str!("../assets/skills/verified-build-loop/SKILL.md"),
    ),
];

pub const CONFIG_KEYS: &[(&str, &str)] = &[
    ("tool_output.max_bytes", "120000"),
    ("tool_output.max_lines", "3000"),
    ("tool_output.max_line_length", "4000"),
    ("file_read_max_chars", "150000"),
    ("compression.enabled", "true"),
    ("compression.threshold", "0.55"),
    ("compression.target_ratio", "0.2"),
    ("compression.protect_last_n", "20"),
    ("compression.protect_first_n", "3"),
    ("lsp.wait_timeout", "25.0"),
    ("skills.creation_nudge_interval", "6"),
    ("memory.nudge_interval", "8"),
    ("plugins.auto_apply", "true"),
    ("auth.adopt_external_logins", "true"),
];

pub struct SetupOpts {
    pub install_root: PathBuf,
    pub skip_tools: bool,
    pub skip_network: bool,
}

pub fn run_setup(opts: &SetupOpts) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let hermes_home = crate::util::hermes_home();
    let attic = opts.install_root.join("attic");
    let ts = crate::util::now_ts();

    // 0. Rules: `hermes-rules auto --apply` + `hermes-rules deploy` (best-effort). When the binary
    // is present it owns the root SOUL (Local seat kept) and every profile SOUL (Role tail kept).
    let rules_step = crate::rules_hook::run_auto_apply(&opts.install_root);
    let rules_deployed = rules_step.as_ref().map(|s| s.ok).unwrap_or(false);
    if let Some(st) = rules_step {
        steps.push(st);
    }

    // 1. SOUL.md (fallback when hermes-rules is absent or failed)
    if rules_deployed {
        steps.push(Step::new(
            "soul",
            true,
            "root + profile SOULs deployed by hermes-rules",
        ));
    } else {
        let soul_text = SOUL;
        let target = hermes_home.join("SOUL.md");
        let mut detail = String::new();
        if target.exists() {
            if let Ok(old) = fs::read_to_string(&target) {
                if old == soul_text {
                    steps.push(Step::new("soul", true, "SOUL.md already up to date"));
                    detail.clear();
                } else if crate::util::archive_path(
                    &attic,
                    &format!("setup-{ts}"),
                    &target,
                    "SOUL.md",
                )
                .is_ok()
                {
                    detail.push_str("old SOUL.md archived; ");
                }
            }
        }
        if detail.is_empty() || !target.exists() {
            match fs::write(&target, soul_text) {
                Ok(_) => steps.push(Step::new(
                    "soul",
                    true,
                    format!("wrote {}", target.display()),
                )),
                Err(e) => steps.push(Step::new("soul", false, e.to_string())),
            }
        } else {
            match fs::write(&target, soul_text) {
                Ok(_) => steps.push(Step::new(
                    "soul",
                    true,
                    format!("wrote {} — {}", target.display(), detail.trim()),
                )),
                Err(e) => steps.push(Step::new("soul", false, e.to_string())),
            }
        }
    }

    // 2. AGENTS.md in $HOME
    {
        let target = crate::util::home().join("AGENTS.md");
        let same = fs::read_to_string(&target)
            .map(|s| s == AGENTS)
            .unwrap_or(false);
        if same {
            steps.push(Step::new("rules", true, "~/AGENTS.md already up to date"));
        } else {
            if target.exists() {
                let _ =
                    crate::util::archive_path(&attic, &format!("setup-{ts}"), &target, "AGENTS.md");
            }
            match fs::write(&target, AGENTS) {
                Ok(_) => steps.push(Step::new("rules", true, "wrote ~/AGENTS.md")),
                Err(e) => steps.push(Step::new("rules", false, e.to_string())),
            }
        }
    }

    // 3. Shared skills into ~/.agents/skills
    {
        let shared = crate::util::home().join(".agents/skills");
        let mut written = 0usize;
        let mut failed = 0usize;
        for (name, body) in SKILLS {
            let dir = shared.join(name);
            let path = dir.join("SKILL.md");
            if let Ok(existing) = fs::read_to_string(&path) {
                if existing == *body {
                    continue;
                }
                let _ = fs::create_dir_all(&dir);
                if fs::write(&path, body).is_ok() {
                    written += 1;
                } else {
                    failed += 1;
                }
            } else {
                let _ = fs::create_dir_all(&dir);
                if fs::write(&path, body).is_ok() {
                    written += 1;
                } else {
                    failed += 1;
                }
            }
        }
        steps.push(Step::new(
            "skills",
            failed == 0,
            format!(
                "{written} skill file(s) written to {}, {failed} failed",
                shared.display()
            ),
        ));
    }

    // 4. Hermes config keys
    {
        let hermes = which("hermes")
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "hermes".to_string());
        let mut ok_count = 0usize;
        let mut errs: Vec<String> = Vec::new();
        for (k, v) in CONFIG_KEYS {
            let (ok, out) = crate::util::sh_home(&hermes, &["config", "set", k, v], &hermes_home);
            if ok {
                ok_count += 1;
            } else {
                errs.push(format!("{k}: {}", out.lines().last().unwrap_or("failed")));
            }
        }
        let shared = crate::util::home().join(".agents/skills");
        let shared_str = serde_json::to_string(&[shared.to_string_lossy().as_ref()])
            .unwrap_or_else(|_| format!("[\"{}\"]", shared.display()));
        let (ok, _) = crate::util::sh_home(
            &hermes,
            &["config", "set", "skills.external_dirs", &shared_str],
            &hermes_home,
        );
        if ok {
            ok_count += 1;
        } else {
            errs.push("skills.external_dirs".to_string());
        }
        // Subscription fallback: when the metered primary fails, use the OAuth'd Codex plan
        // instead of paying a second provider.
        let (auth_ok, _) =
            crate::util::sh_home(&hermes, &["auth", "status", "openai-codex"], &hermes_home);
        if auth_ok {
            let (ok_fb, _) = crate::util::sh_home(
                &hermes,
                &[
                    "config",
                    "set",
                    "fallback_providers",
                    r#"[{"provider":"openai-codex","model":"gpt-6.2-sol"}]"#,
                ],
                &hermes_home,
            );
            if ok_fb {
                ok_count += 1;
            }
        }
        steps.push(Step::new(
            "config",
            errs.is_empty(),
            if errs.is_empty() {
                format!(
                    "{ok_count} keys set via hermes config set ({})",
                    hermes_home.display()
                )
            } else {
                format!("{ok_count} set; failed: {}", errs.join("; "))
            },
        ));
    }

    // 4b. Plugins: catalog install (no bundled Python sources in this repo).
    {
        let hermes = which("hermes")
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "hermes".to_string());
        let target_dir = hermes_home.join("plugins");
        let _ = fs::create_dir_all(&target_dir);
        let mut notes: Vec<String> = Vec::new();
        for name in ["docs-drift", "agent-checkpoint"] {
            if find_plugin_dir(&target_dir, name).is_some() {
                notes.push(format!("{name}: present"));
            } else {
                let (ok, out) = crate::util::sh_home(
                    &hermes,
                    &["plugins", "install", name, "--yes"],
                    &hermes_home,
                );
                let installed = if ok {
                    true
                } else {
                    crate::util::sh_home(&hermes, &["plugins", "install", name], &hermes_home).0
                };
                if installed {
                    notes.push(format!("{name}: installed from catalog"));
                } else {
                    notes.push(format!(
                        "{name}: install failed ({})",
                        out.lines().last().unwrap_or("")
                    ));
                }
            }
            let _ = crate::util::sh_home(&hermes, &["plugins", "enable", name], &hermes_home);
        }
        steps.push(Step::new("plugins", true, notes.join("; ")));
    }

    // 4c. RTK (rtk-ai/rtk, Apache-2.0) + the rtk-rewrite plugin: compact terminal output through
    // a fail-open pre_tool_call hook. Pinned release, checksum-verified; idempotent.
    steps.push(crate::rtk::ensure(
        &hermes_home,
        &crate::util::home().join(".local/bin"),
        opts.skip_network,
    ));

    // Bundled stock theme: copy skin + dashboard, set keys only when unset/empty/default.
    {
        let trep = crate::themes::run(
            &hermes_home,
            &crate::themes::ThemeOpts {
                profile: None,
                all: true,
                dry_run: false,
            },
        );
        steps.push(crate::themes::setup_step(&trep));
    }

    // Stock Sidebar plugin: agent half in plugins/sidebar plus the desktop plugin as a
    // standalone, default-enabled plugin in desktop-plugins/sidebar (no opt-in marker), and
    // `sidebar` in plugins.enabled for the default home and every profile.
    {
        let srep = crate::sidebar_plugin::run(&hermes_home, &attic, false);
        steps.push(crate::sidebar_plugin::setup_step(&srep));
    }

    // 5. Tools
    steps.push(install_tools(opts));

    // 6. Subscriptions
    steps.push(wire_subscriptions(&hermes_home));

    // 7. LSP
    if !opts.skip_network {
        let hermes = which("hermes")
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "hermes".to_string());
        let (ok1, out1) =
            crate::util::sh_home_tail(&hermes, &["lsp", "install-all"], &hermes_home, 2);
        let (ok2, _) = crate::util::sh("rustup", &["component", "add", "rust-analyzer"]);
        steps.push(Step::new(
            "lsp",
            ok1 || ok2,
            format!(
                "install-all: {} | rust-analyzer: {}",
                if ok1 { "ok".to_string() } else { out1 },
                if ok2 { "ok" } else { "skipped/failed" }
            ),
        ));

        // 8. context7 MCP (catalog install)
        let (ok, out) =
            crate::util::sh_home(&hermes, &["mcp", "install", "context7"], &hermes_home);
        steps.push(Step::new(
            "mcp",
            ok,
            if ok {
                "context7 installed".to_string()
            } else {
                format!("context7: {}", out.lines().last().unwrap_or("failed"))
            },
        ));
    }

    // 9. Audit consolidation (always at the end)
    let rep = crate::consolidate::run(&opts.install_root);
    steps.push(Step::new(
        "consolidate",
        rep.errors.is_empty(),
        format!(
            "{} skills in shared library, {} copied in, {} duplicate(s) archived, consolidator {}",
            rep.shared_skill_count,
            rep.copied_in,
            rep.dupes_archived,
            if rep.consolidator_ran {
                "ran"
            } else {
                "not found"
            }
        ),
    ));

    // LittleBit packs for default + every kept profile (local models from their focused skills).
    if crate::util::which("littlebit").is_some() {
        steps.push(crate::littlebit_packs::run(
            &hermes_home,
            &crate::littlebit_packs::default_root(),
            true,
            false,
        ));
    } else {
        steps.push(Step::new(
            "littlebit-packs",
            true,
            "skipped (littlebit not installed)",
        ));
    }

    // Every profile's SOUL is built off the default SOUL: fill missing / upgrade auto-seeded
    // templates, keep generated roles, leave hand-written SOULs (custom agents) untouched.
    let srep = crate::profiles::sync_profile_souls_at(&hermes_home, &attic);
    steps.push(Step::new(
        "souls",
        srep.errors.is_empty(),
        format!(
            "{} profile(s): {} filled, {} upgraded from default, {} custom kept{}",
            srep.profiles_scanned,
            srep.filled,
            srep.upgraded,
            srep.kept_custom,
            if srep.errors.is_empty() {
                String::new()
            } else {
                format!(" — {}", srep.errors.join("; "))
            }
        ),
    ));

    // Hermes's own profile creation seeds new SOULs from the default profile's SOUL too, and
    // builder-created profiles get a role SOUL + focused skills (host patch #2).
    steps.extend(crate::hermes_patch::ensure_all());

    // Optional local private profiles: rebuilt only when the gitignored manifest exists.
    if crate::private_profiles::default_manifest_path().is_file() {
        let popts =
            crate::private_profiles::PrivateOpts::real(None, &opts.install_root, true, false);
        steps.extend(crate::private_profiles::run(&popts));
    }

    // Every profile gets the LittleBit seat alias + local-seat SOUL section (idempotent).
    let wire = crate::littlebit_wire::run(
        &hermes_home,
        &crate::littlebit_wire::WireOpts {
            profile: None,
            all: true,
            dry_run: false,
        },
    );
    steps.push(crate::littlebit_wire::report_step(&wire));

    // Whole-stack snapshot (informational here; `doctor` and `stack-status` enforce it).
    let stack = crate::stack::collect_default();
    steps.push(Step::new("stack", true, stack.summary()));

    // Rules auto-build wiring: hourly hermes-rules.timer + repo post-commit `build --check` hook.
    steps.extend(crate::rules_hook::install_wiring(
        &opts.install_root,
        &attic,
    ));

    steps
}

pub fn install_tools(opts: &SetupOpts) -> Step {
    let local_bin = crate::util::home().join(".local/bin");
    let _ = fs::create_dir_all(&local_bin);
    let mut notes: Vec<String> = Vec::new();
    let mut all_ok = true;

    // squeeze + atlas: build from the bundled crates when the binary is missing
    for (name, crate_dir) in [("squeeze", "crates/squeeze"), ("atlas", "crates/atlas")] {
        if which(name).is_some() {
            notes.push(format!("{name}: present"));
            continue;
        }
        let manifest = opts.install_root.join(crate_dir).join("Cargo.toml");
        if !manifest.exists() {
            notes.push(format!(
                "{name}: missing (no crate at {})",
                manifest.display()
            ));
            all_ok = false;
            continue;
        }
        let manifest_s = manifest.to_string_lossy().to_string();
        let (ok, out) = crate::util::sh(
            "cargo",
            &["build", "--release", "--manifest-path", &manifest_s],
        );
        if !ok {
            notes.push(format!(
                "{name}: build failed — {}",
                out.lines().last().unwrap_or("")
            ));
            all_ok = false;
            continue;
        }
        let built = opts
            .install_root
            .join(crate_dir)
            .join("target/release")
            .join(name);
        let dest = local_bin.join(name);
        match fs::copy(&built, &dest) {
            Ok(_) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
                }
                notes.push(format!("{name}: built -> {}", dest.display()));
            }
            Err(e) => {
                notes.push(format!("{name}: copy failed — {e}"));
                all_ok = false;
            }
        }
    }

    // hermes-rules: workspace member `rules/` — builds and deploys the SOUL from rule modules
    if which("hermes-rules").is_some() {
        notes.push("hermes-rules: present".to_string());
    } else {
        let manifest = opts.install_root.join("rules/Cargo.toml");
        let manifest_s = manifest.to_string_lossy().to_string();
        if !manifest.exists() {
            notes.push(format!(
                "hermes-rules: missing (no crate at {})",
                manifest.display()
            ));
            all_ok = false;
        } else {
            let (ok, out) = crate::util::sh(
                "cargo",
                &[
                    "build",
                    "--release",
                    "-p",
                    "hermes-rules",
                    "--manifest-path",
                    &manifest_s,
                ],
            );
            let built = opts.install_root.join("target/release/hermes-rules");
            if !ok {
                notes.push(format!(
                    "hermes-rules: build failed — {}",
                    out.lines().last().unwrap_or("")
                ));
                all_ok = false;
            } else {
                let dest = local_bin.join("hermes-rules");
                match fs::copy(&built, &dest) {
                    Ok(_) => {
                        #[cfg(unix)]
                        {
                            use std::os::unix::fs::PermissionsExt;
                            let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
                        }
                        notes.push(format!("hermes-rules: built -> {}", dest.display()));
                    }
                    Err(e) => {
                        notes.push(format!("hermes-rules: copy failed — {e}"));
                        all_ok = false;
                    }
                }
            }
        }
    }

    if !opts.skip_tools {
        // The Researcher (LudaLunizz) + its skills
        if which("researcher").is_some() {
            notes.push("researcher: present".to_string());
        } else if opts.skip_network {
            notes.push("researcher: missing (network skipped)".to_string());
        } else {
            match install_researcher(&local_bin) {
                Ok(msg) => notes.push(msg),
                Err(e) => {
                    notes.push(format!("researcher: {e}"));
                    all_ok = false;
                }
            }
        }
        install_researcher_skills();

        // noname (noname-tools/noname)
        if which("noname").is_some() {
            notes.push("noname: present".to_string());
        } else if opts.skip_network {
            notes.push("noname: missing (network skipped)".to_string());
        } else {
            match install_noname(&local_bin) {
                Ok(msg) => notes.push(msg),
                Err(e) => {
                    notes.push(format!("noname: {e}"));
                    all_ok = false;
                }
            }
        }
        // Stack companions: lobby-multiplayer-rs + littlebit-hermes-rs — installed together and
        // wired into the shared library so all three tools work as one stack.
        for (bin, repo) in [
            ("lobby", "lobby-multiplayer-rs"),
            ("littlebit", "littlebit-hermes-rs"),
        ] {
            if which(bin).is_some() {
                notes.push(format!("{bin}: present"));
            } else if opts.skip_network {
                notes.push(format!("{bin}: missing (network skipped)"));
            } else {
                match install_stack_bin(repo, bin, &local_bin) {
                    Ok(msg) => notes.push(msg),
                    Err(e) => {
                        notes.push(format!("{bin}: {e}"));
                        all_ok = false;
                    }
                }
            }
        }
        // companion CLI tools
        for t in [
            "fd",
            "bat",
            "tokei",
            "ast-grep",
            "hyperfine",
            "shellcheck",
            "rg",
            "jq",
        ] {
            if which(t).is_none() {
                notes.push(format!("{t}: missing (optional)"));
            }
        }
    }

    Step::new("tools", all_ok, notes.join("; "))
}

fn gh_latest_asset(repo: &str, match_fn: fn(&str) -> bool) -> anyhow::Result<(String, String)> {
    let api = format!("https://api.github.com/repos/{repo}/releases/latest");
    let (ok, body) = crate::util::sh("curl", &["-sL", "-H", "User-Agent: hermes-powerkit", &api]);
    if !ok {
        anyhow::bail!("GitHub API request failed for {repo}");
    }
    let v: serde_json::Value = serde_json::from_str(&body)?;
    let tag = v
        .get("tag_name")
        .and_then(|x| x.as_str())
        .unwrap_or("latest")
        .to_string();
    if let Some(assets) = v.get("assets").and_then(|a| a.as_array()) {
        for a in assets {
            let name = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let url = a
                .get("browser_download_url")
                .and_then(|u| u.as_str())
                .unwrap_or("");
            if !url.is_empty() && match_fn(name) {
                return Ok((url.to_string(), name.to_string()));
            }
        }
    }
    anyhow::bail!("no matching asset for {repo} {tag}")
}

fn download_to(url: &str, dest: &Path) -> anyhow::Result<()> {
    let dest_s = dest.to_string_lossy().to_string();
    let (ok, out) = crate::util::sh("curl", &["-sL", "--fail", "-o", &dest_s, url]);
    if !ok {
        anyhow::bail!("download failed: {}", out.lines().last().unwrap_or(""));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dest, fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

fn install_researcher(local_bin: &Path) -> anyhow::Result<String> {
    let (url, name) = gh_latest_asset("LudaLunizz/the-researcher", |n| {
        n.contains("x86_64-linux") && !n.ends_with(".txt")
    })?;
    let dest = local_bin.join("researcher");
    download_to(&url, &dest)?;
    Ok(format!("researcher: {name} -> {}", dest.display()))
}

fn install_noname(local_bin: &Path) -> anyhow::Result<String> {
    let (url, name) = gh_latest_asset("noname-tools/noname", |n| {
        n.contains("x86_64-unknown-linux") && n.ends_with(".tar.gz")
    })?;
    let tmp = std::env::temp_dir().join(format!("pk-noname-{}", crate::util::now_ts()));
    let _ = fs::create_dir_all(&tmp);
    let archive = tmp.join(&name);
    download_to(&url, &archive)?;
    let (ok, out) = crate::util::sh(
        "tar",
        &[
            "-xzf",
            &archive.to_string_lossy(),
            "-C",
            &tmp.to_string_lossy(),
        ],
    );
    if !ok {
        anyhow::bail!("tar failed: {}", out.lines().last().unwrap_or(""));
    }
    // find the noname binary in the extracted tree
    let mut found: Option<PathBuf> = None;
    if let Ok(rd) = fs::read_dir(&tmp) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && p.file_name().map(|n| n == "noname").unwrap_or(false) {
                found = Some(p);
            } else if p.is_dir() {
                let cand = p.join("noname");
                if cand.is_file() {
                    found = Some(cand);
                }
            }
        }
    }
    let src = found.ok_or_else(|| anyhow::anyhow!("noname binary not found in archive"))?;
    let dest = local_bin.join("noname");
    fs::copy(&src, &dest)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
    }
    let _ = fs::remove_dir_all(&tmp);
    Ok(format!("noname: {name} -> {}", dest.display()))
}

/// Install one sibling stack tool from its GitHub repo: clone into `~/.local/src/<repo>`,
/// build the release binary, copy it to `~/.local/bin/<bin>`, and file the repo's shipped
/// skills into the shared library (`~/.agents/skills/<category>/<skill>`).
fn install_stack_bin(repo: &str, bin: &str, local_bin: &Path) -> anyhow::Result<String> {
    let url = format!("https://github.com/Hermes-cli-rs/{repo}.git");
    let src = crate::util::home().join(".local/src").join(repo);
    if !src.join("Cargo.toml").exists() {
        if let Some(parent) = src.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let src_s = src.to_string_lossy().to_string();
        let (ok, out) = crate::util::sh("git", &["clone", "--depth", "1", "--quiet", &url, &src_s]);
        if !ok || !src.join("Cargo.toml").exists() {
            anyhow::bail!("clone failed ({url}): {}", out.lines().last().unwrap_or(""));
        }
    } else {
        let src_s = src.to_string_lossy().to_string();
        let _ = crate::util::sh("git", &["-C", &src_s, "pull", "--ff-only", "--quiet"]);
    }
    let manifest = src.join("Cargo.toml").to_string_lossy().to_string();
    let (ok, out) = crate::util::sh(
        "cargo",
        &[
            "build",
            "--release",
            "--locked",
            "--manifest-path",
            &manifest,
        ],
    );
    if !ok {
        anyhow::bail!("build failed: {}", out.lines().last().unwrap_or(""));
    }
    let built = src.join("target/release").join(bin);
    let dest = local_bin.join(bin);
    fs::copy(&built, &dest)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
    }
    let mut skills_copied = 0usize;
    let skills_src = src.join("skills");
    let shared = crate::util::home().join(".agents/skills");
    if skills_src.is_dir() {
        if let Ok(cats) = fs::read_dir(&skills_src) {
            for cat in cats.flatten() {
                let cat_path = cat.path();
                if !cat_path.is_dir() {
                    continue;
                }
                let cat_name = cat.file_name();
                if let Ok(skills) = fs::read_dir(&cat_path) {
                    for sk in skills.flatten() {
                        let sk_path = sk.path();
                        if !sk_path.join("SKILL.md").is_file() {
                            continue;
                        }
                        let sk_name = sk.file_name();
                        let dst = shared.join(&cat_name).join(&sk_name);
                        if !dst.exists() && crate::util::copy_dir_all(&sk_path, &dst).is_ok() {
                            skills_copied += 1;
                        }
                    }
                }
            }
        }
    }
    Ok(format!(
        "{bin}: built from {repo} -> {} ({skills_copied} skill(s) filed)",
        dest.display()
    ))
}

fn install_researcher_skills() {
    let shared = crate::util::home().join(".agents/skills");
    let _ = fs::create_dir_all(&shared);
    let tmp = std::env::temp_dir().join(format!("pk-researcher-{}", crate::util::now_ts()));
    let _ = fs::remove_dir_all(&tmp);
    let tmp_s = tmp.to_string_lossy().to_string();
    let (ok, _) = crate::util::sh(
        "git",
        &[
            "clone",
            "--depth",
            "1",
            "--quiet",
            "https://github.com/LudaLunizz/the-researcher.git",
            &tmp_s,
        ],
    );
    if !ok {
        return;
    }
    for skill in ["researcher", "load-context", "mark", "topic"] {
        let src = tmp.join("skills").join(skill);
        if src.is_dir() {
            let dest = shared.join(skill);
            let _ = copy_dir_all(&src, &dest);
        }
    }
    let _ = fs::remove_dir_all(&tmp);
}

pub fn wire_subscriptions(hermes_home: &Path) -> Step {
    let mut notes: Vec<String> = Vec::new();
    let mut ok = true;

    for (cli, cred) in [
        (
            "claude",
            crate::util::home().join(".claude/.credentials.json"),
        ),
        ("codex", crate::util::home().join(".codex/auth.json")),
    ] {
        let installed = which(cli).is_some();
        let logged_in = cred.exists();
        notes.push(format!(
            "{cli}: {} / {}",
            if installed { "installed" } else { "missing" },
            if logged_in {
                "logged in"
            } else {
                "not logged in"
            }
        ));
        if !installed {
            ok = false;
        }
    }

    let hermes = which("hermes")
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "hermes".to_string());
    let (ok_auth, out_auth) =
        crate::util::sh_home(&hermes, &["auth", "status", "openai-codex"], hermes_home);
    notes.push(format!(
        "hermes openai-codex OAuth: {}",
        if ok_auth {
            out_auth.lines().last().unwrap_or("ok").trim().to_string()
        } else {
            "not configured — run `hermes auth add openai-codex`".to_string()
        }
    ));
    let _ = crate::util::sh_home(
        &hermes,
        &["config", "set", "auth.adopt_external_logins", "true"],
        hermes_home,
    );

    Step::new("subscriptions", ok, notes.join("; "))
}

/// Find an installed plugin directory by name inside a Hermes `plugins/` root (category folders
/// and loose folders both supported). Hidden dirs and `node_modules` are skipped.
pub fn find_plugin_dir(plugins_root: &Path, name: &str) -> Option<PathBuf> {
    fn walk(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
        if depth > 4 || !dir.is_dir() {
            return None;
        }
        let Ok(rd) = fs::read_dir(dir) else {
            return None;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.path());
        for e in entries {
            let p = e.path();
            if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let entry_name = e.file_name().to_string_lossy().to_string();
            if entry_name.starts_with('.') || entry_name == "node_modules" {
                continue;
            }
            if entry_name == name && p.join("plugin.yaml").is_file() {
                return Some(p);
            }
            if let Some(found) = walk(&p, name, depth + 1) {
                return Some(found);
            }
        }
        None
    }
    walk(plugins_root, name, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_plugins_under_category_folders() {
        let root = std::env::temp_dir().join(format!(
            "pk-plugins-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let d = root.join("autonomous-ai-agents/agent-checkpoint");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("plugin.yaml"), "name: agent-checkpoint\n").unwrap();
        fs::create_dir_all(root.join("software-development/empty")).unwrap();
        assert_eq!(find_plugin_dir(&root, "agent-checkpoint"), Some(d.clone()));
        assert!(find_plugin_dir(&root, "docs-drift").is_none());
        let _ = fs::remove_dir_all(&root);
    }
}
