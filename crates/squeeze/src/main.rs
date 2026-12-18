//! squeeze — pack a repository into one LLM-readable context file.
//!
//! Why this exists: an agent exploring an unfamiliar repo spends most of its
//! turns on `ls`, `read_file` and `search_files` before it writes a line of
//! code. Every one of those round-trips costs a full request. squeeze does the
//! survey in ONE command and hands back a deterministic, budgeted document:
//! a full tree, then file bodies ordered by how much they matter.
//!
//!   squeeze .                     -> stdout
//!   squeeze . -o /tmp/ctx.md      -> file
//!   squeeze . --map               -> structure + symbols only, no bodies
//!   squeeze . --budget 200000     -> cap the output characters
//!   squeeze . --include rs,toml   -> restrict to extensions

use anyhow::{Context, Result};
use ignore::WalkBuilder;
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const NOISE: &[&str] = &[
    ".git", "node_modules", "target", "dist", "build", "out", "__pycache__",
    ".venv", "venv", ".mypy_cache", ".pytest_cache", ".next", ".nuxt",
    ".cache", "coverage", ".idea", ".vscode", "vendor", ".gradle",
    ".turbo", ".parcel-cache", "Pods", "DerivedData",
];

/// Extensions we never inline: compiled artifacts, media, archives, data blobs.
const BINARY_EXT: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tiff", "psd",
    "mp3", "mp4", "wav", "flac", "ogg", "webm", "mov", "avi", "mkv",
    "zip", "gz", "tgz", "bz2", "xz", "7z", "rar", "tar", "zst",
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "epub",
    "exe", "dll", "so", "dylib", "o", "a", "lib", "obj", "class", "jar",
    "pyc", "pyo", "wasm", "bin", "dat", "db", "sqlite", "sqlite3",
    "ttf", "otf", "woff", "woff2", "eot", "blend", "fbx", "glb", "gltf",
    "stl", "obj3d", "onnx", "pt", "pth", "safetensors", "gguf", "npy", "npz",
    "iso", "img", "dmg", "msi", "deb", "rpm", "apk", "ipa", "symbols",
];

/// Files an agent should see first: manifests, readmes, entrypoints.
const MANIFESTS: &[&str] = &[
    "readme.md", "readme.txt", "readme", "cargo.toml", "package.json",
    "pyproject.toml", "setup.py", "setup.cfg", "go.mod", "cmakelists.txt",
    "makefile", "dockerfile", "docker-compose.yml", "docker-compose.yaml",
    "requirements.txt", "gemfile", "pom.xml", "build.gradle", "mix.exs",
    "composer.json", "tsconfig.json", "package-lock.json", "cargo.lock",
    "agents.md", "claude.md", ".hermes.md", "skill.md",
];

const ENTRYPOINTS: &[&str] = &[
    "main.rs", "lib.rs", "mod.rs", "main.py", "app.py", "manage.py",
    "index.js", "index.ts", "index.jsx", "index.tsx", "main.go",
    "main.c", "main.cpp", "main.ts", "server.js", "server.ts",
    "__init__.py", "conftest.py", "build.rs", "app.js", "app.ts",
];

struct Args {
    root: PathBuf,
    budget: usize,
    out: Option<PathBuf>,
    map: bool,
    max_file: u64,
    exts: Vec<String>,
}

impl Args {
    fn parse() -> Result<Self> {
        let mut a = Args {
            root: PathBuf::from("."),
            budget: 400_000,
            out: None,
            map: false,
            max_file: 300 * 1024,
            exts: Vec::new(),
        };
        let mut positional_seen = false;
        let argv: Vec<String> = std::env::args().skip(1).collect();
        let mut i = 0;
        while i < argv.len() {
            let s = argv[i].as_str();
            match s {
                "-h" | "--help" => {
                    println!("{}", HELP);
                    std::process::exit(0);
                }
                "-V" | "--version" => {
                    println!("squeeze {}", env!("CARGO_PKG_VERSION"));
                    std::process::exit(0);
                }
                "-o" | "--out" => {
                    i += 1;
                    a.out = Some(PathBuf::from(argv.get(i).context("--out needs a path")?));
                }
                "-b" | "--budget" => {
                    i += 1;
                    a.budget = argv.get(i).context("--budget needs a number")?
                        .replace('_', "").parse().context("--budget must be a number")?;
                }
                "-m" | "--map" => a.map = true,
                "-s" | "--max-file" => {
                    i += 1;
                    let kb: u64 = argv.get(i).context("--max-file needs KB")?.parse()
                        .context("--max-file must be a number (KB)")?;
                    a.max_file = kb * 1024;
                }
                "-i" | "--include" => {
                    i += 1;
                    a.exts = argv.get(i).context("--include needs a list")?
                        .split(',').map(|e| e.trim().trim_start_matches('.').to_lowercase())
                        .filter(|e| !e.is_empty()).collect();
                }
                other => {
                    if other.starts_with('-') {
                        anyhow::bail!("unknown flag {other} (try --help)");
                    }
                    if positional_seen {
                        anyhow::bail!("more than one path given");
                    }
                    a.root = PathBuf::from(other);
                    positional_seen = true;
                }
            }
            i += 1;
        }
        Ok(a)
    }
}

