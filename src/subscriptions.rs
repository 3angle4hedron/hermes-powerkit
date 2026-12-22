//! Subscription / OAuth coding CLI registry for Hermes.
//!
//! A built-in catalog of known coding CLIs (Claude Code, Codex, Gemini, OpenCode, Qwen Code,
//! GitHub Copilot, Cursor Agent, Amp, Goose, Crush, Aider, Ollama), plus discovery:
//! - every candidate binary is resolved on `PATH`, in `~/.local/bin`, and in plugin-declared
//!   locations;
//! - user entries in `~/.hermes/subscriptions.json` extend or override the catalog;
//! - CLI-looking executables in `~/.local/bin` and `cli:`/`command:`/`bin:` fields in
//!   `~/.hermes/plugins/**/plugin.yaml` show up as discovered entries.
//!
//! Auth detection only checks whether a credentials file exists and its mtime — file contents
//! are never read or printed. Hermes wiring uses only verified Hermes config keys:
//! `model.provider`, `model.default`, `model.base_url`, `model.api_mode`, `model.api_key`, and
//! `auth.adopt_external_logins`. Hermes has no `delegation.cli` key, so CLIs without a native
//! provider are marked "CLI delegate only" with their exact delegation command.

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Deserializer, Serialize};

use crate::tokens::{self, tilde_path, LocalEndpoint};
use crate::util::{home, which, Step};

fn default_true() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    fn into_vec(self) -> Vec<String> {
        match self {
            OneOrMany::One(s) => vec![s],
            OneOrMany::Many(v) => v,
        }
    }
}

fn de_str_list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(OneOrMany::deserialize(d)?.into_vec())
}

/// One CLI entry (built-in, user-defined, or discovered).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KnownCli {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub vendor: String,
    #[serde(default, alias = "bin", deserialize_with = "de_str_list")]
    pub binaries: Vec<String>,
    #[serde(default, alias = "auth", deserialize_with = "de_str_list")]
    pub auth_paths: Vec<String>,
    #[serde(default)]
    pub login_cmd: String,
    #[serde(default)]
    pub docs_url: String,
    /// Native Hermes provider id when the CLI login can be wired directly.
    #[serde(default, alias = "provider")]
    pub hermes_provider: String,
    #[serde(default, alias = "model")]
    pub default_model: String,
    /// Base URL for `wiring = custom` (e.g. an Ollama local endpoint).
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    /// Non-interactive delegation command (`claude -p`, `codex exec`, …).
    #[serde(default)]
    pub delegate_cmd: String,
    /// `oauth` | `custom` | `delegate`
    #[serde(default)]
    pub wiring: String,
    #[serde(default = "default_true")]
    pub auth_required: bool,
    #[serde(default)]
    pub note: String,
    #[serde(skip)]
    pub source: String,
}

impl Default for KnownCli {
    fn default() -> Self {
        KnownCli {
            id: String::new(),
            name: String::new(),
            vendor: String::new(),
            binaries: Vec::new(),
            auth_paths: Vec::new(),
            login_cmd: String::new(),
            docs_url: String::new(),
            hermes_provider: String::new(),
            default_model: String::new(),
            base_url: String::new(),
            api_key: String::new(),
            delegate_cmd: String::new(),
            wiring: String::new(),
            auth_required: true,
            note: String::new(),
            source: String::new(),
        }
    }
}

/// Static catalog of known subscription / OAuth coding CLIs.
pub fn builtin_catalog() -> Vec<KnownCli> {
    let mut out = Vec::new();
    let mut add = |id: &str,
                   name: &str,
                   vendor: &str,
                   binaries: &[&str],
                   auth_paths: &[&str],
                   login_cmd: &str,
                   docs_url: &str,
                   hermes_provider: &str,
                   default_model: &str,
                   base_url: &str,
                   delegate_cmd: &str,
                   wiring: &str,
                   auth_required: bool,
                   note: &str| {
        out.push(KnownCli {
            id: id.to_string(),
            name: name.to_string(),
            vendor: vendor.to_string(),
            binaries: binaries.iter().map(|s| s.to_string()).collect(),
            auth_paths: auth_paths.iter().map(|s| s.to_string()).collect(),
            login_cmd: login_cmd.to_string(),
            docs_url: docs_url.to_string(),
            hermes_provider: hermes_provider.to_string(),
            default_model: default_model.to_string(),
            base_url: base_url.to_string(),
            api_key: if wiring == "custom" {
                "local".to_string()
            } else {
                String::new()
            },
            delegate_cmd: delegate_cmd.to_string(),
            wiring: wiring.to_string(),
            auth_required,
            note: note.to_string(),
            source: "builtin".to_string(),
        });
    };

    add(
        "claude",
        "Claude Code",
        "Anthropic",
        &["claude"],
        &["~/.claude/.credentials.json"],
        "claude",
        "https://docs.anthropic.com/en/docs/claude-code",
        "anthropic",
        "claude-sonnet-4-6",
        "",
        "claude -p",
        "oauth",
        true,
        "Hermes borrows the Claude Code login for provider `anthropic` when auth.adopt_external_logins is true.",
    );
    add(
        "codex",
        "ChatGPT / Codex CLI",
        "OpenAI",
        &["codex"],
        &["~/.codex/auth.json"],
        "codex login",
        "https://github.com/openai/codex",
        "openai-codex",
        "gpt-6-sol",
        "",
        "codex exec",
        "oauth",
        true,
        "Hermes borrows the Codex CLI login for provider `openai-codex` when auth.adopt_external_logins is true.",
    );
    add(
        "gemini",
        "Gemini CLI",
        "Google",
        &["gemini"],
        &["~/.gemini/oauth_creds.json", "~/.gemini/settings.json"],
        "gemini",
        "https://github.com/google-gemini/gemini-cli",
        "gemini",
        "",
        "",
        "gemini -p",
        "delegate",
        true,
        "Hermes provider `gemini` uses GOOGLE_API_KEY/GEMINI_API_KEY (API key, not the CLI login); delegate with Gemini CLI instead.",
    );
    add(
        "opencode",
        "OpenCode",
        "SST / OpenCode",
        &["opencode"],
        &[
            "~/.local/share/opencode/auth.json",
            "~/.config/opencode/auth.json",
        ],
        "opencode auth login",
        "https://opencode.ai/docs/",
        "",
        "",
        "",
        "opencode run",
        "delegate",
        true,
        "Hermes has opencode-zen/opencode-go API-key providers; the CLI login file is not adopted.",
    );
    add(
        "qwen",
        "Qwen Code",
        "Alibaba / Qwen",
        &["qwen"],
        &["~/.qwen/oauth_creds.json"],
        "qwen",
        "https://github.com/QwenLM/qwen-code",
        "qwen-oauth",
        "qwen3-coder-plus",
        "",
        "qwen -p",
        "oauth",
        true,
        "Hermes native provider `qwen-oauth` accepts existing Qwen CLI logins; Hermes notes Qwen OAuth is discontinued for new logins.",
    );
    add(
        "copilot",
        "GitHub Copilot CLI",
        "GitHub",
        &["copilot", "github-copilot-cli"],
        &[
            "~/.copilot/config.json",
            "~/.config/github-copilot/hosts.json",
            "~/.config/gh/hosts.json",
        ],
        "copilot",
        "https://github.com/github/copilot-cli",
        "",
        "",
        "",
        "copilot -p",
        "delegate",
        true,
        "GitHub Copilot CLI sign-in; delegate with `copilot -p`.",
    );
    add(
        "cursor-agent",
        "Cursor Agent CLI",
        "Cursor",
        &["cursor-agent", "cursor"],
        &["~/.cursor/cli-config.json", "~/.cursor/auth.json"],
        "cursor-agent login",
        "https://cursor.com/cli",
        "",
        "",
        "",
        "cursor-agent -p",
        "delegate",
        true,
        "Cursor CLI sign-in; delegate with `cursor-agent -p`.",
    );
    add(
        "amp",
        "Amp",
        "Sourcegraph",
        &["amp"],
        &[
            "~/.local/share/amp/secrets.json",
            "~/.config/amp/settings.json",
        ],
        "amp login",
        "https://ampcode.com/manual",
        "",
        "",
        "",
        "amp -x",
        "delegate",
        true,
        "Amp sign-in; delegate with `amp -x`.",
    );
    add(
        "goose",
        "Goose",
        "Block",
        &["goose"],
        &[
            "~/.config/goose/config.yaml",
            "~/.local/share/goose/credentials.json",
        ],
        "goose configure",
        "https://block.github.io/goose/",
        "",
        "",
        "",
        "goose run -t",
        "delegate",
        true,
        "Goose provider configuration; delegate with `goose run -t`.",
    );
    add(
        "crush",
        "Crush",
        "Charm",
        &["crush"],
        &[
            "~/.local/share/crush/crush.json",
            "~/.config/crush/crush.json",
        ],
        "crush",
        "https://github.com/charmbracelet/crush",
        "",
        "",
        "",
        "crush run",
        "delegate",
        true,
        "Crush provider configuration; delegate with `crush run`.",
    );
    add(
        "aider",
        "Aider",
        "Aider",
        &["aider"],
        &["~/.aider.conf.yml", "~/.aider.model.settings.yml"],
        "aider --model <provider/model>",
        "https://aider.chat/docs/",
        "",
        "",
        "",
        "aider --message",
        "delegate",
        true,
        "Aider is mostly API-key based; delegate with `aider --message`.",
    );
    add(
        "ollama",
        "Ollama",
        "Ollama",
        &["ollama"],
        &["~/.ollama/id_ed25519", "~/.ollama/config.json"],
        "ollama serve",
        "https://ollama.com",
        "custom",
        "local",
        "http://127.0.0.1:11434/v1",
        "ollama run",
        "custom",
        false,
        "Local OpenAI-compatible endpoint; no login required. Hermes wires it as provider `custom`.",
    );
    out
}

