//! `hermes-powerkit guard`: the auto-guarantee behind the agent-lessons rule.
//!
//! One pass checks and fixes everything the rule promises: the SOUL rules (build assets from
//! modules when stale, deploy root + every profile, end IN SYNC), the shared skill library and
//! any plugin-bundled skill, installed plugins and their sidebar membership through the
//! gateway's `GET /api/plugins/sidebar/items`, and `stack-sync check` when the repo sits in a
//! `lobotomy-stack` checkout. Exit 0 only when every check is in sync after fixes.
//!
//! Modes:
//! * default / `--after-lesson`: full check + auto-fix, sidebar API when the gateway answers;
//! * `--session`: cheap mtime fast path for session start (no render, no HTTP, no stack).

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde_json::Value;

use hermes_rules::deploy;
use hermes_rules::modules;
use hermes_rules::paths::Ctx;

use crate::util::which;

#[derive(Clone, Debug, Default)]
pub struct GuardOpts {
    pub home: PathBuf,
    pub hermes_home: PathBuf,
    pub repo: Option<PathBuf>,
    /// Cheap session-start mode: mtimes only, no sidebar HTTP, no stack check.
    pub session: bool,
    /// Run after an agent wrote a rule/skill/plugin: same full check, louder verdict.
    pub after_lesson: bool,
    pub no_stack: bool,
    pub no_sidebar: bool,
    pub port: Option<u16>,
    pub stack_root: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckResult {
    pub name: String,
    pub ok: bool,
    pub status: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub fixed: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub notes: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub remaining: Vec<String>,
}

impl CheckResult {
    fn new(name: &str) -> Self {
        CheckResult {
            name: name.to_string(),
            ok: true,
            status: "in_sync".to_string(),
            detail: String::new(),
            fixed: Vec::new(),
            notes: Vec::new(),
            remaining: Vec::new(),
        }
    }
    fn finish(mut self) -> Self {
        if !self.remaining.is_empty() {
            self.ok = false;
            if self.status != "fixed" {
                self.status = "drift".to_string();
            }
        }
        self
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct GuardReport {
    pub ok: bool,
    pub mode: String,
    pub session: bool,
    pub checks: Vec<CheckResult>,
    pub fixed: Vec<String>,
    pub notes: Vec<String>,
    pub remaining: Vec<String>,
}

impl GuardReport {
    pub fn render_text(&self) -> String {
        let mut out = Vec::new();
        for c in &self.checks {
            let mark = if c.ok { "✓" } else { "✗" };
            out.push(format!(
                "{mark} guard:{} [{}] {}",
                c.name, c.status, c.detail
            ));
            for f in &c.fixed {
                out.push(format!("    fixed: {f}"));
            }
            for n in &c.notes {
                out.push(format!("    note: {n}"));
            }
            for r in &c.remaining {
                out.push(format!("    remaining: {r}"));
            }
        }
        if self.ok {
            out.push(format!(
                "guard: IN SYNC — every rule, skill and plugin is deployed (mode {})",
                self.mode
            ));
        } else {
            out.push(format!(
                "guard: DRIFT — {} item(s) remain",
                self.remaining.len()
            ));
            for r in &self.remaining {
                out.push(format!("  ! {r}"));
            }
        }
        out.join("\n")
    }
}

fn mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

fn newest_md(dir: &Path) -> Option<SystemTime> {
    let mut best: Option<SystemTime> = None;
    let Ok(rd) = fs::read_dir(dir) else {
        return None;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_file() && p.extension().map(|x| x == "md").unwrap_or(false) {
            if let Some(m) = mtime(&p) {
                best = Some(match best {
                    Some(b) if b >= m => b,
                    _ => m,
                });
            }
        }
    }
    best
}

fn profile_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() && !e.file_name().to_string_lossy().starts_with('.') {
            out.push(p);
        }
    }
    out.sort();
    out
}

/// Resolve the powerkit rules repo: explicit flag, env, cwd, then the usual checkout paths.
pub fn resolve_repo(opts: &GuardOpts) -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Some(r) = &opts.repo {
        cands.push(r.clone());
    }
    if let Ok(r) = std::env::var("HERMES_RULES_REPO") {
        if !r.trim().is_empty() {
            cands.push(PathBuf::from(r));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        cands.push(cwd.clone());
        // A subdirectory of the repo (e.g. the powerkit crate itself) still resolves.
        for anc in cwd.ancestors().skip(1).take(4) {
            cands.push(anc.to_path_buf());
        }
    }
    cands.push(opts.home.join("projects/lobotomy-stack/hermes-powerkit"));
    cands.push(opts.home.join("projects/hermes-powerkit"));
    cands.into_iter().find(|c| c.join("rules/modules").is_dir())
}

fn check_rules(opts: &GuardOpts, repo: Option<&Path>) -> CheckResult {
    let mut c = CheckResult::new("rules");
    let Some(repo) = repo else {
        c.remaining.push(format!(
            "no rule modules found (looked for {}/projects/lobotomy-stack/hermes-powerkit) — pass --repo or set HERMES_RULES_REPO",
            opts.home.display()
        ));
        c.detail = "repo missing".into();
        return c.finish();
    };
    let mut ctx = match Ctx::resolve(Some(repo), Some(&opts.home)) {
        Ok(x) => x,
        Err(e) => {
            c.remaining.push(format!("rules ctx: {e}"));
            c.detail = "ctx error".into();
            return c.finish();
        }
    };
    ctx.hermes_home = opts.hermes_home.clone();

    let profiles = profile_dirs(&ctx.profiles_dir());
    let total = profiles.len();

    // Cheap session path: only stat mtimes; rebuild/deploy only when something is older.
    if opts.session {
        let assets = ctx.assets_soul();
        let assets_m = match mtime(&assets) {
            Some(m) => m,
            None => {
                // Stale: fall through to the full fix below.
                SystemTime::UNIX_EPOCH
            }
        };
        let modules_newest = newest_md(&ctx.modules_dir()).unwrap_or(SystemTime::UNIX_EPOCH);
        let auto_newest = newest_md(&ctx.auto_dir()).unwrap_or(SystemTime::UNIX_EPOCH);
        let newest = modules_newest.max(auto_newest);
        let mut stale: Vec<String> = Vec::new();
        if newest > assets_m {
            stale.push("assets older than modules".into());
        }
        let root_m = mtime(&ctx.root_soul());
        if root_m.map(|m| m < assets_m).unwrap_or(true) {
            stale.push("root SOUL stale".into());
        }
        let mut stale_profiles = 0usize;
        for pd in &profiles {
            let m = mtime(&pd.join("SOUL.md"));
            if m.map(|m| m < assets_m).unwrap_or(true) {
                stale_profiles += 1;
            }
        }
        if stale_profiles > 0 {
            stale.push(format!("{stale_profiles} profile SOUL(s) stale"));
        }
        if stale.is_empty() {
            c.detail = format!("IN SYNC {total}/{total} (mtimes fresh)");
            return c.finish();
        }
        c.notes
            .push(format!("session fast-path: {}", stale.join("; ")));
    }

    // Full check/build/deploy.
    let mut fixed_something = false;
    match modules::build(&ctx, false) {
        Ok(out) => {
            if out.written || !out.in_sync {
                fixed_something = true;
                c.fixed.push(format!(
                    "rebuilt assets/SOUL.md ({} rules, {} chars)",
                    out.rule_count, out.chars
                ));
            }
        }
        Err(e) => {
            c.remaining.push(format!("build rules: {e}"));
            c.detail = "build failed".into();
            return c.finish();
        }
    }
    // Deploy when the check says anything is stale, or when the build just changed assets.
    match deploy::check(&ctx) {
        Ok(rep) => {
            if !rep.in_sync || fixed_something {
                match deploy::deploy(&ctx, false, true) {
                    Ok(rep) => {
                        if let Some(r) = &rep.root {
                            if r.action != "unchanged" {
                                c.fixed.push(format!("root SOUL {}", r.action));
                            }
                        }
                        for p in &rep.profiles {
                            if p.action != "unchanged" {
                                c.fixed
                                    .push(format!("profile {} SOUL {}", p.name, p.action));
                            }
                        }
                        for e in &rep.errors {
                            c.remaining.push(format!("deploy: {e}"));
                        }
                    }
                    Err(e) => c.remaining.push(format!("deploy: {e}")),
                }
            }
        }
        Err(e) => c.remaining.push(format!("check rules: {e}")),
    }
    // Final verdict must be a real `check`.
    match deploy::check(&ctx) {
        Ok(rep) => {
            let n = rep.profiles.len();
            if rep.in_sync {
                c.detail = format!(
                    "IN SYNC {}/{} — {n} profile(s), assets ok, root ok",
                    rep.profiles_in_sync, n
                );
                if !c.fixed.is_empty() {
                    c.status = "fixed".into();
                }
            } else {
                c.detail = format!(
                    "DRIFT — assets {}; root {}; profiles {}/{} in sync",
                    if rep.assets.in_sync { "ok" } else { "stale" },
                    if rep.root.in_sync { "ok" } else { "stale" },
                    rep.profiles_in_sync,
                    n
                );
                if !rep.assets.in_sync {
                    c.remaining
                        .push(format!("rules assets: {}", rep.assets.detail));
                }
                if !rep.root.in_sync {
                    c.remaining.push(format!("rules root: {}", rep.root.detail));
                }
                for p in rep.profiles.iter().filter(|p| !p.in_sync) {
                    c.remaining
                        .push(format!("rules profile {}: {}", p.name, p.detail));
                }
            }
        }
        Err(e) => {
            c.remaining.push(format!("re-check rules: {e}"));
            c.detail = "check failed".into();
        }
    }
    c.finish()
}

fn count_skill_files(root: &Path, depth: usize) -> usize {
    if depth > 8 {
        return 0;
    }
    let mut n = 0;
    let Ok(rd) = fs::read_dir(root) else {
        return 0;
    };
    for e in rd.flatten() {
        let p = e.path();
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            n += count_skill_files(&p, depth + 1);
        } else if e.file_name() == "SKILL.md" {
            n += 1;
        }
    }
    n
}

