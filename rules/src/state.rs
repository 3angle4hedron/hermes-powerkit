//! Persistent auto-ingest state at `~/.local/share/hermes-rules/state.json`.

use std::collections::BTreeMap;
use std::fs;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::paths::Ctx;
use crate::util::write_atomic;

fn default_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunRecord {
    pub at: String,
    pub new: usize,
    pub skipped: usize,
    pub retired: usize,
    pub over_budget: bool,
    pub new_slugs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct State {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub last_run: Option<String>,
    /// `LESSONS.md` path (relative to the skills dir) → SHA-256 of every bullet currently seen.
    #[serde(default)]
    pub lessons_seen: BTreeMap<String, Vec<String>>,
    /// Audit finding code → message hash when it was processed.
    #[serde(default)]
    pub audit_seen: BTreeMap<String, String>,
    /// Rule-candidate file name → content hash when it was processed.
    #[serde(default)]
    pub corrections_seen: BTreeMap<String, String>,
    #[serde(default)]
    pub history: Vec<RunRecord>,
}

impl Default for State {
    fn default() -> Self {
        State {
            version: 1,
            last_run: None,
            lessons_seen: BTreeMap::new(),
            audit_seen: BTreeMap::new(),
            corrections_seen: BTreeMap::new(),
            history: Vec::new(),
        }
    }
}

impl State {
    /// Load state; a missing or corrupt file yields a fresh state (warn on corrupt).
    pub fn load(ctx: &Ctx) -> (State, Option<String>) {
        let path = ctx.state_path();
        match fs::read_to_string(&path) {
            Ok(s) => match serde_json::from_str::<State>(&s) {
                Ok(st) => (st, None),
                Err(e) => (
                    State::default(),
                    Some(format!(
                        "state {} corrupt ({e}); starting fresh",
                        path.display()
                    )),
                ),
            },
            Err(_) => (State::default(), None),
        }
    }

    pub fn save(&self, ctx: &Ctx) -> Result<()> {
        let path = ctx.state_path();
        let json = serde_json::to_string_pretty(self)?;
        write_atomic(&path, &(json + "\n"), 0o644)
            .with_context(|| format!("write {}", path.display()))
    }

    /// Append one line to the auto log.
    pub fn log_line(ctx: &Ctx, line: &str) {
        let path = ctx.auto_log();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        use std::io::Write as _;
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "{line}");
        }
    }
}
