//! Canonical rule modules: parse, render and build `assets/SOUL.md`.
//!
//! Module file layout (public-safe markdown):
//! ```text
//! <!-- module: 10-stack -->
//! <!-- section: **Stack** -->
//! - rust-only | Rust only: tools, CLIs, services, …
//! ```
//! Metadata keys: `preamble: true` (raw head), `tail: true` (raw tail placed after auto
//! modules), `section: <header>` (`none` keeps the previous block with no blank line),
//! `source`, `source-ref`, `created`, `module`. Rule lines are `- slug | text`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};

use crate::paths::Ctx;
use crate::util::write_atomic;

/// One rule from a module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub slug: String,
    pub text: String,
    pub module: String,
    /// Always-on rule (marked `<!-- core -->` on the rule line or `<!-- core: true -->` in the
    /// module header). Core rules are what the router keeps in the system prompt on every turn.
    pub core: bool,
}

/// A parsed module file.
#[derive(Debug, Clone)]
pub struct Module {
    pub id: String,
    pub path: PathBuf,
    pub preamble: bool,
    pub tail: bool,
    pub auto_rule: bool,
    /// `Some(header)` starts a block with that bold header; `None` continues the previous block.
    pub section: Option<String>,
    pub rules: Vec<Rule>,
    pub raw: String,
    pub meta: BTreeMap<String, String>,
}

impl Module {
    pub fn source(&self) -> Option<&str> {
        self.meta.get("source").map(|s| s.as_str())
    }
    pub fn created(&self) -> Option<&str> {
        self.meta.get("created").map(|s| s.as_str())
    }
}

fn parse_meta_line(inner: &str) -> Option<(String, String)> {
    let inner = inner.trim();
    let (k, v) = inner.split_once(':')?;
    Some((k.trim().to_ascii_lowercase(), v.trim().to_string()))
}

/// Parse one module file. `source` is `"fixed"` or `"auto"` (diagnostics only).
pub fn parse_module(path: &Path, auto_rule: bool) -> Result<Module> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let id = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut meta: BTreeMap<String, String> = BTreeMap::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut idx = 0usize;
    // leading metadata block
    while idx < lines.len() {
        let t = lines[idx].trim();
        if t.is_empty() {
            idx += 1;
            continue;
        }
        if t.starts_with("<!--") && t.ends_with("-->") {
            if let Some((k, v)) = parse_meta_line(&t[4..t.len() - 3]) {
                meta.insert(k, v);
            }
            idx += 1;
            continue;
        }
        break;
    }
    let preamble = meta_looks_like_bool(meta.get("preamble"));
    let tail = meta_looks_like_bool(meta.get("tail"));
    let module_core = meta_looks_like_bool(meta.get("core"));
    let section = match meta.get("section") {
        Some(s) if s.eq_ignore_ascii_case("none") || s.is_empty() => None,
        Some(s) => Some(s.clone()),
        None => None,
    };
    let mut rules: Vec<Rule> = Vec::new();
    let mut raw_lines: Vec<&str> = Vec::new();
    if preamble || tail {
        raw_lines.extend_from_slice(&lines[idx..]);
    } else {
        for (i, line) in lines.iter().enumerate().skip(idx) {
            let t = line.trim_end();
            if t.trim().is_empty() {
                continue;
            }
            let Some(rest) = t.strip_prefix("- ") else {
                bail!(
                    "{}:{}: rule modules accept only metadata comments and `- slug | text` lines, got: {}",
                    path.display(),
                    i + 1,
                    t.trim()
                );
            };
            let Some((slug, body)) = rest.split_once(" | ") else {
                bail!(
                    "{}:{}: rule line needs `slug | text`: {}",
                    path.display(),
                    i + 1,
                    t.trim()
                );
            };
            let slug = slug.trim();
            if slug.is_empty()
                || !slug
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            {
                bail!(
                    "{}:{}: slug must be lowercase kebab-case: {slug:?}",
                    path.display(),
                    i + 1
                );
            }
            let core = module_core || has_core_marker(body);
            let body = strip_trailing_comment(body).trim().to_string();
            if body.is_empty() {
                bail!("{}:{}: empty rule text for {slug}", path.display(), i + 1);
            }
            rules.push(Rule {
                slug: slug.to_string(),
                text: body,
                module: id.clone(),
                core,
            });
        }
    }
    let raw = raw_lines.join("\n").trim_end().to_string();
    Ok(Module {
        id,
        path: path.to_path_buf(),
        preamble,
        tail,
        auto_rule,
        section,
        rules,
        raw,
        meta,
    })
}