#[derive(Clone, Debug, Serialize)]
pub struct AuthInfo {
    pub present: bool,
    pub path: Option<String>,
    pub modified_unix: Option<u64>,
    pub checked: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SubscriptionView {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub source: String,
    pub binaries: Vec<String>,
    pub installed: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub auth: AuthInfo,
    pub auth_required: bool,
    pub login_cmd: String,
    pub docs_url: String,
    pub hermes_provider: String,
    pub default_model: String,
    pub base_url: String,
    pub delegate_cmd: String,
    pub wiring: String,
    pub setup_state: String,
    pub is_hermes_default: bool,
    pub note: String,
}

#[derive(Clone, Debug, Default)]
pub struct Discovery {
    pub entries: Vec<SubscriptionView>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
struct DiscoverEnv {
    hermes_root: PathBuf,
    home_dir: PathBuf,
    path_env: Option<std::ffi::OsString>,
    include_builtin: bool,
}

impl DiscoverEnv {
    fn from_machine() -> Self {
        DiscoverEnv {
            hermes_root: crate::util::hermes_home(),
            home_dir: home(),
            path_env: env::var_os("PATH"),
            include_builtin: true,
        }
    }
}

fn expand_home(p: &str, home_dir: &Path) -> PathBuf {
    if p == "~" {
        home_dir.to_path_buf()
    } else if let Some(rest) = p.strip_prefix("~/") {
        home_dir.join(rest)
    } else {
        PathBuf::from(p)
    }
}

#[cfg(windows)]
fn windows_exe_exts() -> Vec<String> {
    std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string())
        .split(';')
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
        .collect()
}

/// Resolve a bare binary name inside one directory, probing PATHEXT on Windows.
fn resolve_in_dir(dir: &Path, cand: &str) -> Option<PathBuf> {
    let p = dir.join(cand);
    if p.is_file() {
        return Some(p);
    }
    #[cfg(windows)]
    {
        if Path::new(cand).extension().is_none() {
            for ext in windows_exe_exts() {
                let q = dir.join(format!("{cand}.{ext}"));
                if q.is_file() {
                    return Some(q);
                }
            }
        }
    }
    None
}

/// Strip a Windows executable extension (`.cmd`, `.exe`, ...) so discovery names
/// match the candidate binary name used by the catalog and PATH lookup.
fn strip_exe_ext(name: &str) -> String {
    #[cfg(windows)]
    {
        let lower = name.to_ascii_lowercase();
        for ext in windows_exe_exts() {
            let suffix = format!(".{ext}");
            if lower.ends_with(&suffix) && name.len() > suffix.len() {
                return name[..name.len() - suffix.len()].to_string();
            }
        }
    }
    name.to_string()
}

fn find_bin(
    candidates: &[String],
    path_env: Option<&OsStr>,
    extra_dirs: &[PathBuf],
    home_dir: &Path,
) -> Option<PathBuf> {
    for cand in candidates {
        if cand.trim().is_empty() {
            continue;
        }
        if cand.contains('/') {
            let p = expand_home(cand, home_dir);
            if p.is_file() {
                return Some(p);
            }
            continue;
        }
        if let Some(paths) = path_env {
            for dir in env::split_paths(paths) {
                if let Some(p) = resolve_in_dir(&dir, cand) {
                    return Some(p);
                }
            }
        }
        for dir in extra_dirs {
            if let Some(p) = resolve_in_dir(dir, cand) {
                return Some(p);
            }
        }
    }
    None
}

/// Parse `hermes auth status <id>` output (`<id>: logged in` / `logged out`).
pub fn parse_auth_status_output(text: &str) -> Option<bool> {
    let t = text.trim();
    if t.contains(": logged in") {
        Some(true)
    } else if t.contains("logged out") {
        Some(false)
    } else {
        None
    }
}
/// Parse the `◆ API-Key Providers` block of `hermes status --full`.
pub fn parse_api_key_providers(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut in_section = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.contains("API-Key Providers") {
            in_section = true;
            continue;
        }
        if in_section && trimmed.starts_with('◆') {
            break;
        }
        if !in_section {
            continue;
        }
        let marker = match (trimmed.find('✓'), trimmed.find('✗')) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(pos) = marker else {
            continue;
        };
        let label = trimmed[..pos].trim();
        let status = trimmed[pos..].trim();
        if !label.is_empty() {
            out.push((label.to_string(), status.to_string()));
        }
    }
    out
}

/// Parse the first configured model from `ollama list` output.
pub fn parse_ollama_list(text: &str) -> Option<String> {
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() || (i == 0 && t.to_lowercase().starts_with("name")) {
            continue;
        }
        if let Some(first) = t.split_whitespace().next() {
            if first != "NAME" {
                return Some(first.to_string());
            }
        }
    }
    None
}

#[derive(Deserialize)]
#[serde(untagged)]
#[allow(clippy::large_enum_variant)]
enum CustomFile {
    List(Vec<KnownCli>),
    Wrapped {
        #[serde(default)]
        subscriptions: Vec<KnownCli>,
        #[serde(default)]
        clis: Vec<KnownCli>,
    },
    Single(KnownCli),
}

/// Load user-defined entries from `~/.hermes/subscriptions.json`.
pub fn load_custom_entries(path: &Path) -> Result<Vec<KnownCli>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let parsed: CustomFile =
        serde_json::from_str(&text).map_err(|e| format!("parse {}: {e}", path.display()))?;
    let mut list = match parsed {
        CustomFile::List(v) => v,
        CustomFile::Wrapped {
            subscriptions,
            clis,
        } => {
            let mut v = subscriptions;
            v.extend(clis);
            v
        }
        CustomFile::Single(v) => vec![v],
    };
    for e in &mut list {
        e.source = "user".to_string();
        if e.name.is_empty() {
            e.name = e.id.clone();
        }
        if e.wiring.is_empty() {
            e.wiring = if e.base_url.is_empty() {
                "delegate".to_string()
            } else {
                "custom".to_string()
            };
        }
        if e.id.is_empty() {
            e.id = e
                .binaries
                .first()
                .cloned()
                .unwrap_or_else(|| "custom-cli".to_string());
        }
    }
    Ok(list)
}

