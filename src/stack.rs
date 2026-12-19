//! Whole-stack status: binaries, user services, hub health, profile count and LittleBit packs.
//!
//! Used by `hermes-powerkit stack-status`, `doctor` and (informational) `setup`.
//! A service/hub whose systemd unit is absent is reported as optional-missing and does not fail
//! the status; an existing unit must be active and its hub must answer.

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use serde::Serialize;

use crate::util::{hermes_home, which};

#[derive(Default, Clone, Debug, Serialize)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    pub required: bool,
    pub detail: String,
}

#[derive(Default, Clone, Debug, Serialize)]
pub struct StackStatus {
    pub ok: bool,
    pub core_ok: bool,
    pub binaries: Vec<Check>,
    pub services: Vec<Check>,
    pub hubs: Vec<Check>,
    pub profiles: usize,
    pub profiles_ok: bool,
    pub packs_ok: bool,
    pub packs_detail: String,
    pub packs_count: usize,
}

impl StackStatus {
    pub fn summary(&self) -> String {
        let bins_ok = self.binaries.iter().filter(|c| c.required && c.ok).count();
        let bins_total = self.binaries.iter().filter(|c| c.required).count();
        let svc_ok = self.services.iter().filter(|c| c.ok).count();
        let svc_total = self.services.len();
        let hubs_ok = self.hubs.iter().filter(|c| c.ok).count();
        let hubs_total = self.hubs.len();
        format!(
            "stack {}: core binaries {}/{} · services {}/{} ok · hubs {}/{} ok · {} profile(s) · packs {} ({})",
            if self.ok { "OK" } else { "incomplete" },
            bins_ok,
            bins_total,
            svc_ok,
            svc_total,
            hubs_ok,
            hubs_total,
            self.profiles,
            if self.packs_ok { "ok" } else { "failed" },
            self.packs_count
        )
    }

    pub fn table(&self) -> String {
        let mut lines = vec![self.summary()];
        lines.push("binaries:".to_string());
        for c in &self.binaries {
            lines.push(format!(
                "  {} {:<16} {}{}",
                if c.ok {
                    "✓"
                } else if c.required {
                    "✗"
                } else {
                    "-"
                },
                c.name,
                c.detail,
                if c.required { "" } else { " (optional)" }
            ));
        }
        lines.push("services:".to_string());
        for c in &self.services {
            lines.push(format!(
                "  {} {:<24} {}",
                if c.ok { "✓" } else { "✗" },
                c.name,
                c.detail
            ));
        }
        lines.push("hubs:".to_string());
        for c in &self.hubs {
            lines.push(format!(
                "  {} {:<24} {}",
                if c.ok { "✓" } else { "✗" },
                c.name,
                c.detail
            ));
        }
        lines.push(format!(
            "profiles: {} ({})",
            self.profiles,
            if self.profiles_ok { "ok" } else { "none" }
        ));
        lines.push(format!(
            "packs: {} — {}",
            if self.packs_ok { "ok" } else { "failed" },
            self.packs_detail
        ));
        lines.join("\n")
    }
}

const CORE_BINS: [(&str, &str); 4] = [
    ("hermes-powerkit", "hermes-powerkit"),
    ("littlebit", "littlebit"),
    ("lobby", "lobby"),
    ("free-council", "free-council"),
];

const OPTIONAL_BINS: [(&str, &str); 3] = [
    ("lobby-hub", "lobby-hub"),
    ("hermes-tui", "hermes-tui"),
    ("research-worker", "research-worker"),
];

const UNITS: [&str; 3] = [
    "powerkit-hub.service",
    "lobby-hub.service",
    "free-council-serve.service",
];

pub fn is_unit_active_output(text: &str) -> bool {
    text.trim() == "active"
}

pub fn unit_exists(unit: &str) -> bool {
    let home = crate::util::home();
    home.join(".config/systemd/user").join(unit).is_file()
        || crate::util::sh("systemctl", &["--user", "cat", unit]).0
}

fn service_check(unit: &str) -> Check {
    #[cfg(windows)]
    {
        return Check {
            name: unit.to_string(),
            ok: true,
            required: false,
            detail: "windows (no systemd — hub probed directly)".to_string(),
        };
    }
    #[cfg(not(windows))]
    {
        if !unit_exists(unit) {
            return Check {
                name: unit.to_string(),
                ok: true,
                required: false,
                detail: "unit absent (optional)".to_string(),
            };
        }
        let (ok_cmd, out) = crate::util::sh("systemctl", &["--user", "is-active", unit]);
        let active = ok_cmd && is_unit_active_output(&out);
        Check {
            name: unit.to_string(),
            ok: active,
            required: true,
            detail: if active {
                "active".to_string()
            } else {
                format!("inactive ({})", out.trim())
            },
        }
    }
}

/// Minimal HTTP GET on loopback. Returns the status line + body on any HTTP response.
pub fn probe_http(port: u16, path: &str, timeout: Duration) -> Option<(String, String)> {
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).ok()?;
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf).into_owned();
    if !text.starts_with("HTTP/") {
        return None;
    }
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let status = head.lines().next().unwrap_or("").to_string();
    Some((status, body.trim().to_string()))
}

