//! `hermes-rules status [--json]`: one report over modules, built asset, budget, deploy state,
//! auto history, timer and git hook.

use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::Result;
use serde::Serialize;

use crate::deploy::{self, Action};
use crate::lint;
use crate::modules;
use crate::paths::Ctx;
use crate::state::State;
use crate::util::sha256_hex;

#[derive(Debug, Serialize)]
pub struct ModulesStatus {
    pub fixed_modules: usize,
    pub auto_modules: usize,
    pub rules_fixed: usize,
    pub rules_auto: usize,
    pub rules_total: usize,
}

#[derive(Debug, Serialize)]
pub struct BuiltStatus {
    pub path: String,
    pub chars: usize,
    pub bytes: usize,
    pub sha256: String,
    pub assets_chars: usize,
    pub assets_matches_modules: bool,
}

#[derive(Debug, Serialize)]
pub struct BudgetStatus {
    pub chars: usize,
    pub budget: usize,
    pub source: String,
    pub over_budget: bool,
    pub fixed_core_chars: usize,
}

#[derive(Debug, Serialize)]
pub struct RootStatus {
    pub path: String,
    pub chars: usize,
    pub in_sync: bool,
}

#[derive(Debug, Serialize)]
pub struct ProfilesStatus {
    pub scanned: usize,
    pub in_sync: usize,
    pub drifted: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct DeployStatus {
    pub root: RootStatus,
    pub profiles: ProfilesStatus,
    pub in_sync: bool,
}

#[derive(Debug, Serialize)]
pub struct AutoRuleInfo {
    pub file: String,
    pub slug: String,
    pub source: Option<String>,
    pub source_ref: Option<String>,
    pub created: Option<String>,
    pub chars: usize,
}

#[derive(Debug, Serialize)]
pub struct AutoStatus {
    pub state_path: String,
    pub last_run: Option<String>,
    pub last_record: Option<crate::state::RunRecord>,
    pub runs: usize,
    pub rules: Vec<AutoRuleInfo>,
    pub log_path: String,
}

#[derive(Debug, Serialize)]
pub struct TimerStatus {
    pub unit: String,
    pub active: Option<bool>,
    pub unit_file_present: bool,
}

#[derive(Debug, Serialize)]
pub struct HookStatus {
    pub path: String,
    pub installed: bool,
}

#[derive(Debug, Serialize)]
pub struct LintSummary {
    pub ok: bool,
    pub errors: usize,
    pub warnings: usize,
}

#[derive(Debug, Serialize)]
pub struct Status {
    pub repo: String,
    pub hermes_home: String,
    pub modules: ModulesStatus,
    pub built: BuiltStatus,
    pub budget: BudgetStatus,
    pub deploy: DeployStatus,
    pub auto: AutoStatus,
    pub timer: TimerStatus,
    pub hook: HookStatus,
    pub lint: LintSummary,
}

fn timer_active(ctx: &Ctx) -> Option<bool> {
    let real_home = env::var_os("HOME").map(std::path::PathBuf::from);
    if real_home.as_deref() != Some(ctx.home.as_path()) {
        return None;
    }
    let out = Command::new("systemctl")
        .args(["--user", "is-active", "hermes-rules.timer"])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Some(s == "active")
}

fn hook_installed(repo: &Path) -> bool {
    let hook = repo.join(".git/hooks/post-commit");
    match fs::read_to_string(hook) {
        Ok(s) => s.contains("hermes-rules"),
        Err(_) => false,
    }
}

/// Build the status report.
pub fn collect(ctx: &Ctx, budget_flag: Option<usize>) -> Result<Status> {
    ctx.require_repo()?;
    let (fixed, auto) = modules::load_all(ctx)?;
    let built = modules::render(&fixed, &auto)?;
    let assets = fs::read_to_string(ctx.assets_soul()).unwrap_or_default();
    let (budget, budget_source) = ctx.budget(budget_flag);
    let fixed_only = modules::render(&fixed, &[])?;
    let chk = deploy::check(ctx)?;
    let (state, _warn) = State::load(ctx);
    let lint_rep = lint::run(ctx, budget_flag)?;
    let mut rules = Vec::new();
    for m in &auto {
        for r in &m.rules {
            rules.push(AutoRuleInfo {
                file: m
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                slug: r.slug.clone(),
                source: m.source().map(|s| s.to_string()),
                source_ref: m.meta.get("source-ref").cloned(),
                created: m.created().map(|s| s.to_string()),
                chars: r.text.chars().count(),
            });
        }
    }
    let root_chars = fs::read_to_string(ctx.root_soul())
        .map(|s| s.chars().count())
        .unwrap_or(0);
    let root_in_sync = chk.root.in_sync;
    let drifted: Vec<String> = chk
        .profiles
        .iter()
        .filter(|p| !p.in_sync)
        .map(|p| p.name.clone())
        .collect();
    let unit_file = ctx
        .home
        .join(".config/systemd/user/hermes-rules.timer")
        .is_file();
    let hook_path = ctx.repo.join(".git/hooks/post-commit");
    Ok(Status {
        repo: ctx.repo.display().to_string(),
        hermes_home: ctx.hermes_home.display().to_string(),
        modules: ModulesStatus {
            fixed_modules: fixed.len(),
            auto_modules: auto.len(),
            rules_fixed: built.fixed_rules,
            rules_auto: built.auto_rules,
            rules_total: built.rule_count,
        },
        built: BuiltStatus {
            path: ctx.assets_soul().display().to_string(),
            chars: built.chars(),
            bytes: built.text.len(),
            sha256: sha256_hex(&built.text),
            assets_chars: assets.chars().count(),
            assets_matches_modules: assets == built.text,
        },
        budget: BudgetStatus {
            chars: built.chars(),
            budget,
            source: budget_source,
            over_budget: built.chars() > budget,
            fixed_core_chars: fixed_only.chars(),
        },
        deploy: DeployStatus {
            root: RootStatus {
                path: ctx.root_soul().display().to_string(),
                chars: root_chars,
                in_sync: root_in_sync,
            },
            profiles: ProfilesStatus {
                scanned: chk.profiles.len(),
                in_sync: chk.profiles_in_sync,
                drifted,
            },
            in_sync: chk.in_sync,
        },
        auto: AutoStatus {
            state_path: ctx.state_path().display().to_string(),
            last_run: state.last_run.clone(),
            last_record: state.history.last().cloned(),
            runs: state.history.len(),
            rules,
            log_path: ctx.auto_log().display().to_string(),
        },
        timer: TimerStatus {
            unit: "hermes-rules.timer".into(),
            active: timer_active(ctx),
            unit_file_present: unit_file,
        },
        hook: HookStatus {
            path: hook_path.display().to_string(),
            installed: hook_installed(&ctx.repo),
        },
        lint: LintSummary {
            ok: lint_rep.ok,
            errors: lint_rep.errors,
            warnings: lint_rep.warnings,
        },
    })
}

/// Human-readable status text.
pub fn render_text(s: &Status) -> String {
    let mut out = String::new();
    out.push_str(&format!("repo: {}\n", s.repo));
    out.push_str(&format!(
        "modules: {} fixed ({} rules) + {} auto ({} rules) = {} rules\n",
        s.modules.fixed_modules,
        s.modules.rules_fixed,
        s.modules.auto_modules,
        s.modules.rules_auto,
        s.modules.rules_total
    ));
    out.push_str(&format!(
        "built: {} chars, sha256 {}; assets {} chars ({})\n",
        s.built.chars,
        &s.built.sha256[..12.min(s.built.sha256.len())],
        s.built.assets_chars,
        if s.built.assets_matches_modules {
            "in sync"
        } else {
            "STALE"
        }
    ));
    out.push_str(&format!(
        "budget: {} / {} ({}){}; fixed core alone {} chars\n",
        s.budget.chars,
        s.budget.budget,
        s.budget.source,
        if s.budget.over_budget { " OVER" } else { "" },
        s.budget.fixed_core_chars
    ));
    out.push_str(&format!(
        "deploy: root {} chars ({}); profiles {}/{} in sync{}\n",
        s.deploy.root.chars,
        if s.deploy.root.in_sync {
            "in sync"
        } else {
            "DRIFT"
        },
        s.deploy.profiles.in_sync,
        s.deploy.profiles.scanned,
        if s.deploy.profiles.drifted.is_empty() {
            String::new()
        } else {
            format!(" (drift: {})", s.deploy.profiles.drifted.join(", "))
        }
    ));
    out.push_str(&format!(
        "auto: {} run(s), last {}; {} auto rule(s); state {}\n",
        s.auto.runs,
        s.auto.last_run.clone().unwrap_or_else(|| "-".into()),
        s.auto.rules.len(),
        s.auto.state_path
    ));
    for r in &s.auto.rules {
        out.push_str(&format!(
            "  - {} [{}] {} ({} chars)\n",
            r.slug,
            r.source.clone().unwrap_or_else(|| "?".into()),
            r.text_preview(),
            r.chars
        ));
    }
    out.push_str(&format!(
        "timer: {} {} (unit file {})\n",
        s.timer.unit,
        match s.timer.active {
            Some(true) => "active",
            Some(false) => "inactive",
            None => "unknown (fake home)",
        },
        if s.timer.unit_file_present {
            "present"
        } else {
            "missing"
        }
    ));
    out.push_str(&format!(
        "hook: post-commit {}\n",
        if s.hook.installed {
            "installed"
        } else {
            "not installed"
        }
    ));
    out.push_str(&format!(
        "lint: {} error(s), {} warning(s)\n",
        s.lint.errors, s.lint.warnings
    ));
    out
}

impl AutoRuleInfo {
    fn text_preview(&self) -> String {
        format!("{} chars", self.chars)
    }
}

/// True when `Action::Unchanged` (kept here so the status module can reason about deploy actions
/// without pulling in the whole deploy report).
pub fn action_is_unchanged(a: &Action) -> bool {
    *a == Action::Unchanged
}
