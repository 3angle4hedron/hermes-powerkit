mod backup;
mod consolidate;
mod doctor;
mod gui;
mod reset;
mod setup;
mod util;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

use util::{ask, load_settings, save_settings, Settings, Step};

#[derive(Parser, Debug)]
#[command(name = "hermes-powerkit", version, about = "One-shot Hermes Agent setup with consolidated soul, skills, compression and build rules")]
struct Cli {
    /// Where the Powerkit lives / where generated files go. Asked interactively when omitted.
    #[arg(long, global = true)]
    dest: Option<PathBuf>,
    /// Backup drive root (default /media/hunter/Backup)
    #[arg(long, global = true)]
    backup_root: Option<PathBuf>,
    /// Soul persona: powerkit | eni
    #[arg(long, global = true)]
    persona: Option<String>,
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
    /// Open the egui window
    Gui,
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
            let answer = ask("Where should the Powerkit live and place what it builds?", &default_root);
            s.install_root = answer;
        }
    }
    if let Some(b) = &cli.backup_root {
        s.backup_root = b.to_string_lossy().to_string();
    }
    if let Some(p) = &cli.persona {
        s.persona = p.clone();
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
        Some(Cmd::Setup { skip_tools, skip_network }) => {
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
                persona: s.persona.clone(),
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
                let answer = ask("Reset ~/.hermes (backup first; providers + keys kept)?", "Y");
                if answer.eq_ignore_ascii_case("n") {
                    println!("aborted");
                    return;
                }
            }
            let _ = save_settings(&s);
            let steps = reset::run(&root, &s.persona);
            print_steps(&steps);
            if steps.iter().any(|x| !x.ok) {
                std::process::exit(1);
            }
        }
        Some(Cmd::Consolidate) => {
            let _ = save_settings(&s);
            let rep = consolidate::run(&root);
            println!(
                "✓ consolidate: {} skills in shared library, {} copied in, {} duplicates archived, consolidator {}",
                rep.shared_skill_count,
                rep.copied_in,
                rep.dupes_archived,
                if rep.consolidator_ran { "ran" } else { "not found" }
            );
            for e in &rep.errors {
                println!("✗ {e}");
            }
            if !rep.errors.is_empty() {
                std::process::exit(1);
            }
        }
        Some(Cmd::BackupHome { apply, move_originals }) => {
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
    }
}
