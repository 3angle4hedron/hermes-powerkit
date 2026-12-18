//! atlas — index a folder full of projects, then answer "have I already built
//! this?" before a new build starts.
//!
//! Every wasted build starts the same way: nobody checked whether the thing
//! already exists three folders over. atlas walks a root once, records every
//! text file with a content hash and its top-level symbols, and gives you:
//!
//!   atlas index ~/projects            -> writes ~/.atlas/index.tsv
//!   atlas find "raycast"              -> which projects mention it, where
//!   atlas dupes                       -> the same file living in five places
//!   atlas stats                       -> what is in the index
//!
//! Index format is TSV, one record per line:
//!   path <TAB> bytes <TAB> hash16 <TAB> lang <TAB> symbol␟symbol␟...
//! No database, no daemon. `rg` can search the index itself if you want.

use ignore::WalkBuilder;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

const SEP: char = '\u{1f}';
const NOISE: &[&str] = &[
    ".git", "node_modules", "target", "dist", "build", "out", "__pycache__",
    ".venv", "venv", ".mypy_cache", ".pytest_cache", ".next", ".nuxt",
    ".cache", "coverage", ".idea", ".vscode", "vendor", ".gradle",
    ".turbo", ".parcel-cache", "Pods", "DerivedData", ".tox", ".bundle",
];

const BINARY_EXT: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tiff", "psd",
    "mp3", "mp4", "wav", "flac", "ogg", "webm", "mov", "avi", "mkv",
    "zip", "gz", "tgz", "bz2", "xz", "7z", "rar", "tar", "zst",
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "epub",
    "exe", "dll", "so", "dylib", "o", "a", "lib", "obj", "class", "jar",
    "pyc", "pyo", "wasm", "bin", "dat", "db", "sqlite", "sqlite3",
    "ttf", "otf", "woff", "woff2", "eot", "blend", "fbx", "glb", "gltf",
    "stl", "3mf", "obj", "step", "stp", "f3d", "gcode", "nc",
    "onnx", "pt", "pth", "safetensors", "gguf", "npy", "npz", "h5",
    "iso", "img", "dmg", "msi", "deb", "rpm", "apk", "ipa", "lock",
];

const HELP: &str = "\
atlas — find prior art before building it again

USAGE
  atlas index [ROOT] [-o INDEX] [-s KB]     walk and (re)write the index
  atlas find <query> [--index INDEX]        search paths + symbols
  atlas dupes [--index INDEX] [--min N]     identical files in N places
  atlas stats [--index INDEX]               summary of the index
  atlas --version

OPTIONS
  -o, --index PATH   index file (default ~/.atlas/index.tsv)
  -s, --max-file KB  skip files larger than this (default 512)
  -l, --limit N      max rows to print (default 40)
  -h, --help         this text
";

fn default_index() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".atlas").join("index.tsv")
}

fn is_noise(name: &str) -> bool {
    NOISE.iter().any(|n| n.eq_ignore_ascii_case(name))
}

fn looks_binary(path: &Path) -> bool {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let e = ext.to_lowercase();
        if BINARY_EXT.iter().any(|b| *b == e) {
            return true;
        }
    }
    use std::io::Read;
    let mut buf = [0u8; 4096];
    match fs::File::open(path) {
        Ok(mut f) => match f.read(&mut buf) {
            Ok(n) => buf[..n].contains(&0),
            Err(_) => true,
        },
        Err(_) => true,
    }
}

