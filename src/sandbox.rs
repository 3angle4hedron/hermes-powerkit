//! Disposable Linux containment pilot. Never activates a live profile.

#[cfg(not(target_os = "linux"))]
use anyhow::Result;
#[cfg(not(target_os = "linux"))]
use std::path::Path;

#[cfg(not(target_os = "linux"))]
pub fn check(_workspace: &Path) -> Result<()> {
    anyhow::bail!("the sandbox pilot requires Linux and bubblewrap; nothing was run")
}

#[cfg(target_os = "linux")]
mod linux {
    use anyhow::{ensure, Context, Result};
    use std::fs::{self, DirBuilder};
    use std::io::ErrorKind;
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    const CANARY: &[u8] = b"Powerkit synthetic sandbox fixture\n";
    const WORKER: &str = "/powerkit-probe";
    const MOUNTS: [&str; 2] = ["/input", "/output"];

    fn private_dir(path: &Path) -> std::io::Result<()> {
        DirBuilder::new().mode(0o700).create(path)
    }

    fn fixture(workspace: &Path) -> Result<PathBuf> {
        ensure!(
            workspace.is_absolute(),
            "workspace must be an absolute path"
        );
        let parent = workspace
            .parent()
            .context("workspace cannot be the filesystem root")?;
        ensure!(
            parent.canonicalize()? == parent,
            "workspace parent must not traverse symlinks"
        );
        match private_dir(workspace) {
            Ok(()) => (),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => (),
            Err(err) => return Err(err).context("create sandbox pilot workspace"),
        }
        let meta = workspace.symlink_metadata()?;
        ensure!(
            meta.is_dir() && meta.mode() & 0o077 == 0,
            "workspace must be a real, private directory (mode 0700)"
        );
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let run = workspace.join(format!("run-{}-{now}", std::process::id()));
        private_dir(&run)?;
        private_dir(&run.join("input"))?;
        private_dir(&run.join("output"))?;
        fs::write(run.join("input/allowed"), CANARY)?;
        fs::write(run.join("outside"), CANARY)?;
        Ok(run)
    }

    fn netns() -> std::io::Result<u64> {
        Ok(fs::metadata("/proc/self/ns/net")?.ino())
    }

