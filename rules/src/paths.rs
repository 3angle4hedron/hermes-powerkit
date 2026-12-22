//! Paths and host config. Everything hangs off a single `home` root so tests can point the
//! whole tool at a temp directory.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

/// Default SOUL char budget when neither the flag, the env var nor the host config sets one.
pub const DEFAULT_BUDGET_CHARS: usize = 9500;

/// Optional host config at `~/.config/hermes-rules/config.json`.
#[derive(Debug, Default, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub budget_chars: Option<usize>,
    #[serde(default)]
    pub max_new: Option<usize>,
}

impl Config {
    pub fn load(home: &Path) -> Config {
        let path = home.join(".config/hermes-rules/config.json");
        match fs::read_to_string(&path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Config::default(),
        }
    }
}

/// Resolved locations for one invocation.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub home: PathBuf,
    pub repo: PathBuf,
    pub hermes_home: PathBuf,
    pub config: Config,
    /// Login user name derived from the home path (used by the public-safe filter).
    pub login_user: String,
}

impl Ctx {
    /// Resolve from CLI overrides (`--repo`, `--home`), env vars, host config and defaults.
    pub fn resolve(cli_repo: Option<&Path>, cli_home: Option<&Path>) -> Result<Ctx> {
        let home = match cli_home {
            Some(h) => h.to_path_buf(),
            None => env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .or_else(|| {
                    #[cfg(windows)]
                    {
                        env::var_os("USERPROFILE").filter(|v| !v.is_empty())
                    }
                    #[cfg(not(windows))]
                    {
                        None
                    }
                })
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(".")),
        };
        let config = Config::load(&home);
        let repo = if let Some(r) = cli_repo {
            r.to_path_buf()
        } else if let Some(r) = env::var_os("HERMES_RULES_REPO") {
            PathBuf::from(r)
        } else if let Some(r) = config.repo.as_deref() {
            PathBuf::from(expand_tilde(r, &home))
        } else {
            let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            if cwd.join("rules/modules").is_dir() {
                cwd
            } else {
                home.join("projects/hermes-powerkit")
            }
        };
        let hermes_home = if cli_home.is_some() {
            home.join(".hermes")
        } else {
            match env::var_os("HERMES_HOME") {
                Some(h) => {
                    // A profile dir (…/.hermes/profiles/<name>) resolves to the Hermes root, the
                    // same rule hermes-powerkit uses.
                    let p = PathBuf::from(h);
                    let is_profile = p
                        .parent()
                        .and_then(|x| x.file_name())
                        .map(|n| n == "profiles")
                        .unwrap_or(false);
                    if is_profile {
                        p.parent()
                            .and_then(|x| x.parent())
                            .map(PathBuf::from)
                            .unwrap_or(p)
                    } else {
                        p
                    }
                }
                None => {
                    #[cfg(windows)]
                    let win_hermes = env::var_os("LOCALAPPDATA")
                        .filter(|v| !v.is_empty())
                        .map(|la| PathBuf::from(la).join("hermes"))
                        .filter(|p| p.join("config.yaml").is_file() || p.join("hermes-agent").is_dir());
                    #[cfg(not(windows))]
                    let win_hermes: Option<PathBuf> = None;
                    win_hermes.unwrap_or_else(|| home.join(".hermes"))
                }
            }
        };
        let login_user = home
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        Ok(Ctx {
            home,
            repo,
            hermes_home,
            config,
            login_user,
        })
    }

    /// Fail loudly when the repo has no rule modules.
    pub fn require_repo(&self) -> Result<()> {
        let m = self.modules_dir();
        if !m.is_dir() {
            bail!(
                "no rule modules at {} — pass --repo or set HERMES_RULES_REPO",
                m.display()
            );
        }
        Ok(())
    }

    pub fn modules_dir(&self) -> PathBuf {
        self.repo.join("rules/modules")
    }
    pub fn auto_dir(&self) -> PathBuf {
        self.repo.join("rules/auto")
    }
    pub fn assets_soul(&self) -> PathBuf {
        self.repo.join("assets/SOUL.md")
    }
    pub fn root_soul(&self) -> PathBuf {
        self.hermes_home.join("SOUL.md")
    }
    pub fn profiles_dir(&self) -> PathBuf {
        self.hermes_home.join("profiles")
    }
    pub fn state_dir(&self) -> PathBuf {
        self.home.join(".local/share/hermes-rules")
    }
    pub fn state_path(&self) -> PathBuf {
        self.state_dir().join("state.json")
    }
    pub fn auto_log(&self) -> PathBuf {
        self.state_dir().join("auto.log")
    }
    pub fn attic(&self) -> PathBuf {
        self.home.join("attic")
    }
    pub fn skills_dir(&self) -> PathBuf {
        self.home.join(".agents/skills")
    }
    pub fn audit_reports_dir(&self) -> PathBuf {
        self.home.join(".local/share/audit-agent/reports")
    }
    pub fn candidates_dir(&self) -> PathBuf {
        self.hermes_home.join("rule-candidates")
    }
    /// Always-on core rules block written by `deploy` (`<hermes_home>/rules/core.md`).
    pub fn core_rules_path(&self) -> PathBuf {
        self.hermes_home.join("rules/core.md")
    }
    /// Machine rule index (`~/.local/share/powerkit/rules-index.json`).
    pub fn rules_index_path(&self) -> PathBuf {
        crate::route::index_path(&self.home)
    }

    /// Budget chars and where the value came from: `flag`, `env`, `config` or `default`.
    pub fn budget(&self, flag: Option<usize>) -> (usize, String) {
        if let Some(b) = flag {
            return (b, "flag".to_string());
        }
        if let Ok(v) = env::var("HERMES_RULES_BUDGET") {
            if let Ok(n) = v.trim().parse::<usize>() {
                return (n, "env".to_string());
            }
        }
        if let Some(b) = self.config.budget_chars {
            return (b, "config".to_string());
        }
        (DEFAULT_BUDGET_CHARS, "default".to_string())
    }
}

fn expand_tilde(s: &str, home: &Path) -> String {
    if let Some(rest) = s.strip_prefix("~/") {
        home.join(rest).to_string_lossy().to_string()
    } else {
        s.to_string()
    }
}

/// Read a file, mapping the io error to a readable anyhow error.
pub fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).with_context(|| format!("read {}", path.display()))
}