fn meta_looks_like_bool(v: Option<&String>) -> bool {
    matches!(
        v.map(|s| s.trim().to_ascii_lowercase()).as_deref(),
        Some("true") | Some("1") | Some("yes")
    )
}

fn strip_trailing_comment(s: &str) -> &str {
    match s.find("<!--") {
        Some(i) => &s[..i],
        None => s,
    }
}

/// True when the trailing comment carries the `core` marker: `<!-- core -->` or
/// `<!-- core: true -->` (other comments such as `<!-- src: user -->` do not match).
fn has_core_marker(s: &str) -> bool {
    match s.find("<!--") {
        Some(i) => s[i..]
            .trim_start_matches("<!--")
            .trim_end_matches("-->")
            .split(|c: char| c.is_whitespace() || c == ':' || c == ',')
            .any(|w| w.eq_ignore_ascii_case("core")),
        None => false,
    }
}

fn list_md(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    for e in fs::read_dir(dir).with_context(|| format!("list {}", dir.display()))? {
        let e = e?;
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || !name.ends_with(".md") {
            continue;
        }
        if e.file_type()?.is_file() {
            out.push(p);
        }
    }
    out.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    Ok(out)
}

/// Load fixed modules (`rules/modules/*.md`) and auto modules (`rules/auto/*.md`), sorted by name.
pub fn load_all(ctx: &Ctx) -> Result<(Vec<Module>, Vec<Module>)> {
    ctx.require_repo()?;
    let mut fixed = Vec::new();
    for p in list_md(&ctx.modules_dir())? {
        fixed.push(parse_module(&p, false)?);
    }
    let mut auto = Vec::new();
    for p in list_md(&ctx.auto_dir())? {
        auto.push(parse_module(&p, true)?);
    }
    Ok((fixed, auto))
}

/// The assembled SOUL plus counts.
#[derive(Debug, Clone)]
pub struct Built {
    pub text: String,
    pub rule_count: usize,
    pub fixed_rules: usize,
    pub auto_rules: usize,
}

impl Built {
    pub fn chars(&self) -> usize {
        self.text.chars().count()
    }
}

struct Block {
    header: Option<String>,
    lines: Vec<String>,
}

