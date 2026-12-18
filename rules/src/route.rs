//! LittleBit-logic rule router: a tiny always-on **core** plus a task-routed slice of the
//! rule pool, so every prompt does not carry all 100+ rules.
//!
//! * `rules index` builds `~/.local/share/powerkit/rules-index.json` from the canonical
//!   modules: one entry per rule with `id`, `slug`, `title`, `tokens`, `keywords`, `core`.
//! * `rules route --task "..."` scores the pool against the task text (deterministic
//!   keyword/slug weights + a small cue heuristic), keeps at most `--top-k` pool rules inside
//!   `--max-chars`, and renders the assembled block. Core rules are always included.
//! * `--model` optionally asks a local LittleBit seat (OpenAI-compatible, loopback) to pick
//!   among the top [`MODEL_CANDIDATES`] keyword candidates; any failure or timeout falls back
//!   to keyword-only. Model calls are capped at [`MODEL_TIMEOUT_MS`] so routing stays fast.
//! * Results are cached in `~/.local/share/powerkit/rules-route-cache.json` keyed by the task
//!   text hash + index hash + options, so a repeated prompt costs no scoring and returns the
//!   identical block (sorted by rule id, no timestamps).
//!
//! No match -> core only. `--full` returns the entire rule set (safety valve).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::modules;
use crate::paths::Ctx;
use crate::util::{sha256_hex, write_atomic};

pub const INDEX_VERSION: u32 = 1;
pub const DEFAULT_TOP_K: usize = 12;
pub const DEFAULT_MAX_CHARS: usize = 8192;
/// Minimum score for a pool rule to be routed at all (one keyword hit = 150).
pub const MIN_SCORE: i64 = 150;
/// How many keyword candidates are offered to the local model.
pub const MODEL_CANDIDATES: usize = 40;
/// Hard wall for one model call (connect + read), keeping route under ~300 ms.
pub const MODEL_TIMEOUT_MS: u64 = 250;
const CACHE_MAX_ENTRIES: usize = 256;

pub const DEFAULT_MODEL_URL: &str = "http://127.0.0.1:8081/v1/chat/completions";
pub const DEFAULT_MODEL_NAME: &str = "littlebit";

// Scoring weights (integer centi-points so ordering is exact and reproducible).
const SCORE_SLUG_TOKEN: i64 = 300;
const SCORE_KEYWORD: i64 = 150;
const SCORE_SUBSTRING: i64 = 50;
const SCORE_PHRASE: i64 = 200;

/// Fallback core slugs when no rule carries an explicit `<!-- core -->` marker.
pub const DEFAULT_CORE_SLUGS: &[&str] = &[
    "rust-only",
    "public-safe-assets",
    "ask-where",
    "read-before-write",
    "run-before-claiming",
    "measure-then-claim",
    "never-delete",
    "scope-writes",
    "one-source-of-truth",
    "secrets-never-touched",
    "private-stays-private",
    "least-privilege",
    "yolo-mode",
    "no-double-stacking",
];

/// Words that never make a useful keyword or match a task.
const STOPWORDS: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "been", "being", "but", "by", "can", "could", "did",
    "do", "does", "for", "from", "had", "has", "have", "how", "i", "if", "in", "into", "is", "it",
    "its", "just", "like", "make", "made", "me", "more", "most", "my", "no", "not", "of", "on",
    "or", "our", "out", "over", "per", "please", "run", "runs", "same", "she", "should", "so",
    "some", "such", "than", "that", "the", "their", "them", "then", "there", "these", "they",
    "this", "those", "through", "to", "too", "under", "until", "up", "use", "used", "uses",
    "using", "very", "was", "we", "were", "what", "when", "where", "which", "while", "who", "why",
    "will", "with", "without", "would", "you", "your", "yours", "also", "about", "after", "all",
    "any", "because", "before", "between", "both", "each", "every", "few", "other", "own", "only",
    "new", "get", "got", "let", "lets", "want", "wants", "need", "needs", "help", "helps", "via",
    "etc", "never", "always", "must", "keep", "still", "one", "two", "first", "ever", "does",
    "done", "them", "they", "what", "when", "whether", "within", "without", "yet",
];

/// Task cue -> rule module bonus. Small heuristic on top of keyword hits so a task that talks
/// about security/profiles/plugins pulls the matching section even when no exact keyword hits.
const CUE_MODULES: &[(&[&str], &[&str], i64)] = &[
    (
        &["rust", "cargo", "egui", "crate", "cli", "binary"],
        &["10-stack"],
        60,
    ),
    (
        &[
            "crash",
            "panic",
            "bug",
            "error",
            "failing",
            "reproduce",
            "fix",
            "broken",
        ],
        &["20-process"],
        50,
    ),
    (
        &[
            "profile", "profiles", "persona", "avatar", "agent", "agents", "team", "council",
        ],
        &["40-agents-cost", "80-rules-system"],
        50,
    ),
    (
        &[
            "plugin", "plugins", "skill", "skills", "app", "apps", "mcp", "tool", "tools",
            "sidebar",
        ],
        &["70-stack-parts", "10-stack"],
        40,
    ),
    (
        &[
            "secret", "secrets", "key", "keys", "token", "tokens", "leak", "privacy", "security",
            "sandbox", "password",
        ],
        &["30-security"],
        120,
    ),
    (
        &[
            "price", "pricing", "cost", "money", "margin", "revenue", "bill", "budget",
        ],
        &["50-output", "40-agents-cost"],
        50,
    ),
    (
        &[
            "commit",
            "push",
            "git",
            "release",
            "version",
            "pr",
            "repo",
            "stack",
            "submodule",
            "stack-sync",
        ],
        &["70-stack-parts"],
        50,
    ),
    (
        &["prompt", "rule", "rules", "soul", "lint"],
        &["80-rules-system"],
        60,
    ),
    (
        &["output", "voice", "report", "docs", "readme", "summary"],
        &["50-output"],
        40,
    ),
];

