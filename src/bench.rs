//! Tiny public benchmark harness.
//!
//! Measures only what this host can prove:
//! - cold start of the `hermes-powerkit` binary (`--version`, process spawn included),
//! - cold start of the companion `lobby` binary when it is installed,
//! - `lobby group ask --dry-run --json` planning wall time (profile scoring, selection, effort
//!   tiers; no model calls, no network, no keys),
//! - a clearly labelled chars/4 *estimate* of the prompts the planned council would send.
//!
//! Nothing here calls a model. Token figures are heuristic estimates, not tokenizer counts and
//! not billed usage. Output can be printed as text, JSON or Markdown, and optionally written with
//! `--out`.

use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use serde_json::{json, Value};

pub const DEFAULT_QUESTION: &str =
    "How should we harden the Rust audit gate and test the local model pack?";
/// Fixed allowance for the group prompt header (effort instruction, roster line, ASK hint), in
/// estimated tokens. Header text is built by `lobby` from its profile roster and is not in the
/// dry-run JSON.
const HEADER_EST_TOKENS: u64 = 160;

pub struct BenchOpts {
    pub samples: usize,
    pub question: String,
    pub users: u32,
    pub lobby: Option<PathBuf>,
    pub json: bool,
    pub markdown: bool,
    pub out: Option<PathBuf>,
    pub redact: bool,
}

/// One measured timing set in milliseconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Stats {
    pub samples: usize,
    pub min_ms: f64,
    pub median_ms: f64,
    pub p95_ms: f64,
    pub mean_ms: f64,
}

impl Stats {
    pub fn from_ms(samples: &[f64]) -> Self {
        let mut v: Vec<f64> = samples.to_vec();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let n = v.len();
        let mean = if n == 0 {
            0.0
        } else {
            v.iter().sum::<f64>() / n as f64
        };
        let median = if n == 0 {
            0.0
        } else if n % 2 == 1 {
            v[n / 2]
        } else {
            (v[n / 2 - 1] + v[n / 2]) / 2.0
        };
        let idx = if n == 0 {
            0
        } else {
            ((n as f64 * 0.95).ceil() as usize).max(1) - 1
        };
        Self {
            samples: n,
            min_ms: v.first().copied().unwrap_or(0.0),
            median_ms: median,
            p95_ms: v.get(idx).copied().unwrap_or(0.0),
            mean_ms: mean,
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "samples": self.samples,
            "min": round2(self.min_ms),
            "median": round2(self.median_ms),
            "p95": round2(self.p95_ms),
            "mean": round2(self.mean_ms),
        })
    }
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Heuristic token estimate: `ceil(chars / 4)`. Not a tokenizer.
pub fn est_tokens_chars(s: &str) -> u64 {
    (s.chars().count() as u64).div_ceil(4)
}

/// Estimated council prompt + answer tokens from the dry-run selection.
///
/// `selected` holds `(role, effort)` pairs from `lobby group ask --dry-run --json`.
/// Input = question + per-profile role + fixed header allowance. Output = per-effort budget
/// (low 150, medium 400, high 800). The chair prompt is not counted because the dry run does not
/// include model answers.
pub fn estimate_council_tokens(question: &str, selected: &[(String, String)]) -> (u64, u64) {
    let mut input = est_tokens_chars(question);
    let mut output = 0u64;
    for (role, effort) in selected {
        input += est_tokens_chars(role) + HEADER_EST_TOKENS;
        output += match effort.as_str() {
            "high" => 800,
            "medium" => 400,
            _ => 150,
        };
    }
    (input, output)
}

/// Run a command to build a fresh `Command` for each sample.
fn time_spawn(mut make: impl FnMut() -> Command, samples: usize) -> Result<Vec<f64>, String> {
    // One warmup, discarded (page cache and loader effects).
    let warm = make().output().map_err(|e| format!("spawn failed: {e}"))?;
    if !warm.status.success() {
        return Err(format!("warmup exited {}", warm.status));
    }
    let mut out = Vec::with_capacity(samples);
    for _ in 0..samples {
        let started = Instant::now();
        let o = make().output().map_err(|e| format!("spawn failed: {e}"))?;
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        if !o.status.success() {
            return Err(format!("exited {}", o.status));
        }
        out.push(ms);
    }
    Ok(out)
}

fn find_lobby(explicit: Option<&PathBuf>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.clone());
    }
    if let Ok(p) = std::env::var("LOBBY_BIN") {
        if !p.trim().is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join("lobby"))
            .find(|c| c.is_file())
    })
}

