# Changelog

All notable changes to `hermes-powerkit`.

## [1.0.0] - 2026-12-18

### Added

- `organize-skills [--dry-run]`: files every loose skill into `~/.agents/skills/<category>/<skill>` and
  every profile's `skills/`, and every loose plugin into `<plugins>/<category>/<plugin>`; re-files
  items a newer rule sends elsewhere; archives collisions and cross-category duplicates under
  `.dupes/<timestamp>/` (never deletes). Self-named skills (`cloudflare` → `cloudflare/cloudflare`)
  become clean category children. Hermes discovers both recursively, so nested categories load.
- `sync-souls`: every profile's `SOUL.md` is built off the default SOUL — fills missing profiles,
  upgrades Hermes/powerkit auto-seeded templates (keeping generated `## Role —` sections), leaves
  hand-written SOULs untouched, archives old copies.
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

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (16 tests),
  `RUSTDOCFLAGS='-D warnings' cargo doc`, `cargo build --release`, `sh -n install.sh`.