// ── index ────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IndexRule {
    pub id: usize,
    pub slug: String,
    pub module: String,
    pub section: String,
    /// Short label for the model prompt / index readers.
    pub title: String,
    pub text: String,
    pub core: bool,
    pub chars: usize,
    /// Distinct non-stop tokens from the text (sorted, capped) — informative.
    pub tokens: Vec<String>,
    /// Slug tokens + salient text words, the routing vocabulary.
    pub keywords: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuleIndex {
    pub version: u32,
    /// sha256 of the rendered SOUL this index was built from (staleness check).
    pub source_sha: String,
    pub rules: Vec<IndexRule>,
}

impl RuleIndex {
    pub fn core(&self) -> impl Iterator<Item = &IndexRule> {
        self.rules.iter().filter(|r| r.core)
    }
    pub fn by_id(&self, id: usize) -> Option<&IndexRule> {
        self.rules.iter().find(|r| r.id == id)
    }
    pub fn by_slug(&self, slug: &str) -> Option<&IndexRule> {
        self.rules.iter().find(|r| r.slug == slug)
    }
}

/// Path of the machine index (`~/.local/share/powerkit/rules-index.json`).
pub fn index_path(home: &Path) -> PathBuf {
    home.join(".local/share/powerkit/rules-index.json")
}

/// Path of the route result cache.
pub fn cache_path(home: &Path) -> PathBuf {
    home.join(".local/share/powerkit/rules-route-cache.json")
}

fn title_of(text: &str) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= 80 {
        return flat;
    }
    let mut out: String = flat.chars().take(80).collect();
    if let Some(i) = out.rfind(' ') {
        out.truncate(i);
    }
    out.push('…');
    out
}

fn is_stopword(w: &str) -> bool {
    STOPWORDS.contains(&w)
}

/// Lowercase alphanumeric tokens (len >= 2, stopwords removed).
pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        let lw = w.to_ascii_lowercase();
        if lw.len() < 2 || is_stopword(&lw) {
            continue;
        }
        out.push(lw);
    }
    out
}

fn salient_keywords(slug: &str, text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in slug.split('-') {
        if t.len() >= 2 && !is_stopword(t) && !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    }
    // Frequency-ranked, length >= 4 text tokens; ties keep first appearance order.
    let toks = tokenize(text);
    let mut freq: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (i, t) in toks.iter().enumerate() {
        if t.len() < 4 {
            continue;
        }
        let e = freq.entry(t.as_str()).or_insert((0, i));
        e.0 += 1;
    }
    let mut ranked: Vec<(&str, usize, usize)> =
        freq.iter().map(|(w, (f, pos))| (*w, *f, *pos)).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)).then(a.0.cmp(b.0)));
    for (w, _, _) in ranked.into_iter().take(16) {
        if !out.iter().any(|x| x == w) {
            out.push(w.to_string());
        }
    }
    out
}

fn make_rule(id: usize, rule: &modules::Rule, section: &str) -> IndexRule {
    let toks = tokenize(&rule.text);
    let mut distinct: Vec<String> = toks
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    distinct.truncate(64);
    IndexRule {
        id,
        slug: rule.slug.clone(),
        module: rule.module.clone(),
        section: section.to_string(),
        title: title_of(&rule.text),
        text: rule.text.clone(),
        core: rule.core,
        chars: rule.text.chars().count(),
        tokens: distinct,
        keywords: salient_keywords(&rule.slug, &rule.text),
    }
}

/// Build the index from the canonical modules (same order and numbering as the rendered SOUL).
pub fn build_index(ctx: &Ctx) -> Result<RuleIndex> {
    let (fixed, auto) = modules::load_all(ctx)?;
    let built = modules::render(&fixed, &auto)?;
    let mut rules: Vec<IndexRule> = Vec::new();
    let mut id = 0usize;
    let mut section = String::new();
    for m in fixed
        .iter()
        .filter(|m| !m.preamble && !m.tail)
        .chain(auto.iter().filter(|m| !m.preamble && !m.tail))
    {
        if m.rules.is_empty() {
            continue;
        }
        if let Some(s) = &m.section {
            section = s.clone();
        }
        for r in &m.rules {
            id += 1;
            rules.push(make_rule(id, r, &section));
        }
    }
    if !rules.iter().any(|r| r.core) {
        for r in rules.iter_mut() {
            if DEFAULT_CORE_SLUGS.contains(&r.slug.as_str()) {
                r.core = true;
            }
        }
    }
    if !rules.iter().any(|r| r.core) {
        // Tiny/synthetic module sets: the first rules become the always-on core.
        for r in rules.iter_mut().take(12) {
            r.core = true;
        }
    }
    if rules.is_empty() {
        bail!("no rules found — check {}", ctx.modules_dir().display());
    }
    Ok(RuleIndex {
        version: INDEX_VERSION,
        source_sha: sha256_hex(&built.text),
        rules,
    })
}