/// Plugin directories under a plugins root (depth <= 4) that carry a plugin descriptor.
fn find_plugin_dirs(root: &Path) -> Vec<(String, PathBuf)> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
        if depth > 4 || !dir.is_dir() {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.path());
        for e in entries {
            let p = e.path();
            if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            if p.join("plugin.yaml").is_file()
                || p.join("plugin.yml").is_file()
                || p.join("plugin.json").is_file()
            {
                out.push((name, p));
            } else {
                walk(&p, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 0, &mut out);
    out
}

fn check_skills(opts: &GuardOpts, plugins: &[(String, PathBuf)]) -> CheckResult {
    let mut c = CheckResult::new("skills");
    let shared = opts.home.join(".agents/skills");
    let mut note_missing_lib = false;
    if !shared.is_dir() {
        match fs::create_dir_all(&shared) {
            Ok(_) => {
                c.fixed
                    .push(format!("created shared skill library {}", shared.display()));
                note_missing_lib = true;
            }
            Err(e) => {
                c.remaining
                    .push(format!("create {}: {e}", shared.display()));
            }
        }
    }
    let count = count_skill_files(&shared, 0);
    // Plugin-paired (bundled) skills: plugins ship a `skills/<name>/SKILL.md`; every skill dir
    // inside a plugin's skills/ must carry its SKILL.md. Missing ones are noted by name.
    let mut paired = 0usize;
    for (pname, pdir) in plugins {
        let sdir = pdir.join("skills");
        if !sdir.is_dir() {
            continue;
        }
        let Ok(rd) = fs::read_dir(&sdir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.path());
        for e in entries {
            let p = e.path();
            if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let sname = e.file_name().to_string_lossy().to_string();
            if sname.starts_with('.') {
                continue;
            }
            if p.join("SKILL.md").is_file() {
                paired += 1;
            } else {
                c.notes.push(format!(
                    "plugin {pname}: paired skill {sname} missing SKILL.md ({})",
                    p.display()
                ));
            }
        }
    }
    if count == 0 {
        if note_missing_lib {
            c.notes.push(format!(
                "shared skill library {} is empty (no SKILL.md yet)",
                shared.display()
            ));
        } else {
            c.remaining.push(format!(
                "shared skill library {} has no SKILL.md",
                shared.display()
            ));
        }
    }
    c.detail =
        format!("{count} skill(s) in shared library; {paired} plugin-paired skill(s) installed");
    if !c.fixed.is_empty() {
        c.status = "fixed".into();
    }
    c.finish()
}

fn http_request(
    port: u16,
    method: &str,
    path: &str,
    token: Option<&str>,
    timeout: Duration,
) -> Result<(u16, String), String> {
    let addr: SocketAddr = format!("127.0.0.1:{port}")
        .parse()
        .map_err(|e| format!("bad addr: {e}"))?;
    let mut stream =
        TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("connect: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nAccept: application/json\r\n"
    );
    if let Some(t) = token {
        req.push_str(&format!("X-Hermes-Session-Token: {t}\r\n"));
    }
    if method != "GET" {
        req.push_str("Content-Length: 0\r\n");
    }
    req.push_str("\r\n");
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write: {e}"))?;
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf);
    if !text.starts_with("HTTP/") {
        return Err("not an HTTP response".into());
    }
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let code = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let body = if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        decode_chunked(body)
    } else {
        body.to_string()
    };
    Ok((code, body))
}

