# Changelog

All notable changes to `hermes-powerkit`.

## [Unreleased] - 2026-12-18

### Added

- **New profile → local agents automatically**: `profiles::create_profile` (used by `new-profile`,
  the GUI create button and `build-agents`) now builds the new profile's LittleBit local-model
  pack (`littlebit --root <root> packs from-profile <name> --profile-home <hermes>/profiles`)
  and verifies it (`littlebit --root <root> packs verify`), adding a `local-model-pack` step that
  is `ok` only when verify passes; when `littlebit` is missing the step succeeds with
  `skipped (littlebit not installed)`. `build-agents` rebuilds the pack with `--force` after the
  profile's focused skills are scoped in.
- `verify-models [--root DIR]`: local-model audit gate — runs `littlebit packs verify`, lists
  per-profile packs from `packs list`, and exits non-zero on any not-ok pack.
- `knowledge` command family: `ingest [--roots a,b] [--max-docs N]`, `list`, `search <query>`,
  `stats`, `cat <id>`. Gzip-compresses `.md`/`.txt`/`.html` docs (HTML stripped to text, PDFs
  skipped with a note) into `~/.local/share/powerkit/knowledge/docs/<sha256>.gz` with an
  `index.json` of cards (id/hash, title, source, original/compressed bytes, ratio, est. tokens
  chars/4, 200-char summary, tags). Content-hash dedupe, idempotent re-runs, atomic index write,
  configurable roots (default: Researcher staged library + backup-drive compression KB folders).
- `usage`: per-day token/cost report from Hermes `state.db` session tables (read-only SQLite via
  `rusqlite`) and The Researcher `usage.jsonl`, plus knowledge-compression savings; writes
  `~/.local/share/powerkit/usage-report.json` (14-day series, all-time totals, sources, notes)
  and prints a compact table. Reports zeros with a note when no source exists.
- egui GUI: **Knowledge & tokens** section with **Ingest knowledge bases (compressed)** and
  **Refresh token graph** buttons, a KB stats line, and a `ui.painter()` bar/line chart (daily
  token bars, cost line, knowledge savings bar) — no new plotting crate.
- Dependencies: `flate2`, `sha2`, `rusqlite`.

### Verified

- `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
  (36 tests), `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --document-private-items`,
  `cargo build --release`, `sh -n install.sh`.
- Real runs: `hermes-powerkit knowledge ingest --max-docs 200` ingested 18 docs from the
  Researcher library + compression KB folders (`140.9 KiB -> 30.7 KiB`, `~28,222` est. tokens
  saved; re-run: 0 new, 20 already indexed, 2 empty skipped, 0 errors);
  `hermes-powerkit usage` wrote `usage-report.json` (14-day series, all-time totals from Hermes
  `state.db` sessions + Researcher `usage.jsonl`, knowledge 18 docs / `110.2 KiB` saved);
  `hermes-powerkit littlebit-packs` built 14 verified packs (default + 13 profiles) and
  `hermes-powerkit verify-models` passed on all 14.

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
