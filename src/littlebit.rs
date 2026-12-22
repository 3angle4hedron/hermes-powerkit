//! LittleBit compound packs and multi-seat tiny-model runtime.
//!
//! Thin, timeout-bounded wrappers around `littlebit compound …` and `littlebit multi …`
//! commands. All argv lists are built here (never taken from a shell string), output is parsed
//! as JSON where the LittleBit CLI emits JSON, and a missing `littlebit` binary produces a
//! clear error instead of a panic.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::util::{home, which, Step};

pub const STATUS_TIMEOUT: Duration = Duration::from_secs(20);
pub const BUILD_TIMEOUT: Duration = Duration::from_secs(120);
pub const SEATS_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct CompoundEntry {
    #[serde(default)]
    pub pack_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub source_count: u64,
    #[serde(default)]
    pub skill_count: u64,
    #[serde(default)]
    pub example_count: u64,
    #[serde(default)]
    pub review_status: String,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct CompoundList {
    #[serde(default)]
    pub compounds: Vec<CompoundEntry>,
    #[serde(default)]
    pub packs_dir: String,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct SeatEntry {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub pid: Option<i64>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub up: bool,
    #[serde(default)]
    pub status: String,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct MultiStatus {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub state_file: String,
    #[serde(default)]
    pub seats: Vec<SeatEntry>,
    #[serde(default)]
    pub count: usize,
    #[serde(default)]
    pub up_count: usize,
}

/// Combined best-effort snapshot used by `tiny status`, `verify-models`, doctor and the GUI.
#[derive(Default, Clone, Debug, Serialize)]
pub struct TinyStatus {
    pub littlebit: bool,
    pub compounds: Vec<CompoundEntry>,
    pub packs_dir: String,
    pub seats: Vec<SeatEntry>,
    pub state_file: String,
    pub count: usize,
    pub up_count: usize,
    pub packs_ok: bool,
    pub packs_count: usize,
    pub errors: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ProcOut {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

impl ProcOut {
    pub fn combined(&self) -> String {
        let mut s = self.stdout.trim().to_string();
        let e = self.stderr.trim();
        if !e.is_empty() {
            if !s.is_empty() {
                s.push('\n');
            }
            s.push_str(e);
        }
        s
    }

    pub fn last_line(&self) -> String {
        let c = self.combined();
        c.lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim()
            .to_string()
    }
}

/// Resolve the `littlebit` binary on PATH or at `~/.local/bin/littlebit`.
pub fn littlebit_bin() -> Option<PathBuf> {
    which("littlebit").or_else(|| {
        let p = home().join(".local/bin/littlebit");
        p.is_file().then_some(p)
    })
}

fn missing_littlebit() -> String {
    "littlebit binary not found (install littlebit-hermes-rs or run stack-install.sh)".to_string()
}

/// Run a program with argv, capturing stdout/stderr and enforcing a wall-clock timeout.
pub fn run_proc(program: &Path, args: &[String], timeout: Duration) -> Result<ProcOut, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {e}", program.display()))?;
    let mut out_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "stdout pipe unavailable".to_string())?;
    let mut err_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "stderr pipe unavailable".to_string())?;
    let out_thread = thread::spawn(move || {
        let mut b = Vec::new();
        let _ = out_pipe.read_to_end(&mut b);
        b
    });
    let err_thread = thread::spawn(move || {
        let mut b = Vec::new();
        let _ = err_pipe.read_to_end(&mut b);
        b
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Ok(st),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(format!(
                        "{} {:?} timed out after {}s",
                        program.display(),
                        args,
                        timeout.as_secs()
                    ));
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = child.kill();
                break Err(format!("wait failed: {e}"));
            }
        }
    };
    let so = out_thread.join().unwrap_or_default();
    let se = err_thread.join().unwrap_or_default();
    let st = status?;
    Ok(ProcOut {
        ok: st.success(),
        stdout: String::from_utf8_lossy(&so).into_owned(),
        stderr: String::from_utf8_lossy(&se).into_owned(),
    })
}

pub fn run_littlebit(args: &[String], timeout: Duration) -> Result<ProcOut, String> {
    let bin = littlebit_bin().ok_or_else(missing_littlebit)?;
    run_proc(&bin, args, timeout)
}

pub fn parse_compound_list_json(text: &str) -> Result<CompoundList, String> {
    serde_json::from_str::<CompoundList>(text.trim())
        .map_err(|e| format!("littlebit compound list output is not JSON: {e}"))
}

pub fn parse_multi_status_json(text: &str) -> Result<MultiStatus, String> {
    serde_json::from_str::<MultiStatus>(text.trim())
        .map_err(|e| format!("littlebit multi status output is not JSON: {e}"))
}

fn with_root(mut sub: Vec<String>) -> Vec<String> {
    let mut args = vec![
        "--root".to_string(),
        crate::littlebit_packs::default_root()
            .to_string_lossy()
            .to_string(),
    ];
    args.append(&mut sub);
    args
}

pub fn compound_list() -> Result<CompoundList, String> {
    let args = vec![
        "--root".to_string(),
        crate::littlebit_packs::default_root()
            .to_string_lossy()
            .to_string(),
        "compound".to_string(),
        "list".to_string(),
        "--json".to_string(),
    ];
    let out = run_littlebit(&args, STATUS_TIMEOUT)?;
    if !out.ok {
        return Err(format!(
            "littlebit compound list failed: {}",
            out.last_line()
        ));
    }
    parse_compound_list_json(&out.stdout)
}

pub fn multi_status() -> Result<MultiStatus, String> {
    let args = vec![
        "--root".to_string(),
        crate::littlebit_packs::default_root()
            .to_string_lossy()
            .to_string(),
        "multi".to_string(),
        "status".to_string(),
        "--json".to_string(),
    ];
    let out = run_littlebit(&args, STATUS_TIMEOUT)?;
    if !out.ok {
        return Err(format!(
            "littlebit multi status failed: {}",
            out.last_line()
        ));
    }
    parse_multi_status_json(&out.stdout)
}

/// `littlebit packs verify` prints JSON without a `--json` flag.
pub fn packs_verify() -> Result<crate::littlebit_packs::VerifyReportJson, String> {
    let args = vec![
        "--root".to_string(),
        crate::littlebit_packs::default_root()
            .to_string_lossy()
            .to_string(),
        "packs".to_string(),
        "verify".to_string(),
    ];
    let out = run_littlebit(&args, STATUS_TIMEOUT)?;
    crate::littlebit_packs::parse_verify_json(&out.stdout).map_err(|e| {
        if out.ok {
            e
        } else {
            format!("littlebit packs verify failed: {}", out.last_line())
        }
    })
}

/// Collect compound packs, seats and pack verification best-effort. Failures are recorded in
/// `errors`; a missing binary is reported as `littlebit: false`.
pub fn collect_status() -> TinyStatus {
    let mut st = TinyStatus::default();
    if littlebit_bin().is_none() {
        st.errors.push(missing_littlebit());
        return st;
    }
    st.littlebit = true;
    match compound_list() {
        Ok(list) => {
            st.compounds = list.compounds;
            st.packs_dir = list.packs_dir;
        }
        Err(e) => st.errors.push(e),
    }
    match multi_status() {
        Ok(ms) => {
            st.seats = ms.seats;
            st.state_file = ms.state_file;
            st.count = ms.count.max(st.seats.len());
            st.up_count = ms.up_count;
        }
        Err(e) => st.errors.push(e),
    }
    match packs_verify() {
        Ok(rep) => {
            st.packs_ok = crate::littlebit_packs::verify_report_ok(&rep);
            st.packs_count = rep.pack_count.max(rep.reports.len());
            if !st.packs_ok {
                st.errors.push(format!(
                    "littlebit packs verify not ok ({} pack(s))",
                    st.packs_count
                ));
            }
        }
        Err(e) => st.errors.push(e),
    }
    st
}

/// Plain-text table for `tiny status` and the GUI.
pub fn format_status_table(st: &TinyStatus) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "LittleBit: {}",
        if st.littlebit {
            "installed"
        } else {
            "not installed"
        }
    ));
    if !st.packs_dir.is_empty() {
        lines.push(format!(
            "Compound packs ({}) in {}",
            st.compounds.len(),
            st.packs_dir
        ));
    } else {
        lines.push(format!("Compound packs ({})", st.compounds.len()));
    }
    if st.compounds.is_empty() {
        lines.push(
            "  (none — build one with `hermes-powerkit tiny compound --name SLUG --packs a,b`)"
                .to_string(),
        );
    } else {
        for c in &st.compounds {
            let label = if c.name.is_empty() {
                c.pack_id.clone()
            } else {
                format!("{} ({})", c.pack_id, c.name)
            };
            lines.push(format!(
                "  {label}  sources={}  skills={}  examples={}  review={}",
                if c.sources.is_empty() {
                    "-".to_string()
                } else {
                    c.sources.join(",")
                },
                c.skill_count,
                c.example_count,
                if c.review_status.is_empty() {
                    "unknown"
                } else {
                    &c.review_status
                }
            ));
        }
    }
    let state = if st.state_file.is_empty() {
        "seats.json".to_string()
    } else {
        st.state_file.clone()
    };
    lines.push(format!(
        "Seats ({} recorded, {} up) — {}",
        st.count, st.up_count, state
    ));
    if st.seats.is_empty() {
        lines.push("  (none — start with `hermes-powerkit tiny seats start --seat name=model.gguf[:port]`)"
            .to_string());
    } else {
        lines.push(format!(
            "  {:<14} {:<6} {:<6} {:<7} {:<24} MODEL",
            "SEAT", "STATUS", "PORT", "PID", "URL"
        ));
        for s in &st.seats {
            lines.push(format!(
                "  {:<14} {:<6} {:<6} {:<7} {:<24} {}",
                if s.name.is_empty() { "-" } else { &s.name },
                if s.status.is_empty() {
                    if s.up {
                        "up"
                    } else {
                        "down"
                    }
                } else {
                    &s.status
                },
                s.port,
                s.pid
                    .map(|p| p.to_string())
                    .unwrap_or_else(|| "-".to_string()),
                if s.url.is_empty() { "-" } else { &s.url },
                if s.model.is_empty() { "-" } else { &s.model }
            ));
        }
    }
    lines.push(format!(
        "Packs verify: {} ({})",
        if st.packs_ok { "ok" } else { "failed" },
        st.packs_count
    ));
    for e in &st.errors {
        lines.push(format!("  ! {e}"));
    }
    lines.join("\n")
}

