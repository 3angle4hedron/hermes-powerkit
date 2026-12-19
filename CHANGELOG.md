# Changelog

All notable changes to `hermes-powerkit`.

## [Unreleased] - 2026-12-18

### Changed

- **Stock agents upgraded — rich role SOULs for all 12 profiles.** `assets/team.json` now carries a
  `soul` block per profile (identity, when-to-use triggers, numbered operating procedure, a
  default-load skill shortlist validated against the profile's own resolved skills, output format,
  hand-off to the master brain + owner map, guardrails, voice rules, example prompts). The role
  renderer (`profiles::role_prompt_with`, `build_soul_with`) appends these sections to the
  generated `## Role —` tail; profiles without a `soul` block keep the short role. Team SOULs are
  built from the default SOUL **without** the root-only `## Local seat` overlay so the rules deploy
  (`merge_profile`) stays byte-identical and `guard` reports `IN SYNC 17/17`. New
  `build-agents --souls-only --apply` refreshes only team SOUL + description (old SOUL archived
  under `attic/team-<name>-<ts>/`) and leaves each profile's skills/plugins untouched; the manifest
  also selects the top-level shared skills the profiles already carry (`web-pentest`,
  `blender-asset-qa`, resume/career skills, `copywriting`, `writing-clearly-and-concisely`) so a
  full `build-agents --apply` no longer archives them. Manifest validation rejects a `soul` block
  missing any section or naming an unselected skill. Docs `STOCK-VS-PRIVATE.md`, `COMMANDS.md`,
  `MANUAL.md` list the actual 12 stock roles.

### Added

- **Stock Sidebar plugin (`sidebar`).** The full left sidebar (every Hermes screen — built-in
  desktop views plus installed plugin pages, grouped Workspace / Tools / System) now ships in
  `assets/sidebar/` and is installed by `setup` and the new
  `sidebar [--dry-run] [--json]` command: the agent half (`plugin.yaml`, `__init__.py`,
  `dashboard/` with `GET /api/plugins/sidebar/items`) goes to `~/.hermes/plugins/sidebar/`, the
  desktop half goes to `~/.hermes/desktop-plugins/sidebar/plugin.js` as a **standalone**
  desktop plugin (no `.hermes-package.json` marker, no `plugins/sidebar/desktop/` source), and
  `sidebar` is appended to `plugins.enabled` in the default home and every profile config
  (idempotent, comments preserved). Why standalone: the Hermes desktop reconcile pass stamps
  `.hermes-package.json` on a unified package's desktop half and `readFolderIdentity()` maps
  that marker to `defaultEnabled: false` (opt-in), which left the sidebar disabled until
  toggled; a stale marker / `plugins/sidebar/desktop/` is archived (never deleted).
  `doctor` reports `doctor:sidebar` (files, marker absent, no unified half source, enabled).
