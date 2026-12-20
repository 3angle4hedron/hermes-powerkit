mod app_doctor;
mod backup;
mod bench;
mod capacity;
mod categories;
mod consolidate;
mod doctor;
mod guard;
mod gui;
mod hermes_patch;
mod knowledge;
mod lessons;
mod littlebit;
mod littlebit_packs;
mod littlebit_wire;
mod private_profiles;
mod profiles;
mod reset;
mod rtk;
mod rules_hook;
mod sandbox;
mod scan;
mod setup;
mod sidebar_plugin;
mod stack;
mod subscriptions;
mod team;
mod themes;
mod tokens;
mod usage;
mod util;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

use util::{ask, load_settings, save_settings, Settings, Step};

#[derive(Parser, Debug)]
#[command(
    name = "hermes-powerkit",
    version,
    about = "One-shot Hermes Agent setup with consolidated soul, skills, compression and build rules"
)]
struct Cli {
    /// Where the Powerkit lives / where generated files go. Asked interactively when omitted.
    #[arg(long, global = true)]
    dest: Option<PathBuf>,
    /// Backup drive root (default `/media/<user>/Backup`, derived from the login user)
    #[arg(long, global = true)]
    backup_root: Option<PathBuf>,
    /// Don't ask questions; use defaults
    #[arg(long, short = 'y', global = true)]
    yes: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Install / repair the whole setup (asks where things go, then consolidates)
    Setup {
        #[arg(long)]
        skip_tools: bool,
        #[arg(long)]
        skip_network: bool,
    },
    /// Back up ~/.hermes, keep providers + keys, rebuild everything else
    Reset,
    /// Merge skill libraries and fold LESSONS.md into skill bodies
    Consolidate,
    /// List (or --apply) home builds that belong on the backup drive
    BackupHome {
        #[arg(long)]
        apply: bool,
        /// Remove originals after the copy is verified
        #[arg(long)]
        move_originals: bool,
    },
    /// Check tools, config, LSP, plugins, researcher, noname
    Doctor,
    /// Check the running Hermes app: gateway, group chats, plugin load failures, and with
    /// --live whether every guild seat answers on its own provider (not a silent fallback)
    AppDoctor {
        /// Ask each guild seat a one-line question (costs a few tokens per seat)
        #[arg(long)]
        live: bool,
    },
    /// Auto-guarantee agent-made rules, skills and plugins: build/deploy rules, check skills,
    /// plugins, sidebar membership and stack-sync, fixing what is stale
    Guard {
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
        /// Run after an agent wrote a rule/skill/plugin and confirm the guarantee
        #[arg(long)]
        after_lesson: bool,
        /// Cheap session-start mode: mtimes only; skip sidebar HTTP and stack-sync
        #[arg(long)]
        session: bool,
        /// Print only failures (and the final verdict)
        #[arg(long)]
        quiet: bool,
        /// Rules repo override (default: env, cwd, then ~/projects/lobotomy-stack/hermes-powerkit)
        #[arg(long)]
        repo: Option<PathBuf>,
        /// Home root override (default $HOME; test isolation uses a temp dir)
        #[arg(long)]
        home: Option<PathBuf>,
        /// Hermes home override (default `$HERMES_HOME` or `<home>/.hermes`)
        #[arg(long)]
        hermes_home: Option<PathBuf>,
        /// Webapp gateway port for the sidebar items API (default: webapp.port or 9120)
        #[arg(long)]
        port: Option<u16>,
        /// Skip the sidebar items API check
        #[arg(long)]
        no_sidebar: bool,
        /// Skip the stack-sync check
        #[arg(long)]
        no_stack: bool,
    },
    /// Run a disposable Linux isolation pilot without touching live profiles
    SandboxCheck {
        /// Private directory for synthetic inputs and retained test evidence
        #[arg(long)]
        workspace: PathBuf,
    },
    #[command(hide = true)]
    SandboxProbe {
        outside: PathBuf,
        address: String,
        host_ns: u64,
    },
    /// Merge every skill from every profile into the shared library the default profile reads
    DefaultSkills,
    /// Scan the backup drive, the home directory and mounted volumes for skills, Hermes / AI
    /// builds, prompt files and knowledge bases; import missing skills into the shared library
    Scan {
        /// Comma separated roots (default: backup drive + home + removable mounts)
        #[arg(long, value_delimiter = ',')]
        roots: Vec<String>,
        /// Only report what would be imported
        #[arg(long)]
        dry_run: bool,
        /// Directory depth limit (default 9)
        #[arg(long)]
        max_depth: Option<usize>,
    },
    /// File every skill in the shared library under its category folder (security/, website-builder/, 3d-printing/, …)
    OrganizeSkills {
        /// Show what would move, change nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Rebase every profile's SOUL.md on the default SOUL (fill missing / upgrade auto-seeded templates; custom SOULs untouched)
    SyncSouls,
    /// Build a LittleBit local-model pack for the default profile and every profile kept (under ~/.local/share/littlebit/packs)
    LittlebitPacks {
        /// Rebuild existing packs (littlebit archives the old one under attic/)
        #[arg(long)]
        force: bool,
        /// Show what would be built, change nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Audit gate for local models: `littlebit packs verify`, list per-profile packs, fail on any not-ok
    VerifyModels {
        /// LittleBit root (default ~/.local/share/littlebit)
        #[arg(long)]
        root: Option<PathBuf>,
    },
    /// Wire the LittleBit seat alias (model.aliases.littlebit) + local-seat SOUL section into profiles
    LittlebitWire {
        /// One profile name (`default` for the root profile)
        #[arg(long, conflicts_with = "all")]
        profile: Option<String>,
        /// Every profile, including the default profile
        #[arg(long)]
        all: bool,
        /// Show what would change, write nothing
        #[arg(long)]
        dry_run: bool,
        /// Print the per-profile report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Tiny models: compound packs, multi-seat runtime, status (LittleBit)
    Tiny {
        #[command(subcommand)]
        action: TinyCmd,
    },
    /// Install the bundled black-purple theme (skin + dashboard) without overriding a chosen theme
    Themes {
        #[command(subcommand)]
        action: ThemesCmd,
    },
    /// Install the stock Sidebar plugin (full left sidebar) into the default home + every profile
    Sidebar {
        /// Show what would change, write nothing
        #[arg(long)]
        dry_run: bool,
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Whole-stack status: binaries, services, hubs, profiles, LittleBit packs
    StackStatus {
        /// Print the status as JSON
        #[arg(long)]
        json: bool,
    },
    /// Compressed local knowledge base: ingest / list / search / stats / cat
    Knowledge {
        #[command(subcommand)]
        action: KnowledgeCmd,
    },
    /// Token usage and cost report (Hermes state DBs + The Researcher usage) plus knowledge savings
    Usage,
    /// Scan this machine and report the max agents it can hold, per Hermes version (live)
    Capacity {
        /// Print the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Create a profile: asks what the agent is for, then writes its SOUL from the default's
    NewProfile {
        /// Profile name (asked when omitted)
        name: Option<String>,
        /// What the agent is for — one or two sentences (asked when omitted)
        #[arg(long)]
        purpose: Option<String>,
    },
    /// Build the specialized agent team from assets/team.json (focused skills in each profile, old profiles archived then retired)
    BuildAgents {
        /// Write changes: create/refresh profiles, copy focused skills, archive + retire old profiles
        #[arg(long)]
        apply: bool,
        /// Show the plan only (default when --apply is absent)
        #[arg(long, conflicts_with = "apply")]
        dry_run: bool,
        /// Keep old profiles in place (skip the retire step)
        #[arg(long)]
        keep_old: bool,
        /// Refresh only the team profiles' SOUL + description from assets/team.json; leave each
        /// profile's skills and plugins untouched (safe when other processes sync skills in)
        #[arg(long)]
        souls_only: bool,
    },
    /// Rebuild local private profiles from the gitignored manifest (~/.hermes/powerkit-private/profiles.json)
    BuildPrivateProfiles {
        /// Write changes: archive old SOUL/config, create/refresh profiles, copy skills, lock, build packs
        #[arg(long)]
        apply: bool,
        /// Show the plan only (default when --apply is absent)
        #[arg(long, conflicts_with = "apply")]
        dry_run: bool,
        /// Recopy the full shared skill library even when the profile already has every skill
        #[arg(long)]
        force: bool,
        /// Manifest path (default ~/.hermes/powerkit-private/profiles.json)
        #[arg(long)]
        manifest: Option<PathBuf>,
        /// Print the step results as JSON
        #[arg(long)]
        json: bool,
    },
    /// Measure cold start, council planning wall time and heuristic token estimate on this host
    Bench {
        /// Samples per measurement (default 5)
        #[arg(long, default_value_t = 5)]
        samples: usize,
        /// Council question to plan for
        #[arg(long)]
        question: Option<String>,
        /// Simulated active users for effort scaling (default 3)
        #[arg(long, default_value_t = 3)]
        users: u32,
        /// Path to the lobby binary (default: PATH or $LOBBY_BIN)
        #[arg(long)]
        lobby: Option<PathBuf>,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
        /// Print Markdown instead of text
        #[arg(long)]
        markdown: bool,
        /// Also write the report to this file
        #[arg(long)]
        out: Option<PathBuf>,
        /// Replace selected profile names with profile-1, profile-2, … (public docs)
        #[arg(long)]
        redact: bool,
    },
    /// Open the egui window
    Gui,
    /// Subscription / OAuth coding CLI registry: list, status, setup, use, providers
    Subscriptions {
        #[command(subcommand)]
        action: SubscriptionsCmd,
    },
    /// Token usage ON/OFF switch (backs up / restores the profile model config)
    Tokens {
        #[command(subcommand)]
        action: TokensCmd,
    },
    /// Rule router: core rules always on + top-K task-relevant pool rules (LittleBit logic)
    Rules {
        #[command(subcommand)]
        action: RulesCmd,
    },
}

#[derive(Subcommand, Debug)]
enum RulesCmd {
    /// Build the machine rule index (~/.local/share/powerkit/rules-index.json)
    Index {
        /// Print the index summary as JSON
        #[arg(long)]
        json: bool,
    },
    /// Select core + task-relevant rules for a task and print the assembled prompt block
    Route {
        /// Task text to route against (user message / intent)
        #[arg(long)]
        task: String,
        /// Print the route result as JSON
        #[arg(long)]
        json: bool,
        /// Load every rule (safety valve; ignores top-k and max-chars)
        #[arg(long)]
        full: bool,
        /// Maximum pool rules routed for the task (default 12)
        #[arg(long, default_value_t = hermes_rules::route::DEFAULT_TOP_K)]
        top_k: usize,
        /// Hard character cap for the assembled block (default 8192)
        #[arg(long, default_value_t = hermes_rules::route::DEFAULT_MAX_CHARS)]
        max_chars: usize,
        /// Let the local LittleBit seat pick among keyword candidates (falls back on failure)
        #[arg(long)]
        model: bool,
        /// Ignore the task-hash cache (still writes the fresh result)
        #[arg(long)]
        no_cache: bool,
        /// Rule repo root override (default: Powerkit root when it has rules/modules)
        #[arg(long)]
        repo: Option<PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
enum ThemesCmd {
    /// Copy skin + dashboard theme into each home and set display.skin/dashboard.theme when unset/default
    Install {
        /// One profile name (`default` for the root profile)
        #[arg(long, conflicts_with = "all")]
        profile: Option<String>,
        /// Every profile, including the default profile
        #[arg(long)]
        all: bool,
        /// Show what would change, write nothing
        #[arg(long)]
        dry_run: bool,
        /// Print the per-profile report as JSON
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum TinyCmd {
    /// Compound packs, recorded seats and pack-verify status
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Build one compound pack from 2+ verified source packs
    Compound {
        /// Output compound pack slug
        #[arg(long)]
        name: String,
        /// Comma separated source pack ids (at least two)
        #[arg(long, value_delimiter = ',')]
        packs: Vec<String>,
        /// Archive an existing compound pack before rebuilding
        #[arg(long)]
        force: bool,
    },
    /// Multi-seat tiny-model runtime (thin wrapper over `littlebit multi`)
    Seats {
        #[command(subcommand)]
        action: SeatsCmd,
    },
}

#[derive(Subcommand, Debug)]
enum SeatsCmd {
    /// Start seats on auto-free ports: `--seat NAME=MODEL[:PORT]` (repeat)
    Start {
        #[arg(long = "seat", required = true)]
        seat: Vec<String>,
    },
    /// Stop one seat (--name) or all recorded seats
    Stop {
        #[arg(long)]
        name: Option<String>,
    },
    /// Show the port/memory plan without spawning anything
    Plan {
        #[arg(long = "seat", required = true)]
        seat: Vec<String>,
    },
}

#[derive(Subcommand, Debug)]
enum SubscriptionsCmd {
    /// Show every known, installed and discovered subscription CLI with auth state
    List {
        #[arg(long)]
        json: bool,
    },
    /// Summarize installed/auth CLIs, Hermes default model and token-switch state
    Status,
    /// Print (or --run) a CLI's login command
    Setup {
        id: String,
        /// Run the interactive login command in this terminal
        #[arg(long)]
        run: bool,
    },
    /// Set a CLI's native provider/model as the profile's Hermes default
    Use {
        id: String,
        /// Hermes profile name (default: the default profile)
        #[arg(long)]
        profile: Option<String>,
        /// Override the provider's default model
        #[arg(long)]
        model: Option<String>,
    },
    /// List Hermes's native OAuth/subscription and API-key providers with live auth status
    Providers {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum TokensCmd {
    /// Show token-switch state and current provider/model
    Status {
        #[arg(long)]
        profile: Option<String>,
    },
    /// Restore the backed-up model config (token usage ON)
    On {
        #[arg(long)]
        profile: Option<String>,
    },
    /// Stop metered API calls: switch to the local endpoint or a dead loopback endpoint
    Off {
        #[arg(long)]
        profile: Option<String>,
        /// local (free local endpoint) or off (dead loopback endpoint); default auto
        #[arg(long)]
        mode: Option<String>,
        /// Override the local OpenAI-compatible base URL
        #[arg(long)]
        local_url: Option<String>,
        /// Override the local model id
        #[arg(long)]
        local_model: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum KnowledgeCmd {
    /// Compress documents from knowledge roots into ~/.local/share/powerkit/knowledge
    Ingest {
        /// Comma separated roots (default: Researcher staged library + backup-drive compression KB dirs)
        #[arg(long, value_delimiter = ',')]
        roots: Vec<String>,
        /// Maximum documents to consider (default 200)
        #[arg(long)]
        max_docs: Option<usize>,
    },
    /// List indexed documents
    List,
    /// Search titles, summaries, tags and sources
    Search {
        /// Case-insensitive query
        query: String,
    },
    /// Total original vs compressed bytes and estimated token savings
    Stats,
    /// Decompress one document (id or unique prefix) and print its text
    Cat {
        /// Document id (or unique prefix)
        id: String,
    },
}

fn print_steps(steps: &[Step]) {
    for s in steps {
        println!("{} {}: {}", if s.ok { "✓" } else { "✗" }, s.name, s.detail);
    }
}

fn resolve_settings(cli: &Cli) -> Settings {
    let mut s = load_settings();
    let from_env = std::env::var("HERMES_POWERKIT_ROOT").ok();
    if let Some(d) = &cli.dest {
        s.install_root = d.to_string_lossy().to_string();
    } else if let Some(e) = from_env {
        s.install_root = e;
    } else {
        let default_root = s.install_root.clone();
        if !cli.yes && std::io::IsTerminal::is_terminal(&std::io::stdin()) {
            let answer = ask(
                "Where should the Powerkit live and place what it builds?",
                &default_root,
            );
            s.install_root = answer;
        }
    }
    if let Some(b) = &cli.backup_root {
        s.backup_root = b.to_string_lossy().to_string();
    }
    s
}

fn main() {
    let cli = Cli::parse();
    if let Some(Cmd::Guard {
        json,
        after_lesson,
        session,
        quiet,
        repo,
        home,
        hermes_home,
        port,
        no_sidebar,
        no_stack,
    }) = &cli.cmd
    {
        let home_dir = home.clone().unwrap_or_else(util::home);
        let hh = hermes_home.clone().unwrap_or_else(|| {
            if home.is_some() {
                home_dir.join(".hermes")
            } else {
                util::hermes_home()
            }
        });
        let opts = guard::GuardOpts {
            home: home_dir,
            hermes_home: hh,
            repo: repo.clone(),
            session: *session,
            after_lesson: *after_lesson,
            no_stack: *no_stack,
            no_sidebar: *no_sidebar,
            port: *port,
            stack_root: None,
        };
        let rep = guard::run(&opts);
        if *json {
            println!(
                "{}",
                serde_json::to_string_pretty(&rep).unwrap_or_else(|_| "{}".to_string())
            );
        } else if *quiet {
            for c in rep.checks.iter().filter(|c| !c.ok) {
                println!("✗ guard:{} [{}] {}", c.name, c.status, c.detail);
                for r in &c.remaining {
                    println!("    remaining: {r}");
                }
            }
            if rep.ok {
                println!("guard: IN SYNC (mode {})", rep.mode);
            } else {
                println!("guard: DRIFT — {} item(s) remain", rep.remaining.len());
            }
        } else {
            println!("{}", rep.render_text());
        }
        if !rep.ok {
            std::process::exit(1);
        }
        return;
    }
    if let Some(Cmd::Bench {
        samples,
        question,
        users,
        lobby,
        json,
        markdown,
        out,
        redact,
    }) = &cli.cmd
    {
        let opts = bench::BenchOpts {
            samples: *samples,
            question: question
                .clone()
                .unwrap_or_else(|| bench::DEFAULT_QUESTION.to_string()),
            users: *users,
            lobby: lobby.clone(),
            json: *json,
            markdown: *markdown,
            out: out.clone(),
            redact: *redact,
        };
        match bench::run(&opts) {
            Ok(text) => {
                println!("{text}");
                if let Some(path) = out {
                    eprintln!("wrote {}", path.display());
                }
            }
            Err(err) => {
                eprintln!("bench: {err}");
                std::process::exit(1);
            }
        }
        return;
    }
    let pilot = match &cli.cmd {
        Some(Cmd::SandboxCheck { workspace }) => Some(sandbox::check(workspace)),
        Some(Cmd::SandboxProbe {
            outside,
            address,
            host_ns,
        }) => Some(sandbox::probe(outside, address, *host_ns)),
        _ => None,
    };
    if let Some(result) = pilot {
        if let Err(err) = result {
            eprintln!("sandbox: {err:#}");
            std::process::exit(1);
        }
        return;
    }
    let mut s = resolve_settings(&cli);
    let root = PathBuf::from(&s.install_root);

    match cli.cmd {
        Some(
            Cmd::SandboxCheck { .. }
            | Cmd::SandboxProbe { .. }
            | Cmd::Bench { .. }
            | Cmd::Guard { .. },
        ) => {
            unreachable!()
        }
        None | Some(Cmd::Gui) => {
            let _ = save_settings(&s);
            gui::run_gui();
        }
        Some(Cmd::Setup {
            skip_tools,
            skip_network,
        }) => {
            if !cli.yes && std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                let answer = ask(&format!("Run setup into {}?", root.display()), "Y");
                if answer.eq_ignore_ascii_case("n") {
                    println!("aborted");
                    return;
                }
            }
            let _ = save_settings(&s);
            let opts = setup::SetupOpts {
                install_root: root.clone(),
                skip_tools,
                skip_network,
            };
            let steps = setup::run_setup(&opts);
            print_steps(&steps);
            if steps.iter().any(|x| !x.ok) {
                std::process::exit(1);
            }
        }
        Some(Cmd::Reset) => {
            if !cli.yes && std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                let answer = ask(
                    "Reset ~/.hermes (backup first; providers + keys kept)?",
                    "Y",
                );
                if answer.eq_ignore_ascii_case("n") {
                    println!("aborted");
                    return;
                }
            }
            let _ = save_settings(&s);
            let steps = reset::run(&root);
            print_steps(&steps);
            if steps.iter().any(|x| !x.ok) {
                std::process::exit(1);
            }
        }
        Some(Cmd::Consolidate) => {
            let _ = save_settings(&s);
            // Best-effort: ingest lessons/audit/corrections into SOUL rules and deploy before
            // the consolidation pass syncs profile SOULs.
            if let Some(st) = rules_hook::run_auto_apply(&root) {
                print_steps(&[st]);
            }
            let rep = consolidate::run(&root);
            println!(
                "✓ consolidate: {} skills in shared library, {} copied in, {} duplicates archived, {} lesson(s) folded into {} skill(s)",
                rep.shared_skill_count,
                rep.copied_in,
                rep.dupes_archived,
                rep.lessons_absorbed,
                rep.lessons_touched
            );
            println!(
                "✓ default profile: {} skill(s) visible, {} copied from other profiles",
                rep.default_shared_skill_count, rep.default_copied
            );
            for e in &rep.errors {
                println!("✗ {e}");
            }
            if !rep.errors.is_empty() {
                std::process::exit(1);
            }
        }
        Some(Cmd::BackupHome {
            apply,
            move_originals,
        }) => {
            s.backup_root = s.backup_root.trim().to_string();
            let steps = backup::run(&PathBuf::from(&s.backup_root), apply, move_originals);
            print_steps(&steps);
            if steps.iter().any(|x| !x.ok) {
                std::process::exit(1);
            }
        }
        Some(Cmd::Doctor) => {
            let steps = doctor::run(&root);
            print_steps(&steps);
            if steps.iter().any(|x| !x.ok) {
                std::process::exit(1);
            }
        }
        Some(Cmd::AppDoctor { live }) => {
            let steps = app_doctor::run(live);
            print_steps(&steps);
            if steps.iter().any(|x| !x.ok) {
                std::process::exit(1);
            }
        }
        Some(Cmd::DefaultSkills) => {
            let _ = save_settings(&s);
            let rep = profiles::sync_default_skills();
            let st = profiles::ensure_default_sees_shared();
            println!(
                "{} {}: {}",
                if st.ok { "✓" } else { "✗" },
                st.name,
                st.detail
            );
            println!(
                "✓ default-skills-sync: {} skill(s) in the shared library, {} copied in from {} profile(s)",
                rep.shared_skill_count, rep.copied, rep.profiles_scanned
            );
            for e in &rep.errors {
                println!("✗ {e}");
            }
            if !st.ok || !rep.errors.is_empty() {
                std::process::exit(1);
            }
        }
        Some(Cmd::Scan {
            roots,
            dry_run,
            max_depth,
        }) => {
            let _ = save_settings(&s);
            let opts = scan::ScanOpts {
                roots: roots.into_iter().map(PathBuf::from).collect(),
                max_depth: max_depth.unwrap_or(9),
                dry_run,
            };
            let rep = scan::scan_and_report(&root, &opts);
            println!(
                "✓ scan: {} dir(s), {} file(s) across {}",
                rep.dirs_scanned,
                rep.files_seen,
                rep.roots.join(", ")
            );
            println!(
                "✓ skills: {} found, {} imported into ~/.agents/skills{}, {} already present",
                rep.skills_found,
                rep.skills_imported,
                if dry_run { " (dry run)" } else { "" },
                rep.skills_present
            );
            if !rep.imported_skills.is_empty() {
                println!("  imported: {}", rep.imported_skills.join(", "));
            }
            if rep.researcher_staged > 0 || !rep.researcher_sets.is_empty() {
                println!(
                    "✓ researcher: {} doc(s) staged into {}{} (sets: {})",
                    rep.researcher_staged,
                    rep.researcher_library,
                    if dry_run { " (dry run)" } else { "" },
                    rep.researcher_sets.join(", ")
                );
            }
            println!(
                "✓ found: {} knowledge base(s), {} pack dir(s), {} SOUL file(s), {} rule file(s), {} rust project(s), {} hermes/AI build dir(s)",
                rep.knowledge_bases.len(),
                rep.packs.len(),
                rep.soul_files.len(),
                rep.rule_files.len(),
                rep.rust_projects,
                rep.hermes_builds.len()
            );
            for e in &rep.errors {
                println!("✗ {e}");
            }
            println!(
                "report: {}/scan-report.json · {}/knowledge-base.md",
                root.display(),
                root.display()
            );
        }
        Some(Cmd::OrganizeSkills { dry_run }) => {
            let _ = save_settings(&s);
            let shared = util::home().join(".agents/skills");
            let hh = util::hermes_home();
            let reports = categories::organize_everything(&shared, &hh, !dry_run);
            let mut failed = false;
            for (label, rep) in reports {
                println!(
                    "{}organize {label}: {} skill(s)/plugin(s): {} already filed, {} {}, {} refiled, {} archived duplicate(s), {} unfiled (other), {} error(s)",
                    if dry_run { "would " } else { "" },
                    rep.skills_total,
                    rep.already_filed,
                    rep.moved,
                    if dry_run { "would move" } else { "moved" },
                    rep.refiled,
                    rep.dupes_archived,
                    rep.unfiled_other,
                    rep.errors.len()
                );
                for (cat, n) in &rep.by_category {
                    println!("  {cat:<22} {n}");
                }
                for e in &rep.errors {
                    println!("✗ {e}");
                }
                if !rep.errors.is_empty() {
                    failed = true;
                }
            }
            if failed {
                std::process::exit(1);
            }
        }
        Some(Cmd::LittlebitPacks { force, dry_run }) => {
            let _ = save_settings(&s);
            let st = littlebit_packs::run(
                &util::hermes_home(),
                &littlebit_packs::default_root(),
                !dry_run,
                force,
            );
            println!(
                "{} {}: {}",
                if st.ok { "✓" } else { "✗" },
                st.name,
                st.detail
            );
            if !st.ok {
                std::process::exit(1);
            }
        }
        Some(Cmd::VerifyModels { root }) => {
            let _ = save_settings(&s);
            let root = root.unwrap_or_else(littlebit_packs::default_root);
            let st = littlebit_packs::verify_models(&root);
            println!(
                "{} {}: {}",
                if st.ok { "✓" } else { "✗" },
                st.name,
                st.detail
            );
            if !st.ok {
                std::process::exit(1);
            }
        }
        Some(Cmd::LittlebitWire {
            profile,
            all,
            dry_run,
            json,
        }) => {
            let _ = save_settings(&s);
            let rep = littlebit_wire::run(
                &util::hermes_home(),
                &littlebit_wire::WireOpts {
                    profile,
                    all,
                    dry_run,
                },
            );
            if json {
                match serde_json::to_string_pretty(&rep) {
                    Ok(text) => println!("{text}"),
                    Err(e) => {
                        eprintln!("✗ littlebit-wire json: {e}");
                        std::process::exit(1);
                    }
                }
            } else {
                println!("{}", littlebit_wire::format_report(&rep));
            }
            if !rep.ok() {
                std::process::exit(1);
            }
        }
        Some(Cmd::Themes { action }) => {
            let _ = save_settings(&s);
            match action {
                ThemesCmd::Install {
                    profile,
                    all,
                    dry_run,
                    json,
                } => {
                    let rep = themes::run(
                        &util::hermes_home(),
                        &themes::ThemeOpts {
                            profile,
                            all,
                            dry_run,
                        },
                    );
                    if json {
                        match serde_json::to_string_pretty(&rep) {
                            Ok(text) => println!("{text}"),
                            Err(e) => {
                                eprintln!("✗ themes json: {e}");
                                std::process::exit(1);
                            }
                        }
                    } else {
                        println!("{}", themes::format_report(&rep));
                    }
                    if !rep.ok() {
                        std::process::exit(1);
                    }
                }
            }
        }
        Some(Cmd::Sidebar { dry_run, json }) => {
            let _ = save_settings(&s);
            let attic = root.join("attic");
            let rep = sidebar_plugin::run(&util::hermes_home(), &attic, dry_run);
            if json {
                match serde_json::to_string_pretty(&rep) {
                    Ok(text) => println!("{text}"),
                    Err(e) => {
                        eprintln!("✗ sidebar json: {e}");
                        std::process::exit(1);
                    }
                }
            } else {
                println!("{}", sidebar_plugin::format_report(&rep));
            }
            if !rep.ok() {
                std::process::exit(1);
            }
        }
        Some(Cmd::Tiny { action }) => {
            let _ = save_settings(&s);
            match action {
                TinyCmd::Status { json } => {
                    let st = littlebit::collect_status();
                    if json {
                        match serde_json::to_string_pretty(&littlebit::status_json(&st)) {
                            Ok(text) => println!("{text}"),
                            Err(e) => {
                                eprintln!("✗ tiny status json: {e}");
                                std::process::exit(1);
                            }
                        }
                    } else {
                        println!("{}", littlebit::format_status_table(&st));
                    }
                    if !st.errors.is_empty() {
                        std::process::exit(1);
                    }
                }
                TinyCmd::Compound { name, packs, force } => {
                    match littlebit::compound_build(&name, &packs, force) {
                        Ok(out) => println!("{out}"),
                        Err(e) => {
                            eprintln!("✗ {e}");
                            std::process::exit(1);
                        }
                    }
                }
                TinyCmd::Seats { action } => match action {
                    SeatsCmd::Start { seat } => match littlebit::seats_start(&seat) {
                        Ok(out) => println!("{out}"),
                        Err(e) => {
                            eprintln!("✗ {e}");
                            std::process::exit(1);
                        }
                    },
                    SeatsCmd::Stop { name } => match littlebit::seats_stop(name.as_deref()) {
                        Ok(out) => println!("{out}"),
                        Err(e) => {
                            eprintln!("✗ {e}");
                            std::process::exit(1);
                        }
                    },
                    SeatsCmd::Plan { seat } => match littlebit::seats_plan(&seat) {
                        Ok(out) => println!("{out}"),
                        Err(e) => {
                            eprintln!("✗ {e}");
                            std::process::exit(1);
                        }
                    },
                },
            }
        }
        Some(Cmd::StackStatus { json }) => {
            let _ = save_settings(&s);
            let st = stack::collect_default();
            if json {
                match serde_json::to_string_pretty(&st) {
                    Ok(text) => println!("{text}"),
                    Err(e) => {
                        eprintln!("✗ stack-status json: {e}");
                        std::process::exit(1);
                    }
                }
            } else {
                println!("{}", st.table());
            }
            if !st.ok {
                std::process::exit(1);
            }
        }
        Some(Cmd::Knowledge { action }) => {
            let _ = save_settings(&s);
            match action {
                KnowledgeCmd::Ingest { roots, max_docs } => {
                    let opts = knowledge::IngestOpts {
                        roots: roots.into_iter().map(PathBuf::from).collect(),
                        max_docs: max_docs.unwrap_or(knowledge::DEFAULT_MAX_DOCS),
                    };
                    let backup = PathBuf::from(&s.backup_root);
                    let rep = knowledge::ingest(&opts, &backup);
                    println!(
                        "✓ knowledge ingest: {} candidate(s) from [{}] — {} ingested, {} already indexed, {} duplicate(s), {} pdf skipped, {} empty skipped, {} error(s)",
                        rep.candidates,
                        rep.roots.join(", "),
                        rep.ingested,
                        rep.skipped_existing,
                        rep.duplicates,
                        rep.pdf_skipped,
                        rep.empty_skipped,
                        rep.errors.len()
                    );
                    println!("  library: {}", knowledge::format_stats(&rep.stats));
                    println!("  store: {}", knowledge::store_root().display());
                    for e in &rep.errors {
                        println!("✗ {e}");
                    }
                    if !rep.errors.is_empty() {
                        std::process::exit(1);
                    }
                }
                KnowledgeCmd::List => {
                    let cards = knowledge::list_cards_at(&knowledge::store_root());
                    if cards.is_empty() {
                        println!("no documents indexed — run `hermes-powerkit knowledge ingest`");
                    } else {
                        for c in &cards {
                            println!("{}", knowledge::format_card(c));
                        }
                        println!("{} document(s)", cards.len());
                    }
                }
                KnowledgeCmd::Search { query } => {
                    let hits = knowledge::search_at(&knowledge::store_root(), &query);
                    println!("{} match(es) for `{query}`", hits.len());
                    for c in &hits {
                        println!("{}", knowledge::format_card(c));
                    }
                }
                KnowledgeCmd::Stats => {
                    println!("{}", knowledge::format_stats(&knowledge::stats()));
                    println!("store: {}", knowledge::store_root().display());
                }
                KnowledgeCmd::Cat { id } => match knowledge::cat(&id) {
                    Ok(text) => {
                        print!("{text}");
                        if !text.ends_with('\n') {
                            println!();
                        }
                    }
                    Err(e) => {
                        eprintln!("✗ knowledge cat: {e}");
                        std::process::exit(1);
                    }
                },
            }
        }
        Some(Cmd::Capacity { json }) => {
            capacity::run(json);
        }
        Some(Cmd::Usage) => {
            let _ = save_settings(&s);
            let rep = usage::collect_and_save();
            print!("{}", usage::render_table(&rep));
            println!("report: {}", usage::report_path().display());
        }
        Some(Cmd::SyncSouls) => {
            let _ = save_settings(&s);
            let rep = profiles::sync_profile_souls_at(&util::hermes_home(), &root.join("attic"));
            println!(
                "✓ sync-souls: {} profile(s) scanned — {} filled, {} upgraded from the default SOUL, {} custom left alone, {} error(s)",
                rep.profiles_scanned, rep.filled, rep.upgraded, rep.kept_custom, rep.errors.len()
            );
            for e in &rep.errors {
                println!("✗ {e}");
            }
            for st in hermes_patch::ensure_all() {
                println!(
                    "{} {}: {}",
                    if st.ok { "✓" } else { "✗" },
                    st.name,
                    st.detail
                );
            }
            if !rep.errors.is_empty() {
                std::process::exit(1);
            }
        }
        Some(Cmd::NewProfile { name, purpose }) => {
            let _ = save_settings(&s);
            let interactive = !cli.yes && std::io::IsTerminal::is_terminal(&std::io::stdin());
            let name = match name {
                Some(n) => n,
                None if interactive => ask("Profile name (lowercase letters, digits, - or _):", ""),
                None => {
                    eprintln!("hermes-powerkit new-profile: pass a name (or run on a terminal to be asked)");
                    std::process::exit(2);
                }
            };
            let purpose = match purpose {
                Some(p) => p,
                None if interactive => ask(
                    "What is this agent for? (one or two sentences: its role, who it serves, what it should optimise for)",
                    "",
                ),
                None => {
                    eprintln!("hermes-powerkit new-profile: pass --purpose \"...\" (or run on a terminal to be asked)");
                    std::process::exit(2);
                }
            };
            let steps = profiles::create_profile(&name, &purpose, &root);
            print_steps(&steps);
            if steps.iter().any(|x| !x.ok) {
                std::process::exit(1);
            }
        }
        Some(Cmd::BuildAgents {
            apply,
            dry_run,
            keep_old,
            souls_only,
        }) => {
            let _ = save_settings(&s);
            let steps = team::run_build_agents(apply && !dry_run, keep_old, souls_only, &root);
            print_steps(&steps);
            if steps.iter().any(|x| !x.ok) {
                std::process::exit(1);
            }
        }
        Some(Cmd::BuildPrivateProfiles {
            apply,
            dry_run,
            force,
            manifest,
            json,
        }) => {
            let _ = save_settings(&s);
            let opts =
                private_profiles::PrivateOpts::real(manifest, &root, apply && !dry_run, force);
            let steps = private_profiles::run(&opts);
            if json {
                match serde_json::to_string_pretty(&private_profiles::report_json(&opts, &steps)) {
                    Ok(text) => println!("{text}"),
                    Err(e) => {
                        eprintln!("✗ build-private-profiles json: {e}");
                        std::process::exit(1);
                    }
                }
            } else {
                print_steps(&steps);
            }
            if steps.iter().any(|x| !x.ok) {
                std::process::exit(1);
            }
        }
        Some(Cmd::Subscriptions { action }) => {
            let _ = save_settings(&s);
            match action {
                SubscriptionsCmd::List { json } => {
                    let disc = subscriptions::discover();
                    if json {
                        match serde_json::to_string_pretty(&disc.entries) {
                            Ok(s) => println!("{s}"),
                            Err(e) => {
                                eprintln!("✗ subscriptions list: {e}");
                                std::process::exit(1);
                            }
                        }
                    } else {
                        for v in &disc.entries {
                            println!("{}", subscriptions::format_entry(v));
                        }
                        println!("{} CLI(s) listed", disc.entries.len());
                    }
                    for w in &disc.warnings {
                        eprintln!("warning: {w}");
                    }
                }
                SubscriptionsCmd::Status => {
                    println!("{}", subscriptions::status_summary(&util::hermes_home()));
                }
                SubscriptionsCmd::Setup { id, run } => match subscriptions::setup_cli(&id, run) {
                    Ok(out) => {
                        println!("{}", out.message);
                        if !out.ok {
                            std::process::exit(1);
                        }
                    }
                    Err(e) => {
                        eprintln!("✗ subscriptions setup: {e}");
                        std::process::exit(1);
                    }
                },
                SubscriptionsCmd::Use { id, profile, model } => {
                    match subscriptions::use_cli(&id, profile.as_deref(), model.as_deref()) {
                        Ok(out) => {
                            println!("{}", out.message);
                            for st in &out.steps {
                                println!(
                                    "{} {}: {}",
                                    if st.ok { "✓" } else { "✗" },
                                    st.name,
                                    st.detail
                                );
                            }
                            if out.steps.iter().any(|x| !x.ok) {
                                std::process::exit(1);
                            }
                        }
                        Err(e) => {
                            eprintln!("✗ subscriptions use: {e}");
                            std::process::exit(1);
                        }
                    }
                }
                SubscriptionsCmd::Providers { json } => {
                    let list = subscriptions::native_providers(&util::hermes_home());
                    if json {
                        match serde_json::to_string_pretty(&list) {
                            Ok(s) => println!("{s}"),
                            Err(e) => {
                                eprintln!("✗ subscriptions providers: {e}");
                                std::process::exit(1);
                            }
                        }
                    } else {
                        println!("{}", subscriptions::format_providers(&list));
                    }
                }
            }
        }
        Some(Cmd::Rules { action }) => {
            let _ = save_settings(&s);
            let explicit = match &action {
                RulesCmd::Index { .. } => None,
                RulesCmd::Route { repo, .. } => repo.clone(),
            };
            let repo_arg =
                explicit.or_else(|| root.join("rules/modules").is_dir().then(|| root.clone()));
            let rctx = match hermes_rules::paths::Ctx::resolve(repo_arg.as_deref(), None) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("✗ rules: {e:#}");
                    std::process::exit(1);
                }
            };
            match action {
                RulesCmd::Index { json } => match hermes_rules::route::write_index(&rctx) {
                    Ok((path, index)) => {
                        if json {
                            let payload = serde_json::json!({
                                "path": path.display().to_string(),
                                "version": index.version,
                                "source_sha": index.source_sha,
                                "rules": index.rules.len(),
                                "core": index.core().count(),
                            });
                            println!(
                                "{}",
                                serde_json::to_string_pretty(&payload)
                                    .unwrap_or_else(|_| "{}".to_string())
                            );
                        } else {
                            println!(
                                "index: {} rules ({} core), source {} -> {}",
                                index.rules.len(),
                                index.core().count(),
                                &index.source_sha[..12.min(index.source_sha.len())],
                                path.display()
                            );
                        }
                    }
                    Err(e) => {
                        eprintln!("✗ rules index: {e:#}");
                        std::process::exit(1);
                    }
                },
                RulesCmd::Route {
                    task,
                    json,
                    full,
                    top_k,
                    max_chars,
                    model,
                    no_cache,
                    ..
                } => {
                    let opts = hermes_rules::route::RouteOptions {
                        full,
                        top_k,
                        max_chars,
                        model,
                        no_cache,
                        ..Default::default()
                    };
                    match hermes_rules::route::route(&rctx, &task, &opts) {
                        Ok(rep) => {
                            if json {
                                println!(
                                    "{}",
                                    serde_json::to_string_pretty(&rep)
                                        .unwrap_or_else(|_| "{}".to_string())
                                );
                            } else {
                                match hermes_rules::modules::load_all(&rctx)
                                    .and_then(|(f, a)| hermes_rules::modules::render(&f, &a))
                                {
                                    Ok(built) => print!(
                                        "{}",
                                        hermes_rules::route::render_text(&rep, &built.text)
                                    ),
                                    Err(e) => {
                                        eprintln!("✗ rules route: {e:#}");
                                        std::process::exit(1);
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            eprintln!("✗ rules route: {e:#}");
                            std::process::exit(1);
                        }
                    }
                }
            }
        }
        Some(Cmd::Tokens { action }) => {
            let _ = save_settings(&s);
            match action {
                TokensCmd::Status { profile } => match tokens::status(profile.as_deref()) {
                    Ok(st) => {
                        for line in tokens::format_status(&st) {
                            println!("{line}");
                        }
                    }
                    Err(e) => {
                        eprintln!("✗ tokens status: {e}");
                        std::process::exit(1);
                    }
                },
                TokensCmd::On { profile } => match tokens::on(profile.as_deref()) {
                    Ok(out) => {
                        println!("{}", out.message);
                        for line in &out.diff {
                            println!("  {line}");
                        }
                    }
                    Err(e) => {
                        eprintln!("✗ tokens on: {e}");
                        std::process::exit(1);
                    }
                },
                TokensCmd::Off {
                    profile,
                    mode,
                    local_url,
                    local_model,
                } => {
                    let local =
                        subscriptions::local_override(local_url.as_deref(), local_model.as_deref());
                    match tokens::off(profile.as_deref(), mode.as_deref(), local) {
                        Ok(out) => {
                            println!("{}", out.message);
                            for line in &out.diff {
                                println!("  {line}");
                            }
                        }
                        Err(e) => {
                            eprintln!("✗ tokens off: {e}");
                            std::process::exit(1);
                        }
                    }
                }
            }
        }
    }
}