pub fn status_json(st: &TinyStatus) -> Value {
    serde_json::to_value(st).unwrap_or(Value::Null)
}

pub fn summary_line(st: &TinyStatus) -> String {
    format!(
        "tiny: littlebit={}, {} compound(s), {} seat(s) ({} up), packs {}",
        if st.littlebit { "ok" } else { "missing" },
        st.compounds.len(),
        st.count,
        st.up_count,
        if st.packs_ok { "ok" } else { "failed" }
    )
}

pub fn compound_build_args(name: &str, packs: &[String], force: bool) -> Vec<String> {
    let mut args = vec![
        "compound".to_string(),
        "build".to_string(),
        "--name".to_string(),
        name.to_string(),
        "--packs".to_string(),
        packs.join(","),
    ];
    if force {
        args.push("--force".to_string());
    }
    args
}

fn json_result(out: ProcOut, what: &str) -> Result<String, String> {
    let parsed = serde_json::from_str::<Value>(out.stdout.trim()).ok();
    let ok_flag = parsed
        .as_ref()
        .and_then(|v| v.get("ok"))
        .and_then(|v| v.as_bool());
    if out.ok && ok_flag != Some(false) {
        return match parsed {
            Some(v) => Ok(serde_json::to_string_pretty(&v).unwrap_or(out.stdout)),
            None => Ok(out.stdout.trim().to_string()),
        };
    }
    let detail = parsed
        .as_ref()
        .and_then(|v| v.get("error"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| out.last_line());
    Err(format!(
        "{what} failed: {}",
        if detail.is_empty() {
            "littlebit error".to_string()
        } else {
            detail
        }
    ))
}

/// Pure validation matching LittleBit's `NAME=MODEL[:PORT]` seat syntax.
pub fn validate_seat_spec(spec: &str) -> Result<(), String> {
    let Some((name_raw, model_raw)) = spec.split_once('=') else {
        return Err(format!("seat '{spec}' must be NAME=MODEL[:PORT]"));
    };
    let name = name_raw.trim();
    if name.is_empty() {
        return Err(format!("seat '{spec}' has an empty name"));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(format!(
            "seat name '{name}' may only contain letters, digits, '-', '_' and '.'"
        ));
    }
    let model_raw = model_raw.trim();
    if model_raw.is_empty() {
        return Err(format!("seat '{name}' has an empty model path"));
    }
    if let Some((left, right)) = model_raw.rsplit_once(':') {
        if !left.is_empty() {
            if let Ok(p) = right.parse::<u16>() {
                if p == 0 {
                    return Err(format!("seat '{name}' port must be between 1 and 65535"));
                }
            }
        }
    }
    Ok(())
}

pub fn seats_start_args(specs: &[String]) -> Vec<String> {
    let mut args = vec!["multi".to_string(), "start".to_string()];
    for s in specs {
        args.push("--seat".to_string());
        args.push(s.clone());
    }
    args
}

pub fn seats_plan_args(specs: &[String]) -> Vec<String> {
    let mut args = vec!["multi".to_string(), "plan".to_string()];
    for s in specs {
        args.push("--seat".to_string());
        args.push(s.clone());
    }
    args
}

pub fn seats_stop_args(name: Option<&str>) -> Vec<String> {
    let mut args = vec!["multi".to_string(), "stop".to_string()];
    if let Some(n) = name {
        args.push("--name".to_string());
        args.push(n.to_string());
    }
    args
}

fn check_specs(specs: &[String]) -> Result<(), String> {
    if specs.is_empty() {
        return Err("at least one --seat NAME=MODEL[:PORT] is required".to_string());
    }
    for s in specs {
        validate_seat_spec(s)?;
    }
    Ok(())
}

pub fn compound_build_at(
    bin: &Path,
    name: &str,
    packs: &[String],
    force: bool,
) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("compound pack name is required (--name SLUG)".to_string());
    }
    let packs: Vec<String> = packs
        .iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if packs.len() < 2 {
        return Err(format!(
            "compound build needs at least two source packs (got {})",
            packs.len()
        ));
    }
    let args = with_root(compound_build_args(name, &packs, force));
    let out = run_proc(bin, &args, BUILD_TIMEOUT)?;
    json_result(out, "littlebit compound build")
}

