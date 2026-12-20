//! `hermes-rules` library: canonical SOUL rule modules, auto-ingest, lint and deploy.
//!
//! Canonical rules live in `rules/modules/*.md`; auto-built rules live in `rules/auto/*.md`.
//! `build` renders `assets/SOUL.md`; `deploy` writes `~/.hermes/SOUL.md` (keeping the Local seat
//! section) and every profile SOUL (keeping each `## Role —` tail).

pub mod auto;
pub mod deploy;
pub mod lint;
pub mod modules;
pub mod paths;
pub mod rattle_integration;
pub mod rattle_wire;
pub mod route;
pub mod state;
pub mod status;
pub mod util;
