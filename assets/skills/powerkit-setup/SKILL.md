---
name: powerkit-setup
description: "Use when setting up, resetting, checking or extending a Hermes Powerkit install."
---

# Hermes Powerkit

One binary sets up Hermes Agent with consolidated SOUL, skills, compression and build rules.

```bash
hermes-powerkit setup          # ask where things go, then install + consolidate
hermes-powerkit reset          # backup, keep keys/providers, rebuild everything else
hermes-powerkit consolidate    # merge skill libraries, give default every skill, file by category, fold LESSONS.md, write report
hermes-powerkit default-skills # merge every skill from every profile into the shared library default reads
hermes-powerkit organize-skills [--dry-run]  # file every loose skill/plugin into its category folder (security/, website-builder/, …)
hermes-powerkit littlebit-packs [--force]  # verified LittleBit pack per kept profile + default (local models)
hermes-powerkit littlebit-wire [--profile NAME|--all] [--dry-run] [--json]  # model.aliases.littlebit + Local seat SOUL section for profiles
hermes-powerkit themes install [--profile NAME|--all] [--dry-run] [--json]  # bundled black-purple skin + dashboard theme (never overrides a chosen theme)
hermes-powerkit tiny status [--json]       # compound packs + multi-seat runtime + pack verify summary
hermes-powerkit tiny compound --name SLUG --packs a,b,c [--force]  # build a compound pack
hermes-powerkit tiny seats start --seat name=path[:port] ...  # start seats (littlebit multi start)
hermes-powerkit tiny seats stop [--name NAME]  # stop one seat or all
hermes-powerkit tiny seats plan --seat name=path[:port] ...  # dry-run port/memory plan
hermes-powerkit stack-status [--json]      # binaries, services, hubs /health, profiles, packs
hermes-powerkit verify-models [--root DIR] # local-model audit gate: packs verify + per-profile list, fails on any not-ok
hermes-powerkit knowledge ingest [--roots a,b] [--max-docs N]  # gzip local KB docs into ~/.local/share/powerkit/knowledge + index.json
hermes-powerkit knowledge list|search <query>|stats|cat <id>  # cards, search, compression savings, decompress one doc
hermes-powerkit usage           # per-day token/cost table (Hermes state.db + Researcher usage.jsonl) + knowledge savings report
hermes-powerkit subscriptions list|status|providers  # subscription CLI registry, auth state, native Hermes providers
hermes-powerkit subscriptions setup <id> [--run]     # print or run a CLI login command
hermes-powerkit subscriptions use <id> [--profile NAME] [--model ID]  # set native Hermes default model (backs up first)
hermes-powerkit tokens status|on|off [--profile NAME] [--mode local|off]  # token-usage ON/OFF switch (backup/restore model config)
hermes-powerkit sync-souls      # rebase every profile's SOUL.md on the default SOUL; re-apply the Hermes new-SOUL seeding patch
hermes-powerkit new-profile    # ask what the agent is for, create the profile + its SOUL, build + verify its LittleBit pack
hermes-powerkit build-agents [--apply] [--dry-run] [--keep-old]  # build the 12-profile specialized team from assets/team.json
hermes-powerkit build-private-profiles [--apply] [--dry-run] [--force] [--manifest PATH] [--json]  # rebuild local private profiles from ~/.hermes/powerkit-private/profiles.json
hermes-powerkit scan           # scan backup + home + mounts: import skills, stage knowledge bases for The Researcher
hermes-powerkit backup-home    # list (or --apply) home builds that belong on the backup drive
hermes-powerkit doctor         # verify tools, config, LSP, plugins, researcher, noname
hermes-powerkit gui            # egui window with checkboxes for every step

# SOUL rules build themselves (`hermes-rules`, workspace crate `rules/`)
hermes-rules build [--check]          # assemble assets/SOUL.md from rules/modules/*.md + rules/auto/*.md
hermes-rules add "<rule>" [--section S] [--slug S] [--source S] [--deploy]  # append to a fixed module, dedupe
hermes-rules auto [--apply] [--max-new N] [--budget-chars N]  # lessons + audit blockers + corrections -> compact rules (dry-run default)
hermes-rules lint [--strict]          # dupes, over budget, missing sections, numbering, public-safe
hermes-rules deploy [--dry-run] [--quiet]  # root SOUL (+Local seat) and every profile SOUL (+Role tail)
hermes-rules check [--json]           # modules -> assets -> root -> profiles drift check
hermes-rules status [--json]          # modules, budget, deploy drift, auto history, timer, hook
```

## What setup installs

