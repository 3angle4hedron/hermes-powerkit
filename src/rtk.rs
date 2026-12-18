//! RTK (rtk-ai/rtk, Apache-2.0) binary + the `rtk-rewrite` Hermes plugin.
//!
//! RTK rewrites common dev commands (`ls`, `grep`, `git status`, `cargo test`, ...) into
//! compact output before it reaches the model. The Hermes plugin
//! (`kerrz2020/hermes-rtk-rewrite`, a community mirror of upstream's `hooks/hermes/rtk-rewrite`)
//! registers a fail-open `pre_tool_call` hook that sends each terminal command through
//! `rtk rewrite`; when the binary is missing or errors the original command runs unchanged.
//!
//! This step installs the pinned release binary checksum-verified into `~/.local/bin/rtk` and
//! the plugin at the reviewed commit sha into `~/.hermes/plugins/rtk-rewrite`, enabled. Both
//! halves are idempotent: a matching binary and an installed plugin are left alone.

use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::util::Step;

/// Pinned RTK release — same pin the plugin's `scripts/update.sh` validates against.
pub const RTK_VERSION: &str = "0.49.0";
/// Directory / manifest name of the Hermes plugin.
pub const RTK_PLUGIN_NAME: &str = "rtk-rewrite";
/// Plugin source (`owner/repo` for `hermes plugins install`).
pub const RTK_PLUGIN_REPO: &str = "kerrz2020/hermes-rtk-rewrite";
/// Reviewed plugin commit — the sha the Hermes plugin catalog records for `rtk-rewrite`.
pub const RTK_PLUGIN_REF: &str = "4c5f8a5abdfd7980cba5ef02df86b8efe52c00d6";

/// Release asset for a Linux arch (the musl x86_64 tarball is static; the arm build is gnu).
pub fn asset_for_arch(arch: &str) -> Option<&'static str> {
    match arch {
        "x86_64" => Some("rtk-x86_64-unknown-linux-musl.tar.gz"),
        "aarch64" => Some("rtk-aarch64-unknown-linux-gnu.tar.gz"),
        _ => None,
    }
}

