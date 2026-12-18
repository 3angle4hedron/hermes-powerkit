use std::process::Command;

#[test]
fn bench_json_reports_real_binary_cold_start() {
    let out = Command::new(env!("CARGO_BIN_EXE_hermes-powerkit"))
        .args(["bench", "--samples", "1", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let st = &v["binary_cold_start_ms"];
    assert_eq!(st["samples"], 1);
    assert!(st["median"].as_f64().unwrap() > 0.0);
    assert_eq!(v["samples"], 1);
}

#[test]
fn bench_markdown_handles_missing_lobby() {
    let out = Command::new(env!("CARGO_BIN_EXE_hermes-powerkit"))
        .args([
            "bench",
            "--samples",
            "1",
            "--markdown",
            "--lobby",
            "/nonexistent/lobby-binary",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("# Benchmarks"));
    assert!(text.contains("lobby not found") || text.contains("lobby not runnable"));
    assert!(text.contains("Not measured on this host"));
}