/// Assemble the SOUL text deterministically from fixed modules + auto modules.
pub fn render(fixed: &[Module], auto: &[Module]) -> Result<Built> {
    let preambles: Vec<&Module> = fixed.iter().filter(|m| m.preamble).collect();
    if preambles.len() != 1 {
        bail!(
            "expected exactly one preamble module, found {}",
            preambles.len()
        );
    }
    let mut parts: Vec<String> = Vec::new();
    parts.push(preambles[0].raw.trim_end().to_string());

    let mut blocks: Vec<Block> = Vec::new();
    let mut n = 0usize;
    let mut fixed_count = 0usize;
    let mut auto_count = 0usize;
    for m in fixed
        .iter()
        .filter(|m| !m.preamble && !m.tail)
        .chain(auto.iter().filter(|m| !m.preamble && !m.tail))
    {
        if m.rules.is_empty() {
            continue;
        }
        match &m.section {
            Some(sec) => {
                let same = blocks
                    .last()
                    .map(|b| b.header.as_deref() == Some(sec.as_str()))
                    .unwrap_or(false);
                if same {
                    if let Some(last) = blocks.last_mut() {
                        for r in &m.rules {
                            n += 1;
                            last.lines.push(format!("{n}. {}", r.text));
                        }
                    }
                } else {
                    let mut b = Block {
                        header: Some(sec.clone()),
                        lines: Vec::new(),
                    };
                    for r in &m.rules {
                        n += 1;
                        b.lines.push(format!("{n}. {}", r.text));
                    }
                    blocks.push(b);
                }
            }
            None => {
                if let Some(last) = blocks.last_mut() {
                    for r in &m.rules {
                        n += 1;
                        last.lines.push(format!("{n}. {}", r.text));
                    }
                } else {
                    let mut b = Block {
                        header: None,
                        lines: Vec::new(),
                    };
                    for r in &m.rules {
                        n += 1;
                        b.lines.push(format!("{n}. {}", r.text));
                    }
                    blocks.push(b);
                }
            }
        }
        if m.auto_rule {
            auto_count += m.rules.len();
        } else {
            fixed_count += m.rules.len();
        }
    }
    for b in blocks {
        let mut s = String::new();
        if let Some(h) = b.header {
            s.push_str(&h);
            s.push('\n');
        }
        s.push_str(&b.lines.join("\n"));
        parts.push(s);
    }
    for t in fixed.iter().filter(|m| m.tail) {
        parts.push(t.raw.trim_end().to_string());
    }
    let mut out = parts
        .into_iter()
        .map(|p| p.trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n\n");
    out.push('\n');
    Ok(Built {
        text: out,
        rule_count: n,
        fixed_rules: fixed_count,
        auto_rules: auto_count,
    })
}

/// Outcome of `build`.
#[derive(Debug, Default, Clone)]
pub struct BuildOutcome {
    pub written: bool,
    pub in_sync: bool,
    pub chars: usize,
    pub rule_count: usize,
    pub fixed_rules: usize,
    pub auto_rules: usize,
    pub sha256: String,
}

/// Assemble and (unless `check`) write `assets/SOUL.md`.
pub fn build(ctx: &Ctx, check: bool) -> Result<BuildOutcome> {
    let (fixed, auto) = load_all(ctx)?;
    let built = render(&fixed, &auto)?;
    let target = ctx.assets_soul();
    let existing = fs::read_to_string(&target)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    let in_sync = existing == built.text;
    let mut written = false;
    if !check && !in_sync {
        write_atomic(&target, &built.text, 0o644)
            .with_context(|| format!("write {}", target.display()))?;
        written = true;
    }
    Ok(BuildOutcome {
        written,
        in_sync,
        chars: built.chars(),
        rule_count: built.rule_count,
        fixed_rules: built.fixed_rules,
        auto_rules: built.auto_rules,
        sha256: crate::util::sha256_hex(&built.text),
    })
}

/// All rule texts (fixed + auto) for dedupe checks.
pub fn all_rules(fixed: &[Module], auto: &[Module]) -> Vec<Rule> {
    let mut v: Vec<Rule> = Vec::new();
    for m in fixed.iter().chain(auto.iter()) {
        v.extend(m.rules.iter().cloned());
    }
    v
}

/// Render the slice of the built SOUL that starts at `## Rules (` (used when a profile's SOUL
/// has no `## Role —` section).
pub fn rules_block(built: &str) -> Result<&str> {
    built
        .find("\n## Rules (")
        .map(|i| &built[i + 1..])
        .ok_or_else(|| anyhow!("built SOUL has no `## Rules (` heading"))
}

/// Add a rule to a fixed module chosen by `--section` (module id or section title words).
/// Returns the rule number it will render as, or an error on duplicate / unknown section.
pub fn add_rule(
    ctx: &Ctx,
    rule_text: &str,
    slug: Option<&str>,
    section: Option<&str>,
    source: Option<&str>,
    dry_run: bool,
) -> Result<(String, usize, usize)> {
    let (fixed, auto) = load_all(ctx)?;
    let text = rule_text.trim();
    if text.is_empty() {
        bail!("empty rule text");
    }
    let existing = all_rules(&fixed, &auto);
    let norm = crate::auto::normalize_rule_text(text);
    for r in &existing {
        if crate::auto::normalize_rule_text(&r.text) == norm {
            bail!("duplicate rule: same as {} ({})", r.slug, r.module);
        }
        let j = crate::auto::jaccard(&r.text, text);
        if j >= crate::auto::NEAR_DUP_THRESHOLD {
            bail!(
                "near-duplicate (jaccard {:.2}) of rule {} ({})",
                j,
                r.slug,
                r.module
            );
        }
    }
    let want = section.unwrap_or("process").trim().to_ascii_lowercase();
    let target = fixed
        .iter()
        .filter(|m| !m.preamble && !m.tail)
        .find(|m| {
            let id = m.id.to_ascii_lowercase();
            let sec = m
                .section
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase()
                .replace(['*', '&', ','], "");
            id == want
                || id.ends_with(&format!("-{want}"))
                || id.starts_with(&format!("{want}-"))
                || (!sec.is_empty() && sec.split_whitespace().any(|w| w == want))
        })
        .ok_or_else(|| {
            anyhow!(
                "no rule module matches section {want:?} (try: stack, process, security, agents-cost, output, run, stack-parts)"
            )
        })?;
    let mut slug_owned = slug.map(|s| s.trim().to_ascii_lowercase());
    if let Some(s) = &slug_owned {
        if s.is_empty()
            || !s
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            bail!("slug must be lowercase kebab-case: {s:?}");
        }
        if existing.iter().any(|r| &r.slug == s) {
            bail!("slug already used: {s}");
        }
    }
    if slug_owned.is_none() {
        slug_owned = Some(unique_slug(
            &suggest_slug(text),
            existing.iter().map(|r| r.slug.as_str()),
        ));
    }
    let slug = slug_owned.unwrap_or_else(|| "rule".to_string());
    // The rule lands at the end of its module; its rendered number is the count of rules in
    // earlier modules plus this module's existing rules, plus one.
    let mut n = 0usize;
    for m in &fixed {
        if m.preamble || m.tail {
            continue;
        }
        if m.id == target.id {
            n += m.rules.len();
            break;
        }
        n += m.rules.len();
    }
    let new_number = n + 1;
    let mut content = fs::read_to_string(&target.path)?;
    if !content.ends_with('\n') {
        content.push('\n');
    }
    let mut line = format!("- {slug} | {text}");
    if let Some(src) = source {
        let src = src.trim();
        if !src.is_empty() {
            line.push_str(&format!(" <!-- src: {src} -->"));
        }
    }
    content.push_str(&line);
    content.push('\n');
    if !dry_run {
        write_atomic(&target.path, &content, 0o644)
            .with_context(|| format!("write {}", target.path.display()))?;
    }
    Ok((target.id.clone(), new_number, n))
}