fn hub_check(name: &str, port: u16, path: &str, unit: &str, accept_any_http: bool) -> Check {
    if !unit_exists(unit) {
        return Check {
            name: name.to_string(),
            ok: true,
            required: false,
            detail: "unit absent (optional)".to_string(),
        };
    }
    match probe_http(port, path, Duration::from_millis(1500)) {
        Some((status, body)) => {
            let is_200 = status.contains(" 200");
            let ok = if accept_any_http { true } else { is_200 };
            Check {
                name: name.to_string(),
                ok,
                required: true,
                detail: format!(
                    "http://127.0.0.1:{port}{path} -> {}{}",
                    status.split_whitespace().nth(1).unwrap_or("?"),
                    if body.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", body.lines().next().unwrap_or(""))
                    }
                ),
            }
        }
        None => Check {
            name: name.to_string(),
            ok: false,
            required: true,
            detail: format!("http://127.0.0.1:{port}{path} unreachable"),
        },
    }
}

/// Count `default` + every non-hidden profile directory with a config or SOUL.
pub fn profile_count(hermes_root: &Path) -> usize {
    let mut n = 1usize;
    if let Ok(rd) = fs::read_dir(hermes_root.join("profiles")) {
        for e in rd.flatten() {
            if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let p = e.path();
            if p.join("config.yaml").is_file() || p.join("SOUL.md").is_file() {
                n += 1;
            }
        }
    }
    n
}

pub fn collect(hermes_root: &Path, root: Option<&Path>) -> StackStatus {
    let mut st = StackStatus::default();

    for (name, bin) in CORE_BINS {
        let found = which(bin).is_some();
        st.binaries.push(Check {
            name: name.to_string(),
            ok: found,
            required: true,
            detail: which(bin)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "missing".to_string()),
        });
    }
    for (name, bin) in OPTIONAL_BINS {
        let found = which(bin).is_some();
        st.binaries.push(Check {
            name: name.to_string(),
            ok: found,
            required: false,
            detail: if found {
                which(bin)
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            } else {
                "not installed".to_string()
            },
        });
    }

    for unit in UNITS {
        st.services.push(service_check(unit));
    }

    st.hubs.push(hub_check(
        "powerkit-hub :8788",
        8788,
        "/health",
        "powerkit-hub.service",
        false,
    ));
    st.hubs.push(hub_check(
        "lobby-hub :8790",
        8790,
        "/health",
        "lobby-hub.service",
        false,
    ));
    st.hubs.push(hub_check(
        "free-council-serve :37905",
        37905,
        "/",
        "free-council-serve.service",
        true,
    ));

    st.profiles = profile_count(hermes_root);
    st.profiles_ok = st.profiles >= 1;

    let packs_root = root
        .map(|p| p.to_path_buf())
        .unwrap_or_else(crate::littlebit_packs::default_root);
    match crate::littlebit::packs_verify() {
        Ok(rep) => {
            st.packs_ok = crate::littlebit_packs::verify_report_ok(&rep);
            st.packs_count = rep.pack_count.max(rep.reports.len());
            st.packs_detail = format!(
                "{} pack(s) verified under {}",
                st.packs_count,
                packs_root.display()
            );
        }
        Err(e) => {
            st.packs_ok = false;
            st.packs_detail = e;
        }
    }

    let core_bins = st.binaries.iter().filter(|c| c.required).all(|c| c.ok);
    let services_ok = st.services.iter().all(|c| c.ok);
    let hubs_ok = st.hubs.iter().all(|c| c.ok);
    st.core_ok = core_bins && st.profiles_ok && st.packs_ok;
    st.ok = st.core_ok && services_ok && hubs_ok;
    st
}

pub fn collect_default() -> StackStatus {
    collect(&hermes_home(), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_systemd_active_output() {
        assert!(is_unit_active_output("active\n"));
        assert!(!is_unit_active_output("inactive\n"));
        assert!(!is_unit_active_output("failed"));
        assert!(!is_unit_active_output(""));
    }

    #[test]
    fn summary_and_table_render_checks() {
        let st = StackStatus {
            ok: true,
            core_ok: true,
            binaries: vec![Check {
                name: "lobby".into(),
                ok: true,
                required: true,
                detail: "/bin/lobby".into(),
            }],
            services: vec![Check {
                name: "lobby-hub.service".into(),
                ok: true,
                required: true,
                detail: "active".into(),
            }],
            hubs: vec![Check {
                name: "lobby-hub :8790".into(),
                ok: true,
                required: true,
                detail: "-> 200".into(),
            }],
            profiles: 3,
            profiles_ok: true,
            packs_ok: true,
            packs_detail: "2 pack(s) verified".into(),
            packs_count: 2,
        };
        let s = st.summary();
        assert!(s.contains("stack OK"));
        assert!(s.contains("3 profile(s)"));
        assert!(s.contains("packs ok (2)"));
        let t = st.table();
        assert!(t.contains("binaries:"));
        assert!(t.contains("/bin/lobby"));
        assert!(t.contains("lobby-hub.service"));
    }

    #[test]
    fn probe_http_reads_a_loopback_response() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0u8; 256];
                let _ = s.read(&mut buf);
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nok\n");
            }
        });
        let (status, body) = probe_http(port, "/health", Duration::from_millis(1000)).unwrap();
        assert!(status.contains("200"), "{status}");
        assert_eq!(body, "ok");
        t.join().ok();
    }

    #[test]
    fn counts_default_plus_profile_dirs() {
        let root = std::env::temp_dir().join(format!("pk-stack-count-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("profiles/a")).unwrap();
        fs::create_dir_all(root.join("profiles/b")).unwrap();
        fs::create_dir_all(root.join("profiles/.hidden")).unwrap();
        fs::create_dir_all(root.join("profiles/c")).unwrap();
        fs::write(root.join("profiles/a/config.yaml"), "model: {}\n").unwrap();
        fs::write(root.join("profiles/b/SOUL.md"), "# b\n").unwrap();
        assert_eq!(profile_count(&root), 3);
        let _ = fs::remove_dir_all(&root);
    }
}