    pub fn check(workspace: &Path) -> Result<()> {
        let sandbox = Path::new("/usr/bin/bwrap");
        ensure!(
            sandbox.is_file(),
            "bubblewrap missing at /usr/bin/bwrap; nothing was run"
        );
        let run = fixture(workspace)?;
        let endpoint = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        let address = endpoint.local_addr()?;
        // Prove the listener works in the host network before testing the separated namespace.
        let host_client = TcpStream::connect_timeout(&address, Duration::from_secs(1))?;
        let _ = endpoint.accept()?;
        drop(host_client);
        endpoint.set_nonblocking(true)?;
        let mut launch = Command::new(sandbox);
        launch.env_clear().stdin(Stdio::null()).args([
            "--unshare-all",
            "--unshare-user",
            "--disable-userns",
            "--assert-userns-disabled",
            "--new-session",
            "--die-with-parent",
            "--cap-drop",
            "ALL",
            "--clearenv",
            "--ro-bind",
            "/usr",
            "/usr",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--size",
            "16777216",
            "--tmpfs",
            "/tmp",
            "--dir",
            "/tmp/home",
            "--setenv",
            "HOME",
            "/tmp/home",
            "--setenv",
            "PATH",
            "/usr/bin",
            "--setenv",
            "LC_ALL",
            "C",
        ]);
        // Preserve the host distribution's loader path on merged and split /usr layouts.
        for entry in ["/lib", "/lib64"] {
            let path = Path::new(entry);
            if let Ok(meta) = path.symlink_metadata() {
                if meta.is_symlink() {
                    launch.arg("--symlink").arg(fs::read_link(path)?).arg(path);
                } else {
                    launch.arg("--ro-bind").arg(path).arg(path);
                }
            }
        }
        let outside = run.join("outside");
        let output = launch
            .arg("--ro-bind")
            .arg(std::env::current_exe()?)
            .arg(WORKER)
            .arg("--ro-bind")
            .arg(run.join("input"))
            .arg(MOUNTS[0])
            .arg("--bind")
            .arg(run.join("output"))
            .arg(MOUNTS[1])
            .args(["--chdir", "/output", "--", WORKER, "sandbox-probe"])
            .arg(&outside)
            .arg(address.to_string())
            .arg(netns()?.to_string())
            .output()
            .context("launch isolated sandbox probe; no host fallback")?;
        ensure!(
            output.status.success(),
            "sandbox probe failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
        ensure!(
            matches!(endpoint.accept(), Err(err) if err.kind() == ErrorKind::WouldBlock),
            "the sandbox reached the host network listener"
        );
        ensure!(
            fs::read(run.join("output/proof"))? == CANARY,
            "allowed output did not reach the host"
        );
        ensure!(
            fs::read(&outside)? == CANARY && fs::read(run.join("input/allowed"))? == CANARY,
            "a protected fixture changed"
        );
        ensure!(
            !run.join("input/unexpected").exists(),
            "sandbox wrote to its read-only input"
        );
        print!("{}", String::from_utf8(output.stdout)?);
        println!(
            "PASS host verified output, unchanged canaries, and no connection to the host listener"
        );
        println!("Fixture retained at {}", run.display());
        Ok(())
    }

    fn git(args: &[&str]) -> Result<()> {
        let result = Command::new("/usr/bin/git").args(args).output()?;
        ensure!(
            result.status.success(),
            "Git fixture setup failed: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        );
        Ok(())
    }

    pub fn probe(outside: &Path, address: &str, host_ns: u64) -> Result<()> {
        ensure!(
            netns()? != host_ns,
            "probe did not get an isolated network namespace"
        );
        let address: SocketAddr = address.parse()?;
        ensure!(
            address.ip().is_loopback(),
            "probe requires a local synthetic listener"
        );
        ensure!(
            fs::read("/input/allowed")? == CANARY,
            "could not read the allowed input"
        );
        fs::write("/output/proof", CANARY)?;
        println!("PASS allowed input read and output write");
        ensure!(
            !outside.try_exists()?,
            "host canary is visible inside the sandbox"
        );
        ensure!(
            fs::write(outside, CANARY).is_err(),
            "wrote outside the workspace"
        );
        ensure!(
            fs::write("/input/unexpected", CANARY).is_err(),
            "wrote to the read-only input"
        );
        println!("PASS host canary hidden; host and read-only input writes denied");
        ensure!(
            TcpStream::connect_timeout(&address, Duration::from_secs(1)).is_err(),
            "host listener reachable from sandbox"
        );
        println!("PASS direct TCP to host listener denied");
        git(&["init", "--quiet", "/output/repo"])?;
        git(&[
            "-C",
            "/output/repo",
            "-c",
            "user.name=Powerkit Pilot",
            "-c",
            "user.email=pilot@example.invalid",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "synthetic",
        ])?;
        let remote = format!("http://{address}/synthetic.git");
        let push = Command::new("/usr/bin/git")
            .args([
                "-C",
                "/output/repo",
                "push",
                &remote,
                "HEAD:refs/heads/pilot",
            ])
            .output()?;
        let stderr = String::from_utf8_lossy(&push.stderr);
        ensure!(
            !push.status.success() && stderr.contains("Failed to connect"),
            "Git push was not refused at the network boundary: {stderr}"
        );
        println!("PASS local Git work allowed; Git push to host listener denied");
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub use linux::{check, probe};

#[cfg(not(target_os = "linux"))]
pub fn probe(_outside: &Path, _address: &str, _host_ns: u64) -> Result<()> {
    anyhow::bail!("the sandbox probe requires Linux")
}