fn merge_catalog(mut builtins: Vec<KnownCli>, custom: Vec<KnownCli>) -> Vec<KnownCli> {
    for c in custom {
        if let Some(pos) = builtins
            .iter()
            .position(|b| b.id.eq_ignore_ascii_case(&c.id))
        {
            let b = &mut builtins[pos];
            if !c.name.is_empty() && !c.name.eq_ignore_ascii_case(&c.id) {
                b.name = c.name.clone();
            }
            if !c.vendor.is_empty() {
                b.vendor = c.vendor.clone();
            }
            if !c.binaries.is_empty() {
                b.binaries = c.binaries.clone();
            }
            if !c.auth_paths.is_empty() {
                b.auth_paths = c.auth_paths.clone();
            }
            if !c.login_cmd.is_empty() {
                b.login_cmd = c.login_cmd.clone();
            }
            if !c.docs_url.is_empty() {
                b.docs_url = c.docs_url.clone();
            }
            if !c.hermes_provider.is_empty() {
                b.hermes_provider = c.hermes_provider.clone();
            }
            if !c.default_model.is_empty() {
                b.default_model = c.default_model.clone();
            }
            if !c.base_url.is_empty() {
                b.base_url = c.base_url.clone();
            }
            if !c.api_key.is_empty() {
                b.api_key = c.api_key.clone();
            }
            if !c.delegate_cmd.is_empty() {
                b.delegate_cmd = c.delegate_cmd.clone();
            }
            if !c.wiring.is_empty() {
                b.wiring = c.wiring.clone();
            }
            if !c.note.is_empty() {
                b.note = c.note.clone();
            }
            b.auth_required = c.auth_required;
            if !c.source.is_empty() {
                b.source = c.source.clone();
            }
        } else {
            builtins.push(c);
        }
    }
    builtins
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .map(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Heuristic for CLI-looking executable names discovered outside the catalog.
pub fn is_cli_like_name(name: &str) -> bool {
    let n = name.to_lowercase();
    if n.len() < 2 {
        return false;
    }
    let exact = [
        "claude",
        "codex",
        "gemini",
        "opencode",
        "qwen",
        "copilot",
        "cursor-agent",
        "amp",
        "goose",
        "crush",
        "aider",
        "ollama",
        "droid",
        "kilo",
        "grok",
        "llm",
    ];
    if exact.contains(&n.as_str()) {
        return true;
    }
    let suffixes = ["-agent", "-code", "-ai"];
    if suffixes.iter().any(|s| n.ends_with(s)) {
        return true;
    }
    let prefixes = [
        "claude-",
        "codex-",
        "gemini-",
        "opencode-",
        "qwen-",
        "copilot-",
        "amp-",
        "goose-",
        "crush-",
    ];
    prefixes.iter().any(|p| n.starts_with(p))
}

fn scan_local_bin(
    local_bin: &Path,
    known_names: &mut std::collections::HashSet<String>,
    home_dir: &Path,
) -> Vec<KnownCli> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(local_bin) else {
        return out;
    };
    let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        let Some(raw_name) = p.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        let name = strip_exe_ext(&raw_name);
        if name.starts_with('.') || !is_executable(&p) {
            continue;
        }
        if known_names.contains(&name.to_lowercase()) || !is_cli_like_name(&name) {
            continue;
        }
        known_names.insert(name.to_lowercase());
        out.push(KnownCli {
            id: name.clone(),
            name: name.clone(),
            vendor: "discovered".to_string(),
            binaries: vec![name.clone()],
            login_cmd: name.clone(),
            delegate_cmd: format!("{name} <prompt>"),
            wiring: "delegate".to_string(),
            note: format!(
                "discovered in {} — add an entry to ~/.hermes/subscriptions.json for auth/wiring",
                tilde_path(local_bin, home_dir)
            ),
            source: "discovered".to_string(),
            ..KnownCli::default()
        });
    }
    out
}

fn scan_plugin_manifests(
    plugins_dir: &Path,
    known_names: &mut std::collections::HashSet<String>,
) -> Vec<KnownCli> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<(String, String)>) {
        if depth > 4 || !dir.is_dir() {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if e.file_name() == "node_modules" {
                    continue;
                }
                walk(&p, depth + 1, out);
            } else if e.file_name() == "plugin.yaml" {
                if let Ok(text) = fs::read_to_string(&p) {
                    let plugin = p
                        .parent()
                        .and_then(|d| d.file_name())
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    for line in text.lines() {
                        let t = line.trim();
                        for key in ["cli:", "command:", "bin:", "binary:"] {
                            if let Some(rest) = t.strip_prefix(key) {
                                let val = rest.trim().trim_matches('"').trim_matches('\'');
                                let first = val.split_whitespace().next().unwrap_or("").to_string();
                                if !first.is_empty() && first != "true" && first != "null" {
                                    out.push((plugin.clone(), first));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let mut found = Vec::new();
    walk(plugins_dir, 0, &mut found);
    let mut out = Vec::new();
    for (plugin, bin) in found {
        if known_names.contains(&bin.to_lowercase()) {
            continue;
        }
        known_names.insert(bin.to_lowercase());
        out.push(KnownCli {
            id: bin.clone(),
            name: format!("{bin} (plugin {plugin})"),
            vendor: "plugin".to_string(),
            binaries: vec![bin.clone()],
            login_cmd: bin.clone(),
            delegate_cmd: format!("{bin} <prompt>"),
            wiring: "delegate".to_string(),
            note: format!("declared by Hermes plugin `{plugin}`"),
            source: "discovered".to_string(),
            ..KnownCli::default()
        });
    }
    out
}

fn cap_output(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    let line = s
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    let mut out: String = line.chars().take(80).collect();
    if s.lines().filter(|l| !l.trim().is_empty()).count() > 1 {
        out.push_str(" …");
    }
    out
}

/// Run a command with a short timeout and return (success, first-line output).
fn run_capture_timeout(program: &str, args: &[&str], timeout_ms: u64) -> Option<(bool, String)> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let start = Instant::now();
    let limit = Duration::from_millis(timeout_ms);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let out = child.wait_with_output().ok()?;
                let text = cap_output(&out.stdout);
                let text = if text.is_empty() {
                    cap_output(&out.stderr)
                } else {
                    text
                };
                return Some((out.status.success(), text));
            }
            Ok(None) => {
                if start.elapsed() >= limit {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(_) => return None,
        }
    }
}

/// Version string from `<bin> --version` with a short timeout.
pub fn version_of(bin: &Path) -> Option<String> {
    let s = bin.to_string_lossy();
    #[cfg(windows)]
    let res = {
        let ext = bin
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase());
        if matches!(ext.as_deref(), Some("cmd") | Some("bat")) {
            run_capture_timeout("cmd", &["/C", s.as_ref(), "--version"], 1200)
        } else {
            run_capture_timeout(s.as_ref(), &["--version"], 1200)
        }
    };
    #[cfg(not(windows))]
    let res = run_capture_timeout(s.as_ref(), &["--version"], 1200);
    let (ok, out) = res?;
    if out.is_empty() || (!ok && out.to_lowercase().contains("error")) {
        None
    } else {
        Some(out)
    }
}

fn ollama_model_of(bin: &Path) -> Option<String> {
    let s = bin.to_string_lossy();
    let (ok, out) = run_capture_timeout(&s, &["list"], 1500)?;
    if !ok {
        return None;
    }
    parse_ollama_list(&out)
}

fn auth_info(paths: &[String], home_dir: &Path) -> AuthInfo {
    let checked: Vec<String> = paths
        .iter()
        .map(|p| tilde_path(&expand_home(p, home_dir), home_dir))
        .collect();
    for p in paths {
        let full = expand_home(p, home_dir);
        if full.is_file() {
            let modified_unix = fs::metadata(&full)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs());
            return AuthInfo {
                present: true,
                path: Some(tilde_path(&full, home_dir)),
                modified_unix,
                checked,
            };
        }
    }
    AuthInfo {
        present: false,
        path: None,
        modified_unix: None,
        checked,
    }
}

fn view_of(
    entry: &KnownCli,
    env: &DiscoverEnv,
    current: &tokens::ModelSummary,
) -> SubscriptionView {
    let extra_dirs = vec![env.home_dir.join(".local/bin")];
    let found = find_bin(
        &entry.binaries,
        env.path_env.as_deref(),
        &extra_dirs,
        &env.home_dir,
    );
    let mut version = None;
    if let Some(p) = &found {
        version = version_of(p);
    }
    let auth = auth_info(&entry.auth_paths, &env.home_dir);
    let is_default = if entry.wiring == "custom" {
        current.provider == "custom"
            && !entry.base_url.is_empty()
            && current.base_url.trim_end_matches('/') == entry.base_url.trim_end_matches('/')
    } else {
        !entry.hermes_provider.is_empty()
            && current
                .provider
                .eq_ignore_ascii_case(&entry.hermes_provider)
    };
    let wiring = if entry.wiring.is_empty() {
        "delegate".to_string()
    } else {
        entry.wiring.clone()
    };
    let state = if entry.source == "discovered" {
        "discovered — add to ~/.hermes/subscriptions.json for auth/wiring".to_string()
    } else if found.is_none() {
        if wiring == "delegate" {
            "CLI delegate only (not installed)".to_string()
        } else {
            "not installed".to_string()
        }
    } else if is_default {
        "Hermes default".to_string()
    } else if wiring == "delegate" {
        "CLI delegate only".to_string()
    } else if entry.auth_required && !auth.present {
        "installed — needs login".to_string()
    } else {
        "ready — not Hermes default".to_string()
    };
    SubscriptionView {
        id: entry.id.clone(),
        name: if entry.name.is_empty() {
            entry.id.clone()
        } else {
            entry.name.clone()
        },
        vendor: entry.vendor.clone(),
        source: if entry.source.is_empty() {
            "builtin".to_string()
        } else {
            entry.source.clone()
        },
        binaries: entry.binaries.clone(),
        installed: found.is_some(),
        path: found.as_ref().map(|p| tilde_path(p, &env.home_dir)),
        version,
        auth,
        auth_required: entry.auth_required,
        login_cmd: entry.login_cmd.clone(),
        docs_url: entry.docs_url.clone(),
        hermes_provider: entry.hermes_provider.clone(),
        default_model: entry.default_model.clone(),
        base_url: entry.base_url.clone(),
        delegate_cmd: entry.delegate_cmd.clone(),
        wiring,
        setup_state: state,
        is_hermes_default: is_default,
        note: entry.note.clone(),
    }
}

fn discover_with(env: &DiscoverEnv) -> Discovery {
    let mut warnings = Vec::new();
    let mut entries: Vec<KnownCli> = if env.include_builtin {
        builtin_catalog()
    } else {
        Vec::new()
    };
    let custom_path = env.hermes_root.join("subscriptions.json");
    match load_custom_entries(&custom_path) {
        Ok(custom) => {
            entries = merge_catalog(entries, custom);
        }
        Err(e) => warnings.push(e),
    }

    let mut known_names: std::collections::HashSet<String> = std::collections::HashSet::new();
    for e in &entries {
        known_names.insert(e.id.to_lowercase());
        for b in &e.binaries {
            known_names.insert(b.to_lowercase());
        }
    }
    let local_bin = env.home_dir.join(".local/bin");
    let mut discovered = scan_plugin_manifests(&env.hermes_root.join("plugins"), &mut known_names);
    discovered.extend(scan_local_bin(&local_bin, &mut known_names, &env.home_dir));
    entries.extend(discovered);

    let default_home = env.hermes_root.clone();
    let current = tokens::read_model_summary(&default_home);
    let views = entries
        .iter()
        .map(|e| view_of(e, env, &current))
        .collect::<Vec<_>>();
    Discovery {
        entries: views,
        warnings,
    }
}

/// Discover every built-in CLI plus user-defined and discovered CLIs.
pub fn discover() -> Discovery {
    discover_with(&DiscoverEnv::from_machine())
}

/// Look up one entry by id or binary name.
pub fn find_entry<'a>(entries: &'a [SubscriptionView], id: &str) -> Option<&'a SubscriptionView> {
    let key = id.trim().to_lowercase();
    entries
        .iter()
        .find(|e| e.id.eq_ignore_ascii_case(&key))
        .or_else(|| {
            entries
                .iter()
                .find(|e| e.binaries.iter().any(|b| b.eq_ignore_ascii_case(&key)))
        })
}