pub fn compound_build(name: &str, packs: &[String], force: bool) -> Result<String, String> {
    let bin = littlebit_bin().ok_or_else(missing_littlebit)?;
    compound_build_at(&bin, name, packs, force)
}

pub fn seats_start_at(bin: &Path, specs: &[String]) -> Result<String, String> {
    check_specs(specs)?;
    let args = with_root(seats_start_args(specs));
    let out = run_proc(bin, &args, SEATS_TIMEOUT)?;
    json_result(out, "littlebit multi start")
}

pub fn seats_start(specs: &[String]) -> Result<String, String> {
    let bin = littlebit_bin().ok_or_else(missing_littlebit)?;
    seats_start_at(&bin, specs)
}

pub fn seats_plan_at(bin: &Path, specs: &[String]) -> Result<String, String> {
    check_specs(specs)?;
    let args = with_root(seats_plan_args(specs));
    let out = run_proc(bin, &args, STATUS_TIMEOUT)?;
    json_result(out, "littlebit multi plan")
}

pub fn seats_plan(specs: &[String]) -> Result<String, String> {
    let bin = littlebit_bin().ok_or_else(missing_littlebit)?;
    seats_plan_at(&bin, specs)
}

pub fn seats_stop_at(bin: &Path, name: Option<&str>) -> Result<String, String> {
    let args = with_root(seats_stop_args(name));
    let out = run_proc(bin, &args, STATUS_TIMEOUT)?;
    json_result(out, "littlebit multi stop")
}