fn lang_of(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "rs" => "rust",
        "py" | "pyi" => "python",
        "js" | "mjs" | "cjs" => "javascript",
        "ts" | "mts" | "cts" | "tsx" => "typescript",
        "jsx" => "jsx",
        "go" => "go",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" => "cpp",
        "cs" => "csharp",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "rb" => "ruby",
        "php" => "php",
        "sh" | "bash" | "zsh" => "shell",
        "ps1" => "powershell",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "json" => "json",
        "md" | "markdown" => "markdown",
        "html" | "htm" => "html",
        "css" => "css",
        "scss" | "sass" => "scss",
        "sql" => "sql",
        "lua" => "lua",
        "zig" => "zig",
        "gd" => "gdscript",
        "vue" => "vue",
        "svelte" => "svelte",
        "glsl" | "vert" | "frag" | "wgsl" => "shader",
        _ => "text",
    }
}

/// FNV-1a 64. Not cryptographic — it only has to tell two files apart.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn symbols(path: &Path, text: &str) -> Vec<String> {
    let prefixes: &[&str] = match lang_of(path) {
        "rust" => &["pub fn ", "fn ", "pub struct ", "struct ", "pub enum ", "enum ",
                    "impl ", "pub trait ", "trait "],
        "python" => &["def ", "async def ", "class "],
        "javascript" | "typescript" | "jsx" | "vue" | "svelte" => &[
            "export function ", "function ", "export class ", "class ",
            "export const ", "export interface ", "interface ",
        ],
        "go" => &["func ", "type "],
        "c" | "cpp" => &["class ", "struct ", "namespace ", "void ", "int "],
        "csharp" | "java" | "kotlin" => &["public ", "private ", "class ", "interface ", "fun "],
        "ruby" => &["def ", "class ", "module "],
        "php" => &["function ", "class "],
        "lua" => &["function ", "local function "],
        "swift" => &["func ", "class ", "struct ", "protocol "],
        "gdscript" => &["func ", "class_name ", "signal "],
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("//") || t.starts_with('#') || t.starts_with('*') {
            continue;
        }
        if prefixes.iter().any(|p| t.starts_with(p)) {
            let mut s = t.trim_end().to_string();
            if s.len() > 100 {
                s.truncate(100);
            }
            out.push(s);
            if out.len() >= 20 {
                break;
            }
        }
    }
    out
}

/// Project key = first path component under the root. That is how humans
/// think about a folder full of builds, not the leaf file.
fn project_of(rel: &str) -> &str {
    rel.split('/').next().unwrap_or(rel)
}

fn cmd_index(root: &Path, out: &Path, max_kb: u64) -> Result<(), String> {
    let root = root.canonicalize().map_err(|e| format!("cannot open {}: {e}", root.display()))?;
    let max = max_kb * 1024;

    let mut buf = String::with_capacity(1 << 20);
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut skipped = 0usize;

    let walker = WalkBuilder::new(&root)
        .hidden(false)
        .git_ignore(false)   // an index must see ignored files too
        .git_global(false)
        .git_exclude(false)
        .parents(false)
        .follow_links(false)
        .filter_entry(|e| !is_noise(&e.file_name().to_string_lossy()))
        .build();

    for entry in walker {
        let entry = match entry { Ok(e) => e, Err(_) => continue };
        let path = entry.path();
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let rel = match path.strip_prefix(&root) {
            Ok(r) => r.to_string_lossy().replace('\\', "/"),
            Err(_) => continue,
        };
        if rel.split('/').any(is_noise) {
            continue;
        }
        let sz = match entry.metadata() { Ok(m) => m.len(), Err(_) => continue };
        if sz > max || sz == 0 {
            skipped += 1;
            continue;
        }
        if looks_binary(path) {
            skipped += 1;
            continue;
        }
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(_) => { skipped += 1; continue }
        };
        let h = fnv1a(text.as_bytes());
        let syms = symbols(path, &text);
        buf.push_str(&format!(
            "{rel}\t{sz}\t{h:016x}\t{}\t{}\n",
            lang_of(path),
            syms.join(&SEP.to_string())
        ));
        files += 1;
        bytes += sz;
    }

    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent).ok();
    }
    let mut f = fs::File::create(out).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    f.write_all(buf.as_bytes()).map_err(|e| e.to_string())?;

    println!(
        "indexed {files} files, {:.1} MB of text, {skipped} skipped (binary / too large / unreadable)",
        bytes as f64 / 1_048_576.0
    );
    println!("index: {} ({:.1} MB)", out.display(), buf.len() as f64 / 1_048_576.0);
    Ok(())
}