- `SOUL.md` — merged soul prompt (direct + lean voice + build rules).
- `AGENTS.md` — shared working rules (Rust only, egui, Ghidra, ask-where, no double-stacking).
- Skills: `powerkit-build-rules`, `powerkit-setup`, `prior-art-lookup`, `repo-context-packing`, `verified-build-loop`, plus The Researcher's `/researcher`, `/load-context`, `/mark`, `/topic` skills.
- Tools: `squeeze`, `atlas`, `researcher` (LudaLunizz/the-researcher), `noname` (noname-tools/noname), `rtk` (rtk-ai/rtk, Apache-2.0) pinned v0.49.0, checksum-verified from the upstream release into `~/.local/bin/rtk`.
- Hermes config: bigger read/tool-output windows, compaction at 0.55 → 0.2, LSP wait 25 s, shared skill dir, plugin auto-apply.
- Stock black-purple theme: `themes install --all` copies `skins/hermes-purple.yaml` + `dashboard-themes/hermes-purple.yaml` into each profile home and sets `display.skin` / `dashboard.theme` only when unset, empty or `default`.
- LSP servers, context7 MCP; `docs-drift` + `agent-checkpoint` installed from the Hermes plugin catalog when missing (`hermes plugins install <name> --yes`, fallback without `--yes`) and enabled; `rtk-rewrite` (kerrz2020/hermes-rtk-rewrite @ `4c5f8a5`, Apache-2.0) installed at the reviewed commit and enabled — its fail-open `pre_tool_call` hook sends terminal commands through `rtk rewrite` so the model sees compact output. No plugin Python sources ship in this repo.
- Runs consolidation automatically at the end.

## Consolidation

- Merges every profile's skills into `~/.agents/skills`, archiving duplicates under `.dupes/<timestamp>/` (never deletes).
- **Files everything by category, never loose:** skills into `~/.agents/skills/<category>/<skill>` and every profile's `skills/`, plugins into `<plugins>/<category>/<plugin>` across `~/.hermes/plugins` and every profile's `plugins/`. Hermes discovers both recursively (`SKILL.md` / `plugin.yaml`). Collisions archive the loser to `.dupes/`; same-name copies across two categories keep the curated category (otherwise newest), archives the rest; a skill named like its category becomes `<cat>/<cat>/`.
- Default profile gets every skill from every profile: anything missing is copied into `~/.agents/skills` (the `skills.external_dirs` entry default reads); new profiles cloned from default inherit it.
- Folds `LESSONS.md` into skill bodies in Rust.
- **Every new SOUL is built off the default SOUL** (`~/.hermes/SOUL.md`, which carries build rules 14–15: The Researcher repo layout + category filing). `new-profile` writes default SOUL + `## Role —`; the Powerkit patches Hermes's own profile seeding (`hermes_cli/profiles_initialization.py`) so profiles created from the CLI/desktop also seed from the default SOUL, and `setup`/`consolidate`/`sync-souls` re-apply that patch after a Hermes update. `sync-souls` fills missing profile SOULs, upgrades auto-seeded templates, keeps generated roles, and leaves hand-written SOULs untouched. Set `HERMES_AGENT_DIR` if Hermes lives outside `~/.hermes/hermes-agent`.
- Writes `consolidation-report.json` in the install root.

## New profiles

`hermes-powerkit new-profile [NAME] [--purpose "..."]` asks what the agent is for, runs `hermes profile create <name> --clone-from default --no-alias`, writes the profile's `SOUL.md` as the default SOUL plus a role section (duties, scope lock: unrelated requests get "make a new session (or a new profile) for that", no topic changes mid-conversation), and sets the profile description. It then automatically builds the profile's LittleBit local-model pack and verifies it: the `local-model-pack` step is `ok` only when `littlebit packs verify` passes, and is `ok` with `skipped (littlebit not installed)` when the binary is absent. The same step runs for profiles created through `build-agents`. Before using any local model, run `hermes-powerkit verify-models [--root DIR]` — it runs `littlebit packs verify`, lists per-profile packs, and fails on any not-ok pack. Each agent's own new skills go in its profile's `skills/` folder; default's library stays read-only reference. The GUI has the same fields under "New Hermes profile".

## Subscription CLIs and token switch