/// Build and store the index at `~/.local/share/powerkit/rules-index.json`.
pub fn write_index(ctx: &Ctx) -> Result<(PathBuf, RuleIndex)> {
    let index = build_index(ctx)?;
    let path = index_path(&ctx.home);
    let text = serde_json::to_string_pretty(&index)? + "\n";
    write_atomic(&path, &text, 0o644).with_context(|| format!("write {}", path.display()))?;
    Ok((path, index))
}

/// Read an index file; `None` when missing or unparseable.
pub fn read_index_file(path: &Path) -> Option<RuleIndex> {
    let text = fs::read_to_string(path).ok()?;
    let index: RuleIndex = serde_json::from_str(&text).ok()?;
    (index.version == INDEX_VERSION && !index.rules.is_empty()).then_some(index)
}

/// Load the index for routing: use the stored file when it is current, else rebuild + write.
pub fn ensure_index(ctx: &Ctx) -> Result<RuleIndex> {
    let path = index_path(&ctx.home);
    let fresh = build_index(ctx)?;
    if let Some(stored) = read_index_file(&path) {
        if stored.source_sha == fresh.source_sha {
            return Ok(stored);
        }
    }
    let text = serde_json::to_string_pretty(&fresh)? + "\n";
    let _ = write_atomic(&path, &text, 0o644);
    Ok(fresh)
}

// ── scoring ──────────────────────────────────────────────────────────────────────────────────

fn slug_tokens(slug: &str) -> Vec<&str> {
    slug.split('-').filter(|s| s.len() >= 2).collect()
}

fn cue_bonus(rule: &IndexRule, task_tokens: &BTreeSet<String>) -> i64 {
    let mut bonus = 0i64;
    for (cues, modules, pts) in CUE_MODULES {
        if !cues.iter().any(|c| task_tokens.contains(*c)) {
            continue;
        }
        if modules
            .iter()
            .any(|m| rule.module == *m || rule.module.starts_with(&format!("{m}-")))
        {
            bonus += pts;
        }
    }
    bonus
}

/// Score one pool rule against a task. Deterministic integer weights.
pub fn score_rule(rule: &IndexRule, task_tokens: &BTreeSet<String>, task_lower: &str) -> i64 {
    let mut score = 0i64;
    let slug = slug_tokens(&rule.slug);
    for t in &slug {
        if task_tokens.contains(*t) {
            score += SCORE_SLUG_TOKEN;
        }
    }
    let phrase = slug.join(" ");
    if !phrase.is_empty() && task_lower.contains(&phrase) {
        score += SCORE_PHRASE;
    }
    for kw in &rule.keywords {
        if slug.contains(&kw.as_str()) {
            continue; // already counted as a slug-token hit
        }
        if task_tokens.contains(kw) {
            score += SCORE_KEYWORD;
        } else if kw.len() >= 5 && task_lower.contains(kw.as_str()) {
            score += SCORE_SUBSTRING;
        }
    }
    score += cue_bonus(rule, task_tokens);
    score
}

/// Normalized task text used for the cache hash (case + whitespace insensitive).
pub fn normalize_task(task: &str) -> String {
    task.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

// ── rendering ────────────────────────────────────────────────────────────────────────────────

const CORE_HEADER: &str = "## Rules (core — always on; the rest are routed per task)";
const POOL_HEADER: &str = "## Rules routed for this task (core rules are always on)";
const COMBINED_HEADER: &str = "## Rules (core + routed for this task)";

fn render_ids(index: &RuleIndex, ids: &[usize], header: &str) -> String {
    let wanted: BTreeSet<usize> = ids.iter().copied().collect();
    let mut lines: Vec<String> = vec![header.to_string()];
    let mut last_section = String::new();
    let mut first = true;
    for r in &index.rules {
        if !wanted.contains(&r.id) {
            continue;
        }
        if !r.section.is_empty() && r.section != last_section {
            if !first {
                lines.push(String::new());
            }
            lines.push(r.section.clone());
            last_section = r.section.clone();
        }
        lines.push(format!("{}. {}", r.id, r.text));
        first = false;
    }
    lines.join("\n")
}

/// Always-on core block (what the system prompt carries when routing is enabled).
pub fn core_block(index: &RuleIndex) -> String {
    let ids: Vec<usize> = index.core().map(|r| r.id).collect();
    render_ids(index, &ids, CORE_HEADER)
}

/// Pool-only block for the per-turn ephemeral context (core lives in the system prompt).
pub fn pool_block(index: &RuleIndex, pool_ids: &[usize]) -> String {
    if pool_ids.is_empty() {
        return String::new();
    }
    render_ids(index, pool_ids, POOL_HEADER)
}

fn combined_block(index: &RuleIndex, ids: &[usize]) -> String {
    render_ids(index, ids, COMBINED_HEADER)
}

// ── routing ──────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct RouteOptions {
    pub full: bool,
    pub top_k: usize,
    pub max_chars: usize,
    pub model: bool,
    pub no_cache: bool,
    pub model_url: String,
    pub model_name: String,
}

impl Default for RouteOptions {
    fn default() -> Self {
        RouteOptions {
            full: false,
            top_k: DEFAULT_TOP_K,
            max_chars: DEFAULT_MAX_CHARS,
            model: false,
            no_cache: false,
            model_url: env_model_url(),
            model_name: env_model_name(),
        }
    }
}

