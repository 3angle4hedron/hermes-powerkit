//! `hermes-powerkit capacity` — how many agents this machine can hold, per Hermes version.
//!
//! The per-agent cost is measured by the running Hermes build (`hermes capacity`, written to
//! `~/.hermes/capacity.json`); this command reads that live record, scans the hardware itself
//! and reports the max agents for every version that has a measurement. Nothing is hard-coded:
//! when the app gets cheaper per agent, the record changes and the number rises.

use serde_json::Value;
use std::path::PathBuf;

const RECORD_NAME: &str = "capacity.json";
const BUDGET_FRACTION: f64 = 0.85;

fn meminfo() -> (u64, u64, u64, u64) {
    let mut total = 0u64;
    let mut available = 0u64;
    let mut swap_total = 0u64;
    let mut swap_free = 0u64;
    if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
        for line in text.lines() {
            let (key, rest) = line.split_once(':').unwrap_or(("", ""));
            let kb: u64 = rest.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0);
            match key {
                "MemTotal" => total = kb * 1024,
                "MemAvailable" => available = kb * 1024,
                "SwapTotal" => swap_total = kb * 1024,
                "SwapFree" => swap_free = kb * 1024,
                _ => {}
            }
        }
    }
    (total, available, swap_total, swap_free)
}

fn human(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1.073741824e9 {
        format!("{:.1} GB", b / 1.073741824e9)
    } else if b >= 1.048576e6 {
        format!("{:.1} MB", b / 1.048576e6)
    } else {
        format!("{:.0} KB", b / 1024.0)
    }
}

fn record_path() -> PathBuf {
    let home = std::env::var("HERMES_HOME").map(PathBuf::from).unwrap_or_else(|_| {
        dirs::home_dir().unwrap_or_default().join(".hermes")
    });
    home.join(RECORD_NAME)
}

pub fn run(json: bool) {
    let (total, available, swap_total, swap_free) = meminfo();
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    let load = std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()))
        .unwrap_or(0.0);
    let budget = (available as f64 * BUDGET_FRACTION) as u64;

    let record: Option<Value> = std::fs::read_to_string(record_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());

    let per = record.as_ref().and_then(|r| r.get("per_agent"));
    let sub_bytes = per.and_then(|p| p.get("in_process_subagent_bytes")).and_then(|v| v.as_u64()).unwrap_or(0);
    let cli_bytes = per.and_then(|p| p.get("one_shot_cli_peak_bytes")).and_then(|v| v.as_u64()).unwrap_or(0);
    let max_sub = if sub_bytes > 0 { budget / sub_bytes } else { 0 };
    let max_cli = if cli_bytes > 0 { budget / cli_bytes } else { 0 };
    let version = record.as_ref().and_then(|r| r.get("app_version")).and_then(|v| v.as_str()).unwrap_or("?");
    let measured_at = record.as_ref().and_then(|r| r.get("measured_at")).and_then(|v| v.as_str()).unwrap_or("never");
    let builds = record.as_ref().and_then(|r| r.get("running_build_agents"));
    let build_count = builds.and_then(|b| b.get("count")).and_then(|v| v.as_u64()).unwrap_or(0);

    if json {
        let out = serde_json::json!({
            "hardware": {
                "cores": cores, "load_1m": load,
                "ram_total_bytes": total, "ram_available_bytes": available,
                "swap_total_bytes": swap_total, "swap_free_bytes": swap_free,
            },
            "budget_bytes": budget,
            "record": record,
            "running_build_agents": builds,
            "max_agents": {
                "official_gateway_subagents": max_sub,
                "official_one_shot_cli": max_cli,
                "with_running_builds_subagents": max_sub + build_count,
                "with_running_builds_cli": max_cli + build_count,
            },
        });
        println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
        return;
    }

    println!(
        "Hardware: {cores} cores, {} RAM ({} available), {} swap ({} free), load {load:.2}",
        human(total), human(available), human(swap_total), human(swap_free)
    );
    println!("Budget: {} ({:.0}% of available RAM)", human(budget), BUDGET_FRACTION * 100.0);
    if record.is_none() {
        println!("No live record at {} — run `hermes capacity` first.", record_path().display());
        return;
    }
    let build_rss = builds.and_then(|b| b.get("rss_bytes")).and_then(|v| v.as_u64()).unwrap_or(0);
    println!("Measured by build {version} at {measured_at}:");
    println!("  official Hermes, gateway subagents: {max_sub} ({} each)", human(sub_bytes));
    println!("  official Hermes, one-shot CLI:      {max_cli} ({} each)", human(cli_bytes));
    if build_count > 0 {
        println!("  running front-end/Rust/Rattle builds counted in: {build_count} ({}), live total {} subagents / {} CLI",
                 human(build_rss), max_sub + build_count, max_cli + build_count);
    } else {
        println!("  running front-end/Rust/Rattle builds counted in: 0");
    }
    if let Some(versions) = record.as_ref().and_then(|r| r.get("versions")).and_then(|v| v.as_object()) {
        for (name, v) in versions {
            let n = v.get("max_agents").and_then(|x| x.as_u64()).unwrap_or(0);
            let b = v.get("bytes_per_agent").and_then(|x| x.as_u64()).unwrap_or(0);
            println!("  {name}: {n} ({} each)", human(b));
        }
    } else {
        println!("  Rust Hermes / TUI: no measurement in the record yet (each version writes its own).");
    }
    println!("Live number: re-measured whenever a version runs its capacity probe; it rises as per-agent cost falls.");
}