/// Human-readable one-entry block for `subscriptions list`.
pub fn format_entry(v: &SubscriptionView) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "{}  —  {} ({})  [{}]",
        v.id,
        v.name,
        if v.vendor.is_empty() {
            "unknown vendor"
        } else {
            &v.vendor
        },
        v.source
    ));
    let bin_line = match (&v.path, &v.version) {
        (Some(p), Some(ver)) => format!("installed: {p} ({ver})"),
        (Some(p), None) => format!("installed: {p}"),
        (None, _) => "installed: no".to_string(),
    };
    let auth_line = if v.auth.present {
        format!(
            "auth: yes {} (mtime {})",
            v.auth.path.as_deref().unwrap_or("?"),
            v.auth
                .modified_unix
                .map(|x| x.to_string())
                .unwrap_or_else(|| "?".to_string())
        )
    } else if !v.auth_required {
        "auth: n/a (local, no login)".to_string()
    } else {
        format!(
            "auth: no (checked: {})",
            if v.auth.checked.is_empty() {
                "no path configured".to_string()
            } else {
                v.auth.checked.join(", ")
            }
        )
    };
    lines.push(format!(
        "  {bin_line}  ·  {auth_line}  ·  state: {}",
        v.setup_state
    ));
    let wiring = if v.wiring == "oauth" {
        format!(
            "oauth -> provider {} (default model {})",
            v.hermes_provider, v.default_model
        )
    } else if v.wiring == "custom" {
        format!("custom -> {} ({})", v.base_url, v.default_model)
    } else {
        format!(
            "CLI delegate only -> {}",
            if v.delegate_cmd.is_empty() {
                "(no command)"
            } else {
                &v.delegate_cmd
            }
        )
    };
    lines.push(format!(
        "  hermes: {wiring}  ·  login: {}",
        if v.login_cmd.is_empty() {
            "-"
        } else {
            &v.login_cmd
        }
    ));
    if !v.docs_url.is_empty() {
        lines.push(format!("  docs: {}", v.docs_url));
    }
    if !v.note.is_empty() {
        lines.push(format!("  note: {}", v.note));
    }
    lines.join("\n")
}

#[derive(Clone, Debug, Serialize)]
pub struct NativeProvider {
    pub id: String,
    pub name: String,
    pub auth_type: String,
    pub status: String,
    pub authenticated: bool,
    pub login_cmd: String,
    pub note: String,
}

fn run_auth_status(hermes: &str, id: &str, hermes_home: &Path) -> Option<String> {
    let mut child = Command::new(hermes)
        .args(["auth", "status", id])
        .env("HERMES_HOME", hermes_home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let out = child.wait_with_output().ok()?;
                let mut s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
                if !e.is_empty() && e.contains("logged") {
                    s = format!("{s} {e}").trim().to_string();
                }
                return Some(s);
            }
            Ok(None) => {
                if start.elapsed() >= Duration::from_millis(5000) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return None,
        }
    }
}

