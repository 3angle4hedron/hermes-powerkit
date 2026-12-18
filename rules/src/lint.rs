//! `hermes-rules lint`: dupes, near-dupes, over budget, missing sections, numbering gaps,
//! auto-rule shape and public-safe text.

use std::collections::BTreeMap;

use anyhow::Result;
use serde::Serialize;

use crate::auto::{self, NEAR_DUP_THRESHOLD};
use crate::modules::{self, Module};
use crate::paths::Ctx;

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub severity: String,
    pub check: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct LintReport {
    pub ok: bool,
    pub errors: usize,
    pub warnings: usize,
    pub findings: Vec<Finding>,
    pub rules: usize,
    pub fixed_rules: usize,
    pub auto_rules: usize,
    pub chars: usize,
    pub budget: usize,
    pub budget_source: String,
    pub over_budget: bool,
}

fn err(rep: &mut LintReport, check: &str, message: impl Into<String>) {
    rep.findings.push(Finding {
        severity: "error".into(),
        check: check.into(),
        message: message.into(),
    });
    rep.errors += 1;
}

fn warn(rep: &mut LintReport, check: &str, message: impl Into<String>) {
    rep.findings.push(Finding {
        severity: "warning".into(),
        check: check.into(),
        message: message.into(),
    });
    rep.warnings += 1;
}

const REQUIRED_HEADINGS: &[(&str, &str)] = &[
    ("## Rules (non-negotiable", "rules heading"),
    ("**Stack**", "Stack section"),
    ("**Process**", "Process section"),
    ("**Security & privacy**", "Security section"),
    ("**Agents, memory, cost**", "Agents/memory/cost section"),
    ("**Output & voice**", "Output/voice section"),
    ("## Environment", "Environment section"),
];

