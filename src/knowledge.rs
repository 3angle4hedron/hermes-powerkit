//! Compressed local knowledge base.
//!
//! `knowledge ingest` walks local knowledge roots (The Researcher's staged library plus the
//! compression knowledge-base folders when present), reads `.md` / `.txt` / `.html` documents
//! (`.pdf` is skipped with a note), compresses each document with gzip, and stores it under
//! `~/.local/share/powerkit/knowledge/docs/<sha256>.gz` with one card per document in
//! `index.json` (title, source path, original/compressed bytes, ratio, estimated tokens,
//! summary, tags). Duplicate content is deduped by content hash; ingesting twice is a no-op.
//! Nothing is deleted: the index is replaced atomically (`index.json.tmp` + rename).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::util::home;

pub const DEFAULT_MAX_DOCS: usize = 200;
pub const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
pub const SUMMARY_CHARS: usize = 200;

/// Where the compressed store lives: `~/.local/share/powerkit/knowledge`.
pub fn store_root() -> PathBuf {
    home().join(".local/share/powerkit/knowledge")
}

/// Inbox where the Hermes agent drops transcripts on compression or /clear /new /reset,
/// before `knowledge ingest` folds them into the compressed store.
pub fn inbox_root() -> PathBuf {
    home().join(".local/share/powerkit/knowledge-inbox")
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Card {
    /// Content hash (SHA-256 hex); also the blob file name without `.gz`.
    pub id: String,
    pub hash: String,
    pub title: String,
    pub source: String,
    pub kind: String,
    pub original_bytes: u64,
    pub compressed_bytes: u64,
    pub ratio: f64,
    pub est_tokens: u64,
    pub summary: String,
    pub tags: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Index {
    #[serde(default = "index_version")]
    pub version: u32,
    #[serde(default)]
    pub cards: Vec<Card>,
}

fn index_version() -> u32 {
    1
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct KbStats {
    pub docs: usize,
    pub original_bytes: u64,
    pub compressed_bytes: u64,
    pub ratio: f64,
    pub est_tokens: u64,
    pub saved_bytes: u64,
    pub est_tokens_saved: u64,
}

#[derive(Clone, Debug)]
pub struct IngestOpts {
    pub roots: Vec<PathBuf>,
    pub max_docs: usize,
}

impl Default for IngestOpts {
    fn default() -> Self {
        IngestOpts {
            roots: Vec::new(),
            max_docs: DEFAULT_MAX_DOCS,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct IngestReport {
    pub roots: Vec<String>,
    pub candidates: usize,
    pub ingested: usize,
    pub skipped_existing: usize,
    pub duplicates: usize,
    pub pdf_skipped: usize,
    pub empty_skipped: usize,
    pub errors: Vec<String>,
    pub stats: KbStats,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    let digest = h.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Character-count token estimate used throughout the Powerkit (chars / 4).
pub fn est_tokens(chars: usize) -> u64 {
    (chars as u64) / 4
}

/// Normalise whitespace and take at most `SUMMARY_CHARS` characters for the card summary.
pub fn summarize(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for (i, ch) in joined.chars().enumerate() {
        if i >= SUMMARY_CHARS {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

const STOPWORDS: &[&str] = &[
    "about",
    "above",
    "after",
    "again",
    "against",
    "also",
    "among",
    "because",
    "been",
    "before",
    "being",
    "below",
    "between",
    "both",
    "cannot",
    "could",
    "does",
    "doing",
    "down",
    "during",
    "each",
    "from",
    "further",
    "have",
    "having",
    "here",
    "hers",
    "herself",
    "himself",
    "into",
    "itself",
    "just",
    "more",
    "most",
    "must",
    "myself",
    "only",
    "other",
    "ourselves",
    "over",
    "same",
    "should",
    "some",
    "such",
    "than",
    "that",
    "their",
    "theirs",
    "them",
    "themselves",
    "then",
    "there",
    "these",
    "they",
    "this",
    "those",
    "through",
    "under",
    "until",
    "very",
    "were",
    "what",
    "when",
    "where",
    "which",
    "while",
    "will",
    "with",
    "would",
    "your",
    "yours",
    "yourself",
    "yourselves",
    "there's",
    "that's",
    "it's",
    "don't",
    "can't",
    "won't",
    "isn't",
    "aren't",
    "wasn't",
    "weren't",
    "hasn't",
    "haven't",
    "didn't",
    "doesn't",
    "couldn't",
    "shouldn't",
    "wouldn't",
    "you're",
    "we're",
    "they're",
    "i'm",
    "i've",
    "we've",
    "you've",
    "they've",
    "i'll",
    "we'll",
    "you'll",
    "they'll",
    "i'd",
    "we'd",
    "you'd",
    "they'd",
    "like",
    "make",
    "made",
    "using",
    "used",
    "into",
    "onto",
    "per",
    "via",
    "etc",
    "http",
    "https",
    "www",
    "com",
    "org",
    "html",
    "markdown",
    "file",
    "files",
];

/// Top keywords from a document (lowercase words of 4+ chars, stopwords dropped).
pub fn keywords(text: &str, max: usize) -> Vec<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        let w = word.to_lowercase();
        if w.chars().count() < 4 || w.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if STOPWORDS.contains(&w.as_str()) {
            continue;
        }
        *counts.entry(w).or_insert(0) += 1;
    }
    let mut pairs: Vec<(String, usize)> = counts.into_iter().collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    pairs.into_iter().take(max).map(|(w, _)| w).collect()
}

fn find_ci(haystack: &str, needle: &str) -> Option<usize> {
    let lower = haystack.to_ascii_lowercase();
    lower.find(needle)
}

/// Remove an HTML element (tag + contents) case-insensitively.
fn strip_element(text: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = find_ci(rest, &open) {
        out.push_str(&rest[..start]);
        let after_open = &rest[start..];
        let Some(gt) = after_open.find('>') else {
            return out;
        };
        let body = &after_open[gt + 1..];
        let Some(end) = find_ci(body, &close) else {
            return out;
        };
        out.push(' ');
        rest = &body[end + close.len()..];
    }
    out.push_str(rest);
    out
}

/// Extract plain text from HTML: drop script/style blocks and comments, strip tags, decode the
/// common entities, collapse whitespace.
pub fn strip_html(raw: &str) -> String {
    let mut text = raw.to_string();
    while let Some(start) = find_ci(&text, "<!--") {
        let Some(end) = find_ci(&text[start + 4..], "-->") else {
            break;
        };
        let end_abs = start + 4 + end;
        text = format!("{}{}", &text[..start], &text[end_abs + 3..]);
    }
    for tag in ["script", "style", "noscript"] {
        text = strip_element(&text, tag);
    }
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for ch in text.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn html_title(raw: &str) -> Option<String> {
    let start = find_ci(raw, "<title")?;
    let rest = &raw[start..];
    let open_end = rest.find('>')?;
    let body = &rest[open_end + 1..];
    let close = find_ci(body, "</title>")?;
    let title = strip_html(&body[..close]);
    if title.is_empty() {
        None
    } else {
        Some(title.chars().take(140).collect())
    }
}

/// Document title: HTML `<title>`, else the first markdown heading, else the file stem.
pub fn title_for(path: &Path, raw: &str, clean: &str, kind: &str) -> String {
    if kind == "html" {
        if let Some(t) = html_title(raw) {
            return t;
        }
    }
    for line in clean.lines().take(60) {
        let t = line.trim();
        if let Some(h) = t.strip_prefix('#') {
            let h = h.trim_start_matches('#').trim();
            if !h.is_empty() {
                return h.chars().take(140).collect();
            }
        }
    }
    path.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "untitled".to_string())
}

/// Clean document text for storage. HTML is reduced to plain text; other formats stay as-is.
pub fn clean_document(kind: &str, raw: &str) -> String {
    match kind {
        "html" | "htm" => strip_html(raw),
        _ => raw.to_string(),
    }
}

pub fn compress_gzip(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(bytes).map_err(|e| e.to_string())?;
    enc.finish().map_err(|e| e.to_string())
}

pub fn decompress_gzip(bytes: &[u8]) -> Result<String, String> {
    let mut dec = GzDecoder::new(bytes);
    let mut out = String::new();
    dec.read_to_string(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Default ingest roots: The Researcher's staged library (or its library when nothing is staged
/// yet), the agent transcript inbox (`~/.local/share/powerkit/knowledge-inbox`) when present, and
/// the compression knowledge-base folders on the backup drive when present.
pub fn default_roots(backup_root: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let inbox = inbox_root();
    if inbox.is_dir() {
        roots.push(inbox);
    }
    let (lib, _) = crate::scan::researcher_library();
    let staged = lib.join("powerkit");
    if staged.is_dir() {
        roots.push(staged);
    } else if lib.is_dir() {
        roots.push(lib);
    }
    let kb = backup_root.join("01 Projects/AI/Compression & Knowledge Bases");
    if kb.is_dir() {
        roots.push(kb);
    }
    // Any per-agent compression folder under AI/ is picked up without naming it.
    let ai = backup_root.join("01 Projects/AI");
    if let Ok(rd) = std::fs::read_dir(&ai) {
        let mut extra: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .map(|n| n.to_string_lossy().ends_with(" Compression"))
                        .unwrap_or(false)
            })
            .collect();
        extra.sort();
        roots.extend(extra);
    }
    roots
}

fn skip_dir(name: &str) -> bool {
    const SKIP: &[&str] = &[
        ".git",
        "node_modules",
        "target",
        "__pycache__",
        ".cache",
        ".venv",
        "venv",
        "attic",
        ".dupes",
        "site-packages",
        "paq8px_src",
        "paq8pxd_src",
    ];
    SKIP.contains(&name) || name.starts_with('.')
}

fn walk_docs(dir: &Path, out: &mut Vec<PathBuf>, depth: usize, limit: usize) {
    if out.len() >= limit || depth > 6 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.path());
    for e in entries {
        if out.len() >= limit {
            return;
        }
        let p = e.path();
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            if !skip_dir(&name) {
                walk_docs(&p, out, depth + 1, limit);
            }
            continue;
        }
        let ext = p
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "md" | "txt" | "html" | "htm" | "pdf") {
            continue;
        }
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        if size > 0 && size <= MAX_FILE_BYTES {
            out.push(p);
        }
    }
}

/// Walk the roots in order and collect at most `max_docs` candidate documents.
pub fn collect_docs(roots: &[PathBuf], max_docs: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in roots {
        if out.len() >= max_docs {
            break;
        }
        if root.is_file() {
            out.push(root.clone());
        } else if root.is_dir() {
            walk_docs(root, &mut out, 0, max_docs);
        }
    }
    out.truncate(max_docs);
    out
}

fn docs_dir(store: &Path) -> PathBuf {
    store.join("docs")
}

pub fn load_index_at(store: &Path) -> Index {
    fs::read_to_string(store.join("index.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Index>(&s).ok())
        .unwrap_or_default()
}

/// Write `index.json` atomically (temp file + rename).
pub fn save_index_at(store: &Path, index: &Index) -> Result<(), String> {
    fs::create_dir_all(docs_dir(store)).map_err(|e| format!("mkdir {}: {e}", store.display()))?;
    let tmp = store.join("index.json.tmp");
    let json = serde_json::to_string_pretty(index).map_err(|e| e.to_string())?;
    fs::write(&tmp, json).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, store.join("index.json")).map_err(|e| format!("rename {}: {e}", tmp.display()))
}

pub fn stats_of(index: &Index) -> KbStats {
    let mut s = KbStats {
        docs: index.cards.len(),
        ..Default::default()
    };
    for c in &index.cards {
        s.original_bytes += c.original_bytes;
        s.compressed_bytes += c.compressed_bytes;
        s.est_tokens += c.est_tokens;
    }
    s.saved_bytes = s.original_bytes.saturating_sub(s.compressed_bytes);
    s.est_tokens_saved = s.saved_bytes / 4;
    s.ratio = if s.original_bytes > 0 {
        s.compressed_bytes as f64 / s.original_bytes as f64
    } else {
        0.0
    };
    s
}

fn ingest_at(store: &Path, roots: &[PathBuf], max_docs: usize) -> IngestReport {
    let mut rep = IngestReport::default();
    let mut index = load_index_at(store);
    let docs = docs_dir(store);
    if let Err(e) = fs::create_dir_all(&docs) {
        rep.errors.push(format!("mkdir {}: {e}", docs.display()));
        rep.stats = stats_of(&index);
        return rep;
    }
    let existing: HashMap<String, usize> = index
        .cards
        .iter()
        .enumerate()
        .map(|(i, c)| (c.hash.clone(), i))
        .collect();
    let candidates = collect_docs(roots, max_docs);
    rep.candidates = candidates.len();
    let mut seen_this_run: HashSet<String> = HashSet::new();
    let mut changed = false;

    for path in candidates {
        let ext = path
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "pdf" {
            rep.pdf_skipped += 1;
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                if rep.errors.len() < 20 {
                    rep.errors.push(format!("read {}: {e}", path.display()));
                }
                continue;
            }
        };
        let raw = String::from_utf8_lossy(&bytes);
        let clean = clean_document(&ext, &raw);
        if clean.trim().is_empty() {
            rep.empty_skipped += 1;
            continue;
        }
        let hash = sha256_hex(clean.as_bytes());
        let gz_path = docs.join(format!("{hash}.gz"));
        if existing.contains_key(&hash) {
            if !gz_path.is_file() {
                if let Ok(gz) = compress_gzip(clean.as_bytes()) {
                    let _ = fs::write(&gz_path, gz);
                    changed = true;
                }
            }
            rep.skipped_existing += 1;
            continue;
        }
        if !seen_this_run.insert(hash.clone()) {
            rep.duplicates += 1;
            continue;
        }
        let gz = match compress_gzip(clean.as_bytes()) {
            Ok(g) => g,
            Err(e) => {
                if rep.errors.len() < 20 {
                    rep.errors.push(format!("compress {}: {e}", path.display()));
                }
                continue;
            }
        };
        if let Err(e) = fs::write(&gz_path, &gz) {
            if rep.errors.len() < 20 {
                rep.errors.push(format!("write {}: {e}", gz_path.display()));
            }
            continue;
        }
        let original_bytes = bytes.len() as u64;
        let compressed_bytes = gz.len() as u64;
        let chars = clean.chars().count();
        let card = Card {
            id: hash.clone(),
            hash,
            title: title_for(&path, &raw, &clean, &ext),
            source: path.to_string_lossy().to_string(),
            kind: ext,
            original_bytes,
            compressed_bytes,
            ratio: if original_bytes > 0 {
                compressed_bytes as f64 / original_bytes as f64
            } else {
                0.0
            },
            est_tokens: est_tokens(chars),
            summary: summarize(&clean),
            tags: keywords(&clean, 8),
        };
        index.cards.push(card);
        changed = true;
        rep.ingested += 1;
    }
    index.version = 1;
    if changed || !store.join("index.json").exists() {
        if let Err(e) = save_index_at(store, &index) {
            rep.errors.push(e);
        }
    }
    rep.stats = stats_of(&index);
    rep
}

/// Ingest `opts.roots` (default roots when empty) into the default store under
/// `~/.local/share/powerkit/knowledge`.
pub fn ingest(opts: &IngestOpts, backup_root: &Path) -> IngestReport {
    let roots = if opts.roots.is_empty() {
        default_roots(backup_root)
    } else {
        opts.roots.clone()
    };
    let max_docs = if opts.max_docs == 0 {
        DEFAULT_MAX_DOCS
    } else {
        opts.max_docs
    };
    let mut rep = ingest_at(&store_root(), &roots, max_docs);
    rep.roots = roots
        .iter()
        .map(|r| r.to_string_lossy().to_string())
        .collect();
    rep
}

pub fn stats_at(store: &Path) -> KbStats {
    stats_of(&load_index_at(store))
}

pub fn stats() -> KbStats {
    stats_at(&store_root())
}

/// True when the card matches a case-insensitive query in title, summary, tags or source.
pub fn card_matches(c: &Card, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    c.title.to_lowercase().contains(&q)
        || c.summary.to_lowercase().contains(&q)
        || c.source.to_lowercase().contains(&q)
        || c.tags.iter().any(|t| t.to_lowercase().contains(&q))
}

pub fn search_cards(index: &Index, query: &str) -> Vec<Card> {
    index
        .cards
        .iter()
        .filter(|c| card_matches(c, query))
        .cloned()
        .collect()
}

pub fn search_at(store: &Path, query: &str) -> Vec<Card> {
    search_cards(&load_index_at(store), query)
}

/// Resolve an id or unique id prefix to its card.
pub fn resolve_card(index: &Index, id: &str) -> Result<Card, String> {
    let q = id.trim();
    if q.is_empty() {
        return Err("document id is required".into());
    }
    if let Some(c) = index.cards.iter().find(|c| c.id == q || c.hash == q) {
        return Ok(c.clone());
    }
    let hits: Vec<&Card> = index
        .cards
        .iter()
        .filter(|c| c.id.starts_with(q) || c.hash.starts_with(q))
        .collect();
    match hits.len() {
        0 => Err(format!("no document with id {q}")),
        1 => Ok(hits[0].clone()),
        n => Err(format!(
            "{n} documents match id prefix {q}; give more characters"
        )),
    }
}

pub fn cat_at(store: &Path, id: &str) -> Result<String, String> {
    let index = load_index_at(store);
    let card = resolve_card(&index, id)?;
    let gz_path = docs_dir(store).join(format!("{}.gz", card.hash));
    let bytes = fs::read(&gz_path).map_err(|e| format!("read {}: {e}", gz_path.display()))?;
    decompress_gzip(&bytes)
}

pub fn cat(id: &str) -> Result<String, String> {
    cat_at(&store_root(), id)
}

pub fn list_cards_at(store: &Path) -> Vec<Card> {
    load_index_at(store).cards
}

pub fn format_card(c: &Card) -> String {
    format!(
        "{}  {:>8} tok  {} -> {} ({:.0}%)  {}  [{}]",
        &c.id[..c.id.len().min(12)],
        c.est_tokens,
        crate::util::human_bytes(c.original_bytes),
        crate::util::human_bytes(c.compressed_bytes),
        c.ratio * 100.0,
        c.title,
        c.kind
    )
}

pub fn format_stats(s: &KbStats) -> String {
    format!(
        "{} doc(s), {} -> {} ({:.1}% kept, {} saved), ~{} tokens stored, ~{} tokens saved",
        s.docs,
        crate::util::human_bytes(s.original_bytes),
        crate::util::human_bytes(s.compressed_bytes),
        s.ratio * 100.0,
        crate::util::human_bytes(s.saved_bytes),
        s.est_tokens,
        s.est_tokens_saved
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "pk-kb-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn inbox_root_is_under_powerkit() {
        assert!(
            inbox_root().ends_with(".local/share/powerkit/knowledge-inbox"),
            "{}",
            inbox_root().display()
        );
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(sha256_hex(b"").len(), 64);
    }

    #[test]
    fn token_estimate_and_summary() {
        assert_eq!(est_tokens(400), 100);
        assert_eq!(est_tokens(3), 0);
        let long = "word ".repeat(100);
        let s = summarize(&long);
        assert!(
            s.chars().count() <= SUMMARY_CHARS + 1,
            "{}",
            s.chars().count()
        );
        assert!(s.ends_with('…'));
    }

    #[test]
    fn html_is_stripped_and_keywords_picked() {
        let html = "<html><head><title>Rust Notes</title><style>body{color:red}</style></head><body><!-- hidden --><h1>Compression</h1><p>gzip &amp; zstd compression compression</p><script>alert('x')</script></body></html>";
        let text = strip_html(html);
        assert!(!text.contains("color:red"), "{text}");
        assert!(!text.contains("alert"), "{text}");
        assert!(!text.contains("hidden"), "{text}");
        assert!(text.contains("gzip & zstd"), "{text}");
        assert_eq!(html_title(html).as_deref(), Some("Rust Notes"));
        let kw = keywords(&text, 3);
        assert_eq!(
            kw.first().map(|s| s.as_str()),
            Some("compression"),
            "{kw:?}"
        );
        assert_eq!(
            title_for(Path::new("/x/y.html"), html, &text, "html"),
            "Rust Notes"
        );
        let md = "# Local Models\n\nbody text";
        assert_eq!(
            title_for(Path::new("/x/note.md"), md, md, "md"),
            "Local Models"
        );
    }

    #[test]
    fn gzip_roundtrips() {
        let text = "hello compression hello compression hello compression";
        let gz = compress_gzip(text.as_bytes()).unwrap();
        assert!(gz.len() < text.len());
        assert_eq!(decompress_gzip(&gz).unwrap(), text);
    }

    #[test]
    fn ingest_dedupes_is_idempotent_and_cats() {
        let root = tmp("root");
        let store = root.join("store");
        let kb = root.join("kb");
        fs::create_dir_all(&kb).unwrap();
        let big = format!(
            "# One\n\n{}\n",
            "hello world compression knowledge engine ".repeat(60)
        );
        fs::write(kb.join("one.md"), &big).unwrap();
        fs::write(
            kb.join("two.txt"),
            "another document about local models and packs\n",
        )
        .unwrap();
        // same content under another name: deduped
        fs::write(kb.join("copy.md"), &big).unwrap();
        fs::write(kb.join("skip.pdf"), "not text").unwrap();
        fs::write(kb.join("empty.txt"), "   \n").unwrap();
        fs::write(
            kb.join("page.html"),
            "<html><title>Page</title><body><p>html body words</p></body></html>",
        )
        .unwrap();

        let rep = ingest_at(&store, std::slice::from_ref(&kb), 10);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert_eq!(rep.pdf_skipped, 1);
        assert_eq!(rep.empty_skipped, 1);
        assert_eq!(rep.ingested, 3, "{rep:?}");
        assert_eq!(rep.duplicates, 1, "{rep:?}");
        assert_eq!(rep.stats.docs, 3);
        assert!(rep.stats.saved_bytes > 0);
        assert!(rep.stats.est_tokens_saved > 0);

        // idempotent second run
        let rep2 = ingest_at(&store, &[kb], 10);
        assert_eq!(rep2.ingested, 0);
        assert_eq!(
            rep2.skipped_existing, 4,
            "one.md + copy.md + two.txt + page.html"
        );
        assert_eq!(rep2.stats.docs, 3);

        // list/search/cat
        let cards = list_cards_at(&store);
        assert_eq!(cards.len(), 3);
        let hits = search_at(&store, "local models");
        assert_eq!(hits.len(), 1);
        let text = cat_at(&store, &cards[0].id[..8]).unwrap();
        assert!(!text.is_empty());
        assert!(cat_at(&store, "deadbeef").is_err());

        // index.json exists, no temp file left
        assert!(store.join("index.json").is_file());
        assert!(!store.join("index.json.tmp").exists());
        let idx: Index =
            serde_json::from_str(&fs::read_to_string(store.join("index.json")).unwrap()).unwrap();
        assert_eq!(idx.cards.len(), 3);
        let _ = fs::remove_dir_all(&root);
    }
}
