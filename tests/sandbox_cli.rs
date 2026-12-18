use std::process::Command;

#[test]
fn sandbox_check_requires_an_explicit_workspace() {
    let missing = Command::new(env!("CARGO_BIN_EXE_hermes-powerkit"))
        .arg("sandbox-check")
        .output()
        .unwrap();
    assert!(!missing.status.success());
    let stderr = String::from_utf8(missing.stderr).unwrap();
    assert!(stderr.contains("--workspace"), "{stderr}");
}

#[cfg(target_os = "linux")]
#[test]
fn sandbox_check_rejects_relative_workspace() {
    let invalid = Command::new(env!("CARGO_BIN_EXE_hermes-powerkit"))
        .args(["sandbox-check", "--workspace", "relative-pilot"])
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    let stderr = String::from_utf8(invalid.stderr).unwrap();
    assert!(
        stderr.contains("workspace must be an absolute path"),
        "{stderr}"
    );
}