/// Native Hermes OAuth/subscription providers, with live auth status from
/// `hermes auth status <id>`. A final section lists the API-key providers Hermes reports in
/// `hermes status --full`.
pub fn native_providers(hermes_home: &Path) -> Vec<NativeProvider> {
    let oauth: &[(&str, &str, &str, &str, &str)] = &[
        (
            "openai-codex",
            "ChatGPT or Codex Subscription",
            "oauth_external",
            "hermes auth add openai-codex",
            "Borrows ~/.codex/auth.json when auth.adopt_external_logins is true.",
        ),
        (
            "anthropic",
            "Anthropic",
            "oauth_external/borrowed",
            "claude (Claude Code login) or hermes auth add anthropic",
            "Borrows ~/.claude/.credentials.json when auth.adopt_external_logins is true.",
        ),
        (
            "nous",
            "Nous Portal",
            "oauth_device_code",
            "hermes portal",
            "Nous portal account.",
        ),
        (
            "xai-oauth",
            "xAI Grok OAuth (SuperGrok / Premium+)",
            "oauth_external",
            "hermes auth add xai-oauth",
            "xAI subscription login.",
        ),
        (
            "qwen-oauth",
            "Qwen OAuth (Portal)",
            "oauth_external",
            "hermes auth add qwen-oauth",
            "Existing Qwen CLI logins only; Hermes notes Qwen OAuth is discontinued.",
        ),
        (
            "minimax-oauth",
            "MiniMax (OAuth)",
            "oauth_minimax",
            "hermes auth add minimax-oauth",
            "MiniMax Coding Plan OAuth login.",
        ),
        (
            "solstice",
            "Solstice",
            "oauth_external",
            "hermes auth add solstice",
            "Google-backed OAuth provider in Hermes.",
        ),
    ];
    let hermes = which("hermes")
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "hermes".to_string());
    let mut out = Vec::new();
    for (id, name, auth_type, login_cmd, note) in oauth {
        let (status, authenticated) = match run_auth_status(&hermes, id, hermes_home) {
            Some(s) => {
                let ok = parse_auth_status_output(&s).unwrap_or(false);
                (s, ok)
            }
            None => ("unknown (hermes auth status failed)".to_string(), false),
        };
        out.push(NativeProvider {
            id: (*id).to_string(),
            name: (*name).to_string(),
            auth_type: (*auth_type).to_string(),
            status,
            authenticated,
            login_cmd: (*login_cmd).to_string(),
            note: (*note).to_string(),
        });
    }

    // API-key providers Hermes lists in `hermes status --full`.
    if let Some((_, text)) = run_capture_timeout(&hermes, &["status", "--full"], 12000) {
        for (label, status) in parse_api_key_providers(&text) {
            let id = label
                .to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>()
                .trim_matches('-')
                .to_string();
            out.push(NativeProvider {
                id,
                name: label,
                auth_type: "api_key".to_string(),
                authenticated: status.contains('✓'),
                status,
                login_cmd: "hermes model".to_string(),
                note: "API-key provider reported by `hermes status --full` (metered key, not a CLI login)."
                    .to_string(),
            });
        }
    }
    out
}

/// Plan for wiring a CLI as the profile's Hermes default model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WiringPlan {
    pub provider: String,
    pub model: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub api_mode: Option<String>,
    pub adopt_external: bool,
    pub delegate_only: bool,
    pub delegate_cmd: String,
    pub note: String,
}

/// Build a wiring plan from a catalog entry. Hermes-native providers use verified keys; CLIs
/// without a native provider are `delegate_only`.
pub fn plan_for(
    entry: &KnownCli,
    model_override: Option<&str>,
    detected_ollama: Option<&str>,
) -> WiringPlan {
    let wiring = if entry.wiring.is_empty() {
        "delegate"
    } else {
        entry.wiring.as_str()
    };
    if wiring == "oauth" && !entry.hermes_provider.is_empty() {
        let model = model_override
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&entry.default_model)
            .to_string();
        return WiringPlan {
            provider: entry.hermes_provider.clone(),
            model,
            base_url: None,
            api_key: None,
            api_mode: None,
            adopt_external: matches!(entry.hermes_provider.as_str(), "anthropic" | "openai-codex"),
            delegate_only: false,
            delegate_cmd: entry.delegate_cmd.clone(),
            note: entry.note.clone(),
        };
    }
    if wiring == "custom" && !entry.base_url.is_empty() {
        let model = model_override
            .filter(|s| !s.trim().is_empty())
            .or(detected_ollama)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(if entry.default_model.is_empty() {
                "local"
            } else {
                &entry.default_model
            })
            .to_string();
        let api_key = if entry.api_key.is_empty() {
            "local".to_string()
        } else {
            entry.api_key.clone()
        };
        return WiringPlan {
            provider: "custom".to_string(),
            model,
            base_url: Some(entry.base_url.clone()),
            api_key: Some(api_key),
            api_mode: Some("chat_completions".to_string()),
            adopt_external: false,
            delegate_only: false,
            delegate_cmd: entry.delegate_cmd.clone(),
            note: entry.note.clone(),
        };
    }
    WiringPlan {
        provider: String::new(),
        model: String::new(),
        base_url: None,
        api_key: None,
        api_mode: None,
        adopt_external: false,
        delegate_only: true,
        delegate_cmd: if entry.delegate_cmd.is_empty() {
            format!("{} <prompt>", entry.id)
        } else {
            entry.delegate_cmd.clone()
        },
        note: entry.note.clone(),
    }
}

#[derive(Clone, Debug)]
#[allow(dead_code)] // full outcome fields are part of the module API and asserted by tests
pub struct UseOutcome {
    pub switched: bool,
    pub profile: String,
    pub provider: String,
    pub model: String,
    pub backup: Option<String>,
    pub message: String,
    pub steps: Vec<Step>,
}

fn hermes_config(hermes: &str, profile_home: &Path, key: &str, value: &str) -> (bool, String) {
    crate::util::sh_home(hermes, &["config", "set", key, value], profile_home)
}

fn hermes_config_unset(hermes: &str, profile_home: &Path, key: &str) {
    let _ = crate::util::sh_home(hermes, &["config", "unset", key], profile_home);
}