const HELP: &str = "\
squeeze — pack a repository into one LLM-ready context file

USAGE
  squeeze [PATH] [OPTIONS]

OPTIONS
  -o, --out PATH       write to PATH instead of stdout
  -b, --budget N       max output characters (default 400000)
  -m, --map            structure + symbol list only, no file bodies
  -i, --include LIST   only these extensions, comma separated (rs,toml,md)
  -s, --max-file KB    skip files larger than this (default 300)
  -V, --version        print version
  -h, --help           this text

OUTPUT
  Markdown: repo header, full directory tree, then each file in a fenced
  block with its path. Order is deterministic: manifests, entrypoints, then
  everything else by size. Stats go to stderr so stdout stays pipeable.
";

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
    // Null byte in the first 8 KiB is the cheap, reliable heuristic.
    // Read a slice, never the whole file: a 300 MB asset must not be loaded
    // just to decide it is binary.
    use std::io::Read;
    let mut buf = [0u8; 8192];
    match fs::File::open(path) {
        Ok(mut f) => match f.read(&mut buf) {
            Ok(n) => buf[..n].contains(&0),
            Err(_) => true,
        },
        Err(_) => true,
    }
}

fn priority(rel: &Path) -> u8 {
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("")
        .to_lowercase();
    if MANIFESTS.iter().any(|m| *m == name) {
        return 0;
    }
    if ENTRYPOINTS.iter().any(|m| *m == name) {
        return 1;
    }
    let depth = rel.components().count();
    if depth <= 2 {
        return 2;
    }
    3
}

fn fence_lang(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "rs" => "rust",
        "py" | "pyi" => "python",
        "js" | "mjs" | "cjs" => "javascript",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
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
        "sh" | "bash" | "zsh" => "bash",
        "ps1" => "powershell",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "json" => "json",
        "jsonc" => "jsonc",
        "md" | "markdown" => "markdown",
        "html" | "htm" => "html",
        "css" => "css",
        "scss" | "sass" => "scss",
        "sql" => "sql",
        "lua" => "lua",
        "zig" => "zig",
        "ex" | "exs" => "elixir",
        "dart" => "dart",
        "vue" => "vue",
        "svelte" => "svelte",
        "glsl" | "vert" | "frag" => "glsl",
        "wgsl" => "wgsl",
        "dockerfile" => "dockerfile",
        "gd" => "gdscript",
        _ => "",
    }
}

/// Cheap symbol scan — good enough to tell an agent what is where without
/// inlining the whole file.
fn symbols(path: &Path, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let prefixes: &[&str] = match ext.as_str() {
        "rs" => &["pub fn ", "fn ", "pub struct ", "struct ", "pub enum ", "enum ",
                  "impl ", "pub trait ", "trait ", "pub async fn ", "async fn "],
        "py" | "pyi" => &["def ", "async def ", "class "],
        "js" | "mjs" | "cjs" | "ts" | "mts" | "cts" | "tsx" | "jsx" => &[
            "export function ", "export async function ", "function ", "async function ",
            "export class ", "class ", "export const ", "const ", "export interface ",
            "interface ", "export type ", "type ", "def ",
        ],
        "go" => &["func ", "type ", "struct "],
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" => &[
            "int ", "void ", "char ", "float ", "double ", "bool ", "std::", "class ",
            "struct ", "template", "namespace ",
        ],
        "cs" => &["public ", "private ", "internal ", "protected ", "class ", "interface "],
        "java" | "kt" => &["public ", "private ", "protected ", "class ", "interface ", "fun "],
        "rb" => &["def ", "class ", "module "],
        "php" => &["function ", "class ", "public function "],
        "lua" => &["function ", "local function "],
        "swift" => &["func ", "class ", "struct ", "enum ", "protocol "],
        "gd" => &["func ", "class_name ", "signal "],
        _ => return out,
    };
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("//") || t.starts_with('#') || t.starts_with('*') {
            continue;
        }
        if prefixes.iter().any(|p| t.starts_with(p)) {
            let mut s = t.trim_end().to_string();
            if s.len() > 110 {
                s.truncate(110);
                s.push('…');
            }
            out.push(s);
            if out.len() >= 60 {
                out.push("…".to_string());
                break;
            }
        }
    }
    out
}