- **Sidebar plugin auto-adds every installed plugin page.** `GET /api/plugins/sidebar/items`
  now derives one entry for every installed plugin that declares a screen — a
  `dashboard/manifest.json` (`name` / `label` / `tab.path` / `sidebar.path` / `nav` / `route`) or
  a desktop `plugin.js` `ROUTES_AREA` / `SIDEBAR_NAV_AREA` contribution (including simple
  `const PATH = '/x'` aliases, e.g. design-review's `/design`), falling back to `/<plugin-name>`
  when a manifest declares no route. Merged with the 15 built-in views, de-duplicated by path
  (a built-in always wins) and sorted by group/order/label; the result is cached on an on-disk
  signature and `POST /api/plugins/sidebar/refresh` rescans immediately (the desktop half calls
  it on register). Plugin `sidebar` version 0.2.0; 19 unit tests (`python3 -m unittest -v
  test_plugin_api`), including manifest-only fixtures and the refresh endpoint.
- **RTK + `rtk-rewrite` plugin in `setup`.** `src/rtk.rs` installs the pinned RTK release
  v0.49.0 (`rtk-ai/rtk`, Apache-2.0) from upstream's GitHub release, verifies its sha256 against
  the release `checksums.txt`, and installs `~/.local/bin/rtk` (idempotent: matching version is
  left alone); then installs the `rtk-rewrite` Hermes plugin
  (`kerrz2020/hermes-rtk-rewrite` @ `4c5f8a5`, Apache-2.0) with `hermes plugins install
  kerrz2020/hermes-rtk-rewrite --ref <sha> --enable --yes-deps` when missing and enables it. The
  plugin's fail-open `pre_tool_call` hook rewrites terminal commands through `rtk rewrite`, so a
  fresh stack install gets compact command output; `doctor` now reports `rtk` and
  `rtk-rewrite`.

- **`hermes-rules` (workspace crate `rules/`) — auto-building SOUL rules.** Canonical rules live
  in `rules/modules/*.md` (preamble, stack, process, security, agents-cost, output, run,
  stack-parts, rules-system, environment); `hermes-rules build [--check]` renders
  `assets/SOUL.md` deterministically. Commands: `add` (append to a fixed module, dedupe, rebuild,
  optional `--deploy`), `auto` (scan new `LESSONS.md` bullets, latest audit-agent **blocker**
  codes via a builtin map, and `~/.hermes/rule-candidates/*.md`; condense to ≤160-char imperative
  rules, strip dates/paths/host data, skip exact/near-duplicates ≥0.55 Jaccard, write
  `rules/auto/YYYY-MM-DD-<slug>.md`, enforce the char budget by retiring oldest auto rules to
  `~/attic/rules-retired/`; dry-run unless `--apply`), `lint` (dupes, near-dupes, over budget,
  missing sections, numbering, auto shape, public-safe scan), `deploy` (root SOUL keeps the
  `## Local seat — LittleBit` section; every profile SOUL keeps its `## Role —` tail; 0600,
  backups to `~/attic/rule-deploy-<ts>/`, idempotent), `check` (drift), `status [--json]`.
  Budget: default 9500 chars, configurable via `--budget-chars`, `$HERMES_RULES_BUDGET` or
  `~/.config/hermes-rules/config.json`. `setup`/`consolidate` run `auto --apply` +
  `deploy --quiet` first; `assets/systemd/hermes-rules.timer` runs it hourly; `assets/hooks/post-commit`
  runs `build --check`; SOUL rule 71 records the contract. `install.sh` and `setup` install the
  binary; `Cargo.toml` gains a `[workspace]` with `rules` as a default member.
- `themes install [--profile NAME|--all] [--dry-run] [--json]`: copies the bundled black-purple
  skin and dashboard theme into each profile home (`skins/hermes-purple.yaml`,
  `dashboard-themes/hermes-purple.yaml`) and sets `display.skin` + `dashboard.theme` to
  `hermes-purple` only when the current value is unset, empty or `default`; a user's chosen theme
  is never overridden. `setup` runs it for all profiles; assets live in `assets/themes/`.
- `littlebit-wire [--profile NAME|--all] [--dry-run] [--json]`: sets `model.aliases.littlebit`
  (model `littlebit`, provider `custom`, base_url `http://127.0.0.1:8081/v1`, api_key `local`)
  on the default profile, every profile or one profile via `hermes config set` (pinned
  `HERMES_HOME`), falling back to a direct YAML write that preserves other keys. Appends the
  public-safe `## Local seat — LittleBit` section to each `SOUL.md` when its marker is absent
  (idempotent; existing section text untouched). `setup` runs it for all profiles after SOUL
  sync; report is per-profile human text or JSON.
- `tiny` command family: `tiny status [--json]` (best-effort `littlebit compound list --json`,
  `littlebit multi status --json`, `littlebit packs verify`), `tiny compound --name SLUG --packs
  a,b,c [--force]`, `tiny seats start --seat NAME=MODEL[:PORT] ...`, `tiny seats stop [--name]`,
  `tiny seats plan --seat ...`. Thin timeout-bounded argv wrappers with seat-spec validation and
  clear missing-binary errors. `verify-models` appends a tiny summary; `doctor` adds
  `doctor:tiny` + `doctor:stack` steps.
- egui GUI **Tiny models** panel: compound pack list, seat table (name/status/port/pid/url),
  Refresh, Build compound (name + comma packs), Start seats / Plan seats / Stop seats (path
  text fields). Start failure (missing llama-server) logs the error and still shows the dry-run
  `littlebit multi plan` output.
- `stack-status [--json]`: core binaries (`hermes-powerkit`, `littlebit`, `lobby`,
  `free-council`) + optional add-ons, user systemd units active (only when a unit file exists),
  hub health (`/health` 200 on powerkit-hub :8788 and lobby-hub :8790, free-council :37905
  reachable), profile count, LittleBit pack verify. Used by `doctor` and setup summary.
- `install-stack.sh` now builds the four core repos from latest `main` plus add-ons when present
  into `~/.local/bin`, runs setup + `littlebit-wire --all`, restarts existing user systemd units
  (`powerkit-hub`, `lobby-hub`, `free-council-serve`), and prints the verification summary
  (doctor, verify-models, stack-status, hub health).
- `docs/ONBOARD.md`: onboarding another user onto the stack — prerequisites, one-command install,
  Hermes Desktop auto-loaded plugins, dashboard `plugins.enabled` + restart cache note, phone
  hub/Tailscale URLs + APK build/install, Hermes mobile per-agent Plugins screen, free-council
  token page from `~/.hermes/free-council/serve-token`.
- Tests: LittleBit compound/seat JSON parsers, seat spec validation, argv builders, mock CLI
  wrapper (success, error payload, missing binary, timeout path), `littlebit-wire` YAML helper,
  SOUL append idempotence, all/default/single profile wiring, stack status rendering and loopback
  HTTP probe.
- `build-private-profiles [--apply] [--dry-run] [--force] [--manifest PATH] [--json]`: rebuilds
  local private profiles declared in an optional gitignored manifest at
  `~/.hermes/powerkit-private/profiles.json` (`name`, `purpose`, relative `overlay` markdown,
  `skills` = `all` / comma list / `default`). Validates names, rejects duplicates and team-managed
  names; archives existing `SOUL.md`/`config.yaml`/`.env` into
  `<install-root>/attic/private-<name>-<ts>/`; writes SOUL = default SOUL + role + `## Local build
  overlay` + overlay markdown (fresh rebuild each run; one heading, idempotent); copies the shared
  skill library (hidden `.dupes` excluded, changed files only, skipped when the profile already has
  at least as many skills) or focused skills; locks dir `700` and SOUL/config/.env `600`; rebuilds
  and verifies the LittleBit pack with `--force`. Never retires other profiles or touches
  team-managed profiles; dry run default; never prints prompt or overlay text. `setup` runs it when
  the manifest exists and the GUI has a **Build private profiles** button.
- `subscriptions` command family: `list [--json]`, `status`, `setup <id> [--run]`, `use <id>
  [--profile NAME] [--model ID]`, `providers [--json]`. Static catalog of known subscription/OAuth
  coding CLIs (claude, codex, gemini, opencode, qwen, copilot, cursor-agent, amp, goose, crush,
  aider, ollama) plus discovery from `PATH`, `~/.local/bin` CLI-like executables, `plugin.yaml`
  `cli:`/`command:`/`bin:` fields and user entries in `~/.hermes/subscriptions.json`. Auth status
  is credentials-file presence + mtime (contents never read); installed shows path + `--version`
  with a short timeout. `use` backs up the old model section to `~/.hermes/attic/`, then sets
  native provider/model via `hermes config set` (claude→anthropic, codex→openai-codex,
  qwen→qwen-oauth, ollama→custom local endpoint); delegate-only CLIs print their exact command
  and change nothing (Hermes has no `delegation.cli` key).
- `tokens` command family: `status`, `off [--profile NAME] [--mode local|off] [--local-url URL]
  [--local-model ID]`, `on [--profile NAME]`. OFF backs up the profile model section (and touched
  fallback/delegation/auxiliary sections) to `~/.hermes/attic/model-backup-<ts>.json`, writes
  `~/.hermes/token-switch.json`, and points the resolved model route at a free local endpoint
  (discovered `model.aliases.local` / loopback alias / `HERMES_LOCAL_BASE_URL` override) or a dead
  loopback endpoint, clearing fallback and explicit delegation/auxiliary provider pins so no
  metered call is made. ON restores the backed-up config exactly. Hermes has no native token/spend
  budget key; `tokens status` reports that plainly.
- egui GUI: prominent **Token usage: ON/OFF** toggle with the current provider/model label, and a
  **Subscriptions** panel listing all CLIs with installed/auth marks, **Refresh** and **Set as
  Hermes default** buttons.
- Unit tests (15 new): catalog contents, custom `subscriptions.json` parsing/merging, PATH and
  `~/.local/bin` scan with temp dirs, plugin manifest discovery, auth status parsing, Hermes
  status output parsing, wiring plans, and token-switch backup/OFF/ON exact restoration for
  default and named profiles and both local/off modes.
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

- `build-private-profiles`: unit tests cover manifest parse/validation (bad name, duplicate,
  empty purpose, bad/unknown skills, absolute/`..`/missing overlay, team-managed name, unsupported
  version, malformed JSON), absent-manifest error, dry-run no-writes (plan only, no purpose text
  printed), apply (archive of SOUL/config/.env, SOUL = default + role + overlay, shared skills
  copied with `.dupes` excluded, external_dirs stripped, modes 700/600), second-run idempotency
  (SOUL unchanged, overlay heading count 1, skills copy skipped), overlay append idempotency,
  team-managed refusal, `skills=default`, focused skill list and `--force`. Two CLI integration
  tests cover missing-manifest exit and `--dry-run`/`--json` no-writes. On this box:
  `build-private-profiles --dry-run` printed only the plan; `--apply` archived the old
  SOUL/config/.env to `attic/private-<name>-<ts>/`, wrote SOUL = default SOUL + role + one
  `## Local build overlay` heading, locked the profile dir 700 and SOUL/config/.env 600, and
  rebuilt + verified its LittleBit pack (2019 skills, verify ok); a second `--apply` left SOUL
  byte-identical (same sha256) with exactly one overlay heading and pack verify still ok.
- `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (57 unit tests + 2 CLI integration tests), `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --document-private-items`, `cargo build --release`, `sh -n install.sh`, installed to `~/.local/bin/hermes-powerkit`.
- Subscription/token verification: on a throwaway cloned profile, `tokens off --profile <name>`
  switched `hermes config get model` from `openrouter`/cloud model to `custom`/local alias
  (`http://127.0.0.1:8081/v1`) and cleared `fallback_providers` to `[]`; `tokens on` restored
  `openrouter`, the original model/base_url and fallback provider exactly. `subscriptions use
  codex|claude|ollama --profile <name>` wrote `openai-codex`/`anthropic`/`custom` provider and
  the expected model/base_url; `subscriptions use gemini` printed the CLI-delegate recipe and
  changed nothing. Throwaway profile deleted afterwards. Real installed runs:
  `hermes-powerkit subscriptions list` showed 13 entries — 12 built-ins + 1 discovered
  (`claude` 2.1.352, `codex` 0.177.4, `ollama` 0.40.18 installed; `claude`/`codex` auth files
  present; `gemini` auth file present but binary absent); `hermes-powerkit tokens status`
  reported `ON`, profile `default`, provider `openrouter`, model
  `deepseek/deepseek-v4.1-flash-1214`.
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
  keeping the default profile intact. Verifies every profile after apply.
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
  older profiles archived to `~/.hermes/attic/profiles-souls-<ts>/` and retired; the default
  profile left intact.
- Host patch #2 exercised on a throwaway `HERMES_HOME` (role SOUL from description, `keep_skills`
  copied locally, shared external_dirs stripped, empty description falls back to default SOUL,
  `keep_skills=("*",)` keeps the shared library).