/// Set a CLI's native provider/model as the profile's Hermes default. Backs up the old model
/// section to the attic first.
pub fn use_cli(
    id: &str,
    profile: Option<&str>,
    model_override: Option<&str>,
) -> Result<UseOutcome, String> {
    let env = DiscoverEnv::from_machine();
    let disc = discover_with(&env);
    let view = find_entry(&disc.entries, id)
        .ok_or_else(|| format!("unknown CLI `{id}` — run `hermes-powerkit subscriptions list`"))?;
    let label = match profile {
        None | Some("") | Some("default") => "default".to_string(),
        Some(n) => n.to_string(),
    };
    let profile_home = tokens::profile_home_at(&env.hermes_root, profile)?;

    // Recover the raw catalog entry (view has every field needed, but plan_for wants the wire
    // shape; reconstruct it from the view).
    let raw = KnownCli {
        id: view.id.clone(),
        binaries: view.binaries.clone(),
        auth_paths: view.auth.checked.clone(),
        hermes_provider: view.hermes_provider.clone(),
        default_model: view.default_model.clone(),
        base_url: view.base_url.clone(),
        delegate_cmd: view.delegate_cmd.clone(),
        wiring: view.wiring.clone(),
        note: view.note.clone(),
        ..KnownCli::default()
    };
    let mut detected_ollama = None;
    if view.id == "ollama" && model_override.is_none() {
        if let Some(p) = &view.path {
            let full = expand_home(p, &env.home_dir);
            detected_ollama = ollama_model_of(&full);
        }
    }
    let plan = plan_for(&raw, model_override, detected_ollama.as_deref());

    if plan.delegate_only {
        let mut steps = Vec::new();
        steps.push(Step::new(
            "claude-delegate",
            true,
            format!(
                "CLI delegate only — no native Hermes default changed. Delegate with: `{}`",
                plan.delegate_cmd
            ),
        ));
        let mut message = format!(
            "{} is CLI delegate only: no native Hermes provider uses this CLI's login, so Hermes's default model was not changed.\nDelegate with: {}\nLogin: {}\nDocs: {}",
            view.id, plan.delegate_cmd, view.login_cmd, view.docs_url
        );
        if !plan.note.is_empty() {
            message.push_str(&format!("\nNote: {}", plan.note));
        }
        if !view.installed {
            message.push_str(&format!("\nNot installed: {}", view.binaries.join(", ")));
        }
        return Ok(UseOutcome {
            switched: false,
            profile: label,
            provider: String::new(),
            model: String::new(),
            backup: None,
            message,
            steps,
        });
    }

    let backup = tokens::backup_model_section(&env.hermes_root, &profile_home, &label)?;
    let hermes = which("hermes")
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "hermes".to_string());
    let mut steps = Vec::new();
    let mut ok_all = true;

    let (ok, out) = hermes_config(&hermes, &profile_home, "model.provider", &plan.provider);
    ok_all &= ok;
    steps.push(Step::new(
        "model.provider",
        ok,
        format!(
            "{} -> {}",
            plan.provider,
            if ok {
                ""
            } else {
                out.lines().last().unwrap_or("failed")
            }
        ),
    ));

    if plan.model.is_empty() {
        ok_all = false;
        steps.push(Step::new(
            "model.default",
            false,
            "no default model known — pass --model <id>",
        ));
    } else {
        let (ok, out) = hermes_config(&hermes, &profile_home, "model.default", &plan.model);
        ok_all &= ok;
        steps.push(Step::new(
            "model.default",
            ok,
            format!(
                "{} -> {}",
                plan.model,
                if ok {
                    ""
                } else {
                    out.lines().last().unwrap_or("failed")
                }
            ),
        ));
    }

    if let Some(base_url) = &plan.base_url {
        let (ok, out) = hermes_config(&hermes, &profile_home, "model.base_url", base_url);
        ok_all &= ok;
        steps.push(Step::new(
            "model.base_url",
            ok,
            format!(
                "{base_url} -> {}",
                if ok {
                    ""
                } else {
                    out.lines().last().unwrap_or("failed")
                }
            ),
        ));
    } else {
        hermes_config_unset(&hermes, &profile_home, "model.base_url");
    }
    if let Some(api_mode) = &plan.api_mode {
        let (ok, out) = hermes_config(&hermes, &profile_home, "model.api_mode", api_mode);
        ok_all &= ok;
        steps.push(Step::new(
            "model.api_mode",
            ok,
            format!(
                "{api_mode} -> {}",
                if ok {
                    ""
                } else {
                    out.lines().last().unwrap_or("failed")
                }
            ),
        ));
    } else {
        hermes_config_unset(&hermes, &profile_home, "model.api_mode");
    }
    if let Some(api_key) = &plan.api_key {
        let (ok, out) = hermes_config(&hermes, &profile_home, "model.api_key", api_key);
        ok_all &= ok;
        steps.push(Step::new(
            "model.api_key",
            ok,
            if ok {
                "set (Hermes stores it in the profile .env)".to_string()
            } else {
                out.lines().last().unwrap_or("failed").to_string()
            },
        ));
    } else {
        hermes_config_unset(&hermes, &profile_home, "model.api_key");
    }
    if plan.adopt_external {
        let (ok, _) = hermes_config(&hermes, &profile_home, "auth.adopt_external_logins", "true");
        if ok {
            steps.push(Step::new(
                "auth.adopt_external_logins",
                true,
                "true (Hermes borrows the CLI login)",
            ));
        }
    }

    let (_, got_provider) =
        crate::util::sh_home(&hermes, &["config", "get", "model.provider"], &profile_home);
    let summary = tokens::read_model_summary(&profile_home);
    steps.push(Step::new(
        "verify",
        ok_all,
        format!(
            "hermes config get model.provider => {}; model={} (backup {})",
            if got_provider.is_empty() {
                "(empty)"
            } else {
                &got_provider
            },
            if summary.model.is_empty() {
                "(unset)"
            } else {
                &summary.model
            },
            tilde_path(&backup, &env.home_dir)
        ),
    ));

    let mut message = format!(
        "profile `{label}` default model set to provider={} model={} via hermes config set (old model backed up to {})",
        plan.provider,
        plan.model,
        tilde_path(&backup, &env.home_dir)
    );
    if view.auth_required && !view.auth.present {
        message.push_str(&format!(
            "\nWarning: no auth file found ({}) — run `{}` before using it.",
            if view.auth.checked.is_empty() {
                "no auth path configured".to_string()
            } else {
                view.auth.checked.join(" or ")
            },
            view.login_cmd
        ));
    }
    if !view.installed && plan.provider != "anthropic" && plan.provider != "openai-codex" {
        message.push_str(&format!(
            "\nNote: binary not installed (looked for {}).",
            view.binaries.join(", ")
        ));
    }
    if !plan.note.is_empty() {
        message.push_str(&format!("\nNote: {}", plan.note));
    }

    Ok(UseOutcome {
        switched: true,
        profile: label,
        provider: plan.provider,
        model: plan.model,
        backup: Some(backup.display().to_string()),
        message,
        steps,
    })
}

#[derive(Clone, Debug)]
#[allow(dead_code)] // `entry`/`ran` are part of the setup API surface
pub struct SetupOutcome {
    pub entry: SubscriptionView,
    pub ran: bool,
    pub ok: bool,
    pub message: String,
}

/// Split a login command string into argv tokens without invoking a shell.
///
/// Whitespace separates tokens; single quotes keep their contents literal; double quotes keep
/// spaces and support backslash escapes for `"` and `\`. Empty tokens are rejected so a
/// malformed config fails cleanly instead of running the wrong binary.
fn split_command_args(input: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else if q == '"' && ch == '\\' {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    } else {
                        return Err("dangling backslash in login command".to_string());
                    }
                } else {
                    cur.push(ch);
                }
            }
            None => match ch {
                '\'' | '"' => {
                    quote = Some(ch);
                    in_token = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                        in_token = true;
                    } else {
                        return Err("dangling backslash in login command".to_string());
                    }
                }
                c if c.is_whitespace() => {
                    if in_token {
                        out.push(std::mem::take(&mut cur));
                        in_token = false;
                    }
                }
                c => {
                    cur.push(c);
                    in_token = true;
                }
            },
        }
    }
    if quote.is_some() {
        return Err("unterminated quote in login command".to_string());
    }
    if in_token {
        out.push(cur);
    }
    if out.is_empty() {
        return Err("empty login command".to_string());
    }
    if let Some(bad) = out.iter().find(|a| a.contains('\0')) {
        return Err(format!("invalid NUL byte in login command: {bad:?}"));
    }
    Ok(out)
}

/// Print or run (`--run`) a CLI's interactive login command.
pub fn setup_cli(id: &str, run: bool) -> Result<SetupOutcome, String> {
    let disc = discover();
    let view = find_entry(&disc.entries, id)
        .ok_or_else(|| format!("unknown CLI `{id}` — run `hermes-powerkit subscriptions list`"))?
        .clone();
    let login = view.login_cmd.trim();
    if login.is_empty() {
        return Err(format!(
            "{} has no login command configured — add `login_cmd` in ~/.hermes/subscriptions.json",
            view.id
        ));
    }
    let mut message = format!(
        "{} ({})\n  installed: {}\n  auth: {}\n  login command: {}\n  docs: {}",
        view.id,
        view.name,
        view.path.as_deref().unwrap_or("no"),
        if view.auth.present {
            format!(
                "yes ({}, mtime {})",
                view.auth.path.as_deref().unwrap_or("?"),
                view.auth
                    .modified_unix
                    .map(|x| x.to_string())
                    .unwrap_or_else(|| "?".to_string())
            )
        } else if !view.auth_required {
            "n/a (local, no login)".to_string()
        } else {
            "no".to_string()
        },
        login,
        view.docs_url
    );
    if !run {
        message.push_str(&format!(
            "\nRun it with: hermes-powerkit subscriptions setup {} --run\n(or run `{login}` directly in a terminal)",
            view.id
        ));
        return Ok(SetupOutcome {
            entry: view,
            ran: false,
            ok: true,
            message,
        });
    }
    let argv = split_command_args(login)?;
    let program = argv
        .first()
        .ok_or_else(|| format!("empty login command for {}", view.id))?;
    let status = Command::new(program)
        .args(&argv[1..])
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("run `{login}`: {e}"))?;
    let ok = status.success();
    message = format!(
        "ran login command `{login}` for {}: {}",
        view.id,
        if ok {
            "finished ok — re-check with `subscriptions list`".to_string()
        } else {
            format!("exited with {}", status.code().unwrap_or(-1))
        }
    );
    Ok(SetupOutcome {
        entry: view,
        ran: true,
        ok,
        message,
    })
}