struct File {
    rel: PathBuf,
    size: u64,
    prio: u8,
}

fn collect(args: &Args) -> Result<(Vec<File>, BTreeSet<PathBuf>, usize)> {
    let root = args.root.canonicalize()
        .with_context(|| format!("cannot open {}", args.root.display()))?;

    let mut files: Vec<File> = Vec::new();
    let mut entries: BTreeSet<PathBuf> = BTreeSet::new();
    let mut skipped = 0usize;

    let walker = WalkBuilder::new(&root)
        .hidden(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(true)
        .parents(true)
        .follow_links(false)
        .filter_entry(|e| !is_noise(&e.file_name().to_string_lossy()))
        .build();

    for entry in walker {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        let rel = match path.strip_prefix(&root) {
            Ok(r) => r.to_path_buf(),
            Err(_) => continue,
        };
        if rel.as_os_str().is_empty() {
            continue;
        }

        // Skip noise that the ignore walker still hands back (no .gitignore).
        if rel.components().any(|c| is_noise(&c.as_os_str().to_string_lossy())) {
            continue;
        }

        let depth = rel.components().count();
        if depth > 12 {
            continue;
        }

        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            entries.insert(rel);
            continue;
        }
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }

        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.len() > args.max_file {
            skipped += 1;
            continue;
        }

        if !args.exts.is_empty() {
            let ext = rel.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            if !args.exts.iter().any(|e| *e == ext) {
                continue;
            }
        }

        if looks_binary(path) {
            skipped += 1;
            continue;
        }

        entries.insert(rel.clone());
        files.push(File {
            prio: priority(&rel),
            size: meta.len(),
            rel,
        });
    }

    files.sort_by(|a, b| {
        a.prio.cmp(&b.prio)
            .then(a.rel.components().count().cmp(&b.rel.components().count()))
            .then(a.size.cmp(&b.size))
            .then(a.rel.cmp(&b.rel))
    });

    Ok((files, entries, skipped))
}