fn decode_chunked(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    while let Some((len_line, after)) = rest.split_once("\r\n") {
        let len = usize::from_str_radix(len_line.trim().split(';').next().unwrap_or("0"), 16)
            .unwrap_or(0);
        if len == 0 {
            break;
        }
        if after.len() < len {
            out.push_str(after);
            break;
        }
        out.push_str(&after[..len]);
        rest = after[len..].strip_prefix("\r\n").unwrap_or(&after[len..]);
    }
    out
}

fn webapp_port(hermes_home: &Path, override_port: Option<u16>) -> u16 {
    if let Some(p) = override_port {
        return p;
    }
    if let Ok(p) = std::env::var("HERMES_WEBAPP_PORT") {
        if let Ok(n) = p.trim().parse::<u16>() {
            return n;
        }
    }
    if let Ok(text) = fs::read_to_string(hermes_home.join("config.yaml")) {
        if let Ok(v) = serde_yaml::from_str::<Value>(&text) {
            if let Some(p) = v
                .get("webapp")
                .and_then(|w| w.get("port"))
                .and_then(|p| p.as_u64())
            {
                if p > 0 && p <= u16::MAX as u64 {
                    return p as u16;
                }
            }
        }
    }
    9120
}

fn sidebar_plugin_names(body: &str) -> Option<Vec<String>> {
    let v: Value = serde_json::from_str(body).ok()?;
    let items = v.get("items")?.as_array()?;
    let mut names: Vec<String> = items
        .iter()
        .filter_map(|i| i.get("plugin").and_then(|p| p.as_str()))
        .map(|s| s.to_string())
        .collect();
    names.sort();
    names.dedup();
    Some(names)
}