/// Format the native provider list.
pub fn format_providers(list: &[NativeProvider]) -> String {
    let mut lines = Vec::new();
    lines.push(
        "Native Hermes providers (from hermes auth status / hermes status --full):".to_string(),
    );
    let mut oauth_count = 0;
    let mut key_count = 0;
    for p in list {
        if p.auth_type == "api_key" {
            key_count += 1;
            if key_count == 1 {
                lines.push(String::new());
                lines.push("API-key providers:".to_string());
            }
            lines.push(format!(
                "  {:<28} {}  (login: {})",
                p.name,
                if p.authenticated {
                    "✓ configured"
                } else {
                    "✗ not configured"
                },
                p.login_cmd
            ));
        } else {
            oauth_count += 1;
            lines.push(format!(
                "  {:<18} {:<32} {}  [{}]",
                p.id,
                p.name,
                if p.authenticated {
                    "✓ logged in"
                } else {
                    "✗ logged out"
                },
                p.auth_type
            ));
            lines.push(format!("    login: {}  ·  {}", p.login_cmd, p.note));
        }
    }
    if oauth_count == 0 {
        lines.push("  (no OAuth/subscription providers queried)".to_string());
    }
    lines.join("\n")
}

/// Backing status summary for `subscriptions status`.
pub fn status_summary(hermes_home: &Path) -> String {
    let disc = discover();
    let default_home = hermes_home.to_path_buf();
    let current = tokens::read_model_summary(&default_home);
    let installed = disc.entries.iter().filter(|e| e.installed).count();
    let authed = disc
        .entries
        .iter()
        .filter(|e| e.installed && e.auth.present)
        .count();
    let ready: Vec<&str> = disc
        .entries
        .iter()
        .filter(|e| e.installed && (e.auth.present || !e.auth_required) && e.wiring != "delegate")
        .map(|e| e.id.as_str())
        .collect();
    let mut lines = Vec::new();
    lines.push(format!(
        "Hermes default profile: provider={} model={}{}",
        if current.provider.is_empty() {
            "(unset)"
        } else {
            &current.provider
        },
        if current.model.is_empty() {
            "(unset)"
        } else {
            &current.model
        },
        if current.base_url.is_empty() {
            String::new()
        } else {
            format!(" base_url={}", current.base_url)
        }
    ));
    lines.push(format!(
        "CLIs: {} known, {} installed, {} with auth file{}",
        disc.entries.len(),
        installed,
        authed,
        if ready.is_empty() {
            String::new()
        } else {
            format!(", ready to wire: {}", ready.join(", "))
        }
    ));
    match tokens::status_at(hermes_home, None) {
        Ok(st) => lines.extend(tokens::format_status(&st)),
        Err(e) => lines.push(format!("token switch: {e}")),
    }
    for w in &disc.warnings {
        lines.push(format!("warning: {w}"));
    }
    lines.join("\n")
}

