mod backup;
mod categories;
mod consolidate;
mod doctor;
mod gui;
mod hermes_patch;
mod knowledge;
mod lessons;
mod littlebit_packs;
mod profiles;
mod reset;
mod scan;
mod setup;
mod team;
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
    /// Backup drive root (default /media/hunter/Backup)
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
    /// Compressed local knowledge base: ingest / list / search / stats / cat
    Knowledge {
        #[command(subcommand)]
        action: KnowledgeCmd,
    },
    /// Token usage and cost report (Hermes state DBs + The Researcher usage) plus knowledge savings
    Usage,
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
    },
    /// Open the egui window
    Gui,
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
    let mut s = resolve_settings(&cli);
    let root = PathBuf::from(&s.install_root);

    match cli.cmd {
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
        }) => {
            let _ = save_settings(&s);
            let steps = team::run_build_agents(apply && !dry_run, keep_old, &root);
            print_steps(&steps);
            if steps.iter().any(|x| !x.ok) {
                std::process::exit(1);
            }
        }
    }
}