struct Rec {
    path: String,
    size: u64,
    hash: String,
    lang: String,
    syms: String,
}

fn read_index(p: &Path) -> Result<Vec<Rec>, String> {
    let f = fs::File::open(p)
        .map_err(|e| format!("cannot read index {}: {e}\nrun `atlas index <root>` first", p.display()))?;
    let mut out = Vec::new();
    for line in BufReader::new(f).lines() {
        let line = match line { Ok(l) => l, Err(_) => continue };
        let mut it = line.splitn(5, '\t');
        let path = it.next().unwrap_or("").to_string();
        if path.is_empty() { continue }
        let size = it.next().unwrap_or("0").parse().unwrap_or(0);
        let hash = it.next().unwrap_or("").to_string();
        let lang = it.next().unwrap_or("").to_string();
        let syms = it.next().unwrap_or("").to_string();
        out.push(Rec { path, size, hash, lang, syms });
    }
    Ok(out)
}

fn cmd_find(idx: &Path, query: &str, limit: usize) -> Result<(), String> {
    let recs = read_index(idx)?;
    let q = query.to_lowercase();
    let mut hits: Vec<&Rec> = recs
        .iter()
        .filter(|r| r.path.to_lowercase().contains(&q) || r.syms.to_lowercase().contains(&q))
        .collect();

    if hits.is_empty() {
        println!("no match for {query:?} in {} records", recs.len());
        return Ok(());
    }

    // Rank: path match beats symbol match, then shorter paths first.
    hits.sort_by_key(|r| {
        let p = r.path.to_lowercase();
        (!p.contains(&q), r.path.len())
    });

    let mut by_project: BTreeMap<String, Vec<&Rec>> = BTreeMap::new();
    for r in &hits {
        by_project.entry(project_of(&r.path).to_string()).or_default().push(r);
    }

    let mut shown = 0usize;
    println!("{} hit(s) across {} project(s)\n", hits.len(), by_project.len());
    for (proj, rs) in by_project.iter() {
        println!("{proj}  ({})", rs.len());
        for r in rs.iter().take(6) {
            println!("    {:<64} {:>8} B  {}", ellipsis(&r.path, 64), r.size, r.lang);
        }
        shown += rs.len().min(6);
        println!();
        if shown >= limit {
            println!("… stopped at {limit} rows, refine the query");
            break;
        }
    }
    Ok(())
}

fn ellipsis(s: &str, n: usize) -> String {
    let count = s.chars().count();
    if count <= n {
        return s.to_string();
    }
    let tail: String = s.chars().skip(count - (n - 1)).collect();
    format!("…{tail}")
}

fn cmd_dupes(idx: &Path, min: usize, limit: usize) -> Result<(), String> {
    let recs = read_index(idx)?;
    let mut groups: HashMap<(u64, String), Vec<&Rec>> = HashMap::new();
    for r in &recs {
        groups.entry((r.size, r.hash.clone())).or_default().push(r);
    }
    let mut dupes: Vec<_> = groups
        .into_iter()
        .filter(|(_, v)| v.len() >= min)
        .collect();
    dupes.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0 .0.cmp(&b.0 .0)));

    let wasted: u64 = dupes
        .iter()
        .map(|((size, _), v)| size * (v.len() as u64 - 1))
        .sum();

    println!(
        "{} group(s) with >= {min} identical copies — {:.1} MB duplicated\n",
        dupes.len(),
        wasted as f64 / 1_048_576.0
    );
    for ((size, hash), v) in dupes.iter().take(limit) {
        println!("{size:>9} B  {hash}  x{}", v.len());
        for r in v.iter().take(8) {
            println!("    {}", ellipsis(&r.path, 110));
        }
        if v.len() > 8 {
            println!("    … {} more", v.len() - 8);
        }
        println!();
    }
    Ok(())
}