/// Run every lint check. `strict` is handled by the caller (warnings become failures).
pub fn run(ctx: &Ctx, budget_flag: Option<usize>) -> Result<LintReport> {
    let (fixed, auto) = modules::load_all(ctx)?;
    let built = modules::render(&fixed, &auto)?;
    let (budget, budget_source) = ctx.budget(budget_flag);
    let mut rep = LintReport {
        rules: built.rule_count,
        fixed_rules: built.fixed_rules,
        auto_rules: built.auto_rules,
        chars: built.chars(),
        budget,
        budget_source: budget_source.clone(),
        ..Default::default()
    };

    // Missing sections / modules.
    if !fixed.iter().any(|m| m.preamble) {
        err(&mut rep, "missing-section", "no preamble module");
    } else {
        let pre = fixed.iter().find(|m| m.preamble).unwrap();
        let pre_text = pre.raw.to_lowercase();
        if !pre_text.contains("you are hermes") {
            err(
                &mut rep,
                "missing-section",
                "preamble does not start with the Hermes preamble",
            );
        }
    }
    if !fixed.iter().any(|m| m.tail) {
        err(
            &mut rep,
            "missing-section",
            "no tail module (95-environment.md)",
        );
    }
    for (needle, label) in REQUIRED_HEADINGS {
        if !built.text.contains(needle) {
            err(
                &mut rep,
                "missing-section",
                format!("built SOUL is missing {label}: {needle}"),
            );
        }
    }

    // Numbering: 1..N contiguous.
    let mut nums: Vec<usize> = Vec::new();
    for line in built.text.lines() {
        if let Some((head, _)) = line.split_once(". ") {
            if !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(n) = head.parse::<usize>() {
                    nums.push(n);
                }
            }
        }
    }
    let mut gap: Option<(usize, usize)> = None;
    for (i, n) in nums.iter().enumerate() {
        let expect = i + 1;
        if *n != expect {
            gap = Some((expect, *n));
            break;
        }
    }
    if let Some((expect, n)) = gap {
        err(
            &mut rep,
            "numbering",
            format!("numbering gap: expected {expect}, found {n}"),
        );
    }
    if nums.len() != built.rule_count {
        err(
            &mut rep,
            "numbering",
            format!(
                "found {} numbered lines but {} rules in modules",
                nums.len(),
                built.rule_count
            ),
        );
    }

    // Slugs + dupes.
    let mut slug_map: BTreeMap<String, String> = BTreeMap::new();
    let mut text_owner: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut all: Vec<(&Module, &modules::Rule)> = Vec::new();
    for m in fixed.iter().chain(auto.iter()) {
        for r in &m.rules {
            all.push((m, r));
        }
    }
    for (m, r) in &all {
        if let Some(prev) = slug_map.get(&r.slug) {
            err(
                &mut rep,
                "dupes",
                format!("duplicate slug {} in {} and {}", r.slug, prev, m.id),
            );
        } else {
            slug_map.insert(r.slug.clone(), m.id.clone());
        }
        let norm = auto::normalize_rule_text(&r.text);
        if let Some((pslug, pmod)) = text_owner.get(&norm) {
            err(
                &mut rep,
                "dupes",
                format!(
                    "duplicate rule text: {} ({}) repeats {} ({})",
                    r.slug, m.id, pslug, pmod
                ),
            );
        } else {
            text_owner.insert(norm, (r.slug.clone(), m.id.clone()));
        }
    }
    // Near-dupes between rules (warning).
    for i in 0..all.len() {
        for j in (i + 1)..all.len() {
            let jac = auto::jaccard(&all[i].1.text, &all[j].1.text);
            if jac >= NEAR_DUP_THRESHOLD {
                warn(
                    &mut rep,
                    "near-dupes",
                    format!(
                        "{} ({}) and {} ({}) are {:.2} similar",
                        all[i].1.slug, all[i].0.id, all[j].1.slug, all[j].0.id, jac
                    ),
                );
            }
        }
    }

    // Rule text sanity + public-safe scan.
    for m in fixed.iter().chain(auto.iter()) {
        let texts: Vec<&str> = if m.preamble || m.tail {
            vec![m.raw.as_str()]
        } else {
            m.rules.iter().map(|r| r.text.as_str()).collect()
        };
        for t in texts {
            if t.trim_start()
                .chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
                && t.split_once(". ")
                    .map(|(h, _)| h.chars().all(|c| c.is_ascii_digit()))
                    .unwrap_or(false)
            {
                err(
                    &mut rep,
                    "numbering",
                    format!("module {} has a hand-written number in its rule text", m.id),
                );
            }
            // `/home/<user>` and `/Users/<user>` are public-safe placeholders, not host paths.
            let absolute_home = (t.contains("/home/") && !t.contains("/home/<"))
                || (t.contains("/Users/") && !t.contains("/Users/<"))
                || t.contains("C:\\Users");
            if absolute_home {
                err(
                    &mut rep,
                    "public-safe",
                    format!("module {} contains an absolute home path", m.id),
                );
            }
            // A test home like `.../home` is not a host user name; only real login names count.
            const GENERIC_ROOT_WORDS: &[&str] = &[
                "home",
                "user",
                "users",
                "root",
                "test",
                "tmp",
                "runner",
                "admin",
                "workspace",
            ];
            if ctx.login_user.len() >= 3
                && !GENERIC_ROOT_WORDS.contains(&ctx.login_user.to_lowercase().as_str())
            {
                let needle = ctx.login_user.to_lowercase();
                let has = t
                    .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
                    .any(|w| w.to_lowercase() == needle);
                if has {
                    err(
                        &mut rep,
                        "public-safe",
                        format!("module {} mentions the host user name", m.id),
                    );
                }
            }
        }
    }

    // Auto module checks.
    for m in &auto {
        if m.preamble || m.tail {
            err(
                &mut rep,
                "auto-shape",
                format!("auto module {} must be a rule module", m.id),
            );
        }
        if m.source().is_none() {
            warn(
                &mut rep,
                "auto-shape",
                format!("auto module {} has no source metadata", m.id),
            );
        }
        if m.created().is_none() {
            warn(
                &mut rep,
                "auto-shape",
                format!("auto module {} has no created metadata", m.id),
            );
        }
        if m.section.is_none() {
            warn(
                &mut rep,
                "auto-shape",
                format!("auto module {} has no section metadata", m.id),
            );
        }
        for r in &m.rules {
            if r.text.chars().count() > auto::MAX_RULE_CHARS {
                err(
                    &mut rep,
                    "auto-shape",
                    format!(
                        "auto rule {} is {} chars (max {})",
                        r.slug,
                        r.text.chars().count(),
                        auto::MAX_RULE_CHARS
                    ),
                );
            }
        }
    }

    // Budget.
    rep.over_budget = rep.chars > budget;
    if rep.over_budget {
        let fixed_only = modules::render(&fixed, &[])?;
        let chars = rep.chars;
        let auto_rules = rep.auto_rules;
        err(
            &mut rep,
            "over-budget",
            format!(
                "SOUL is {chars} chars > budget {budget} (source: {budget_source}); fixed core alone is {} chars, auto rules {auto_rules} — raise the host config budget_chars or trim rules",
                fixed_only.chars(),
            ),
        );
    }

    rep.ok = rep.errors == 0;
    Ok(rep)
}
