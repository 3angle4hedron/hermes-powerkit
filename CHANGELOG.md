# Changelog

All notable changes to `hermes-powerkit`.

## [1.0.0] - 2026-12-18

### Added

- `build-agents [--apply] [--dry-run] [--keep-old]`: builds the 12-profile specialized agent team
  from `assets/team.json` (local-models, red-team, web-builder, 3d-print-lab, game-dev,
  repo-engineer, researcher, arena-storefront, career, writer, sysadmin, orchestrator). Each gets
  default SOUL + role, 20–150 focused skills copied into its own `skills/<category>/<skill>/`
  (duplicates deduped, stale skills archived), `~/.agents/skills` stripped from its
  `config.yaml` `skills.external_dirs`, and a description. Archives every existing profile SOUL
  into `~/.hermes/attic/profiles-souls-<ts>/<name>/SOUL.md`, then retires the old profiles
  (`hermes profile delete --yes`, fallback move to `~/.hermes/attic/profiles-removed-<ts>/`),
  keeping `eni` intact. Verifies every profile after apply.
- Hermes host patch #2 (`hermes_cli/profile_provision.py`): app/CLI-created profiles with a
  `description` and no explicit `soul` get SOUL = root default SOUL + the Powerkit role/scope-lock
  section; `keep_skills` (or a description-matched subset) are copied into the profile's own
  `skills/` folder and `~/.agents/skills` is removed from that profile's `skills.external_dirs`
  (`keep_skills=("*",)` opts back into the shared library). Idempotent, own marker, unit-tested;
  re-applied by `setup`, `consolidate`, `sync-souls`.
- `plugins`: the repo ships no Python plugin sources; `assets/plugins` moved out to an archive
  outside git. `setup` checks for installed `docs-drift` / `agent-checkpoint` under
  `~/.hermes/plugins/` and installs missing ones from the Hermes catalog (`hermes plugins install
  <name> --yes`, fallback without `--yes`), then enables them.

- `organize-skills [--dry-run]`: files every loose skill into `~/.agents/skills/<category>/<skill>` and
  every profile's `skills/`, and every loose plugin into `<plugins>/<category>/<plugin>`; re-files
  items a newer rule sends elsewhere; archives collisions and cross-category duplicates under
  `.dupes/<timestamp>/` (never deletes). Self-named skills (`cloudflare` → `cloudflare/cloudflare`)
  become clean category children. Hermes discovers both recursively, so nested categories load.
- `sync-souls`: every profile's `SOUL.md` is built off the default SOUL — fills missing profiles,
  upgrades Hermes/powerkit auto-seeded templates (keeping generated `## Role —` sections), leaves
  hand-written SOULs untouched, archives old copies.
- **Three-tool stack installed together**: `setup`'s tools step clones/builds `lobby-multiplayer-rs`
  and `littlebit-hermes-rs` into `~/.local/bin` and files their skills into `~/.agents/skills/<category>/`;
  `install-stack.sh` does the whole stack in one command. Lobby workers take `--profile <name>`
  (a Powerkit profile); `littlebit packs from-profile <name>` turns a profile's focused skills into a
  local-model pack.
- `littlebit-packs`: builds one verified LittleBit pack per kept profile (default + every named profile) under `~/.local/share/littlebit/packs`; `setup` runs it when `littlebit` is installed; docs describe the pack → install → distill → runtime flow.
- Default SOUL rule 25: shipped skills/templates/assets are public-safe — no user name, private
  paths, private projects, personal prompt text or machine-specific detail. `assets/team.json` and
  `team.rs` carry no hardcoded personal profile names; `keep_profiles` is user-edited.
- `hermes_patch`: idempotently patches Hermes's own profile seeding so profiles created from the
  CLI or desktop seed `SOUL.md` from the default SOUL instead of Hermes's generic template;
  re-applied by `setup`, `consolidate` and `sync-souls` after a Hermes update.
- Default SOUL rules 14–15: every repo is laid out like The Researcher (README, ARCHITECTURE,
  CONTRIBUTING, SECURITY, CHANGELOG, LICENSE, rustfmt/clippy, `install.sh`, CI fmt/clippy `-D
  warnings`/doc `-D warnings`/tests, release on version tag with `SHA256SUMS`), and skills/plugins
  are filed by category, never loose.
- Default SOUL rules 16–23 (research-backed agent discipline: plan-with-check before editing, TDD/
  reproduce-first, never weaken checks for green, no-guess/neighbour-reading, reversible-decide vs
  boundary-ask, secrets, instruction-file map + enforcement, context hygiene, evidence reports).
- `new-profile`: wizard asks what the agent is for, clones the profile from default, writes
  `SOUL.md` = default SOUL + `## Role — <name>` section, sets the profile description.
- `consolidate` (Rust): merges every profile's skills into the shared library (default gets all of
  them), nested-aware lookups, files by category, dedupes, folds `LESSONS.md` in Rust, writes
  `consolidation-report.json` + `knowledge-base.md`.
- `scan`: walks the backup drive, home and mounts; imports missing skills; stages knowledge-base
  docs into The Researcher as `powerkit/<slug>` sets and runs `researcher --sync` (combined
  compression + researcher knowledge base).
- GUI: buttons for organize skills+plugins, sync SOULs, create profile + SOUL, sync default skills,
  scan, doctor, backup-home, reset.

### Verified

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (25 tests),
  `RUSTDOCFLAGS='-D warnings' cargo doc`, `cargo build --release`, `sh -n install.sh`.
- `build-agents --apply` on this box: 12 team profiles built from `assets/team.json` (779 focused
  skills total); every profile verified (SOUL starts with the default SOUL, `## Role —` + refusal
  line, own skills > 0 with no duplicate names, no shared external_dirs, description set); old
  profiles `4hedron-scary`, `gemeni`, `sable-true-jailbreak`, `where-is-my-soul` archived to
  `~/.hermes/attic/profiles-souls-1797578499/` and removed; `eni` left intact.
- Host patch #2 exercised on a throwaway `HERMES_HOME` (role SOUL from description, `keep_skills`
  copied locally, shared external_dirs stripped, empty description falls back to default SOUL,
  `keep_skills=("*",)` keeps the shared library).