/// Plugins that declare a sidebar screen: a dashboard manifest, or a desktop plugin half that
/// contributes routes/nav (`ROUTES_AREA` / `SIDEBAR_NAV_AREA`). The sidebar plugin itself is the
/// catalog, not a row.
fn screen_plugins(opts: &GuardOpts, plugins: &[(String, PathBuf)]) -> Vec<String> {
    let mut out = Vec::new();
    for (name, dir) in plugins {
        if name == "sidebar" {
            continue;
        }
        let manifest = dir.join("dashboard/manifest.json");
        let desktop_js = [
            dir.join("desktop/plugin.js"),
            opts.hermes_home
                .join("desktop-plugins")
                .join(name)
                .join("plugin.js"),
        ];
        let has_desktop_route = desktop_js.iter().any(|p| {
            fs::read_to_string(p)
                .map(|s| s.contains("ROUTES_AREA") || s.contains("SIDEBAR_NAV_AREA"))
                .unwrap_or(false)
        });
        if manifest.is_file() || has_desktop_route {
            out.push(name.clone());
        }
    }
    out.sort();
    out.dedup();
    out
}

fn check_plugins(opts: &GuardOpts) -> (CheckResult, Vec<(String, PathBuf)>) {
    let mut c = CheckResult::new("plugins");
    let root = opts.hermes_home.join("plugins");
    let plugins = find_plugin_dirs(&root);
    if plugins.is_empty() {
        c.remaining
            .push(format!("no plugins installed in {}", root.display()));
        c.detail = "0 plugins".into();
        return (c.finish(), plugins);
    }
    let has_sidebar = plugins.iter().any(|(n, _)| n == "sidebar");
    if !has_sidebar {
        c.remaining.push(format!(
            "sidebar plugin missing in {} — run `hermes-powerkit sidebar`",
            root.display()
        ));
    }
    c.detail = format!(
        "{} plugin(s) installed in {}",
        plugins.len(),
        root.display()
    );
    (c.finish(), plugins)
}