pub fn seats_stop(name: Option<&str>) -> Result<String, String> {
    let bin = littlebit_bin().ok_or_else(missing_littlebit)?;
    seats_stop_at(&bin, name)
}

/// Setup/doctor summary step for the tiny-model stack.
pub fn status_step(name: &str) -> Step {
    let st = collect_status();
    let mut detail = summary_line(&st);
    if !st.errors.is_empty() {
        detail.push_str(" — ");
        detail.push_str(&st.errors.join("; "));
    }
    Step::new(name, st.littlebit && st.packs_ok, detail)
}

#[cfg(all(test, unix))] // mock_bin writes a chmod +x /bin/sh stub; Windows has no such stub
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    #[cfg(unix)]
    fn mock_bin(dir: &Path, body: &str) -> PathBuf {
        let p = dir.join("mock-littlebit");
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[test]
    fn parses_compound_list_and_seats() {
        let cl = parse_compound_list_json(
            r#"{"compounds":[{"pack_id":"mix","name":"Mixed","sources":["a","b"],"source_count":2,"skill_count":3,"example_count":12,"review_status":"needs_review"}],"packs_dir":"/x/packs"}"#,
        )
        .unwrap();
        assert_eq!(cl.compounds.len(), 1);
        assert_eq!(cl.compounds[0].pack_id, "mix");
        assert_eq!(cl.compounds[0].sources, vec!["a", "b"]);
        assert_eq!(cl.packs_dir, "/x/packs");

        let ms = parse_multi_status_json(
            r#"{"ok":true,"state_file":"/x/seats.json","seats":[{"name":"s1","model":"/m.gguf","port":8081,"pid":42,"url":"http://127.0.0.1:8081/v1","up":true,"status":"up"}],"count":1,"up_count":1}"#,
        )
        .unwrap();
        assert!(ms.ok);
        assert_eq!(ms.seats[0].name, "s1");
        assert_eq!(ms.seats[0].port, 8081);
        assert!(ms.seats[0].up);
        assert_eq!(ms.up_count, 1);
    }

    #[test]
    fn rejects_non_json() {
        assert!(parse_compound_list_json("not json").is_err());
        assert!(parse_multi_status_json("").is_err());
    }

    #[test]
    fn validates_seat_specs() {
        assert!(validate_seat_spec("a=/models/x.gguf").is_ok());
        assert!(validate_seat_spec("a=/models/x.gguf:8082").is_ok());
        assert!(validate_seat_spec("a=/models/x.gguf:0").is_err());
        assert!(validate_seat_spec("a=").is_err());
        assert!(validate_seat_spec("=/x.gguf").is_err());
        assert!(validate_seat_spec("bad name=/x.gguf").is_err());
        assert!(validate_seat_spec("missing-equals").is_err());
    }

    #[test]
    fn builds_argv_arrays() {
        let packs = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(
            compound_build_args("mix", &packs, false),
            vec!["compound", "build", "--name", "mix", "--packs", "a,b,c"]
        );
        assert_eq!(
            compound_build_args("mix", &packs, true).last().unwrap(),
            "--force"
        );
        let specs = vec!["one=/a.gguf:8081".to_string(), "two=/b.gguf".to_string()];
        assert_eq!(
            seats_start_args(&specs),
            vec![
                "multi",
                "start",
                "--seat",
                "one=/a.gguf:8081",
                "--seat",
                "two=/b.gguf"
            ]
        );
        assert_eq!(seats_stop_args(None), vec!["multi", "stop"]);
        assert_eq!(
            seats_stop_args(Some("one")),
            vec!["multi", "stop", "--name", "one"]
        );
        assert_eq!(
            seats_plan_args(&specs[..1]),
            vec!["multi", "plan", "--seat", "one=/a.gguf:8081"]
        );
    }

    #[test]
    fn formats_table_with_and_without_data() {
        let st = TinyStatus {
            littlebit: true,
            compounds: vec![CompoundEntry {
                pack_id: "mix".into(),
                sources: vec!["a".into(), "b".into()],
                skill_count: 4,
                example_count: 8,
                review_status: "needs_review".into(),
                ..Default::default()
            }],
            packs_dir: "/p".into(),
            seats: vec![SeatEntry {
                name: "s1".into(),
                model: "/m.gguf".into(),
                port: 8081,
                pid: Some(7),
                url: "http://127.0.0.1:8081/v1".into(),
                up: true,
                status: "up".into(),
            }],
            state_file: "/s/seats.json".into(),
            count: 1,
            up_count: 1,
            packs_ok: true,
            packs_count: 3,
            errors: vec![],
        };
        let t = format_status_table(&st);
        assert!(t.contains("mix"));
        assert!(t.contains("sources=a,b"));
        assert!(t.contains("s1"));
        assert!(t.contains("8081"));
        assert!(t.contains("Packs verify: ok (3)"));
        let empty = format_status_table(&TinyStatus::default());
        assert!(empty.contains("not installed"));
        assert!(empty.contains("(none"));
        assert!(summary_line(&st).contains("1 compound(s)"));
    }

    #[cfg(unix)]
    #[test]
    fn mock_cli_compound_seats_and_missing() {
        let dir = std::env::temp_dir().join(format!("pk-lb-mock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let script = mock_bin(
            &dir,
            r#"case "$*" in
  *"compound build"*) echo '{"ok":true,"pack_id":"mix","skill_count":4}' ;;
  *"multi start"*) echo '{"ok":true,"seats":[{"name":"one","port":8081,"up":true}]}' ;;
  *"multi stop"*) echo '{"ok":true,"stopped":["one"],"remaining":0}' ;;
  *"multi plan"*) echo '{"ok":true,"plan":[{"name":"one","port":8081}]}' ;;
  *) echo '{"ok":false,"error":"unknown"}' ;;