pub fn env_model_url() -> String {
    std::env::var("HERMES_RULES_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_MODEL_URL.to_string())
}

pub fn env_model_name() -> String {
    std::env::var("HERMES_RULES_MODEL_NAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_MODEL_NAME.to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct RoutedRule {
    pub id: usize,
    pub slug: String,
    pub module: String,
    pub section: String,
    pub score: i64,
    pub core: bool,
    pub chars: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct RouteResult {
    pub task: String,
    pub task_hash: String,
    pub cache_hit: bool,
    /// `keyword`, `model`, `fallback` (model failed -> keyword) or `full`.
    pub mode: String,
    pub full: bool,
    pub elapsed_ms: f64,
    pub model_ms: Option<f64>,
    pub top_k: usize,
    pub max_chars: usize,
    pub total_rules: usize,
    pub core_count: usize,
    pub routed_count: usize,
    pub selected: Vec<RoutedRule>,
    /// Slugs that scored but were left out by the top-K / char budget.
    pub dropped: Vec<String>,
    /// Chars of the combined core+routed block.
    pub chars: usize,
    /// Estimate only (chars / 4).
    pub tokens_est: usize,
    /// Combined core+routed block (replace the SOUL rules region with this).
    pub block: String,
    /// Pool-only block for the per-turn ephemeral context (empty when nothing routed).
    pub pool_block: String,
}

struct Picked {
    pool: Vec<usize>,
    scores: BTreeMap<usize, i64>,
    dropped: Vec<String>,
}

/// Choose pool ids: score -> threshold -> top-K -> char budget (core first, hard cap).
fn pick(index: &RuleIndex, task: &str, top_k: usize, max_chars: usize) -> Picked {
    let task_tokens: BTreeSet<String> = tokenize(task).into_iter().collect();
    let task_lower = normalize_task(task);
    let mut scored: Vec<(usize, i64)> = Vec::new();
    for r in index.rules.iter().filter(|r| !r.core) {
        let s = score_rule(r, &task_tokens, &task_lower);
        if s >= MIN_SCORE {
            scored.push((r.id, s));
        }
    }
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let scores: BTreeMap<usize, i64> = scored.iter().copied().collect();

    // Base length: header + every core rule line (and its section heading).
    let core_ids: Vec<usize> = index.core().map(|r| r.id).collect();
    let mut used = combined_block(index, &core_ids).chars().count();
    let mut core_kept: Vec<usize> = core_ids.clone();
    if used > max_chars {
        // Hard cap: drop core rules from the end (lowest priority) so the cap always holds.
        while core_kept.len() > 1 {
            core_kept.pop();
            used = combined_block(index, &core_kept).chars().count();
            if used <= max_chars {
                break;
            }
        }
    }
    let mut pool: Vec<usize> = Vec::new();
    let mut dropped: Vec<String> = Vec::new();
    for (id, _) in &scored {
        let Some(rule) = index.by_id(*id) else {
            continue;
        };
        if pool.len() >= top_k {
            dropped.push(rule.slug.clone());
            continue;
        }
        let mut trial = core_kept.clone();
        trial.extend(pool.iter().copied());
        trial.push(*id);
        trial.sort_unstable();
        if combined_block(index, &trial).chars().count() <= max_chars {
            pool.push(*id);
        } else {
            dropped.push(rule.slug.clone());
        }
    }
    Picked {
        pool,
        scores,
        dropped,
    }
}

fn routed_rule(rule: &IndexRule, score: i64) -> RoutedRule {
    RoutedRule {
        id: rule.id,
        slug: rule.slug.clone(),
        module: rule.module.clone(),
        section: rule.section.clone(),
        score,
        core: rule.core,
        chars: rule.chars,
    }
}

fn assemble(
    index: &RuleIndex,
    result: &mut RouteResult,
    core_ids: &[usize],
    pool_ids: &[usize],
    scores: &BTreeMap<usize, i64>,
) {
    let mut all: Vec<usize> = core_ids.iter().chain(pool_ids.iter()).copied().collect();
    all.sort_unstable();
    all.dedup();
    result.selected = all
        .iter()
        .filter_map(|id| {
            index.by_id(*id).map(|r| {
                routed_rule(
                    r,
                    if r.core {
                        0
                    } else {
                        *scores.get(id).unwrap_or(&0)
                    },
                )
            })
        })
        .collect();
    result.core_count = result.selected.iter().filter(|r| r.core).count();
    result.routed_count = result.selected.iter().filter(|r| !r.core).count();
    result.block = combined_block(index, &all);
    result.pool_block = pool_block(index, pool_ids);
    result.chars = result.block.chars().count();
    result.tokens_est = result.chars / 4;
}

/// Pure routing against an index (no model, no cache). Used by tests and as the keyword path.
pub fn route_keyword(index: &RuleIndex, task: &str, opts: &RouteOptions) -> RouteResult {
    let core_ids: Vec<usize> = index.core().map(|r| r.id).collect();
    let mut result = RouteResult {
        task: task.to_string(),
        task_hash: sha256_hex(&normalize_task(task)),
        cache_hit: false,
        mode: "keyword".into(),
        full: opts.full,
        elapsed_ms: 0.0,
        model_ms: None,
        top_k: opts.top_k,
        max_chars: opts.max_chars,
        total_rules: index.rules.len(),
        core_count: 0,
        routed_count: 0,
        selected: Vec::new(),
        dropped: Vec::new(),
        chars: 0,
        tokens_est: 0,
        block: String::new(),
        pool_block: String::new(),
    };
    if opts.full {
        let all: Vec<usize> = index.rules.iter().map(|r| r.id).collect();
        let mut all_sorted = all.clone();
        all_sorted.sort_unstable();
        result.mode = "full".into();
        result.selected = index.rules.iter().map(|r| routed_rule(r, 0)).collect();
        result.core_count = result.selected.iter().filter(|r| r.core).count();
        result.routed_count = result.selected.len() - result.core_count;
        result.block = render_ids(
            index,
            &all_sorted,
            "## Rules (non-negotiable — full rule set)",
        );
        result.pool_block = result.block.clone();
        result.chars = result.block.chars().count();
        result.tokens_est = result.chars / 4;
        return result;
    }
    let picked = pick(index, task, opts.top_k, opts.max_chars);
    // If the hard cap forced core rules out, use the kept core subset.
    let core_ids_kept = {
        let mut kept: Vec<usize> = core_ids.clone();
        if combined_block(index, &kept).chars().count() > opts.max_chars {
            while kept.len() > 1 && combined_block(index, &kept).chars().count() > opts.max_chars {
                kept.pop();
            }
        }
        kept
    };
    let mut pool = picked.pool;
    pool.sort_unstable();
    result.dropped = picked.dropped;
    assemble(index, &mut result, &core_ids_kept, &pool, &picked.scores);
    result
}

// ── cache ────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct CacheEntry {
    mode: String,
    slugs: Vec<String>,
    /// slug -> score, kept so a cache hit reports the same ranking as the miss.
    #[serde(default)]
    scores: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct RouteCache {
    version: u32,
    entries: BTreeMap<String, CacheEntry>,
}

fn cache_key(index: &RuleIndex, task: &str, opts: &RouteOptions) -> String {
    sha256_hex(&format!(
        "v{}|idx:{}|k:{}|c:{}|full:{}|model:{}|task:{}",
        INDEX_VERSION,
        index.source_sha,
        opts.top_k,
        opts.max_chars,
        opts.full,
        opts.model,
        normalize_task(task)
    ))
}

fn load_cache(path: &Path) -> RouteCache {
    let mut cache: RouteCache = fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    cache.version = INDEX_VERSION;
    cache
}

fn save_cache(path: &Path, cache: &mut RouteCache) {
    while cache.entries.len() > CACHE_MAX_ENTRIES {
        if let Some(k) = cache.entries.keys().next().cloned() {
            cache.entries.remove(&k);
        } else {
            break;
        }
    }
    if let Ok(text) = serde_json::to_string_pretty(cache) {
        let _ = write_atomic(path, &(text + "\n"), 0o600);
    }
}

// ── local model (LittleBit, OpenAI-compatible, loopback) ────────────────────────────────────

fn parse_http_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("http://")?;
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().ok()?),
        None => (hostport.to_string(), 80u16),
    };
    Some((host, port, path.to_string()))
}

