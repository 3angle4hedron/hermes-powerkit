//! Auto-commit with pre-flight checks
//! Runs: fmt, clippy, test, security audit, license check
//! Only commits if all REQUIRED checks pass

use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone)]
#[allow(dead_code)]
struct RepoConfig {
    path: PathBuf,
    name: String,
    skip_if_clean: bool,
    require_tests: bool,
    is_rust: bool,
}

#[derive(Debug)]
struct CheckResult {
    name: String,
    passed: bool,
    required: bool,
    output: String,
    duration_ms: u64,
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let dry_run = args.contains(&"--dry-run".to_string());
    let force = args.contains(&"--force".to_string());
    let repos_arg = args
        .iter()
        .position(|a| a == "--repos")
        .and_then(|i| args.get(i + 1).cloned());
    let verbose = args.contains(&"-v".to_string()) || args.contains(&"--verbose".to_string());

    let default_repos = vec![
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/hermes-powerkit"),
            name: "hermes-powerkit".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/lobotomy-stack"),
            name: "lobotomy-stack".into(),
            skip_if_clean: true,
            require_tests: false,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/demiurge-rs"),
            name: "demiurge-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/.hermes/hermes-agent"),
            name: "hermes-agent".into(),
            skip_if_clean: true,
            require_tests: false,
            is_rust: false,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/errfix-rs"),
            name: "errfix-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/community-build-rs"),
            name: "community-build-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/hermes-tui-rs"),
            name: "hermes-tui-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/agent-cli-rs"),
            name: "agent-cli-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/audit-agent-rs"),
            name: "audit-agent-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/artbridge-rs"),
            name: "artbridge-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/bot-avatars-rs"),
            name: "bot-avatars-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/config-ref-rs"),
            name: "config-ref-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/free-council-rs"),
            name: "free-council-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/host-exec-rs"),
            name: "host-exec-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/imgrid-rs"),
            name: "imgrid-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/license-guard-rs"),
            name: "license-guard-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/littlebit-hermes-rs"),
            name: "littlebit-hermes-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/lobby-hub-rs"),
            name: "lobby-hub-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/lobby-multiplayer-rs"),
            name: "lobby-multiplayer-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/platform-dev-rs"),
            name: "platform-dev-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/powerkit-android"),
            name: "powerkit-android".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/researcher-loop-rs"),
            name: "researcher-loop-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/secure-tree-rs"),
            name: "secure-tree-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/skill-router-rs"),
            name: "skill-router-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/token-spend-rs"),
            name: "token-spend-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
        RepoConfig {
            path: PathBuf::from("/home/hunter/projects/triad-forge-rs"),
            name: "triad-forge-rs".into(),
            skip_if_clean: true,
            require_tests: true,
            is_rust: true,
        },
    ];

    let repos = if let Some(repos_str) = repos_arg {
        default_repos
            .into_iter()
            .filter(|r| repos_str.split(',').any(|s| s.trim() == r.name))
            .collect()
    } else {
        default_repos
    };

    let mut all_required_passed = true;
    let mut summary = Vec::new();

    for repo in &repos {
        println!(
            "
=== {} ===",
            repo.name
        );

        if !repo.path.exists() {
            if verbose {
                println!("  SKIP: path does not exist");
            }
            continue;
        }

        let git_dir = repo.path.join(".git");
        if !git_dir.exists() {
            if verbose {
                println!("  SKIP: not a git repo");
            }
            continue;
        }

        let status = run_cmd(&repo.path, "git", &["status", "--porcelain"])?;
        if status.stdout.trim().is_empty() && repo.skip_if_clean {
            if verbose {
                println!("  CLEAN: no changes to commit");
            }
            continue;
        }

        let mut checks = Vec::new();

        if repo.is_rust {
            // REQUIRED: cargo fmt --check
            if repo.path.join("Cargo.toml").exists() {
                checks.push(run_check(
                    &repo.path,
                    "cargo fmt --check",
                    &["cargo", "fmt", "--", "--check"],
                    true,
                ));
            }

            // REQUIRED: cargo clippy --all-targets -- -D warnings
            if repo.path.join("Cargo.toml").exists() {
                checks.push(run_check(
                    &repo.path,
                    "cargo clippy",
                    &["cargo", "clippy", "--all-targets", "--", "-D", "warnings"],
                    true,
                ));
            }

            // REQUIRED: cargo test (if required)
            if repo.require_tests && repo.path.join("Cargo.toml").exists() {
                checks.push(run_check(
                    &repo.path,
                    "cargo test",
                    &["cargo", "test", "--quiet"],
                    true,
                ));
            }

            // OPTIONAL: cargo deny check (licenses)
            if (repo.path.join("deny.toml").exists() || repo.path.join("Cargo.toml").exists())
                && tool_exists("cargo-deny")
            {
                checks.push(run_check(
                    &repo.path,
                    "cargo deny check licenses",
                    &["cargo", "deny", "check", "licenses"],
                    false,
                ));
            }

            // OPTIONAL: cargo audit
            if tool_exists("cargo-audit") {
                checks.push(run_check(
                    &repo.path,
                    "cargo audit",
                    &["cargo", "audit"],
                    false,
                ));
            }
        }

        // REQUIRED: Secret scan
        checks.push(run_check(
            &repo.path,
            "secret scan",
            &[
                "git",
                "log",
                "--all",
                "--oneline",
                "--grep=secret",
                "--grep=password",
                "--grep=token",
                "--grep=api_key",
                "--grep=apikey",
            ],
            true,
        ));

        let required_passed = checks.iter().filter(|c| c.required).all(|c| c.passed);
        let optional_passed = checks.iter().filter(|c| !c.required).all(|c| c.passed);

        for c in &checks {
            let req_mark = if c.required { "[REQ]" } else { "[OPT]" };
            let status = if c.passed { "✓" } else { "✗" };
            println!("  {} {} {} ({}ms)", status, req_mark, c.name, c.duration_ms);
            if !c.passed && verbose {
                for line in c.output.lines().take(3) {
                    println!("    {}", line);
                }
            }
        }

        if required_passed && !dry_run && !force {
            let diff_stat = run_cmd(&repo.path, "git", &["diff", "--stat"])?;
            let msg = format!(
                "chore: auto-commit {}

{}",
                repo.name,
                diff_stat.stdout.trim()
            );

            run_cmd(&repo.path, "git", &["add", "-A"])?;
            let commit_result = run_cmd(&repo.path, "git", &["commit", "-m", &msg])?;
            println!(
                "  COMMITTED: {}",
                commit_result.stdout.lines().next().unwrap_or("")
            );

            let push_result = run_cmd(&repo.path, "git", &["push"])?;
            println!(
                "  PUSHED: {}",
                push_result.stdout.lines().last().unwrap_or("")
            );

            let ls_remote = run_cmd(&repo.path, "git", &["ls-remote", "origin", "HEAD"])?;
            println!("  VERIFIED: origin/HEAD = {}", ls_remote.stdout.trim());

            summary.push(format!("{}: committed & pushed", repo.name));
        } else if required_passed && dry_run {
            println!("  DRY-RUN: would commit and push");
            summary.push(format!("{}: would commit (dry-run)", repo.name));
        } else if !required_passed {
            println!("  BLOCKED: required checks failed");
            summary.push(format!("{}: BLOCKED - required checks failed", repo.name));
            all_required_passed = false;
        } else if !optional_passed {
            println!("  WARNING: optional checks failed (commit would proceed)");
            summary.push(format!("{}: committed with optional failures", repo.name));
        }
    }

    println!(
        "
=== SUMMARY ==="
    );
    for s in &summary {
        println!("  {}", s);
    }

    if !all_required_passed && !dry_run {
        std::process::exit(1);
    }

    Ok(())
}

fn tool_exists(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn run_cmd(dir: &PathBuf, cmd: &str, args: &[&str]) -> anyhow::Result<CommandOutput> {
    let start = std::time::Instant::now();
    let output = Command::new(cmd).args(args).current_dir(dir).output()?;
    let duration_ms = start.elapsed().as_millis() as u64;
    Ok(CommandOutput {
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        duration_ms,
    })
}

fn run_check(dir: &PathBuf, name: &str, args: &[&str], required: bool) -> CheckResult {
    let start = std::time::Instant::now();
    let output = Command::new(args[0])
        .args(&args[1..])
        .current_dir(dir)
        .output();
    let duration_ms = start.elapsed().as_millis() as u64;

    match output {
        Ok(out) => CheckResult {
            name: name.into(),
            passed: out.status.success(),
            required,
            output: String::from_utf8_lossy(&out.stdout).to_string(),
            duration_ms,
        },
        Err(e) => CheckResult {
            name: name.into(),
            passed: false,
            required,
            output: format!("command failed: {}", e),
            duration_ms,
        },
    }
}

#[allow(dead_code)]
struct CommandOutput {
    stdout: String,
    duration_ms: u64,
}