esac"#,
        );
        let packs = vec!["a".into(), "b".into()];
        assert!(compound_build_at(&script, "mix", &packs, false)
            .unwrap()
            .contains("\"pack_id\": \"mix\""));
        assert!(compound_build_at(&script, "mix", &["a".into()], false).is_err());
        let specs = vec!["one=/x.gguf".to_string()];
        assert!(seats_start_at(&script, &specs).unwrap().contains("8081"));
        assert!(seats_stop_at(&script, Some("one"))
            .unwrap()
            .contains("stopped"));
        assert!(seats_plan_at(&script, &specs).unwrap().contains("plan"));
        assert!(seats_start_at(&script, &[]).is_err());

        // Non-zero exit reports the error payload.
        let bad = mock_bin(
            &dir,
            r#"echo '{"ok":false,"error":"no llama-server"}' ; exit 1"#,
        );
        let err = seats_start_at(&bad, &specs).unwrap_err();
        assert!(err.contains("no llama-server"), "{err}");

        // Missing program is a clear error, never a panic.
        let missing = dir.join("does-not-exist");
        let err = compound_build_at(&missing, "mix", &packs, false).unwrap_err();
        assert!(err.contains("does-not-exist"), "{err}");

        let _ = fs::remove_dir_all(&dir);
    }
}