fn current_exe() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|e| format!("cannot resolve current executable: {e}"))
}

/// Run one council dry run and return (wall ms, parsed plan JSON).
fn council_dry_run(lobby: &PathBuf, question: &str, users: u32) -> Result<(f64, Value), String> {
    let started = Instant::now();
    let o = Command::new(lobby)
        .args([
            "group",
            "ask",
            "--question",
            question,
            "--users",
            &users.to_string(),
            "--dry-run",
            "--json",
        ])
        .output()
        .map_err(|e| format!("could not run {}: {e}", lobby.display()))?;
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    if !o.status.success() {
        return Err(format!(
            "lobby group ask --dry-run exited {}: {}",
            o.status,
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    let v: Value = serde_json::from_slice(&o.stdout)
        .map_err(|e| format!("lobby dry-run JSON did not parse: {e}"))?;
    Ok((ms, v))
}

/// Build the report value. All measurements are real; missing tools become `null` with a note.
pub fn collect(opts: &BenchOpts) -> Value {
    let samples = opts.samples.max(1);
    let mut notes: Vec<String> = Vec::new();
    let mut out = json!({
        "tool": "hermes-powerkit",
        "version": env!("CARGO_PKG_VERSION"),
        "host": {
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "logical_cpus": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        },
        "samples": samples,
        "binary_cold_start_ms": null,
        "lobby_cold_start_ms": null,
        "council_plan": null,
        "notes": notes,
    });

    match current_exe() {
        Ok(exe) => match time_spawn(
            || {
                let mut c = Command::new(&exe);
                c.args(["--version"]);
                c
            },
            samples,
        ) {
            Ok(ms) => {
                out["binary_cold_start_ms"] = Stats::from_ms(&ms).to_json();
            }
            Err(e) => notes.push(format!("hermes-powerkit cold start skipped: {e}")),
        },
        Err(e) => notes.push(e),
    }

    let lobby = find_lobby(opts.lobby.as_ref());
    match &lobby {
        None => {
            notes.push("lobby not found (PATH or --lobby); council plan not measured".to_string())
        }
        Some(bin) => {
            let version = Command::new(bin).args(["--version"]).output();
            let lobby_ok = matches!(&version, Ok(o) if o.status.success());
            match &version {
                Ok(o) if o.status.success() => {
                    let label = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    if !label.is_empty() {
                        notes.push(format!("lobby version: {label}"));
                    }
                }
                Ok(o) => notes.push(format!("lobby --version exited {}", o.status)),
                Err(e) => notes.push(format!("lobby not runnable: {e}")),
            }
            if lobby_ok {
                match time_spawn(
                    || {
                        let mut c = Command::new(bin);
                        c.args(["--version"]);
                        c
                    },
                    samples,
                ) {
                    Ok(ms) => out["lobby_cold_start_ms"] = Stats::from_ms(&ms).to_json(),
                    Err(e) => notes.push(format!("lobby cold start skipped: {e}")),
                }
            }
            if lobby_ok {
                let mut wall = Vec::with_capacity(samples);
                let mut last_plan = None;
                let mut fail = None;
                for _ in 0..samples {
                    match council_dry_run(bin, &opts.question, opts.users) {
                        Ok((ms, plan)) => {
                            wall.push(ms);
                            last_plan = Some(plan);
                        }
                        Err(e) => {
                            fail = Some(e);
                            break;
                        }
                    }
                }
                match (fail, last_plan) {
                    (Some(e), _) => notes.push(format!("council plan skipped: {e}")),
                    (None, Some(plan)) => {
                        let selected: Vec<Value> = plan
                            .get("selected")
                            .and_then(|v| v.as_array())
                            .cloned()
                            .unwrap_or_default();
                        let pairs: Vec<(String, String)> = selected
                            .iter()
                            .map(|s| {
                                (
                                    s.get("role")
                                        .and_then(|r| r.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                    s.get("effort")
                                        .and_then(|e| e.as_str())
                                        .unwrap_or("low")
                                        .to_string(),
                                )
                            })
                            .collect();
                        let (est_in, est_out) = estimate_council_tokens(&opts.question, &pairs);
                        out["council_plan"] = json!({
                            "question": opts.question,
                            "users": opts.users,
                            "global_effort": plan
                                .get("effort_plan")
                                .and_then(|p| p.get("global_effort"))
                                .cloned()
                                .unwrap_or(Value::Null),
                            "candidates": plan.get("effort_plan").and_then(|p| p.get("candidates")).cloned().unwrap_or(Value::Null),
                            "selected": selected.iter().enumerate().map(|(i, s)| {
                                let profile = if opts.redact {
                                    json!(format!("profile-{}", i + 1))
                                } else {
                                    s.get("profile").cloned().unwrap_or(Value::Null)
                                };
                                json!({
                                    "profile": profile,
                                    "effort": s.get("effort").cloned().unwrap_or(Value::Null),
                                    "score": s.get("score").cloned().unwrap_or(Value::Null),
                                })
                            }).collect::<Vec<_>>(),
                            "wall_ms": Stats::from_ms(&wall).to_json(),
                            "est_prompt_tokens": est_in,
                            "est_output_tokens": est_out,
                            "est_total_tokens": est_in + est_out,
                            "est_note": "chars/4 heuristic + fixed header allowance; not a tokenizer count and not billed usage; chair prompt excluded",
                        });
                    }
                    (None, None) => {}
                }
            }
        }
    }

    notes.push(
        "cold start includes process spawn; council plan is a dry run (no model calls); token figures are heuristic estimates"
            .to_string(),
    );
    out["notes"] = json!(notes);
    out
}

/// Render the report as Markdown suitable for `docs/BENCHMARKS.md`.
pub fn to_markdown(v: &Value) -> String {
    let mut s = String::new();
    s.push_str("# Benchmarks\n\n");
    s.push_str(
        "Measured on this host by `hermes-powerkit bench` — only what the harness can prove. ",
    );
    s.push_str("No model calls, no network, no API keys.\n\n");
    let host = &v["host"];
    s.push_str(&format!(
        "Host: {} {} ({} logical CPUs) · tool version {} · {} sample(s) per metric.\n\n",
        host["os"].as_str().unwrap_or("?"),
        host["arch"].as_str().unwrap_or("?"),
        host["logical_cpus"].as_u64().unwrap_or(0),
        v["version"].as_str().unwrap_or("?"),
        v["samples"].as_u64().unwrap_or(0)
    ));
    s.push_str(
        "| Metric | Median (ms) | p95 (ms) | Min (ms) | Samples |\n|---|---:|---:|---:|---:|\n",
    );
    let row = |label: &str, st: &Value| -> Option<String> {
        if st.is_null() {
            return None;
        }
        Some(format!(
            "| {} | {:.2} | {:.2} | {:.2} | {} |\n",
            label,
            st["median"].as_f64().unwrap_or(0.0),
            st["p95"].as_f64().unwrap_or(0.0),
            st["min"].as_f64().unwrap_or(0.0),
            st["samples"].as_u64().unwrap_or(0)
        ))
    };
    if let Some(r) = row(
        "`hermes-powerkit --version` cold start",
        &v["binary_cold_start_ms"],
    ) {
        s.push_str(&r);
    }
    if let Some(r) = row("`lobby --version` cold start", &v["lobby_cold_start_ms"]) {
        s.push_str(&r);
    }
    if let Some(r) = row(
        "`lobby group ask --dry-run` council plan wall",
        &v["council_plan"]["wall_ms"],
    ) {
        s.push_str(&r);
    }
    if v["binary_cold_start_ms"].is_null() {
        s.push_str("| `hermes-powerkit --version` cold start | n/a | n/a | n/a | 0 |\n");
    }
    s.push_str("\n## Council plan (dry run)\n\n");
    let plan = &v["council_plan"];
    if plan.is_null() {
        s.push_str("Not measured on this host (`lobby` missing or failed).\n\n");
    } else {
        s.push_str(&format!(
            "- Question: `{}`\n- Active users: {}\n- Global effort: `{}`\n- Candidates scored: {}\n- Selected profiles:\n",
            plan["question"].as_str().unwrap_or(""),
            plan["users"].as_u64().unwrap_or(0),
            plan["global_effort"].as_str().unwrap_or("?"),
            plan["candidates"].as_u64().unwrap_or(0)
        ));
        for sel in plan["selected"].as_array().cloned().unwrap_or_default() {
            s.push_str(&format!(
                "  - `{}` — effort `{}`, score {}\n",
                sel["profile"].as_str().unwrap_or("?"),
                sel["effort"].as_str().unwrap_or("?"),
                sel["score"].as_u64().unwrap_or(0)
            ));
        }
        s.push_str(&format!(
            "\nEstimated council tokens (heuristic): input {} + output {} = **{}** total.\n",
            plan["est_prompt_tokens"].as_u64().unwrap_or(0),
            plan["est_output_tokens"].as_u64().unwrap_or(0),
            plan["est_total_tokens"].as_u64().unwrap_or(0)
        ));
        s.push_str(&format!(
            "Estimate basis: {}\n\n",
            plan["est_note"].as_str().unwrap_or("")
        ));
    }
    s.push_str("## Notes\n\n");
    for n in v["notes"].as_array().cloned().unwrap_or_default() {
        if let Some(t) = n.as_str() {
            s.push_str(&format!("- {t}\n"));
        }
    }
    s.push_str(
        "\nReproduce: `./examples/smoke.sh` (or `hermes-powerkit bench --samples N --markdown`). ",
    );
    s.push_str("Numbers vary by host, load and build flags; compare like-for-like.\n");
    s
}

/// Render the report as plain text.
pub fn to_text(v: &Value) -> String {
    let mut s = String::new();
    let st_line = |label: &str, st: &Value| -> String {
        if st.is_null() {
            format!("{label}: n/a\n")
        } else {
            format!(
                "{label}: median {:.2} ms, p95 {:.2} ms, min {:.2} ms ({} samples)\n",
                st["median"].as_f64().unwrap_or(0.0),
                st["p95"].as_f64().unwrap_or(0.0),
                st["min"].as_f64().unwrap_or(0.0),
                st["samples"].as_u64().unwrap_or(0)
            )
        }
    };
    s.push_str(&st_line("binary cold start", &v["binary_cold_start_ms"]));
    s.push_str(&st_line("lobby cold start", &v["lobby_cold_start_ms"]));
    s.push_str(&st_line("council plan wall", &v["council_plan"]["wall_ms"]));
    if !v["council_plan"].is_null() {
        s.push_str(&format!(
            "council plan: {} selected, global effort {}, est tokens {} (input {} + output {})\n",
            v["council_plan"]["selected"]
                .as_array()
                .map(|a| a.len())
                .unwrap_or(0),
            v["council_plan"]["global_effort"].as_str().unwrap_or("?"),
            v["council_plan"]["est_total_tokens"].as_u64().unwrap_or(0),
            v["council_plan"]["est_prompt_tokens"].as_u64().unwrap_or(0),
            v["council_plan"]["est_output_tokens"].as_u64().unwrap_or(0)
        ));
    }
    for n in v["notes"].as_array().cloned().unwrap_or_default() {
        if let Some(t) = n.as_str() {
            s.push_str(&format!("note: {t}\n"));
        }
    }
    s
}

/// Execute the benchmark command. Writes `--out` when set and returns the rendered text.
pub fn run(opts: &BenchOpts) -> Result<String, String> {
    let value = collect(opts);
    let rendered = if opts.json {
        serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?
    } else if opts.markdown {
        to_markdown(&value)
    } else {
        to_text(&value)
    };
    if let Some(path) = &opts.out {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
            }
        }
        std::fs::write(path, format!("{rendered}\n"))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(rendered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_median_and_p95_on_odd_and_even() {
        let odd = Stats::from_ms(&[4.0, 1.0, 3.0]);
        assert_eq!(odd.median_ms, 3.0);
        assert_eq!(odd.min_ms, 1.0);
        assert_eq!(odd.p95_ms, 4.0);
        let even = Stats::from_ms(&[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(even.median_ms, 2.5);
        assert_eq!(even.mean_ms, 2.5);
        assert_eq!(even.p95_ms, 4.0);
    }

    #[test]
    fn token_estimate_is_deterministic_and_labels_effort_tiers() {
        let (i, o) =
            estimate_council_tokens("hello world", &[("role".to_string(), "high".to_string())]);
        assert!(i >= HEADER_EST_TOKENS);
        assert_eq!(o, 800);
        let (_, o2) = estimate_council_tokens(
            "",
            &[
                ("a".to_string(), "low".to_string()),
                ("b".to_string(), "medium".to_string()),
            ],
        );
        assert_eq!(o2, 550);
        assert_eq!(est_tokens_chars("abcd"), 1);
        assert_eq!(est_tokens_chars("abcde"), 2);
    }

    #[test]
    fn zero_samples_is_clamped_at_call_site_but_stats_handles_empty() {
        let s = Stats::from_ms(&[]);
        assert_eq!(s.samples, 0);
        assert_eq!(s.median_ms, 0.0);
        assert_eq!(s.p95_ms, 0.0);
    }
}