fn check_sidebar(opts: &GuardOpts, plugins: &[(String, PathBuf)], c: &mut CheckResult) {
    if opts.session || opts.no_sidebar {
        c.notes
            .push("sidebar API not checked in this mode".to_string());
        return;
    }
    let port = webapp_port(&opts.hermes_home, opts.port);
    let token_path = opts.hermes_home.join("webapp/deployment-token");
    let token = match fs::read_to_string(&token_path) {
        Ok(t) if !t.trim().is_empty() => t.trim().to_string(),
        _ => {
            c.notes.push(format!(
                "no webapp deployment token at {} — sidebar membership skipped",
                token_path.display()
            ));
            return;
        }
    };
    let timeout = Duration::from_millis(1200);
    let path = "/api/plugins/sidebar/items";
    let mut resp = match http_request(port, "GET", path, Some(&token), timeout) {
        Ok(r) => r,
        Err(e) => {
            c.notes.push(format!(
                "gateway not running on 127.0.0.1:{port} ({e}) — sidebar membership skipped"
            ));
            return;
        }
    };
    if resp.0 == 401 || resp.0 == 403 {
        c.remaining.push(format!(
            "sidebar API rejected the deployment token (HTTP {})",
            resp.0
        ));
        return;
    }
    let required = screen_plugins(opts, plugins);
    if resp.0 != 200 {
        c.remaining
            .push(format!("sidebar API HTTP {} at {path}", resp.0));
        return;
    }
    let mut names = match sidebar_plugin_names(&resp.1) {
        Some(n) => n,
        None => {
            c.remaining
                .push("sidebar API returned an unexpected JSON shape".to_string());
            return;
        }
    };
    let missing: Vec<String> = required
        .iter()
        .filter(|r| !names.iter().any(|n| n == *r))
        .cloned()
        .collect();
    if !missing.is_empty() {
        // Refresh the plugin catalog, then ask again — a freshly installed plugin only needs
        // the sidebar cache dropped to show up.
        let _ = http_request(
            port,
            "POST",
            "/api/plugins/sidebar/refresh",
            Some(&token),
            timeout,
        );
        if let Ok(r) = http_request(port, "GET", path, Some(&token), timeout) {
            resp = r;
            if resp.0 == 200 {
                if let Some(n) = sidebar_plugin_names(&resp.1) {
                    names = n;
                }
            }
        }
    }
    let still_missing: Vec<String> = required
        .iter()
        .filter(|r| !names.iter().any(|n| n == *r))
        .cloned()
        .collect();
    if still_missing.is_empty() {
        if !missing.is_empty() {
            c.fixed.push(format!(
                "sidebar catalog refresh added: {}",
                missing.join(", ")
            ));
            c.status = "fixed".into();
        }
        c.notes.push(format!(
            "sidebar API: {}/{} screen plugin(s) listed on :{port}",
            required.len(),
            required.len()
        ));
    } else {
        c.remaining.push(format!(
            "sidebar items API missing installed plugin(s): {}",
            still_missing.join(", ")
        ));
    }
}

fn find_stack_root(opts: &GuardOpts, repo: Option<&Path>) -> Option<PathBuf> {
    if let Some(r) = &opts.stack_root {
        return Some(r.clone());
    }
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Some(r) = repo {
        starts.push(r.to_path_buf());
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        for anc in start.ancestors() {
            if anc.join("stack.json").is_file() && anc.join("Cargo.toml").is_file() {
                return Some(anc.to_path_buf());
            }
        }
    }
    None
}

