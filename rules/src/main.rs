//! `hermes-rules` CLI: build, add, auto, lint, deploy, check, status.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};

use hermes_rules::auto::{self, AutoOpts, AutoReport};
use hermes_rules::deploy::{self, CheckReport, DeployReport};
use hermes_rules::lint::{self, LintReport};
use hermes_rules::modules;
use hermes_rules::paths::Ctx;
use hermes_rules::route::{self, RouteOptions};
use hermes_rules::status::{self, Status};

#[derive(Parser, Debug)]
#[command(
    name = "hermes-rules",
    version,
    about = "Build, lint and deploy the Hermes SOUL from canonical rule modules and auto-ingested lessons"
)]
struct Cli {
    /// Powerkit repo holding rules/modules, rules/auto and assets/SOUL.md
    #[arg(long, global = true)]
    repo: Option<PathBuf>,
    /// Home root override (default $HOME); test isolation uses a temp dir
    #[arg(long, global = true)]
    home: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Assemble assets/SOUL.md from rule modules (+ rules/auto); --check fails on drift
    Build {
        /// Compare only; exit 1 when assets/SOUL.md differs from the modules
        #[arg(long)]
        check: bool,
    },
    /// Append one rule to a fixed module, dedupe, rebuild (and optionally deploy)
    Add {
        /// Rule text (compact imperative sentence)
        rule: String,
        /// Explicit kebab-case slug (derived from the text when omitted)
        #[arg(long)]
        slug: Option<String>,
        /// Target section/module: stack, process, security, agents-cost, output, run, stack-parts
        #[arg(long)]
        section: Option<String>,
        /// Provenance note stored beside the rule (e.g. `audit` or `user`)
        #[arg(long)]
        source: Option<String>,
        /// Deploy after the rebuild
        #[arg(long)]
        deploy: bool,
        /// Show what would be written, change nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Scan lessons, audit blockers and rule-candidates into compact auto rules (dry-run unless --apply)
    Auto {
        /// Write auto modules, rebuild assets/SOUL.md and update state
        #[arg(long)]
        apply: bool,
        /// Show the plan only (default when --apply is absent)
        #[arg(long, conflicts_with = "apply")]
        dry_run: bool,
        /// Maximum new rules accepted in one run
        #[arg(long, default_value_t = 8)]
        max_new: usize,
        /// SOUL char budget override (default: $HERMES_RULES_BUDGET, host config, then 9500)
        #[arg(long)]
        budget_chars: Option<usize>,
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Check dupes, near-dupes, over budget, missing sections, numbering gaps and public-safe text
    Lint {
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
        /// Treat warnings (over-budget, near-dupes) as failures
        #[arg(long)]
        strict: bool,
        /// SOUL char budget override
        #[arg(long)]
        budget_chars: Option<usize>,
    },
    /// Write ~/.hermes/SOUL.md (Local seat kept) and refresh every profile SOUL (Role tail kept)
    Deploy {
        /// Show what would change, write nothing
        #[arg(long)]
        dry_run: bool,
        /// Print nothing on success
        #[arg(long)]
        quiet: bool,
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Compare modules → assets/SOUL.md → deployed root → every profile SOUL; exit 1 on drift
    Check {
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Report modules, built asset, budget, deploy drift, auto history, timer and hook
    Status {
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
        /// SOUL char budget override
        #[arg(long)]
        budget_chars: Option<usize>,
    },
    /// Build the machine rule index (~/.local/share/powerkit/rules-index.json)
    Index {
        /// Print the index summary as JSON
        #[arg(long)]
        json: bool,
    },
    /// Select core + task-relevant rules for a task (core always on, top-K pool in a char cap)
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
        #[arg(long, default_value_t = route::DEFAULT_TOP_K)]
        top_k: usize,
        /// Hard character cap for the assembled block (default 8192)
        #[arg(long, default_value_t = route::DEFAULT_MAX_CHARS)]
        max_chars: usize,
        /// Let the local LittleBit seat pick among keyword candidates (falls back on failure)
        #[arg(long)]
        model: bool,
        /// Ignore the task-hash cache (still writes the fresh result)
        #[arg(long)]
        no_cache: bool,
    },
}

fn ctx_of(cli: &Cli) -> Result<Ctx> {
    Ctx::resolve(cli.repo.as_deref(), cli.home.as_deref())
}

fn print_build(out: &modules::BuildOutcome, check: bool) {
    if check {
        if out.in_sync {
            println!(
                "hermes-rules build --check: OK — {} rules ({} fixed + {} auto), {} chars, sha256 {}",
                out.rule_count,
                out.fixed_rules,
                out.auto_rules,
                out.chars,
                &out.sha256[..12.min(out.sha256.len())]
            );
        } else {
            println!(
                "hermes-rules build --check: STALE — assets/SOUL.md differs from modules ({} rules, {} chars expected); run `hermes-rules build`",
                out.rule_count, out.chars
            );
        }
    } else {
        println!(
            "built assets/SOUL.md: {} rules ({} fixed + {} auto), {} chars, sha256 {}{}",
            out.rule_count,
            out.fixed_rules,
            out.auto_rules,
            out.chars,
            &out.sha256[..12.min(out.sha256.len())],
            if out.written { "" } else { " (unchanged)" }
        );
    }
}

fn print_auto_text(rep: &AutoReport) {
    let mode = if rep.dry_run { "dry-run" } else { "apply" };
    println!(
        "auto ({mode}): candidates {} — new {}, skipped {}, retired {}; SOUL {} -> {} chars (budget {} from {}, {})",
        rep.candidates_seen,
        rep.new.len(),
        rep.skipped.len(),
        rep.retired.len(),
        rep.chars_before,
        rep.chars_after,
        rep.budget,
        rep.budget_source,
        if rep.over_budget { "OVER" } else { "ok" }
    );
    for n in &rep.new {
        println!("  + {} [{}] {}", n.slug, n.source, n.text);
    }
    for s in &rep.skipped {
        println!(
            "  - {} ({}, {}): {}",
            s.reason,
            s.source,
            s.source_ref,
            preview(&s.raw, 90)
        );
    }
    if !rep.retired.is_empty() {
        println!(
            "  retired: {}{}",
            rep.retired.join(", "),
            match &rep.retired_dir {
                Some(d) => format!(" -> {d}"),
                None => String::new(),
            }
        );
    }
    for e in &rep.errors {
        println!("  ! {e}");
    }
}

fn preview(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        out.push('…');
    }
    out.replace('\n', " ")
}

fn print_deploy_text(rep: &DeployReport) {
    let mode = if rep.dry_run { "dry-run" } else { "apply" };
    let root = match &rep.root {
        Some(r) => format!("{} {} -> {} chars", r.action, r.before_chars, r.after_chars),
        None => "none".to_string(),
    };
    println!(
        "deploy ({mode}): root {root}; profiles {} scanned: {} updated, {} appended, {} created, {} unchanged{}",
        rep.profiles_scanned,
        rep.updated,
        rep.appended,
        rep.created,
        rep.unchanged,
        match &rep.backup_dir {
            Some(d) => format!("; backups {d}"),
            None => String::new(),
        }
    );
    for p in &rep.profiles {
        if p.action != "unchanged" {
            println!(
                "  {} {} {} -> {} chars",
                p.action, p.name, p.before_chars, p.after_chars
            );
        }
    }
    for e in &rep.errors {
        println!("  ! {e}");
    }
}

fn print_check_text(rep: &CheckReport) {
    println!(
        "check: {} — assets {}; root {}; profiles {}/{} in sync",
        if rep.in_sync { "IN SYNC" } else { "DRIFT" },
        if rep.assets.in_sync {
            "ok"
        } else {
            &rep.assets.detail
        },
        if rep.root.in_sync {
            "ok"
        } else {
            &rep.root.detail
        },
        rep.profiles_in_sync,
        rep.profiles.len()
    );
    for p in &rep.profiles {
        if !p.in_sync {
            println!("  drift {}: {}", p.name, p.detail);
        }
    }
}

fn print_lint_text(rep: &LintReport) {
    println!(
        "lint: {} — {} error(s), {} warning(s); {} rules ({} fixed + {} auto), {} chars / budget {} ({})",
        if rep.ok { "OK" } else { "FAIL" },
        rep.errors,
        rep.warnings,
        rep.rules,
        rep.fixed_rules,
        rep.auto_rules,
        rep.chars,
        rep.budget,
        rep.budget_source
    );
    for f in &rep.findings {
        println!("  [{}/{}] {}", f.severity, f.check, f.message);
    }
}

fn print_status_text(s: &Status) {
    print!("{}", status::render_text(s));
}

fn run(cli: Cli) -> Result<ExitCode> {
    let ctx = ctx_of(&cli)?;
    match cli.cmd {
        Cmd::Build { check } => {
            let out = modules::build(&ctx, check)?;
            print_build(&out, check);
            Ok(if check && !out.in_sync {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            })
        }
        Cmd::Add {
            rule,
            slug,
            section,
            source,
            deploy: do_deploy,
            dry_run,
        } => {
            let (module, number, _before) = modules::add_rule(
                &ctx,
                &rule,
                slug.as_deref(),
                section.as_deref(),
                source.as_deref(),
                dry_run,
            )?;
            if dry_run {
                println!("add (dry-run): would append rule {number} to {module}.md");
                return Ok(ExitCode::SUCCESS);
            }
            let out = modules::build(&ctx, false)?;
            print_build(&out, false);
            println!("added rule {number} to rules/modules/{module}.md");
            if do_deploy {
                let rep = deploy::deploy(&ctx, false, true)?;
                print_deploy_text(&rep);
                if rep.errors.is_empty() {
                    return Ok(ExitCode::SUCCESS);
                }
                return Ok(ExitCode::from(1));
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Auto {
            apply,
            dry_run: _,
            max_new,
            budget_chars,
            json,
        } => {
            let rep = auto::run(
                &ctx,
                &AutoOpts {
                    apply,
                    max_new,
                    budget_flag: budget_chars,
                },
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                print_auto_text(&rep);
            }
            Ok(if rep.errors.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        Cmd::Lint {
            json,
            strict,
            budget_chars,
        } => {
            let rep = lint::run(&ctx, budget_chars)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                print_lint_text(&rep);
            }
            let fail = rep.errors > 0 || (strict && rep.warnings > 0);
            Ok(if fail {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            })
        }
        Cmd::Deploy {
            dry_run,
            quiet,
            json,
        } => {
            let rep = deploy::deploy(&ctx, dry_run, !dry_run)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else if !quiet {
                print_deploy_text(&rep);
            } else {
                for e in &rep.errors {
                    eprintln!("deploy: {e}");
                }
            }
            Ok(if rep.errors.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        Cmd::Check { json } => {
            let rep = deploy::check(&ctx)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                print_check_text(&rep);
            }
            Ok(if rep.in_sync {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        Cmd::Status { json, budget_chars } => {
            let st = status::collect(&ctx, budget_chars)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&st)?);
            } else {
                print_status_text(&st);
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Index { json } => {
            let (path, index) = route::write_index(&ctx)?;
            let core = index.core().count();
            if json {
                let payload = serde_json::json!({
                    "path": path.display().to_string(),
                    "version": index.version,
                    "source_sha": index.source_sha,
                    "rules": index.rules.len(),
                    "core": core,
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                println!(
                    "index: {} rules ({} core), source {} -> {}",
                    index.rules.len(),
                    core,
                    &index.source_sha[..12.min(index.source_sha.len())],
                    path.display()
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Route {
            task,
            json,
            full,
            top_k,
            max_chars,
            model,
            no_cache,
        } => {
            let opts = RouteOptions {
                full,
                top_k,
                max_chars,
                model,
                no_cache,
                ..Default::default()
            };
            let rep = route::route(&ctx, &task, &opts)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                let (fixed, auto) = modules::load_all(&ctx)?;
                let built = modules::render(&fixed, &auto)?;
                print!("{}", route::render_text(&rep, &built.text));
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("hermes-rules: {e:#}");
            ExitCode::from(1)
        }
    }
}