/// Pull the hex digest for *asset* out of an RTK release `checksums.txt` body.
pub fn checksum_for(checksums: &str, asset: &str) -> Option<String> {
    checksums.lines().find_map(|line| {
        let mut it = line.split_whitespace();
        let hash = it.next()?;
        let name = it.next()?.trim_start_matches('*');
        (name == asset && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

/// Whether `rtk --version` output names the pinned version (`rtk 0.49.0`).
pub fn version_matches(version_output: &str) -> bool {
    version_output
        .split_whitespace()
        .any(|tok| tok == RTK_VERSION)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

/// Whether the `rtk-rewrite` plugin manifest sits under *plugins_root* (any category depth).
pub fn plugin_installed(plugins_root: &Path) -> bool {
    crate::setup::find_plugin_dir(plugins_root, RTK_PLUGIN_NAME).is_some()
}

fn download(url: &str, dest: &Path) -> anyhow::Result<()> {
    let dest_s = dest.to_string_lossy().to_string();
    let (ok, out) = crate::util::sh("curl", &["-fsSL", "--max-time", "120", "-o", &dest_s, url]);
    if !ok {
        anyhow::bail!("download failed: {}", out.lines().last().unwrap_or(""));
    }
    Ok(())
}

fn install_rtk(local_bin: &Path) -> anyhow::Result<String> {
    let arch = std::env::consts::ARCH;
    let asset = asset_for_arch(arch).ok_or_else(|| anyhow::anyhow!("unsupported arch {arch}"))?;
    let base = format!("https://github.com/rtk-ai/rtk/releases/download/v{RTK_VERSION}");
    let tmp = std::env::temp_dir().join(format!("pk-rtk-{}", crate::util::now_ts()));
    let _ = fs::create_dir_all(&tmp);
    let result = (|| -> anyhow::Result<String> {
        let archive = tmp.join(asset);
        let checksums = tmp.join("checksums.txt");
        download(&format!("{base}/{asset}"), &archive)?;
        download(&format!("{base}/checksums.txt"), &checksums)?;
        let text = fs::read_to_string(&checksums)?;
        let expected = checksum_for(&text, asset)
            .ok_or_else(|| anyhow::anyhow!("no checksum for {asset} in checksums.txt"))?;
        let got = sha256_hex(&fs::read(&archive)?);
        if got != expected {
            anyhow::bail!("checksum mismatch for {asset}: expected {expected}, got {got}");
        }
        let (ok, out) = crate::util::sh(
            "tar",
            &[
                "-xzf",
                &archive.to_string_lossy(),
                "-C",
                &tmp.to_string_lossy(),
            ],
        );
        if !ok {
            anyhow::bail!("tar failed: {}", out.lines().last().unwrap_or(""));
        }
        let src = tmp.join("rtk");
        if !src.is_file() {
            anyhow::bail!("rtk binary not found in {asset}");
        }
        let dest = local_bin.join("rtk");
        fs::copy(&src, &dest)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
        }
        Ok(format!(
            "rtk: {RTK_VERSION} (checksum ok) -> {}",
            dest.display()
        ))
    })();
    let _ = fs::remove_dir_all(&tmp);
    result
}

/// Install/keep RTK + the `rtk-rewrite` Hermes plugin. Idempotent; network-gated.
pub fn ensure(hermes_home: &Path, local_bin: &Path, skip_network: bool) -> Step {
    let _ = fs::create_dir_all(local_bin);
    let mut notes: Vec<String> = Vec::new();
    let mut ok = true;

    // 1. the RTK binary — pinned release, checksum-verified
    let current =
        crate::util::which("rtk").map(|p| crate::util::sh(&p.to_string_lossy(), &["--version"]).1);
    match current {
        Some(out) if version_matches(&out) => notes.push(format!("rtk: present ({RTK_VERSION})")),
        Some(out) if skip_network => notes.push(format!(
            "rtk: {} (network skipped, need {RTK_VERSION})",
            out.lines().next().unwrap_or("present").trim()
        )),
        None if skip_network => notes.push("rtk: missing (network skipped)".to_string()),
        _ => match install_rtk(local_bin) {
            Ok(msg) => notes.push(msg),
            Err(e) => {
                notes.push(format!("rtk: {e}"));
                ok = false;
            }
        },
    }

    // 2. the rtk-rewrite Hermes plugin — catalog sha, enabled
    let plugins_root = hermes_home.join("plugins");
    let _ = fs::create_dir_all(&plugins_root);
    let hermes = crate::util::which("hermes")
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "hermes".to_string());
    if plugin_installed(&plugins_root) {
        let _ = crate::util::sh_home(
            &hermes,
            &["plugins", "enable", RTK_PLUGIN_NAME],
            hermes_home,
        );
        notes.push(format!("{RTK_PLUGIN_NAME}: present"));
    } else if skip_network {
        notes.push(format!("{RTK_PLUGIN_NAME}: missing (network skipped)"));
    } else {
        let mut res = crate::util::sh_home(
            &hermes,
            &[
                "plugins",
                "install",
                RTK_PLUGIN_REPO,
                "--ref",
                RTK_PLUGIN_REF,
                "--enable",
                "--yes-deps",
            ],
            hermes_home,
        );
        if !res.0 {
            res = crate::util::sh_home(
                &hermes,
                &[
                    "plugins",
                    "install",
                    RTK_PLUGIN_REPO,
                    "--ref",
                    RTK_PLUGIN_REF,
                    "--enable",
                ],
                hermes_home,
            );
        }
        if res.0 && plugin_installed(&plugins_root) {
            let _ = crate::util::sh_home(
                &hermes,
                &["plugins", "enable", RTK_PLUGIN_NAME],
                hermes_home,
            );
            notes.push(format!(
                "{RTK_PLUGIN_NAME}: installed @ {} and enabled",
                &RTK_PLUGIN_REF[..7]
            ));
        } else {
            notes.push(format!(
                "{RTK_PLUGIN_NAME}: install failed ({})",
                res.1.lines().last().unwrap_or("")
            ));
            ok = false;
        }
    }

    Step::new("rtk", ok, notes.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_supported_linux_arches() {
        assert_eq!(
            asset_for_arch("x86_64"),
            Some("rtk-x86_64-unknown-linux-musl.tar.gz")
        );
        assert_eq!(
            asset_for_arch("aarch64"),
            Some("rtk-aarch64-unknown-linux-gnu.tar.gz")
        );
        assert_eq!(asset_for_arch("riscv64"), None);
    }

    #[test]
    fn parses_pinned_checksum_from_release_file() {
        let text = "\
49c2d021956d049d08593ff7745b1aaa85e799159a635d8b1f1d41e7274914fc  rtk-0.49.0-1.x86_64.rpm
7278231dfd7e6a730a4ab7f847b195bcf02289c2d57622b0dab75a6411100c8f  rtk-x86_64-unknown-linux-musl.tar.gz
";
        assert_eq!(
            checksum_for(text, "rtk-x86_64-unknown-linux-musl.tar.gz").as_deref(),
            Some("7278231dfd7e6a730a4ab7f847b195bcf02289c2d57622b0dab75a6411100c8f")
        );
        assert_eq!(checksum_for(text, "other.tar.gz"), None);
    }

    #[test]
    fn rejects_non_64_hex_checksum_lines() {
        let text = "deadbeef  rtk-x86_64-unknown-linux-musl.tar.gz\n";
        assert_eq!(
            checksum_for(text, "rtk-x86_64-unknown-linux-musl.tar.gz"),
            None
        );
    }

    #[test]
    fn version_output_matches_only_the_pinned_release() {
        assert!(version_matches("rtk 0.49.0"));
        assert!(!version_matches("rtk 1.4.0"));
        assert!(!version_matches(""));
    }

    #[test]
    fn sha256_hex_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn plugin_detected_under_plugins_root_at_any_depth() {
        let root = std::env::temp_dir().join(format!("pk-rtk-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        assert!(!plugin_installed(&root));
        let flat = root.join("rtk-rewrite");
        fs::create_dir_all(&flat).unwrap();
        fs::write(flat.join("plugin.yaml"), "name: rtk-rewrite\n").unwrap();
        assert!(plugin_installed(&root));

        let _ = fs::remove_dir_all(&root);
        let nested = root.join("tools/rtk-rewrite");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("plugin.yaml"), "name: rtk-rewrite\n").unwrap();
        assert!(plugin_installed(&root));
        let _ = fs::remove_dir_all(&root);
    }
}