fn decode_chunked(mut body: &str) -> Option<String> {
    let mut out = String::new();
    loop {
        let (len_hex, rest) = body.split_once("\r\n")?;
        let len = usize::from_str_radix(len_hex.trim().split(';').next().unwrap_or(""), 16).ok()?;
        if len == 0 {
            return Some(out);
        }
        let data = rest.get(..len)?;
        out.push_str(data);
        body = rest.get(len..)?.strip_prefix("\r\n")?;
    }
}

fn http_post_json(url: &str, body: &str, timeout_ms: u64) -> Option<String> {
    let (host, port, path) = parse_http_url(url)?;
    let addr = (host.as_str(), port).to_socket_addrs().ok()?.next()?;
    let start = Instant::now();
    let connect_ms = (timeout_ms / 3).max(40);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(connect_ms)).ok()?;
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).ok()?;
    let _ = stream.flush();
    let deadline = start + Duration::from_millis(timeout_ms);
    let mut raw: Vec<u8> = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let remaining = deadline.checked_duration_since(Instant::now())?;
        stream
            .set_read_timeout(Some(remaining.max(Duration::from_millis(1))))
            .ok()?;
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&raw[..pos]).to_ascii_lowercase();
                    let body_len = raw.len() - (pos + 4);
                    if let Some(cl) = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse::<usize>().ok())
                    {
                        if body_len >= cl {
                            break;
                        }
                    } else if head.contains("transfer-encoding: chunked")
                        && raw.ends_with(b"0\r\n\r\n")
                    {
                        break;
                    }
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                return None
            }
            Err(_) => return None,
        }
        if Instant::now() >= deadline {
            return None;
        }
    }
    let text = String::from_utf8(raw).ok()?;
    let (head, rest) = text.split_once("\r\n\r\n")?;
    if !head.starts_with("HTTP/1.") || !(head.contains(" 200 ") || head.contains(" 200\r")) {
        return None;
    }
    let lower = head.to_ascii_lowercase();
    let parsed_body = if lower.contains("transfer-encoding: chunked") {
        decode_chunked(rest)?
    } else {
        rest.to_string()
    };
    Some(parsed_body)
}

