# hermes-powerkit v1.0.0

First tagged release of the Rust Hermes Powerkit: profiles, skills, local models, knowledge
compression, token switch, hub and the egui app.

## Added

- **12-profile agent team builder** (`build-agents`): builds the team from `assets/team.json`
  (local-models, red-team, web-builder, 3d-print-lab, game-dev, repo-engineer, researcher,
  arena-storefront, career, writer, sysadmin, orchestrator), each with the default SOUL + role and
  20–150 focused skills copied into its own `skills/` folder; archives old profiles to `~/.hermes/attic/`.
- **Profile provisioning patch**: app/CLI-created profiles with a description inherit the default
  SOUL + Powerkit role section and their focused skills; re-applied by `setup`, `consolidate` and
  `sync-souls`.
- **Skills and plugin organisation**: `organize-skills` files loose skills and plugins by category,
  dedupes, archives collisions; `sync-souls` rebuilds profile SOULs from the default SOUL while
  keeping generated role sections.
- **Stack tools installed together**: `setup` / `install-stack.sh` install `lobby-multiplayer-rs`
  and `littlebit-hermes-rs` into `~/.local/bin`; `littlebit-packs` builds a verified LittleBit pack
  per profile.
- **Consolidate** in Rust with nested-aware skill merge, dedupe, LESSONS folding,
  `consolidation-report.json` and `knowledge-base.md`; `scan` stages knowledge bases for
  researcher sync.
- **egui GUI** with buttons for organise skills/plugins, sync SOULs, create profile, scan, doctor,
  backup and reset.
- Default SOUL rules for repo layout, agent discipline, public-safe shipped assets (#25), and
  `hermes_patch` for profile seeding.
- `new-profile` wizard.

## Verified

- `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
  (25 tests), `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --document-private-items`,
  `cargo build --release --locked`, `sh -n install.sh`.
- `build-agents --apply` built and verified 12 profiles from `assets/team.json`.

## Artifacts

- `hermes-powerkit-1.0.0-x86_64-linux.tar.gz`
- `SHA256SUMS`

## Notes

- Linux x86_64 only; the binary uses Unix file modes and `/proc/mounts`.