/// All rule slugs in the fixed modules (for uniqueness).
pub fn suggest_slug(text: &str) -> String {
    const STOP: &[&str] = &[
        "a", "an", "the", "and", "or", "of", "to", "in", "on", "for", "is", "are", "be", "this",
        "that", "it", "its", "own", "by", "with", "as", "at", "from", "so", "when", "if", "do",
        "not", "never", "always", "must", "use", "keep", "every", "each", "no", "into", "than",
        "then", "before", "after", "only", "just", "per", "via",
    ];
    let mut words: Vec<String> = Vec::new();
    for w in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        let lw = w.to_ascii_lowercase();
        if lw.len() < 3 || STOP.contains(&lw.as_str()) {
            continue;
        }
        words.push(lw);
        if words.len() == 4 {
            break;
        }
    }
    if words.is_empty() {
        "rule".to_string()
    } else {
        words.join("-")
    }
}

/// Make a slug unique against existing slugs (append `-2`, `-3`, ...).
pub fn unique_slug<'a>(base: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    let taken: Vec<&str> = taken.collect();
    if !taken.contains(&base) {
        return base.to_string();
    }
    for i in 2..1000 {
        let cand = format!("{base}-{i}");
        if !taken.contains(&cand.as_str()) {
            return cand;
        }
    }
    format!("{base}-x")
}