fn extract_ids(content: &str) -> Option<Vec<usize>> {
    let trimmed = content.trim().trim_matches('`').trim();
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if end > start {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&trimmed[start..=end]) {
                if let Some(arr) = v.get("ids").and_then(|a| a.as_array()) {
                    let mut out = Vec::new();
                    for item in arr {
                        let n = item
                            .as_u64()
                            .map(|x| x as usize)
                            .or_else(|| item.as_str().and_then(|s| s.trim().parse::<usize>().ok()));
                        if let Some(n) = n {
                            out.push(n);
                        }
                    }
                    return Some(out);
                }
            }
        }
    }
    // Fallback: any integer tokens in the reply.
    let nums: Vec<usize> = trimmed
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<usize>().ok())
        .collect();
    (!nums.is_empty()).then_some(nums)
}

/// Ask the local model to pick among the keyword candidates. `None` on any failure (fallback).
fn model_pick(
    index: &RuleIndex,
    task: &str,
    candidates: &[(usize, i64)],
    opts: &RouteOptions,
) -> Option<(Vec<usize>, f64)> {
    let cands: Vec<&IndexRule> = candidates
        .iter()
        .take(MODEL_CANDIDATES)
        .filter_map(|(id, _)| index.by_id(*id))
        .collect();
    if cands.is_empty() {
        return None;
    }
    let mut list = String::new();
    for r in &cands {
        list.push_str(&format!("{}. {}: {}\n", r.id, r.slug, r.title));
    }
    let task_short: String = task.chars().take(600).collect();
    let system = format!(
        "You route Hermes agent rules. Given a task and candidate rules (id. slug: summary), reply ONLY JSON {{\"ids\":[...]}} with up to {} ids of rules that clearly apply. No prose.",
        opts.top_k
    );
    let payload = json!({
        "model": opts.model_name,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": format!("TASK: {task_short}\n\nCANDIDATES:\n{list}")}
        ],
        "temperature": 0,
        "max_tokens": 96,
        "stream": false
    });
    let started = Instant::now();
    let body = http_post_json(&opts.model_url, &payload.to_string(), MODEL_TIMEOUT_MS)?;
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let response: serde_json::Value = serde_json::from_str(&body).ok()?;
    let content = response
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())?;
    let ids = extract_ids(content)?;
    let valid: BTreeSet<usize> = cands.iter().map(|r| r.id).collect();
    let mut out: Vec<usize> = Vec::new();
    for id in ids {
        if valid.contains(&id) && !out.contains(&id) {
            out.push(id);
        }
        if out.len() >= opts.top_k {
            break;
        }
    }
    (!out.is_empty()).then_some((out, ms))
}

// ── top-level route ──────────────────────────────────────────────────────────────────────────

/// Route the task against a fresh index, with cache + optional model. Never fails on the
/// model or cache: both fall back to deterministic keyword routing.
pub fn route(ctx: &Ctx, task: &str, opts: &RouteOptions) -> Result<RouteResult> {
    let index = ensure_index(ctx)?;
    route_index(ctx, &index, task, opts)
}

/// Route against an explicit index (tests pass a custom index / home).
pub fn route_index(
    ctx: &Ctx,
    index: &RuleIndex,
    task: &str,
    opts: &RouteOptions,
) -> Result<RouteResult> {
    let started = Instant::now();
    let key = cache_key(index, task, opts);
    let cache_file = cache_path(&ctx.home);
    if !opts.no_cache && !opts.full {
        if let Some(hit) = load_cache(&cache_file).entries.get(&key).cloned() {
            if let Some(mut r) = rebuild_from_slugs(index, task, opts, &hit) {
                r.cache_hit = true;
                r.mode = hit.mode.clone();
                r.elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
                return Ok(r);
            }
        }
    }
    let mut result = route_keyword(index, task, opts);
    if opts.full {
        result.elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        return Ok(result);
    }
    if opts.model {
        // Candidate list: keyword-scored non-core rules, top-40 including zero-score fillers
        // is avoided — only rules with any signal are offered.
        let task_tokens: BTreeSet<String> = tokenize(task).into_iter().collect();
        let task_lower = normalize_task(task);
        let mut candidates: Vec<(usize, i64)> = index
            .rules
            .iter()
            .filter(|r| !r.core)
            .map(|r| (r.id, score_rule(r, &task_tokens, &task_lower)))
            .filter(|(_, s)| *s > 0)
            .collect();
        candidates.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let candidates: Vec<(usize, i64)> = candidates.into_iter().take(MODEL_CANDIDATES).collect();
        if let Some((ids, ms)) = model_pick(index, task, &candidates, opts) {
            let mut r = route_keyword(index, task, opts);
            let slug_of = |id: usize| index.by_id(id).map(|x| x.slug.clone());
            // Respect the char budget: drop lowest keyword-scored picks first.
            let mut scores: BTreeMap<usize, i64> = candidates.iter().copied().collect();
            let mut kept: Vec<usize> = Vec::new();
            let core_ids: Vec<usize> = index.core().map(|r| r.id).collect();
            let mut ids_ranked = ids.clone();
            ids_ranked.sort_by(|a, b| {
                scores
                    .get(b)
                    .unwrap_or(&0)
                    .cmp(scores.get(a).unwrap_or(&0))
                    .then(a.cmp(b))
            });
            for id in ids_ranked {
                let mut trial: Vec<usize> = core_ids.iter().chain(kept.iter()).copied().collect();
                trial.push(id);
                trial.sort_unstable();
                if combined_block(index, &trial).chars().count() <= opts.max_chars {
                    kept.push(id);
                } else {
                    scores.remove(&id);
                }
            }
            kept.sort_unstable();
            let kept_slugs: Vec<String> = kept.iter().filter_map(|id| slug_of(*id)).collect();
            assemble(index, &mut r, &core_ids, &kept, &scores);
            r.mode = "model".into();
            r.model_ms = Some(ms);
            r.cache_hit = false;
            r.elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            if !opts.no_cache {
                let mut cache = load_cache(&cache_file);
                cache.entries.insert(
                    key.clone(),
                    CacheEntry {
                        mode: "model".into(),
                        slugs: kept_slugs,
                        scores: scores
                            .iter()
                            .filter_map(|(id, s)| index.by_id(*id).map(|r| (r.slug.clone(), *s)))
                            .collect(),
                    },
                );
                save_cache(&cache_file, &mut cache);
            }
            return Ok(r);
        }
        result.mode = "fallback".into();
    }
    result.elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    if !opts.no_cache {
        let slugs: Vec<String> = result
            .selected
            .iter()
            .filter(|r| !r.core)
            .map(|r| r.slug.clone())
            .collect();
        let scores: BTreeMap<String, i64> = result
            .selected
            .iter()
            .filter(|r| !r.core)
            .map(|r| (r.slug.clone(), r.score))
            .collect();
        let mut cache = load_cache(&cache_file);
        cache.entries.insert(
            key,
            CacheEntry {
                mode: result.mode.clone(),
                slugs,
                scores,
            },
        );
        save_cache(&cache_file, &mut cache);
    }
    Ok(result)
}

