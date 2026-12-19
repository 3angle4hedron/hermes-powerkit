//! `hermes-powerkit app-doctor`: a doctor for the running Hermes app.
//!
//! `doctor` checks the install (tools, config, files). This checks the live app: the gateway
//! answers, group chats exist and members reply, plugins load, and every seat really runs on the
//! provider it names. Seat probes are the point of `--live`: `hermes auth status` says "logged in"
//! for a Nous account with no credits, and Hermes silently falls back to another provider when a
//! seat's own auth fails, so the only honest test is to ask each profile and read what answered.
//! Parsers are pure so the silent-failure cases are pinned by tests on real captured output.
use crate::util::{hermes_home, sh, Step};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const GATEWAY: &str = "127.0.0.1:9120";
/// A seat probe is one tiny prompt; 120 s covers a cold ACP spawn (`agy acp` measured ~10 s).
const PROBE_TIMEOUT: Duration = Duration::from_secs(120);
/// Recent log window for plugin failures: the log keeps a week of boots, so counting the whole
/// file reports plugins that were fixed long ago (basic/fal showed 48 stale failures each).
const LOG_TAIL_LINES: usize = 500;

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The seat answered with the token on its own provider.
    Ok,
    /// The seat answered, but only after Hermes switched to a fallback provider.
    FellBack(String),
    /// The command ran but the token never came back.
    NoReply(String),
    /// Hermes reported it could not reach a model at all.
    Error(String),
}

/// Classify one `hermes chat -Q` probe. `Normalized model` lines are cosmetic and must not count
/// as a fallback; `Primary auth failed — switching to fallback` must.
pub fn classify_probe(output: &str, token: &str) -> Verdict {
    let flat = |s: &str| s.replace('\r', "");
    let text = flat(output);
    if let Some(line) = text.lines().find(|l| {
        l.contains("switching to fallback")
            || l.contains("using fallback")
            || l.contains("Primary auth failed")
    }) {
        let to = line
            .split("fallback:")
            .nth(1)
            .unwrap_or(line)
            .trim()
            .to_string();
        return Verdict::FellBack(to);
    }
    if text.contains("couldn't start the model connection") || text.contains("Gateway disconnected")
    {
        let first = text
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim();
        return Verdict::Error(first.chars().take(120).collect());
    }
    if text.contains(token) {
        Verdict::Ok
    } else {
        let first = text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty() && !l.starts_with("session_id"))
            .unwrap_or("");
        Verdict::NoReply(first.trim().chars().take(120).collect())
    }
}

/// `{"ok":true,"version":"1.0.7",...}` -> Some("1.0.7") only when ok is true.
pub fn parse_health(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body.trim()).ok()?;
    if v["ok"].as_bool()? {
        Some(
            v["displayVersion"]
                .as_str()
                .or_else(|| v["version"].as_str())?
                .to_string(),
        )
    } else {
        None
    }
}

/// Distinct plugin names that failed to load in `tail`, each with its reason.
pub fn plugin_load_failures(tail: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in tail.lines() {
        let Some(rest) = line.split("Failed to load plugin '").nth(1) else {
            continue;
        };
        let Some((name, reason)) = rest.split_once("': ") else {
            continue;
        };
        if !out.iter().any(|(n, _)| n == name) {
            out.push((name.to_string(), reason.trim().chars().take(100).collect()));
        }
    }
    out
}

fn http_get(addr: &str, path: &str) -> Result<String, String> {
    let sock: SocketAddr = addr
        .parse()
        .map_err(|e| format!("bad address {addr}: {e}"))?;
    let mut s = TcpStream::connect_timeout(&sock, Duration::from_secs(3))
        .map_err(|e| format!("connect {addr}: {e}"))?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    s.write_all(format!("GET {path} HTTP/1.0\r\nHost: {addr}\r\n\r\n").as_bytes())
        .map_err(|e| e.to_string())?;
    let mut raw = String::new();
    s.read_to_string(&mut raw)
        .map_err(|e| format!("read: {e}"))?;
    raw.split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .ok_or_else(|| "no HTTP body".to_string())
}

fn gateway_step() -> Step {
    match http_get(GATEWAY, "/api/health") {
        Ok(body) => match parse_health(&body) {
            Some(v) => Step::new(
                "app:gateway",
                true,
                format!("answering on {GATEWAY}, Hermes {v}"),
            ),
            None => Step::new(
                "app:gateway",
                false,
                format!(
                    "{GATEWAY} answered but not ok: {}",
                    body.trim().chars().take(100).collect::<String>()
                ),
            ),
        },
        Err(e) => Step::new(
            "app:gateway",
            false,
            format!("{e} — run `hermes gateway restart`"),
        ),
    }
}