/// Offline local endpoint constructor for CLI flags (`--local-url`, `--local-model`).
pub fn local_override(url: Option<&str>, model: Option<&str>) -> Option<LocalEndpoint> {
    let url = url?.trim();
    if url.is_empty() {
        return None;
    }
    Some(LocalEndpoint {
        base_url: url.trim_end_matches('/').to_string(),
        model: model
            .filter(|m| !m.trim().is_empty())
            .unwrap_or("local")
            .to_string(),
        api_key: "local".to_string(),
        source: "flag".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_has_required_clis() {
        let cat = builtin_catalog();
        for id in [
            "claude",
            "codex",
            "gemini",
            "opencode",
            "qwen",
            "copilot",
            "cursor-agent",
            "amp",
            "goose",
            "crush",
            "aider",
            "ollama",
        ] {
            let e = cat
                .iter()
                .find(|c| c.id == id)
                .unwrap_or_else(|| panic!("missing {id}"));
            assert!(!e.name.is_empty());
            assert!(!e.binaries.is_empty());
            assert!(!e.login_cmd.is_empty());
            assert!(!e.wiring.is_empty());
        }
        let codex = cat.iter().find(|c| c.id == "codex").unwrap();
        assert_eq!(codex.hermes_provider, "openai-codex");
        assert_eq!(codex.wiring, "oauth");
        let claude = cat.iter().find(|c| c.id == "claude").unwrap();
        assert_eq!(claude.hermes_provider, "anthropic");
        assert!(claude.delegate_cmd.starts_with("claude -p"));
        let gemini = cat.iter().find(|c| c.id == "gemini").unwrap();
        assert_eq!(gemini.wiring, "delegate");
        assert_eq!(gemini.delegate_cmd, "gemini -p");
        let ollama = cat.iter().find(|c| c.id == "ollama").unwrap();
        assert_eq!(ollama.wiring, "custom");
        assert!(ollama.base_url.starts_with("http://127.0.0.1"));
    }

    #[test]
    fn parses_custom_subscriptions_variants() {
        let dir = std::env::temp_dir().join(format!(
            "pk-subs-parse-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let array_path = dir.join("array.json");
        fs::write(
            &array_path,
            r#"[
              {"id":"mycode","name":"My Code","bin":"mycode","auth_paths":["~/.mycode/auth.json"],"login_cmd":"mycode auth login","docs_url":"https://example.invalid","provider":"custom","model":"my-model","base_url":"http://127.0.0.1:9999/v1","delegate_cmd":"mycode run"}
            ]"#,
        )
        .unwrap();
        let list = load_custom_entries(&array_path).unwrap();
        assert_eq!(list.len(), 1);
        let e = &list[0];
        assert_eq!(e.id, "mycode");
        assert_eq!(e.binaries, vec!["mycode"]);
        assert_eq!(e.auth_paths, vec!["~/.mycode/auth.json"]);
        assert_eq!(e.hermes_provider, "custom");
        assert_eq!(e.base_url, "http://127.0.0.1:9999/v1");
        assert_eq!(e.wiring, "custom");
        assert_eq!(e.source, "user");

        let wrapped_path = dir.join("wrapped.json");
        fs::write(
            &wrapped_path,
            r#"{"subscriptions":[{"id":"other","bin":["other","other-cli"],"auth":"~/.other/creds.json","login_cmd":"other login"}]}"#,
        )
        .unwrap();
        let wrapped = load_custom_entries(&wrapped_path).unwrap();
        assert_eq!(wrapped.len(), 1);
        assert_eq!(wrapped[0].binaries, vec!["other", "other-cli"]);
        assert_eq!(wrapped[0].auth_paths, vec!["~/.other/creds.json"]);
        assert_eq!(wrapped[0].wiring, "delegate");

        let bad_path = dir.join("bad.json");
        fs::write(&bad_path, "{not json").unwrap();
        assert!(load_custom_entries(&bad_path).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn custom_entry_overrides_builtin_fields() {
        let builtins = builtin_catalog();
        let custom = vec![KnownCli {
            id: "codex".to_string(),
            auth_paths: vec!["~/.custom/auth.json".to_string()],
            source: "user".to_string(),
            ..KnownCli::default()
        }];
        let merged = merge_catalog(builtins, custom);
        let codex = merged.iter().find(|c| c.id == "codex").unwrap();
        assert_eq!(codex.auth_paths, vec!["~/.custom/auth.json"]);
        assert_eq!(codex.hermes_provider, "openai-codex");
        assert!(!codex.binaries.is_empty());
        assert_eq!(codex.source, "user");
    }

    #[test]
    fn path_scan_finds_binary_in_temp_dir() {
        let dir = std::env::temp_dir().join(format!(
            "pk-subs-path-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let bin_dir = dir.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        let bin = bin_dir.join("claude");
        fs::write(&bin, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path_env = std::ffi::OsString::from(bin_dir.to_string_lossy().to_string());
        let found = find_bin(
            &["claude".to_string()],
            Some(path_env.as_os_str()),
            &[],
            &dir,
        );
        assert_eq!(found, Some(bin.clone()));
        let home_dir = dir.join("home");
        fs::create_dir_all(home_dir.join(".local/bin")).unwrap();
        let local = home_dir.join(".local/bin/claude");
        fs::write(&local, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&local, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let found_local = find_bin(
            &["claude".to_string()],
            None,
            &[home_dir.join(".local/bin")],
            &home_dir,
        );
        assert_eq!(found_local, Some(local));
        let _ = fs::remove_dir_all(&dir);
    }

    /// Write a fake CLI for tests: an executable shell script on unix, a `.cmd`
    /// script on Windows (which `find_bin` resolves through PATHEXT).
    #[cfg_attr(not(windows), allow(dead_code))]
    fn write_fake_cli(dir: &Path, name: &str, unix_body: &str, win_body: &str) -> PathBuf {
        #[cfg(unix)]
        {
            let _ = win_body;
            use std::os::unix::fs::PermissionsExt;
            let p = dir.join(name);
            fs::write(&p, unix_body).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
            p
        }
        #[cfg(windows)]
        {
            let _ = unix_body;
            let p = dir.join(format!("{name}.cmd"));
            fs::write(&p, win_body).unwrap();
            p
        }
    }

    #[test]
    fn discovers_user_entry_and_local_bin_cli_with_fake_home() {
        let root = std::env::temp_dir().join(format!(
            "pk-subs-disc-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let hermes_root = root.join(".hermes");
        let home_dir = root.join("home");
        let local_bin = home_dir.join(".local/bin");
        fs::create_dir_all(&local_bin).unwrap();
        fs::create_dir_all(hermes_root.join("profiles")).unwrap();
        fs::write(
            hermes_root.join("config.yaml"),
            "model:\n  default: vendor/model\n  provider: openrouter\n  base_url: https://openrouter.ai/api/v1\n",
        )
        .unwrap();
        fs::write(
            hermes_root.join("subscriptions.json"),
            r#"{"subscriptions":[{"id":"mycli","name":"My CLI","bin":"mycli","auth_paths":["~/.mycli/auth.json"],"login_cmd":"mycli login","wiring":"delegate","delegate_cmd":"mycli run"}]}"#,
        )
        .unwrap();
        let _mycli = write_fake_cli(
            &local_bin,
            "mycli",
            "#!/bin/sh\necho mycli 1.0\n",
            "@echo off\r\necho mycli 1.0\r\n",
        );
        let _mystery = write_fake_cli(
            &local_bin,
            "mystery-agent",
            "#!/bin/sh\necho 2.0\n",
            "@echo off\r\necho 2.0\r\n",
        );
        let _not_cli = write_fake_cli(
            &local_bin,
            "ffmpeg",
            "#!/bin/sh\n",
            "@echo off\r\n",
        );
        let auth_file = home_dir.join(".mycli/auth.json");
        fs::create_dir_all(auth_file.parent().unwrap()).unwrap();
        fs::write(&auth_file, "{\"token\":\"do-not-read\"}").unwrap();
        // plugin manifest declaring a CLI
        let plugin_dir = hermes_root.join("plugins/demo/demo-plugin");
        fs::create_dir_all(&plugin_dir).unwrap();
        fs::write(
            plugin_dir.join("plugin.yaml"),
            "name: demo-plugin\ncli: demo-cli\n",
        )
        .unwrap();
        let _demo_cli = write_fake_cli(
            &local_bin,
            "demo-cli",
            "#!/bin/sh\n",
            "@echo off\r\n",
        );

        let env = DiscoverEnv {
            hermes_root: hermes_root.clone(),
            home_dir: home_dir.clone(),
            path_env: Some(std::ffi::OsString::new()),
            include_builtin: false,
        };
        let disc = discover_with(&env);
        assert!(disc.warnings.is_empty());
        let my = disc.entries.iter().find(|e| e.id == "mycli").unwrap();
        assert!(my.installed);
        assert!(my.auth.present);
        assert!(my.auth.modified_unix.is_some());
        #[cfg(unix)]
        assert_eq!(my.version.as_deref(), Some("mycli 1.0"));
        assert_eq!(my.setup_state, "CLI delegate only");
        let mystery_view = disc
            .entries
            .iter()
            .find(|e| e.id == "mystery-agent")
            .unwrap();
        assert_eq!(mystery_view.source, "discovered");
        assert!(mystery_view.installed);
        assert!(disc.entries.iter().all(|e| e.id != "ffmpeg"));
        let demo = disc.entries.iter().find(|e| e.id == "demo-cli").unwrap();
        assert_eq!(demo.source, "discovered");
        assert!(demo.note.contains("demo-plugin"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn plans_wiring_for_native_and_delegate_clis() {
        let cat = builtin_catalog();
        let codex = cat.iter().find(|c| c.id == "codex").unwrap();
        let p = plan_for(codex, None, None);
        assert!(!p.delegate_only);
        assert_eq!(p.provider, "openai-codex");
        assert_eq!(p.model, "gpt-6-sol");
        assert!(p.adopt_external);
        let claude = cat.iter().find(|c| c.id == "claude").unwrap();
        let p = plan_for(claude, Some("claude-sonnet-4-5"), None);
        assert_eq!(p.provider, "anthropic");
        assert_eq!(p.model, "claude-sonnet-4-5");
        let gemini = cat.iter().find(|c| c.id == "gemini").unwrap();
        let p = plan_for(gemini, None, None);
        assert!(p.delegate_only);
        assert_eq!(p.delegate_cmd, "gemini -p");
        let ollama = cat.iter().find(|c| c.id == "ollama").unwrap();
        let p = plan_for(ollama, None, Some("llama3.2:latest"));
        assert_eq!(p.provider, "custom");
        assert_eq!(p.model, "llama3.2:latest");
        assert_eq!(p.base_url.as_deref(), Some("http://127.0.0.1:11434/v1"));
        let p = plan_for(ollama, Some("mistral"), Some("llama3.2:latest"));
        assert_eq!(p.model, "mistral");
    }

    #[test]
    fn parses_hermes_outputs() {
        assert_eq!(
            parse_auth_status_output("openai-codex: logged in"),
            Some(true)
        );
        assert_eq!(
            parse_auth_status_output("anthropic: logged out"),
            Some(false)
        );
        assert_eq!(
            parse_auth_status_output("qwen-oauth: logged out (gone)"),
            Some(false)
        );
        assert_eq!(parse_auth_status_output("weird"), None);
        assert_eq!(
            parse_ollama_list("NAME\tID\tSIZE\nllama3.2:latest\tabc\t4GB\nqwen3:8b\tdef\t5GB\n"),
            Some("llama3.2:latest".to_string())
        );
        assert_eq!(parse_ollama_list("NAME ID\n"), None);
        let status = "◆ API-Key Providers\n  Z.AI / GLM       ✗ not configured (run: hermes model)\n  Kimi / Moonshot  ✓ configured\n\n◆ Terminal Backend\n  Backend: local\n";
        let got = parse_api_key_providers(status);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].0, "Z.AI / GLM");
        assert!(got[0].1.contains("not configured"));
        assert_eq!(got[1].0, "Kimi / Moonshot");
        assert!(got[1].1.contains("configured"));
    }

    #[test]
    fn cli_like_heuristic_accepts_agents_not_utils() {
        assert!(is_cli_like_name("my-agent"));
        assert!(is_cli_like_name("foo-code"));
        assert!(is_cli_like_name("claude"));
        assert!(!is_cli_like_name("ffmpeg"));
        assert!(!is_cli_like_name("pdflatex"));
        assert!(!is_cli_like_name("a"));
    }

    #[test]
    fn split_command_args_handles_quotes_and_rejects_empty() {
        assert_eq!(
            split_command_args("claude auth login").unwrap(),
            vec!["claude", "auth", "login"]
        );
        assert_eq!(
            split_command_args("  tool --name \"two words\" 'a b'  ").unwrap(),
            vec!["tool", "--name", "two words", "a b"]
        );
        assert_eq!(
            split_command_args("tool \"say \\\"hi\\\"\"").unwrap(),
            vec!["tool", "say \"hi\""]
        );
        assert!(split_command_args("   ").is_err());
        assert!(split_command_args("tool 'unterminated").is_err());
        assert!(split_command_args("tool trailing\\").is_err());
    }

    #[test]
    fn local_override_builds_endpoint() {
        assert!(local_override(None, None).is_none());
        let ep = local_override(Some("http://127.0.0.1:8081/v1/"), Some("tiny")).unwrap();
        assert_eq!(ep.base_url, "http://127.0.0.1:8081/v1");
        assert_eq!(ep.model, "tiny");
        assert_eq!(ep.api_key, "local");
    }
}