fn rebuild_from_slugs(
    index: &RuleIndex,
    task: &str,
    opts: &RouteOptions,
    hit: &CacheEntry,
) -> Option<RouteResult> {
    let core_ids: Vec<usize> = index.core().map(|r| r.id).collect();
    let mut pool: Vec<usize> = Vec::new();
    for s in &hit.slugs {
        if let Some(r) = index.by_slug(s) {
            if !r.core && !pool.contains(&r.id) {
                pool.push(r.id);
            }
        }
    }
    pool.truncate(opts.top_k);
    pool.sort_unstable();
    let scores: BTreeMap<usize, i64> = hit
        .scores
        .iter()
        .filter_map(|(slug, s)| index.by_slug(slug).map(|r| (r.id, *s)))
        .collect();
    let mut result = RouteResult {
        task: task.to_string(),
        task_hash: sha256_hex(&normalize_task(task)),
        cache_hit: true,
        mode: hit.mode.clone(),
        full: false,
        elapsed_ms: 0.0,
        model_ms: None,
        top_k: opts.top_k,
        max_chars: opts.max_chars,
        total_rules: index.rules.len(),
        core_count: 0,
        routed_count: 0,
        selected: Vec::new(),
        dropped: Vec::new(),
        chars: 0,
        tokens_est: 0,
        block: String::new(),
        pool_block: String::new(),
    };
    assemble(index, &mut result, &core_ids, &pool, &scores);
    Some(result)
}

// ── text report ──────────────────────────────────────────────────────────────────────────────

/// `(full SOUL chars, rules-region chars)` — the rules region is `## Rules (` up to the next
/// `## ` section (Environment/Role) or the end of the file.
pub fn soul_stats(soul: &str) -> (usize, usize) {
    let total = soul.chars().count();
    let Some(start) = soul.find("\n## Rules (") else {
        return (total, 0);
    };
    let after = &soul[start + 1..];
    let end = after
        .find("\n## Environment")
        .or_else(|| after.find("\n## Role — "))
        .unwrap_or(after.len());
    (total, after[..end].chars().count())
}

