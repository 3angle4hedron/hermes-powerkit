//! Token usage / cost report and knowledge-compression savings.
//!
//! Reads what exists locally, never invents numbers:
//! - Hermes session databases (`~/.hermes/state.db` and `~/.hermes/profiles/*/state.db`):
//!   per-day `input_tokens`, `output_tokens` and `cost` from the `sessions` table.
//! - The Researcher's anonymous usage log (`~/.local/share/researcher/usage.jsonl`):
//!   per-day estimated tokens and document counts.
//! - The compressed knowledge index (`~/.local/share/powerkit/knowledge/index.json`):
//!   original vs compressed bytes and estimated tokens saved.
//!
//! Writes `~/.local/share/powerkit/usage-report.json` (atomic temp + rename) and prints a
//! compact table with `hermes-powerkit usage`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::util::{hermes_home, home};

pub const WINDOW_DAYS: usize = 14;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct DayPoint {
    pub day: String,
    #[serde(default)]
    pub hermes_input_tokens: u64,
    #[serde(default)]
    pub hermes_output_tokens: u64,
    #[serde(default)]
    pub hermes_cost_usd: f64,
    #[serde(default)]
    pub researcher_tokens: u64,
    #[serde(default)]
    pub researcher_docs: u64,
    #[serde(default)]
    pub researcher_chars: u64,
    #[serde(default)]
    pub total_tokens: u64,
    #[serde(default)]
    pub total_cost_usd: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub hermes_input_tokens: u64,
    pub hermes_output_tokens: u64,
    pub hermes_cost_usd: f64,
    pub researcher_tokens: u64,
    pub researcher_docs: u64,
    pub total_tokens: u64,
    pub total_cost_usd: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct KnowledgeSavings {
    pub docs: usize,
    pub original_bytes: u64,
    pub compressed_bytes: u64,
    pub saved_bytes: u64,
    pub est_tokens_saved: u64,
}

impl From<crate::knowledge::KbStats> for KnowledgeSavings {
    fn from(s: crate::knowledge::KbStats) -> Self {
        KnowledgeSavings {
            docs: s.docs,
            original_bytes: s.original_bytes,
            compressed_bytes: s.compressed_bytes,
            saved_bytes: s.saved_bytes,
            est_tokens_saved: s.est_tokens_saved,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct UsageReport {
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub window_days: usize,
    #[serde(default)]
    pub daily: Vec<DayPoint>,
    #[serde(default)]
    pub all_time: Totals,
    #[serde(default)]
    pub knowledge: KnowledgeSavings,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub notes: Vec<String>,
}

/// `~/.local/share/powerkit/usage-report.json`.
pub fn report_path() -> PathBuf {
    home().join(".local/share/powerkit/usage-report.json")
}

/// Hermes state databases: the default profile plus every named profile.
pub fn hermes_state_dbs(hermes_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let root_db = hermes_dir.join("state.db");
    if root_db.is_file() {
        out.push(("default".to_string(), root_db));
    }
    if let Ok(rd) = fs::read_dir(hermes_dir.join("profiles")) {
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path())
            .collect();
        dirs.sort();
        for d in dirs {
            let name = d
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            let db = d.join("state.db");
            if db.is_file() {
                out.push((name, db));
            }
        }
    }
    out
}

#[derive(Default, Clone, Debug)]
struct HermesDay {
    input: u64,
    output: u64,
    cost: f64,
}

/// Read one Hermes `state.db` and fold its session token/cost counts into `days`.
fn fold_hermes_db(path: &Path, days: &mut BTreeMap<String, HermesDay>) -> Result<u64, String> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut stmt = conn
        .prepare(
            "SELECT strftime('%Y-%m-%d', started_at, 'unixepoch', 'localtime'), \
                    COALESCE(SUM(input_tokens), 0), \
                    COALESCE(SUM(output_tokens), 0), \
                    COALESCE(SUM(CASE WHEN actual_cost_usd IS NOT NULL AND actual_cost_usd > 0 \
                                      THEN actual_cost_usd ELSE COALESCE(estimated_cost_usd, 0) END), 0) \
             FROM sessions WHERE started_at > 0 GROUP BY 1",
        )
        .map_err(|e| format!("query {}: {e}", path.display()))?;
    let mut rows = stmt
        .query([])
        .map_err(|e| format!("query {}: {e}", path.display()))?;
    let mut sessions = 0u64;
    while let Some(row) = rows
        .next()
        .map_err(|e| format!("row {}: {e}", path.display()))?
    {
        let day: Option<String> = row.get(0).ok();
        let Some(day) = day else { continue };
        let input: u64 = row.get::<_, i64>(1).unwrap_or(0).max(0) as u64;
        let output: u64 = row.get::<_, i64>(2).unwrap_or(0).max(0) as u64;
        let cost: f64 = row.get::<_, f64>(3).unwrap_or(0.0);
        let e = days.entry(day).or_default();
        e.input += input;
        e.output += output;
        e.cost += cost.max(0.0);
        sessions += 1;
    }
    Ok(sessions)
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ResearcherDay {
    pub day: String,
    #[serde(default)]
    pub tk: u64,
    #[serde(default)]
    pub docs: u64,
    #[serde(default)]
    pub chars: u64,
}

/// Parse The Researcher's `usage.jsonl` lines (`{day, tk, docs, chars, ...}`). Malformed lines
/// are skipped.
pub fn parse_researcher_usage(text: &str) -> Vec<ResearcherDay> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(t) else {
            continue;
        };
        let Some(day) = v.get("day").and_then(|d| d.as_str()) else {
            continue;
        };
        out.push(ResearcherDay {
            day: day.to_string(),
            tk: v.get("tk").and_then(|x| x.as_u64()).unwrap_or(0),
            docs: v
                .get("docs")
                .or_else(|| v.get("lib_docs"))
                .and_then(|x| x.as_u64())
                .unwrap_or(0),
            chars: v
                .get("chars")
                .or_else(|| v.get("lib_chars"))
                .and_then(|x| x.as_u64())
                .unwrap_or(0),
        });
    }
    out
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn format_day(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn parse_day(day: &str) -> Option<i64> {
    let mut it = day.trim().split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

/// Local calendar day (`date +%Y-%m-%d`); UTC fallback when `date` is unavailable.
pub fn today_local() -> String {
    if let Ok(o) = std::process::Command::new("date").arg("+%Y-%m-%d").output() {
        let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if o.status.success() && parse_day(&s).is_some() {
            return s;
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_day(secs.div_euclid(86400))
}

/// `n` consecutive days ending at `end` inclusive (oldest first).
pub fn day_range(end: &str, n: usize) -> Vec<String> {
    let Some(last) = parse_day(end) else {
        return Vec::new();
    };
    let n = n.max(1) as i64;
    (last - n + 1..=last).map(format_day).collect()
}

pub fn generated_at_local() -> String {
    if let Ok(o) = std::process::Command::new("date")
        .arg("+%Y-%m-%dT%H:%M:%S%:z")
        .output()
    {
        let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if o.status.success() && !s.is_empty() {
            return s;
        }
    }
    today_local()
}

fn recompute_totals(p: &mut DayPoint) {
    p.total_tokens = p.hermes_input_tokens + p.hermes_output_tokens + p.researcher_tokens;
    p.total_cost_usd = p.hermes_cost_usd;
}

/// Build the report from explicit paths (testable).
pub fn collect_at(
    hermes_dir: &Path,
    researcher_usage: &Path,
    knowledge_index: &Path,
    end_day: &str,
    window: usize,
) -> UsageReport {
    let mut rep = UsageReport {
        generated_at: generated_at_local(),
        window_days: window,
        ..Default::default()
    };
    let mut days: BTreeMap<String, DayPoint> = BTreeMap::new();
    let mut hermes_days: BTreeMap<String, HermesDay> = BTreeMap::new();
    let mut session_groups = 0u64;
    for (name, db) in hermes_state_dbs(hermes_dir) {
        match fold_hermes_db(&db, &mut hermes_days) {
            Ok(n) => {
                session_groups += n;
                rep.sources
                    .push(format!("hermes:{name}:state.db ({n} day group(s))"));
            }
            Err(e) => rep.notes.push(format!("{name}: {e}")),
        }
    }
    for (day, h) in &hermes_days {
        let p = days.entry(day.clone()).or_default();
        p.day = day.clone();
        p.hermes_input_tokens = h.input;
        p.hermes_output_tokens = h.output;
        p.hermes_cost_usd = h.cost;
    }
    if let Ok(text) = fs::read_to_string(researcher_usage) {
        let entries = parse_researcher_usage(&text);
        if !entries.is_empty() {
            rep.sources.push(format!(
                "researcher:{} ({} line(s), estimated tokens)",
                researcher_usage.display(),
                entries.len()
            ));
        }
        for e in entries {
            let p = days.entry(e.day.clone()).or_default();
            p.day = e.day;
            p.researcher_tokens += e.tk;
            p.researcher_docs += e.docs;
            p.researcher_chars += e.chars;
        }
    }
    for p in days.values_mut() {
        recompute_totals(p);
    }
    let mut all = Totals::default();
    for p in days.values() {
        all.hermes_input_tokens += p.hermes_input_tokens;
        all.hermes_output_tokens += p.hermes_output_tokens;
        all.hermes_cost_usd += p.hermes_cost_usd;
        all.researcher_tokens += p.researcher_tokens;
        all.researcher_docs += p.researcher_docs;
        all.total_tokens += p.total_tokens;
    }
    all.total_cost_usd = all.hermes_cost_usd;
    rep.all_time = all;

    let range = day_range(end_day, window);
    for day in &range {
        let mut p = days.get(day).cloned().unwrap_or_default();
        p.day = day.clone();
        recompute_totals(&mut p);
        rep.daily.push(p);
    }
    let has_tokens = rep.all_time.total_tokens > 0;
    if !has_tokens {
        rep.notes.push(format!(
            "no token data found ({} Hermes state.db session day group(s) with tokens, researcher log {}) — reporting zeros",
            session_groups,
            if researcher_usage.is_file() { "present" } else { "absent" }
        ));
    }

    // `knowledge_index` is `<store>/index.json`; `stats_at` reads the store directory.
    let kb = match knowledge_index.parent() {
        Some(store) => crate::knowledge::stats_at(store),
        None => crate::knowledge::KbStats::default(),
    };
    rep.knowledge = kb.into();
    if rep.knowledge.docs == 0 {
        rep.notes.push(
            "no knowledge index yet — run `hermes-powerkit knowledge ingest` for compression savings"
                .to_string(),
        );
    }
    rep
}

/// Collect real data, write `usage-report.json` atomically, and return the report.
pub fn collect_and_save() -> UsageReport {
    let hh = hermes_home();
    let usage = home().join(".local/share/researcher/usage.jsonl");
    let kb_index = crate::knowledge::store_root().join("index.json");
    let end = today_local();
    let rep = collect_at(&hh, &usage, &kb_index, &end, WINDOW_DAYS);
    let path = report_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if let Ok(json) = serde_json::to_string_pretty(&rep) {
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
    rep
}

/// Load the last saved report, if one exists.
pub fn load_report() -> Option<UsageReport> {
    let text = fs::read_to_string(report_path()).ok()?;
    serde_json::from_str(&text).ok()
}

fn with_commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Compact table for `hermes-powerkit usage`.
pub fn render_table(r: &UsageReport) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "Tokens & cost — last {} day(s), local time ({})\n",
        r.daily.len(),
        r.generated_at
    ));
    s.push_str(&format!(
        "{:<12} {:>12} {:>12} {:>10} {:>12} {:>14}\n",
        "day", "hermes_in", "hermes_out", "cost_usd", "researcher", "total_tokens"
    ));
    for d in &r.daily {
        s.push_str(&format!(
            "{:<12} {:>12} {:>12} {:>10.4} {:>12} {:>14}\n",
            d.day,
            with_commas(d.hermes_input_tokens),
            with_commas(d.hermes_output_tokens),
            d.hermes_cost_usd,
            with_commas(d.researcher_tokens),
            with_commas(d.total_tokens)
        ));
    }
    let a = &r.all_time;
    s.push_str(&format!(
        "all time: {} input + {} output hermes tokens, ${:.2} cost, {} researcher tokens ({} docs)\n",
        with_commas(a.hermes_input_tokens),
        with_commas(a.hermes_output_tokens),
        a.hermes_cost_usd,
        with_commas(a.researcher_tokens),
        with_commas(a.researcher_docs)
    ));
    let k = &r.knowledge;
    s.push_str(&format!(
        "knowledge: {} doc(s), {} -> {} ({} saved, ~{} est. tokens saved)\n",
        k.docs,
        crate::util::human_bytes(k.original_bytes),
        crate::util::human_bytes(k.compressed_bytes),
        crate::util::human_bytes(k.saved_bytes),
        with_commas(k.est_tokens_saved)
    ));
    if !r.sources.is_empty() {
        s.push_str(&format!("sources: {}\n", r.sources.join("; ")));
    }
    for n in &r.notes {
        s.push_str(&format!("note: {n}\n"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "pk-usage-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn day_math_and_range() {
        let days = day_range("2026-12-18", 14);
        assert_eq!(days.len(), 14);
        assert_eq!(days.first().map(|s| s.as_str()), Some("2026-12-05"));
        assert_eq!(days.last().map(|s| s.as_str()), Some("2026-12-18"));
        assert_eq!(format_day(days_from_civil(2026, 12, 18)), "2026-12-18");
        assert_eq!(parse_day("1970-01-01"), Some(0));
        assert!(day_range("bad", 3).is_empty());
        assert_eq!(with_commas(1234567), "1,234,567");
    }

    #[test]
    fn parses_researcher_usage() {
        let text = "{\"day\":\"2026-12-17\",\"tk\":2400,\"docs\":5,\"chars\":5452}\nnot json\n{\"day\":\"2026-12-16\",\"tk\":100,\"lib_docs\":2,\"lib_chars\":400}\n";
        let rows = parse_researcher_usage(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].tk, 2400);
        assert_eq!(rows[0].docs, 5);
        assert_eq!(rows[1].docs, 2);
    }

    #[test]
    fn collects_hermes_sqlite_and_researcher_into_report() {
        let root = tmp("collect");
        let hh = root.join("hermes");
        let pdir = hh.join("profiles/demo");
        fs::create_dir_all(&pdir).unwrap();
        let db_path = pdir.join("state.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE sessions (id TEXT PRIMARY KEY, started_at REAL NOT NULL, \
                 input_tokens INTEGER DEFAULT 0, output_tokens INTEGER DEFAULT 0, \
                 actual_cost_usd REAL, estimated_cost_usd REAL);",
            )
            .unwrap();
            // 2026-12-17 12:00 UTC, 2026-12-16 12:00 UTC
            conn.execute(
                "INSERT INTO sessions (id, started_at, input_tokens, output_tokens, actual_cost_usd, estimated_cost_usd) \
                 VALUES ('a', 1797518400.0, 1000, 200, 0.5, 0.1), ('b', 1797432000.0, 300, 50, NULL, 0.05)",
                [],
            )
            .unwrap();
        }
        let usage = root.join("usage.jsonl");
        fs::write(
            &usage,
            "{\"day\":\"2026-12-17\",\"tk\":400,\"docs\":2,\"chars\":1600}\n",
        )
        .unwrap();
        let kb_store = root.join("knowledge");
        fs::create_dir_all(&kb_store).unwrap();
        let card = crate::knowledge::Card {
            id: "abc".into(),
            hash: "abc".into(),
            title: "t".into(),
            source: "s".into(),
            kind: "md".into(),
            original_bytes: 4000,
            compressed_bytes: 1000,
            ratio: 0.25,
            est_tokens: 1000,
            summary: "x".into(),
            tags: vec![],
        };
        let idx = crate::knowledge::Index {
            version: 1,
            cards: vec![card],
        };
        crate::knowledge::save_index_at(&kb_store, &idx).unwrap();

        // pick an end day that covers both timestamps in local time regardless of timezone
        let end = today_local();
        let rep = collect_at(&hh, &usage, &kb_store.join("index.json"), &end, 14);
        assert!(rep.all_time.total_tokens >= 1950, "{:?}", rep.all_time);
        assert!(rep.all_time.hermes_cost_usd >= 0.54, "{:?}", rep.all_time);
        assert_eq!(rep.all_time.researcher_tokens, 400);
        assert_eq!(rep.knowledge.docs, 1);
        assert_eq!(rep.knowledge.saved_bytes, 3000);
        assert_eq!(rep.knowledge.est_tokens_saved, 750);
        assert_eq!(rep.daily.len(), 14);
        let table = render_table(&rep);
        assert!(table.contains("knowledge: 1 doc(s)"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_sources_report_zeros_with_note() {
        let root = tmp("empty");
        let rep = collect_at(
            &root.join("no-hermes"),
            &root.join("no-usage"),
            &root.join("no-knowledge/index.json"),
            "2026-12-18",
            14,
        );
        assert_eq!(rep.all_time.total_tokens, 0);
        assert_eq!(rep.knowledge.docs, 0);
        assert!(rep.notes.iter().any(|n| n.contains("no token data found")));
        assert!(rep.notes.iter().any(|n| n.contains("no knowledge index")));
        let _ = fs::remove_dir_all(&root);
    }
}