fn group_chat_step(hh: &Path) -> Step {
    let db = hh.join("state.db");
    let conn = match rusqlite::Connection::open_with_flags(
        &db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    ) {
        Ok(c) => c,
        Err(e) => {
            return Step::new(
                "app:group-chat",
                false,
                format!("cannot open {}: {e}", db.display()),
            )
        }
    };
    let rooms: Result<Vec<(String, String)>, rusqlite::Error> = conn
        .prepare("select room_id, name from hosted_rooms where disbanded_at is null")
        .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect());
    let rooms = match rooms {
        Ok(r) => r,
        Err(e) => {
            return Step::new(
                "app:group-chat",
                false,
                format!("hosted_rooms unreadable: {e}"),
            )
        }
    };
    if rooms.is_empty() {
        return Step::new(
            "app:group-chat",
            false,
            "no live group chat — create one in Chats",
        );
    }
    let mut silent = Vec::new();
    let mut parts = Vec::new();
    for (id, name) in &rooms {
        let n: i64 = conn
            .query_row("select count(*) from hosted_room_events where room_id=?1 and kind='message.member'", [id], |r| r.get(0))
            .unwrap_or(0);
        if n == 0 {
            silent.push(name.clone());
        }
        parts.push(format!(
            "{name}: {n} member repl{}",
            if n == 1 { "y" } else { "ies" }
        ));
    }
    let ok = silent.is_empty();
    let note = if ok {
        String::new()
    } else {
        format!(" — no member has ever answered in: {}", silent.join(", "))
    };
    Step::new("app:group-chat", ok, format!("{}{note}", parts.join("; ")))
}

fn plugin_step(hh: &Path) -> Step {
    let log = hh.join("logs/errors.log");
    let tail = std::fs::read_to_string(&log)
        .map(|t| {
            let lines: Vec<&str> = t.lines().collect();
            lines[lines.len().saturating_sub(LOG_TAIL_LINES)..].join("\n")
        })
        .unwrap_or_default();
    let fails = plugin_load_failures(&tail);
    let (_, listing) = sh("hermes", &["plugins", "list", "--json"]);
    let (enabled, total) =
        serde_json::from_str::<Vec<serde_json::Value>>(listing.trim_start_matches(|c| c != '['))
            .map(|v| {
                (
                    v.iter().filter(|p| p["status"] == "enabled").count(),
                    v.len(),
                )
            })
            .unwrap_or((0, 0));
    if fails.is_empty() {
        Step::new("app:plugins", total > 0, format!("{enabled}/{total} enabled, no load failures in the last {LOG_TAIL_LINES} log lines"))
    } else {
        let list: Vec<String> = fails.iter().map(|(n, r)| format!("{n} ({r})")).collect();
        Step::new(
            "app:plugins",
            false,
            format!(
                "{enabled}/{total} enabled; failing to load: {}",
                list.join(", ")
            ),
        )
    }
}

/// Run `hermes -p <profile> chat -Q -q …` with a hard timeout; returns combined output.
fn probe_profile(profile: &str, token: &str) -> Result<String, String> {
    let mut child = Command::new("hermes")
        .args([
            "-p",
            profile,
            "chat",
            "-Q",
            "-q",
            &format!("Reply with exactly: {token}"),
        ])
        .current_dir("/tmp")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("hermes: {e}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > PROBE_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("no answer in {}s", PROBE_TIMEOUT.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let o = child.wait_with_output().map_err(|e| e.to_string())?;
    Ok(format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    ))
}

/// Profiles whose config names a provider, with that provider, from `<home>/profiles/*/config.yaml`.
fn seats(hh: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(hh.join("profiles")) else {
        return out;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        // Only the private guild seats are paid subscriptions worth a live probe.
        if !name.starts_with("guild-") {
            continue;
        }
        let provider = std::fs::read_to_string(e.path().join("config.yaml"))
            .ok()
            .and_then(|t| serde_yaml::from_str::<serde_yaml::Value>(&t).ok())
            .and_then(|v| v["model"]["provider"].as_str().map(str::to_string))
            .unwrap_or_default();
        out.push((name, provider));
    }
    out.sort();
    out
}