- `hermes-powerkit subscriptions list [--json]` shows every known subscription/OAuth coding CLI (claude, codex, gemini, opencode, qwen, copilot, cursor-agent, amp, goose, crush, aider, ollama), plus entries in `~/.hermes/subscriptions.json` and discovered binaries from PATH, `~/.local/bin` and `plugin.yaml` `cli:`/`command:`/`bin:`. Each row shows install path, `--version`, auth file presence + mtime (contents never read), and setup state.
- `hermes-powerkit subscriptions setup <id> [--run]` prints the login command; `--run` runs it in the terminal.
- `hermes-powerkit subscriptions use <id> [--profile NAME] [--model ID]` backs up the old model section to `~/.hermes/attic/model-backup-<ts>.json` and sets a native Hermes provider via `hermes config set`: claude→`anthropic` (borrowed Claude Code login), codex→`openai-codex` (borrowed Codex login), qwen→`qwen-oauth`, ollama→`custom` local endpoint (`http://127.0.0.1:11434/v1`). Other CLIs are **CLI delegate only** (`gemini -p`, `opencode run`, `copilot -p`, `cursor-agent -p`, `amp -x`, `goose run -t`, `crush run`, `aider --message`) and `use` changes nothing; Hermes has no `delegation.cli` key.
- `hermes-powerkit subscriptions providers` lists Hermes native OAuth/subscription providers with live `hermes auth status`, plus API-key providers from `hermes status --full`.
- `hermes-powerkit tokens off [--profile NAME] [--mode local|off]` stops metered API calls: backup `model` (plus touched fallback/delegation/auxiliary sections) to the attic, write `~/.hermes/token-switch.json`, switch `model` to a free local endpoint (discovered `model.aliases.local` / loopback alias / `HERMES_LOCAL_BASE_URL`, default `http://127.0.0.1:8081/v1` model `local`) or dead loopback (`--mode off`, `127.0.0.1:9/v1`), clear `fallback_providers`, redirect explicit delegation pins, and set explicit auxiliary provider pins to `auto`. `hermes-powerkit tokens on [--profile NAME]` restores the backed-up sections exactly. `tokens status` reports state + current provider/model and notes Hermes has no native token/spend budget key.
- egui GUI: **Token usage: ON/OFF** toggle at the top with the current provider/model label, and a **Subscriptions** panel with Refresh + Set as Hermes default buttons.

## Compressed knowledge base and token graph

- `hermes-powerkit knowledge ingest [--roots a,b] [--max-docs N]` gzip-compresses local `.md`/`.txt`/`.html` docs (PDFs skipped with a note) into `~/.local/share/powerkit/knowledge/docs/<sha256>.gz` with an `index.json` of cards (title, source, original/compressed bytes, ratio, est. tokens = chars/4, summary, tags). Content-hash dedupe, idempotent re-runs, atomic index write, configurable roots; default roots are The Researcher's staged library plus backup-drive compression KB folders when present.
- `hermes-powerkit knowledge list`, `search <query>`, `stats`, `cat <id>` read the index; `stats` shows original vs compressed bytes and estimated token savings.
- `hermes-powerkit usage` collects local token/cost data (Hermes `state.db` sessions + The Researcher `usage.jsonl`), writes `~/.local/share/powerkit/usage-report.json` (14-day daily series, all-time totals, knowledge savings), and prints a compact table. Reports zeros with a clear note when no data source exists.
- The egui GUI has a "Knowledge & tokens" section with Ingest / Refresh buttons and a `ui.painter()` bar/line chart of daily token usage, cost and knowledge savings.

**Every new SOUL file is built off the default SOUL.** Profiles created by Hermes itself (CLI or desktop) get the default profile's SOUL patched into their seed path (not the generic Hermes template), and `sync-souls` upgrades existing auto-seeded templates while preserving generated `## Role —` sections and leaving hand-written SOULs untouched. Set `HERMES_AGENT_DIR` if Hermes lives outside `~/.hermes/hermes-agent`.