/// Compact human-readable route report (used by both `hermes-rules route` and
/// `hermes-powerkit rules route`). `soul` is the full rendered SOUL, for the comparison line.
pub fn render_text(r: &RouteResult, soul: &str) -> String {
    let mut out = String::new();
    let (soul_chars, region_chars) = soul_stats(soul);
    let overhead = soul_chars.saturating_sub(region_chars);
    let routed_prompt = overhead + r.chars;
    let pct = if soul_chars > 0 {
        100.0 * (1.0 - (routed_prompt as f64 / soul_chars as f64))
    } else {
        0.0
    };
    out.push_str(&format!(
        "route: {:?} -> {} of {} rules ({} core + {} routed), {} chars, ~{} tokens (est 4 chars/token)\n",
        r.task, r.selected.len(), r.total_rules, r.core_count, r.routed_count, r.chars, r.tokens_est
    ));
    out.push_str(&format!(
        "prompt: full SOUL {soul_chars} chars (~{} tokens) -> routed {routed_prompt} chars (~{} tokens); {pct:.1}% smaller ({} chars saved; {} rules in full vs {} routed)\n",
        soul_chars / 4,
        routed_prompt / 4,
        soul_chars.saturating_sub(routed_prompt),
        r.total_rules,
        r.selected.len()
    ));
    out.push_str(&format!(
        "cache: {} · mode: {} · {:.2} ms{}{}\n",
        if r.cache_hit { "hit" } else { "miss" },
        r.mode,
        r.elapsed_ms,
        r.model_ms
            .map(|m| format!(" · model {m:.1} ms"))
            .unwrap_or_default(),
        if r.dropped.is_empty() {
            String::new()
        } else {
            format!(" · dropped {} (top-k/budget)", r.dropped.len())
        }
    ));
    out.push_str("selected: ");
    let parts: Vec<String> = r
        .selected
        .iter()
        .map(|x| {
            if x.core {
                format!("{} (core)", x.slug)
            } else {
                format!("{} ({})", x.slug, x.score)
            }
        })
        .collect();
    out.push_str(&if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(", ")
    });
    out.push_str("\n\n");
    out.push_str(&r.block);
    if !r.block.ends_with('\n') {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: usize, slug: &str, text: &str, core: bool, module: &str) -> IndexRule {
        IndexRule {
            id,
            slug: slug.into(),
            module: module.into(),
            section: "**Test**".into(),
            title: title_of(text),
            text: text.into(),
            core,
            chars: text.chars().count(),
            tokens: tokenize(text)
                .into_iter()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            keywords: salient_keywords(slug, text),
        }
    }

    fn sample_index() -> RuleIndex {
        RuleIndex {
            version: INDEX_VERSION,
            source_sha: "test".into(),
            rules: vec![
                rule(
                    1,
                    "rust-only",
                    "Rust only: tools, CLIs and services use cargo; GUI egui.",
                    true,
                    "10-stack",
                ),
                rule(
                    2,
                    "never-delete",
                    "Never delete: pruned material moves to attic.",
                    true,
                    "20-process",
                ),
                rule(
                    3,
                    "secrets-never-touched",
                    "Secrets never touched: never read or print keys or tokens.",
                    true,
                    "30-security",
                ),
                rule(
                    4,
                    "ask-where",
                    "Ask where it goes before creating a project in an unnamed folder.",
                    true,
                    "20-process",
                ),
                rule(
                    5,
                    "plugin-sidebar",
                    "Any installed plugin appears in the sidebar automatically.",
                    false,
                    "70-stack-parts",
                ),
                rule(
                    6,
                    "profile-avatars",
                    "Every Hermes profile gets a procedural avatar; run bot-avatars install.",
                    false,
                    "20-process",
                ),
                rule(
                    7,
                    "commit-author",
                    "Commit with the GitHub-linked email so commits link to the account.",
                    false,
                    "20-process",
                ),
                rule(
                    8,
                    "money-math",
                    "Load money-math before pricing; never quote a margin you did not compute.",
                    false,
                    "50-output",
                ),
                rule(
                    9,
                    "sandbox-profile",
                    "Profiles stay in the docker sandbox and reach the host over the bridge.",
                    false,
                    "30-security",
                ),
            ],
        }
    }

    #[test]
    fn scoring_prefers_slug_and_keyword_hits() {
        let idx = sample_index();
        let opts = RouteOptions {
            top_k: 3,
            ..Default::default()
        };
        let r = route_keyword(&idx, "add a plugin to the sidebar", &opts);
        assert!(r
            .selected
            .iter()
            .any(|x| x.slug == "plugin-sidebar" && x.score > 0));
        assert!(r.core_count == 4, "all core rules stay");
        assert_eq!(
            r.block,
            route_keyword(&idx, "add a plugin to the sidebar", &opts).block
        );
    }

    #[test]
    fn no_match_is_core_only() {
        let idx = sample_index();
        let opts = RouteOptions::default();
        let r = route_keyword(&idx, "zzz qqq", &opts);
        assert_eq!(r.routed_count, 0);
        assert_eq!(r.selected.len(), r.core_count);
        assert!(r.pool_block.is_empty());
        assert!(r.block.contains("Never delete"));
        assert!(!r.block.contains("sidebar automatically"));
    }

    #[test]
    fn top_k_caps_pool_and_budget_is_hard() {
        let idx = sample_index();
        let opts = RouteOptions {
            top_k: 1,
            max_chars: 100_000,
            ..Default::default()
        };
        let r = route_keyword(&idx, "plugin sidebar profile commit money pricing", &opts);
        assert_eq!(r.routed_count, 1);
        let tight = RouteOptions {
            top_k: 5,
            max_chars: r.chars,
            ..Default::default()
        };
        let r2 = route_keyword(&idx, "plugin sidebar profile commit money pricing", &tight);
        assert!(r2.chars <= r.chars);
    }

    #[test]
    fn full_includes_every_rule() {
        let idx = sample_index();
        let opts = RouteOptions {
            full: true,
            ..Default::default()
        };
        let r = route_keyword(&idx, "anything", &opts);
        assert_eq!(r.selected.len(), idx.rules.len());
        assert_eq!(r.mode, "full");
        assert!(r.block.contains("money-math"));
    }

    #[test]
    fn sorted_output_is_stable_across_input_order() {
        let idx = sample_index();
        let opts = RouteOptions::default();
        let a = route_keyword(&idx, "plugin sidebar profile", &opts);
        let ids: Vec<usize> = a.selected.iter().map(|r| r.id).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(ids, sorted);
    }

    #[test]
    fn model_ids_parse_from_json_and_prose() {
        assert_eq!(extract_ids("{\"ids\":[5,3]}"), Some(vec![5, 3]));
        assert_eq!(
            extract_ids("```json\n{\"ids\": [\"8\"]}\n```"),
            Some(vec![8])
        );
        assert_eq!(extract_ids("rules 2 and 7 apply"), Some(vec![2, 7]));
        assert_eq!(extract_ids("no idea"), None);
    }

    #[test]
    fn unreachable_model_url_parses() {
        assert_eq!(
            parse_http_url("http://127.0.0.1:8081/v1/chat/completions"),
            Some(("127.0.0.1".into(), 8081, "/v1/chat/completions".into()))
        );
        assert!(http_post_json("http://127.0.0.1:1/v1/x", "{}", 150).is_none());
    }
}