fn seat_steps(hh: &Path) -> Vec<Step> {
    let list = seats(hh);
    std::thread::scope(|sc| {
        let handles: Vec<_> = list
            .iter()
            .map(|(profile, provider)| {
                sc.spawn(move || {
                    let token = format!("DOCTOR-{}-OK", profile.to_uppercase());
                    let name = format!("seat:{profile}");
                    let detail_head = format!("{profile} on {provider}");
                    match probe_profile(profile, &token) {
                        Err(e) => Step::new(&name, false, format!("{detail_head}: {e}")),
                        Ok(out) => match classify_probe(&out, &token) {
                            Verdict::Ok => Step::new(
                                &name,
                                true,
                                format!("{detail_head}: answered on its own seat"),
                            ),
                            Verdict::FellBack(to) => Step::new(
                                &name,
                                false,
                                format!("{detail_head}: auth failed, silently fell back to {to}"),
                            ),
                            Verdict::NoReply(l) => {
                                Step::new(&name, false, format!("{detail_head}: no answer ({l})"))
                            }
                            Verdict::Error(l) => {
                                Step::new(&name, false, format!("{detail_head}: {l}"))
                            }
                        },
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Step::new("seat:?", false, "probe thread panicked"))
            })
            .collect()
    })
}

pub fn run(live: bool) -> Vec<Step> {
    let hh = hermes_home();
    let mut steps = vec![gateway_step(), group_chat_step(&hh), plugin_step(&hh)];
    if live {
        steps.extend(seat_steps(&hh));
    } else {
        steps.push(Step::new(
            "seat:probes",
            true,
            "skipped — add --live to ask every guild seat which provider answers",
        ));
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    // Real output captured 2026-12-18 from `hermes -p guild-builder chat -Q`.
    const FALLBACK: &str = "⚠️  Primary auth failed — switching to fallback: openrouter / openai/gpt-6.2-sol\r\nSEAT-builder-OK\nsession_id: local-1";
    const NORMALIZED: &str = "⚠️  Normalized model 'sonnet' to 'claude-sonnet-5-5' for claude-direct.\nCLAUDE-OK\nsession_id: local-2";
    const NO_MODEL: &str = "Hermes couldn't start the model connection: Hermes is taking too long to answer;\nit may be busy";
    const TRUNCATED: &str = "The prompt arrived truncated (<truncated 85058 bytes>) mid-way through the list\nsession_id: local-3";

    #[test]
    fn answered_on_own_seat_is_ok_even_with_a_cosmetic_model_note() {
        assert_eq!(classify_probe(NORMALIZED, "CLAUDE-OK"), Verdict::Ok);
    }

    #[test]
    fn silent_fallback_is_a_failure_even_though_the_token_came_back() {
        // The token is present in FALLBACK; a doctor that only looked for it would report green.
        assert!(FALLBACK.contains("SEAT-builder-OK"));
        assert_eq!(
            classify_probe(FALLBACK, "SEAT-builder-OK"),
            Verdict::FellBack("openrouter / openai/gpt-6.2-sol".to_string())
        );
    }

    #[test]
    fn unreachable_model_and_missing_token_are_distinct_failures() {
        assert!(matches!(classify_probe(NO_MODEL, "X"), Verdict::Error(_)));
        assert!(matches!(
            classify_probe(TRUNCATED, "GEMINI-OK"),
            Verdict::NoReply(_)
        ));
    }

    #[test]
    fn health_requires_ok_true() {
        let good =
            r#"{"ok":true,"version":"1.0.7","displayVersion":"1.0.7+17","auth_required":false}"#;
        assert_eq!(parse_health(good).as_deref(), Some("1.0.7+17"));
        assert_eq!(parse_health(r#"{"ok":false,"version":"1.0.7"}"#), None);
        assert_eq!(parse_health("<html>502</html>"), None);
    }

    #[test]
    fn plugin_failures_are_deduped_by_name_and_keep_the_reason() {
        let tail = "2026-12-18 21:55:50,006 WARNING hermes_cli.plugins: Failed to load plugin 'hermes-crm': No module named 'sqlalchemy'\n\
                    2026-12-18 21:56:50,006 WARNING hermes_cli.plugins: Failed to load plugin 'hermes-crm': No module named 'sqlalchemy'\n\
                    2026-12-18 21:57:00,000 INFO something else";
        let f = plugin_load_failures(tail);
        assert_eq!(
            f,
            vec![(
                "hermes-crm".to_string(),
                "No module named 'sqlalchemy'".to_string()
            )]
        );
        assert!(plugin_load_failures("all quiet").is_empty());
    }

    #[test]
    fn seats_reads_only_guild_profiles_and_their_provider() {
        let dir = std::env::temp_dir().join(format!("appdoc-{}", std::process::id()));
        for (n, p) in [("guild-chair", "claude-direct"), ("eni", "openrouter")] {
            let d = dir.join("profiles").join(n);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(
                d.join("config.yaml"),
                format!("model:\n  default: x\n  provider: {p}\n"),
            )
            .unwrap();
        }
        assert_eq!(
            seats(&dir),
            vec![("guild-chair".to_string(), "claude-direct".to_string())]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