fn cmd_stats(idx: &Path) -> Result<(), String> {
    let recs = read_index(idx)?;
    let mut by_lang: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
    let mut by_project: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    for r in &recs {
        let e = by_lang.entry(r.lang.as_str()).or_default();
        e.0 += 1;
        e.1 += r.size;
        let p = by_project.entry(project_of(&r.path).to_string()).or_default();
        p.0 += 1;
        p.1 += r.size;
    }
    let total: u64 = recs.iter().map(|r| r.size).sum();
    println!(
        "{} files, {:.1} MB, {} projects, {} languages\n",
        recs.len(), total as f64 / 1_048_576.0, by_project.len(), by_lang.len()
    );
    println!("by project");
    let mut ps: Vec<_> = by_project.into_iter().collect();
    ps.sort_by(|a, b| b.1 .1.cmp(&a.1 .1));
    for (p, (n, b)) in ps.iter().take(25) {
        println!("  {:<52} {:>6} files {:>9.1} MB", ellipsis(p, 52), n, *b as f64 / 1_048_576.0);
    }
    println!("\nby language");
    let mut ls: Vec<_> = by_lang.into_iter().collect();
    ls.sort_by(|a, b| b.1 .1.cmp(&a.1 .1));
    for (l, (n, b)) in ls.iter().take(15) {
        println!("  {:<14} {:>6} files {:>9.1} MB", l, n, *b as f64 / 1_048_576.0);
    }
    Ok(())
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() {
        print!("{HELP}");
        std::process::exit(2);
    }
    if argv[0] == "-h" || argv[0] == "--help" {
        print!("{HELP}");
        return;
    }
    if argv[0] == "-V" || argv[0] == "--version" {
        println!("atlas {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    let cmd = argv[0].clone();
    let mut index = default_index();
    let mut root = PathBuf::from(".");
    let mut max_kb = 512u64;
    let mut limit = 40usize;
    let mut min = 2usize;
    let mut positional: Vec<String> = Vec::new();
    let mut has_root = false;

    let mut i = 1;
    while i < argv.len() {
        match argv[i].as_str() {
            "-o" | "--index" => { i += 1; index = PathBuf::from(argv.get(i).map(|s| s.as_str()).unwrap_or("")); }
            "-s" | "--max-file" => { i += 1; max_kb = argv.get(i).and_then(|s| s.parse().ok()).unwrap_or(512); }
            "-l" | "--limit" => { i += 1; limit = argv.get(i).and_then(|s| s.parse().ok()).unwrap_or(40); }
            "--min" => { i += 1; min = argv.get(i).and_then(|s| s.parse().ok()).unwrap_or(2); }
            "-h" | "--help" => { print!("{HELP}"); return; }
            other if other.starts_with('-') => { eprintln!("atlas: unknown flag {other}"); std::process::exit(2); }
            other => {
                if cmd == "index" && !has_root {
                    root = PathBuf::from(other);
                    has_root = true;
                } else {
                    positional.push(other.to_string());
                }
            }
        }
        i += 1;
    }

    let res = match cmd.as_str() {
        "index" => cmd_index(&root, &index, max_kb),
        "find" => match positional.first() {
            // An explicit --index with no separate root: the first positional is the query.
            Some(q) => cmd_find(&index, q, limit),
            None => Err("usage: atlas find <query>".into()),
        },
        "dupes" => cmd_dupes(&index, min, limit),
        "stats" => cmd_stats(&index),
        other => Err(format!("unknown command {other:?}\n\n{HELP}")),
    };

    if let Err(e) = res {
        eprintln!("atlas: {e}");
        std::process::exit(1);
    }
}