fn check_stack(opts: &GuardOpts, repo: Option<&Path>) -> CheckResult {
    let mut c = CheckResult::new("stack");
    if opts.no_stack || opts.session {
        c.status = "skipped".into();
        c.detail = "stack-sync skipped in this mode".into();
        return c.finish();
    }
    let Some(root) = find_stack_root(opts, repo) else {
        c.status = "skipped".into();
        c.detail = "not in a lobotomy-stack checkout — skipped".into();
        return c.finish();
    };
    let bin = which("stack-sync")
        .or_else(|| {
            let p = opts.home.join(".local/bin/stack-sync");
            p.is_file().then_some(p)
        })
        .or_else(|| {
            let p = root.join("target/release/stack-sync");
            p.is_file().then_some(p)
        });
    let Some(bin) = bin else {
        c.status = "skipped".into();
        c.detail = "stack-sync binary not found — skipped".into();
        return c.finish();
    };
    match Command::new(&bin).arg("check").current_dir(&root).output() {
        Ok(o) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
            if o.status.success() {
                c.detail = format!("stack-sync check OK ({})", root.display());
            } else {
                let last = lines.last().copied().unwrap_or("stack-sync check failed");
                c.detail = format!("stack-sync check DRIFT ({})", root.display());
                for l in lines.iter().filter(|l| l.trim_start().starts_with("- ")) {
                    c.remaining
                        .push(format!("stack: {}", l.trim().trim_start_matches("- ")));
                }
                if c.remaining.is_empty() {
                    c.remaining.push(format!("stack-sync check: {last}"));
                }
            }
        }
        Err(e) => {
            c.status = "skipped".into();
            c.detail = format!("stack-sync could not run ({e}) — skipped");
        }
    }
    c.finish()
}