fn main() -> Result<()> {
    let args = Args::parse()?;
    let t0 = std::time::Instant::now();
    let (files, entries, mut skipped) = collect(&args)?;
    let t_collect = t0.elapsed();
    let trace = std::env::var_os("SQUEEZE_TRACE").is_some();
    if trace {
        eprintln!("trace: collect {:?}", t_collect);
    }

    let mut out = String::with_capacity(args.budget.min(8 * 1024 * 1024));
    // Resolve the root once. Calling canonicalize() inside the file loop costs
    // a syscall per file and was the slowest line in the first build.
    let root_abs = args.root.canonicalize()?;
    let root_name = root_abs
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "repository".to_string());

    // One set of file paths, built once. The first build recomputed this per
    // entry (25910 x 25910 comparisons) and spent 20 s on a no-op run.
    let file_set: std::collections::HashSet<&PathBuf> = files.iter().map(|f| &f.rel).collect();
    let dir_count = entries.len().saturating_sub(file_set.len());

    out.push_str(&format!("# {root_name}\n\n"));
    out.push_str(&format!(
        "Generated by squeeze 1.0 — {} files, {:.1} KB on disk, {} dirs.\n\
         Order: manifests, entrypoints, then remaining files by size.\n\n",
        files.len(),
        files.iter().map(|f| f.size).sum::<u64>() as f64 / 1024.0,
        dir_count
    ));

    // ---- tree ------------------------------------------------------------
    // The tree is an index, not the payload: never let it eat the bodies.
    out.push_str("## Tree\n\n```\n");
    // Leave room for the "not included" tail, and never let one file eat the
    // pack: a 400 KB README would otherwise starve every entrypoint behind it.
    let content_budget = args.budget - args.budget / 12;
    let file_cap = (content_budget * 2 / 5).min(12_000);
    // The tree gets a fifth of the budget, hard. An unfiltered 3000-line tree
    // is 100 KB of paths and leaves nothing for the code.
    let tree_char_budget = content_budget / 5;
    let mut tree_chars = 0usize;
    let mut shown = 0usize;
    for p in &entries {
        if tree_chars >= tree_char_budget {
            out.push_str(&format!("… {} more entries\n", entries.len() - shown));
            break;
        }
        let depth = p.components().count().saturating_sub(1);
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let is_file = file_set.contains(p);
        let pad = "  ".repeat(depth);
        tree_chars += pad.len() + name.len() + 2;
        out.push_str(&pad);
        out.push_str(&name);
        if !is_file {
            out.push('/');
        }
        out.push('\n');
        shown += 1;
    }
    out.push_str("```\n\n");

    // ---- bodies ----------------------------------------------------------
    // Two rules keep this fast and predictable:
    //   1. never read a file that cannot possibly fit the remaining budget,
    //   2. when a file half-fits, show its head with a truncation marker
    //      instead of throwing the whole file away.
    let mut included = 0usize;
    let mut truncated = 0usize;
    let mut elided: Vec<PathBuf> = Vec::new();
    let fail_floor = 800usize; // below this, a truncated stub is not worth it

    for f in &files {
        let remaining = content_budget.saturating_sub(out.len());
        let estimate = if args.map {
            (f.size as usize).min(6000)
        } else {
            f.size as usize
        };
        // Manifests and entrypoints are worth a truncated head even when the
        // whole file cannot fit; everything else is skipped before it is read.
        let must_show = f.prio <= 1;
        if remaining < fail_floor || (!must_show && estimate + 200 > remaining) {
            elided.push(f.rel.clone());
            continue;
        }

        let path = root_abs.join(&f.rel);
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let lang = fence_lang(&f.rel);
        let rel = f.rel.to_string_lossy();

        let body = if args.map {
            let mut b = format!("### {rel}  ({} lines)\n\n", text.lines().count());
            let syms = symbols(&f.rel, &text);
            if syms.is_empty() {
                b.push_str("- (no symbols detected)\n\n");
            } else {
                for s in syms {
                    b.push_str(&format!("- `{s}`\n"));
                }
                b.push('\n');
            }
            b
        } else {
            text.replace("\n```", "\n``\u{200b}`")
        };

        if args.map {
            if out.len() + body.len() > content_budget {
                elided.push(f.rel.clone());
                continue;
            }
            out.push_str(&body);
            included += 1;
            continue;
        }

        let header = format!("## {rel}\n\n```{lang}\n");
        let footer = "```\n\n";
        let fixed = header.len() + footer.len();
        let room = content_budget
            .saturating_sub(out.len() + fixed)
            .min(file_cap);
        if room < fail_floor {
            elided.push(f.rel.clone());
            continue;
        }

        out.push_str(&header);
        if body.len() <= room {
            out.push_str(&body);
            if !out.ends_with('\n') {
                out.push('\n');
            }
        } else {
            // Cut on a line boundary so the fragment still parses. Walk back
            // to a UTF-8 boundary first: a byte index inside a multi-byte
            // glyph panics, and this repo is full of box-drawing characters.
            let mut end = room.min(body.len());
            while end > 0 && !body.is_char_boundary(end) {
                end -= 1;
            }
            let cut = body[..end].rfind('\n').unwrap_or(end);
            out.push_str(&body[..cut]);
            out.push_str(&format!(
                "\n… [squeeze: {} of {} lines shown, budget reached]",
                body[..cut].lines().count(),
                body.lines().count()
            ));
            out.push('\n');
            truncated += 1;
        }
        out.push_str(footer);
        included += 1;
    }

    if !elided.is_empty() {
        let tail_room = args.budget - out.len();
        let mut tail = format!(
            "## Not included ({} files)\n\nBudget of {} chars reached. \
             Re-run with a higher --budget or target these directly:\n\n",
            elided.len(), args.budget
        );
        let mut listed = 0usize;
        for p in elided.iter() {
            let line = format!("- {}\n", p.to_string_lossy());
            if tail.len() + line.len() + 40 > tail_room {
                tail.push_str(&format!("… {} more not listed\n", elided.len() - listed));
                break;
            }
            tail.push_str(&line);
            listed += 1;
        }
        out.push_str(&tail);
    }

    match &args.out {
        Some(p) => {
            if let Some(parent) = p.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).ok();
                }
            }
            fs::write(p, &out).with_context(|| format!("cannot write {}", p.display()))?;
        }
        None => {
            let stdout = std::io::stdout();
            let mut lock = stdout.lock();
            lock.write_all(out.as_bytes())?;
        }
    }

    if trace {
        eprintln!("trace: render {:?}", t0.elapsed() - t_collect);
    }
    eprintln!(
        "squeeze: {} files inlined ({} truncated), {} skipped, {} elided by budget | {} chars (~{} tokens)",
        included,
        truncated,
        skipped,
        elided.len(),
        out.len(),
        out.len() / 4
    );
    Ok(())
}