**App-created profiles (host patch #2, in `hermes_cli/profile_provision.py`).** When `soul` is empty and `description` has text, `provision_profile` builds SOUL = root default SOUL + the role/scope-lock section (heading `## Role — <Display> (<name>)`, duties, how-this-role-works, `### Scope — one session, one job` with the refusal line `That is outside this agent's scope — make a new session (or a new profile) for that.`); an empty description falls through to default-SOUL seeding. It also removes `~/.agents/skills` from that profile's `config.yaml` `skills.external_dirs` and copies the kept `keep_skills` (or a description-matched subset up to 30 when none are sent) into the profile's own `skills/<category>/<skill>/` folder. `keep_skills=("*",)` explicitly keeps the full shared library. Re-applied by `setup`, `consolidate`, `sync-souls`.

## Agent team

`hermes-powerkit build-agents --apply` builds 12 specialized profiles from `assets/team.json`:
local-models, red-team, web-builder, 3d-print-lab, game-dev, repo-engineer, researcher,
arena-storefront, career, writer, sysadmin, orchestrator. Each gets default SOUL + role (built by
`build_soul`), 20–150 focused skills copied from `~/.agents/skills` into its own
`skills/<category>/<skill>/`, the shared library removed from its `skills.external_dirs`, and a
description. Before building it archives every existing profile's SOUL.md to
`~/.hermes/attic/profiles-souls-<timestamp>/<name>/SOUL.md` and retires the manifest's old profiles
(`hermes profile delete <name> --yes`, else move the dir to `~/.hermes/attic/profiles-removed-<ts>/`);
Names listed under `keep_profiles` are never touched. Dry run by default; `--keep-old` keeps old profiles.

## Local private profiles

`hermes-powerkit build-private-profiles [--apply] [--dry-run] [--force] [--manifest PATH] [--json]` rebuilds private profiles declared in a local-only manifest at `~/.hermes/powerkit-private/profiles.json` (optional folder, gitignored, never committed; manifest holds `name`, `purpose`, relative `overlay` markdown file, `skills` = `"all"` / comma list / `"default"`). Dry run by default and prints no purpose or overlay text. `--apply` validates names, archives existing `SOUL.md`/`config.yaml`/`.env` to `<install-root>/attic/private-<name>-<ts>/`, writes SOUL = default SOUL + role + `## Local build overlay` + overlay markdown (one heading; rebuilds fresh each run so it never duplicates), copies the shared skill library or focused skills (hidden `.dupes` skipped, changed files overwritten, skipped when the profile already has enough skills), locks dir `700` and SOUL/config/.env `600`, and rebuilds + verifies the profile's LittleBit pack with `--force`. It never retires other profiles and refuses names owned by `assets/team.json`. `setup` runs it when the manifest exists; the GUI has a **Build private profiles** button.

## SOUL rules are build output — `hermes-rules`

Canonical SOUL rules live in `<repo>/rules/modules/*.md` (`00-preamble`, `10-stack`, `20-process`,
`30-security`, `40-agents-cost`, `50-output`, `60-run`, `70-stack-parts`, `80-rules-system`,
`95-environment`); auto rules live in `rules/auto/YYYY-MM-DD-<slug>.md`. `hermes-rules build`
assembles `assets/SOUL.md` deterministically (sequential numbering); never hand-edit the deployed
`~/.hermes/SOUL.md` or a profile SOUL.

- `hermes-rules auto` reads new `~/.agents/skills/**/LESSONS.md` bullets, the latest audit-agent
  **blocker** findings (fixed generic code map), and `~/.hermes/rule-candidates/*.md` user
  corrections; condenses each to a ≤160-char imperative rule, strips dates/paths/host data, skips
  exact/near-duplicates (Jaccard ≥ 0.55), enforces `budget_chars` (default 9500; `--budget-chars`,
  `$HERMES_RULES_BUDGET` or `~/.config/hermes-rules/config.json`) by retiring oldest auto rules to
  `~/attic/rules-retired/<ts>/`, and rebuilds `assets/SOUL.md`; dry-run unless `--apply`; state in
  `~/.local/share/hermes-rules/state.json`, log in `.../auto.log`.
- `hermes-rules deploy` writes root SOUL = built + preserved `## Local seat — LittleBit` section,
  every profile SOUL = built + preserved `## Role —` tail (no role heading → replace the
  `## Rules (` block or append the rules block), mode 0600, backs up changed files to
  `~/attic/rule-deploy-<ts>/`, idempotent. `check` reports drift; `lint` errors on over-budget,
  dupes, missing sections, numbering gaps, oversized auto rules and host paths/user names.
- Wiring: `setup` and `consolidate` run `hermes-rules auto --apply` + `deploy --quiet` first
  (fallback: old direct SOUL write when the binary is absent); `setup` installs and enables
  `hermes-rules.timer` (hourly `auto --apply && deploy --quiet` from
  `assets/systemd/hermes-rules.{service,timer}`) and installs `assets/hooks/post-commit`
  (`hermes-rules build --check`). `install.sh` installs `hermes-powerkit` and `hermes-rules`.
- Env: `HERMES_RULES_REPO` (repo root), `HERMES_RULES_BUDGET` (char budget), `--repo`, `--home`.

## Credits

- **The Researcher** and **noname** by [@LudaLunizz](https://github.com/LudaLunizz) — tick-what-loads research loading and the quiet terminal front end.
- **mcomp** — Master Compression Kit.
- **RTK** ([rtk-ai/rtk](https://github.com/rtk-ai/rtk), Apache-2.0) — command-output proxy; pinned release v0.49.0 installed checksum-verified.
- **hermes-rtk-rewrite** ([kerrz2020/hermes-rtk-rewrite](https://github.com/kerrz2020/hermes-rtk-rewrite), Apache-2.0) — community Hermes plugin mirroring RTK's own `hooks/hermes/rtk-rewrite`; not affiliated with rtk-ai.
- **squeeze** and **atlas** — Rust repo packer and prior-art indexer from Hermes Build Powerkit 1.0.