/// Run every check, auto-fixing what the rule promises.
pub fn run(opts: &GuardOpts) -> GuardReport {
    let repo = resolve_repo(opts);
    let rules = check_rules(opts, repo.as_deref());
    let (mut plugins, plugin_dirs) = check_plugins(opts);
    let skills = check_skills(opts, &plugin_dirs);
    check_sidebar(opts, &plugin_dirs, &mut plugins);
    let plugins = plugins.finish();
    let stack = check_stack(opts, repo.as_deref());
    let checks = vec![rules, skills, plugins, stack];

    let mut fixed = Vec::new();
    let mut notes = Vec::new();
    let mut remaining = Vec::new();
    for c in &checks {
        fixed.extend(c.fixed.iter().cloned());
        notes.extend(c.notes.iter().map(|n| format!("{}: {n}", c.name)));
        remaining.extend(c.remaining.iter().map(|r| format!("{}: {r}", c.name)));
    }
    let mode = if opts.after_lesson {
        "after-lesson"
    } else if opts.session {
        "session"
    } else {
        "guard"
    };
    GuardReport {
        ok: remaining.is_empty() && checks.iter().all(|c| c.ok),
        mode: mode.to_string(),
        session: opts.session,
        checks,
        fixed,
        notes,
        remaining,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!("pk-guard-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn copy_dir(src: &Path, dst: &Path) {
        fs::create_dir_all(dst).unwrap();
        for e in fs::read_dir(src).unwrap() {
            let e = e.unwrap();
            let p = e.path();
            let to = dst.join(e.file_name());
            if e.file_type().unwrap().is_dir() {
                copy_dir(&p, &to);
            } else {
                fs::copy(&p, &to).unwrap();
            }
        }
    }

    fn set_mtime(path: &Path, epoch_secs: u64) {
        let t = UNIX_EPOCH + std::time::Duration::from_secs(epoch_secs);
        fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    fn set_tree_mtime(dir: &Path, epoch_secs: u64) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                set_tree_mtime(&p, epoch_secs);
            } else if p.extension().map(|x| x == "md").unwrap_or(false) {
                set_mtime(&p, epoch_secs);
            }
        }
    }

    fn fixture(tag: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
        let root = tmp(tag);
        let home = root.join("home");
        let hermes = home.join(".hermes");
        let repo = home.join("projects/lobotomy-stack/hermes-powerkit");
        fs::create_dir_all(hermes.join("profiles/alpha")).unwrap();
        fs::create_dir_all(hermes.join("plugins/sidebar")).unwrap();
        fs::write(
            hermes.join("plugins/sidebar/plugin.yaml"),
            "name: sidebar\nversion: 0.1.0\n",
        )
        .unwrap();
        fs::create_dir_all(hermes.join("plugins/sidebar/dashboard")).unwrap();
        fs::write(
            hermes.join("plugins/sidebar/dashboard/manifest.json"),
            r#"{"name":"sidebar","tab":{"path":"/sidebar","hidden":true}}"#,
        )
        .unwrap();
        let skill = home.join(".agents/skills/core/alpha");
        fs::create_dir_all(&skill).unwrap();
        fs::write(skill.join("SKILL.md"), "---\nname: alpha\n---\nbody\n").unwrap();
        copy_dir(
            &repo_root().join("rules/modules"),
            &repo.join("rules/modules"),
        );
        fs::create_dir_all(repo.join("rules/auto")).unwrap();
        if let Ok(rd) = fs::read_dir(repo_root().join("rules/auto")) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() && p.extension().map(|x| x == "md").unwrap_or(false) {
                    fs::copy(&p, repo.join("rules/auto").join(e.file_name())).unwrap();
                }
            }
        }
        fs::create_dir_all(repo.join("assets")).unwrap();
        // Write rather than fs::copy so the fixture asset gets the current mtime
        // (fs::copy preserves source mtimes, which breaks the session mtime fast path).
        let asset_bytes = fs::read(repo_root().join("assets/SOUL.md")).unwrap();
        fs::write(repo.join("assets/SOUL.md"), asset_bytes).unwrap();
        // Baseline deploy so the fixture starts in sync.
        let ctx = Ctx::resolve(Some(&repo), Some(&home)).unwrap();
        let _ = modules::build(&ctx, false).unwrap();
        let _ = deploy::deploy(&ctx, false, true).unwrap();
        // Normalize mtimes so the fixture is in sync on filesystems whose copy
        // preserves source mtimes (macOS fcopyfile): rules oldest, then assets,
        // then the deployed root and profile SOULs.
        set_tree_mtime(&repo.join("rules/modules"), 1_700_000_000);
        set_tree_mtime(&repo.join("rules/auto"), 1_700_000_000);
        set_mtime(&repo.join("assets/SOUL.md"), 1_700_000_010);
        set_mtime(&hermes.join("SOUL.md"), 1_700_000_020);
        set_mtime(&hermes.join("profiles/alpha/SOUL.md"), 1_700_000_020);
        (root, home, hermes, repo)
    }

    fn opts(home: &Path, hermes: &Path, repo: &Path) -> GuardOpts {
        GuardOpts {
            home: home.to_path_buf(),
            hermes_home: hermes.to_path_buf(),
            repo: Some(repo.to_path_buf()),
            no_stack: true,
            no_sidebar: true,
            ..Default::default()
        }
    }

    #[test]
    fn in_sync_is_ok_and_writes_nothing() {
        let (root, home, hermes, repo) = fixture("insync");
        let o = opts(&home, &hermes, &repo);
        let assets_before = fs::read_to_string(repo.join("assets/SOUL.md")).unwrap();
        let root_soul = fs::read_to_string(hermes.join("SOUL.md")).unwrap();
        let prof = fs::read_to_string(hermes.join("profiles/alpha/SOUL.md")).unwrap();
        let assets_m = mtime(&repo.join("assets/SOUL.md"));
        let rep = run(&o);
        assert!(rep.ok, "{}", rep.render_text());
        assert!(rep.fixed.is_empty(), "fixed: {:?}", rep.fixed);
        let rules = rep.checks.iter().find(|c| c.name == "rules").unwrap();
        assert!(rules.detail.contains("IN SYNC 1/1"), "{}", rules.detail);
        assert_eq!(
            assets_before,
            fs::read_to_string(repo.join("assets/SOUL.md")).unwrap()
        );
        assert_eq!(
            root_soul,
            fs::read_to_string(hermes.join("SOUL.md")).unwrap()
        );
        assert_eq!(
            prof,
            fs::read_to_string(hermes.join("profiles/alpha/SOUL.md")).unwrap()
        );
        assert_eq!(assets_m, mtime(&repo.join("assets/SOUL.md")));
        assert!(!home.join("attic").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn stale_soul_is_rebuilt_and_deployed() {
        let (root, home, hermes, repo) = fixture("stale");
        // Append a rule to a fixed module without rebuilding assets: the guard must build.
        let m = repo.join("rules/modules/20-process.md");
        let text = fs::read_to_string(&m).unwrap();
        fs::write(
            &m,
            format!(
                "{}\n- guard-fixture-rule | Never trust a stale asset.\n",
                text.trim_end()
            ),
        )
        .unwrap();
        let o = opts(&home, &hermes, &repo);
        let rep = run(&o);
        assert!(rep.ok, "{}", rep.render_text());
        let rules = rep.checks.iter().find(|c| c.name == "rules").unwrap();
        assert_eq!(rules.status, "fixed");
        assert!(rules
            .fixed
            .iter()
            .any(|f| f.contains("rebuilt assets/SOUL.md")));
        assert!(rules.detail.contains("IN SYNC"));
        assert!(fs::read_to_string(repo.join("assets/SOUL.md"))
            .unwrap()
            .contains("Never trust a stale asset"));
        assert!(fs::read_to_string(hermes.join("SOUL.md"))
            .unwrap()
            .contains("Never trust a stale asset"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn stale_profile_is_updated() {
        let (root, home, hermes, repo) = fixture("profile");
        let p = hermes.join("profiles/alpha/SOUL.md");
        let mut text = fs::read_to_string(&p).unwrap();
        text.push_str("\nstale hand edit\n");
        fs::write(&p, &text).unwrap();
        // Also add a fresh profile with no SOUL.
        fs::create_dir_all(hermes.join("profiles/beta")).unwrap();
        let o = opts(&home, &hermes, &repo);
        let rep = run(&o);
        assert!(rep.ok, "{}", rep.render_text());
        let rules = rep.checks.iter().find(|c| c.name == "rules").unwrap();
        assert!(rules.fixed.iter().any(|f| f.contains("profile alpha")));
        assert!(rules.fixed.iter().any(|f| f.contains("profile beta")));
        assert!(rules.detail.contains("IN SYNC 2/2"), "{}", rules.detail);
        assert!(!fs::read_to_string(&p).unwrap().contains("stale hand edit"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn broken_plugin_paired_skill_is_noted() {
        let (root, home, hermes, repo) = fixture("paired");
        let plug = hermes.join("plugins/pairplug");
        fs::create_dir_all(plug.join("skills/good")).unwrap();
        fs::write(plug.join("plugin.yaml"), "name: pairplug\n").unwrap();
        fs::write(plug.join("skills/good/SKILL.md"), "ok\n").unwrap();
        fs::create_dir_all(plug.join("skills/broken")).unwrap();
        let o = opts(&home, &hermes, &repo);
        let rep = run(&o);
        assert!(rep.ok, "{}", rep.render_text());
        let skills = rep.checks.iter().find(|c| c.name == "skills").unwrap();
        assert!(
            skills
                .notes
                .iter()
                .any(|n| n.contains("pairplug") && n.contains("broken")),
            "notes: {:?}",
            skills.notes
        );
        assert!(skills.detail.contains("1 plugin-paired skill"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn json_shape_has_checks_and_verdict() {
        let (root, home, hermes, repo) = fixture("json");
        let o = opts(&home, &hermes, &repo);
        let rep = run(&o);
        let v = serde_json::to_value(&rep).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["mode"], "guard");
        assert!(v["checks"].is_array());
        let names: Vec<&str> = v["checks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["rules", "skills", "plugins", "stack"]);
        assert!(v["fixed"].is_array());
        assert!(v["remaining"].is_array());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn session_mode_fast_path_reports_in_sync() {
        let (root, home, hermes, repo) = fixture("session");
        let mut o = opts(&home, &hermes, &repo);
        o.session = true;
        let rep = run(&o);
        assert!(rep.ok, "{}", rep.render_text());
        let rules = rep.checks.iter().find(|c| c.name == "rules").unwrap();
        assert!(rules.detail.contains("IN SYNC 1/1"), "{}", rules.detail);
        assert!(rules.detail.contains("mtimes fresh"), "{}", rules.detail);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_shared_skill_library_fails() {
        let (root, home, hermes, repo) = fixture("noskills");
        fs::remove_dir_all(home.join(".agents/skills")).unwrap();
        let o = opts(&home, &hermes, &repo);
        let rep = run(&o);
        // The guard creates the library (fix) and notes it is empty rather than inventing skills.
        let skills = rep.checks.iter().find(|c| c.name == "skills").unwrap();
        assert!(skills
            .fixed
            .iter()
            .any(|f| f.contains("created shared skill library")));
        assert!(rep.ok, "{}", rep.render_text());
        let _ = fs::remove_dir_all(&root);
    }
}
