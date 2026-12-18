<div align="center">

<pre>
█▀█ █▀█ █░█░█ █▀▀ █▀█ █▄▀ █ ▀█▀
█▀▀ █▄█ ▀▄▀▄▀ ██▄ █▀▄ █░█ █ ░█░
</pre>

**Rust toolkit for the Hermes stack — profiles, skills, local models, knowledge compression, token switch, hub + egui app**

[![Rust](https://img.shields.io/badge/rust-2021-orange?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![CI](https://img.shields.io/github/actions/workflow/status/hunterlaidlawwork/hermes-powerkit/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/hunterlaidlawwork/hermes-powerkit/actions/workflows/ci.yml)
[![license](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)
[![egui](https://img.shields.io/badge/GUI-egui-5c6bc0?style=flat-square)](https://github.com/emilk/egui)
[![Hermes](https://img.shields.io/badge/for-Hermes%20Agent-8a5cf6?style=flat-square)](https://hermes-agent.nousresearch.com/docs)
[![LittleBit](https://img.shields.io/badge/local%20models-LittleBit-2ea043?style=flat-square)](https://github.com/hunterlaidlawwork/littlebit-hermes-rs)
[![platform](https://img.shields.io/badge/platform-Linux-9aa7b4?style=flat-square&logo=linux&logoColor=white)](#requirements)

<img src="docs/img/hero.png" width="860" alt="hermes-powerkit --help and tokens status output in a terminal">

</div>

---

## What this part is

**What:** Setup and control plane for a Hermes Agent machine: one Rust binary and an optional egui window that write the merged SOUL and working rules, consolidate profile skills into one shared library, build focused profiles, wire subscription CLIs, install companion tools and report stack health.
**Why:** One command installs, repairs and inspects a Hermes machine without hand-editing config, SOULs or skill folders, and keeps every profile aligned with the same rules and tools.
**Interfaces:** CLI `hermes-powerkit setup`, `hermes-powerkit doctor`, `hermes-powerkit new-profile NAME --purpose TEXT`, `hermes-powerkit build-agents --apply` ...; plugins installs and enables Hermes plugins (agent-checkpoint, docs-drift, powerkit, lobby) and theme files
**Health:** `hermes-powerkit doctor && hermes-powerkit stack-status`
**Depends on:** none · **Used by:** littlebit-hermes-rs, lobby-multiplayer-rs, lobby-hub-rs, free-council-rs, hermes-tui-rs, researcher-loop-rs, audit-agent-rs, powerkit-android · self-description: `stack-part.json`

## About

Hermes Powerkit is the setup and control plane for a Hermes Agent machine: one Rust binary, an
optional egui window, and one command (`setup`) that writes the merged SOUL and working rules,
consolidates every profile's skills into one category-filed library, wires subscription CLIs, builds
focused profiles with their own local-model packs, and installs the companion tools. It runs headless
and asks where files go before writing anything.

- **One-shot setup** — `setup` writes `SOUL.md` and `AGENTS.md`, tunes Hermes config, installs tools,
  plugins, `context7` MCP and LSP, then auto-consolidates.
- **One library, filed by category** — every profile's skills merge into
  `~/.agents/skills/<category>/<skill>`, duplicates are archived under `.dupes/` (never deleted), and
  `LESSONS.md` folds into skill bodies.
- **One agent, one job** — `new-profile`, `build-agents` (a 12-role team from `assets/team.json`) and
  `build-private-profiles` (local manifest) write default SOUL + role, scope each profile's skills,
  lock private directories 700/600, and build a verified LittleBit pack.
- **No double-stacking** — route coding to installed subscription CLIs (Claude Code, Codex, …) first,
  local LittleBit for repeat skills, metered API keys last. `tokens off` moves the model route to a
  local seat or a dead loopback endpoint; `tokens on` restores the backed-up config exactly.
- **Compressed knowledge and token graph** — `knowledge` gzips local knowledge bases into a deduped,
  indexed library; `usage` reports per-day tokens, cost and savings from local Hermes state DBs and
  The Researcher.
- **egui front end** — `hermes-powerkit gui` exposes the same operations with a checkbox per step and
  a token ON/OFF switch.

## Quick start

```sh
git clone https://github.com/hunterlaidlawwork/hermes-powerkit ~/projects/hermes-powerkit
cd ~/projects/hermes-powerkit
./install-stack.sh            # builds powerkit; setup builds lobby + littlebit and wires skills

# or build this repo alone
cargo build --release
install -m755 target/release/hermes-powerkit ~/.local/bin/hermes-powerkit
hermes-powerkit setup         # asks where things go, then installs and consolidates
hermes-powerkit doctor        # verify tools, config, LSP, plugins, researcher, noname
```

Or `hermes-powerkit gui` for the egui window with a checkbox per step and a path field that asks
where everything lands before writing a single file.

## At a glance

| Command | What you get |
|---|---|
| `setup` | Full install or repair: SOUL, rules, skills, config, tools, plugins, LSP, consolidate |
| `doctor` | Health check: tools, config keys, LSP, plugins, consolidation report, backup drive |
| `new-profile [NAME]` | One focused profile: default SOUL + role, scoped skills, verified local-model pack |
| `build-agents --apply` | 12-role agent team from `assets/team.json`; archives old SOULs first |
| `consolidate` | Merge profile skills into the shared library, categorize, dedupe, fold lessons |
| `subscriptions list` / `use <id>` | Discover coding CLIs, their auth state, and wire one as Hermes default |
| `tokens off` / `tokens on` | Stop metered API calls (local seat or dead loopback); restore old config |
| `knowledge ingest` / `search` | Gzip and index local knowledge bases; search cards and token savings |
| `usage` | Per-day token and cost table from Hermes state DBs and The Researcher |
| `verify-models` | Audit gate: `littlebit packs verify` plus every per-profile pack |
| `themes install` | Bundled black-purple skin + dashboard theme; never overrides a chosen theme |
| `gui` | egui window over the same operations |

## Get the whole stack

Four core Rust repos work together; each covers a different job. Optional add-ons plug into the
same profiles, keys and receipts.

**One clone, every part:** **[hermes-stack](https://github.com/hunterlaidlawwork/hermes-stack)** is the
umbrella repo — every live part stays its own repo and its own checked-out folder via git
submodules, with a machine-readable `stack.json` manifest, `HOW-IT-WORKS.md` system map,
per-part `stack-part.json` self-descriptions and one installer:

```sh
git clone --recurse-submodules https://github.com/hunterlaidlawwork/hermes-stack.git
cd hermes-stack && ./install.sh
```

| Repo | Why it matters |
|---|---|
| **[hermes-powerkit](https://github.com/hunterlaidlawwork/hermes-powerkit)** | Setup and orchestration: `setup` writes the merged SOUL and working rules, consolidates skills, builds focused profiles (`new-profile`, `build-agents`), flips the token ON/OFF switch, runs the hub on **:8788** and the egui app. |
| **[littlebit-hermes-rs](https://github.com/hunterlaidlawwork/littlebit-hermes-rs)** | Per-profile tiny local models: builds and verifies a pack from each Powerkit profile, compounds packs, distills a dataset and serves tiny models multi-seat (`littlebit multi`). |
| **[lobby-multiplayer-rs](https://github.com/hunterlaidlawwork/lobby-multiplayer-rs)** | Multi-agent build board: atomic claims, fenced worktrees, one gate to `main`, and `lobby group ask` with auto effort, peer asks and a chaired synthesis. |
| **[free-council-rs](https://github.com/hunterlaidlawwork/free-council-rs)** | Tracks free LLM providers and models daily, serves a phone page that pastes keys into `~/.hermes/.env`, pins seats as Hermes profiles and runs parallel councils across free seats. |

Add-ons:

| Repo | Why it matters |
|---|---|
| **[lobby-hub-rs](https://github.com/hunterlaidlawwork/lobby-hub-rs)** | In-app group hub on **:8790**: Lobby Group page plus Hermes Desktop and dashboard plugins that call `lobby group ask`. |
| [hermes-tui-rs](https://github.com/hunterlaidlawwork/hermes-tui-rs) | Terminal front-end for the Hermes stack — clean-room Rust ratatui TUI: streaming Hermes chat, tool cards, @file mentions, stack panel. |
| [researcher-loop-rs](https://github.com/hunterlaidlawwork/researcher-loop-rs) | Free research cron (BluePages skills, arXiv, OpenAlex, Crossref, PubMed, HF, GitHub, Wikipedia) feeding LittleBit datasets. |

One command installs the whole stack from latest `main` of the four core repos (powerkit, lobby,
littlebit, free-council), plus the add-ons when available:

```sh
git clone https://github.com/hunterlaidlawwork/hermes-powerkit ~/projects/hermes-powerkit
cd ~/projects/hermes-powerkit
./install-stack.sh --dir ~/projects/hermes-powerkit
hermes-powerkit stack-status    # binaries, services, hubs, profiles, packs
```

`install-stack.sh` builds every core tool into `~/.local/bin`, runs `hermes-powerkit setup`,
wires the LittleBit seat alias into every profile (`littlebit-wire --all`), restarts existing
user systemd units (`powerkit-hub`, `lobby-hub`, `free-council-serve`), and prints a
verification summary. Onboarding a fresh machine: **[docs/ONBOARD.md](docs/ONBOARD.md)**.

Or install each repo by hand, then wire them with `hermes-powerkit setup`:

```sh
# 1. hermes-powerkit — setup, orchestration, hub :8788, egui app, token switch
git clone https://github.com/hunterlaidlawwork/hermes-powerkit ~/projects/hermes-powerkit
cd ~/projects/hermes-powerkit && cargo build --release
install -m755 target/release/hermes-powerkit ~/.local/bin/hermes-powerkit

# 2. littlebit-hermes-rs — packs, distillation, multi-seat tiny models
git clone https://github.com/hunterlaidlawwork/littlebit-hermes-rs ~/projects/littlebit-hermes-rs
cd ~/projects/littlebit-hermes-rs && ./install.sh

# 3. lobby-multiplayer-rs — multi-agent board + lobby group ask
git clone https://github.com/hunterlaidlawwork/lobby-multiplayer-rs ~/projects/lobby-multiplayer-rs
cd ~/projects/lobby-multiplayer-rs && ./install.sh

# 4. free-council-rs — free LLM tracker, phone key page, councils
git clone https://github.com/hunterlaidlawwork/free-council-rs ~/projects/free-council-rs
cd ~/projects/free-council-rs && ./install.sh

# 5. lobby-hub-rs (add-on) — in-app group hub on :8790
git clone https://github.com/hunterlaidlawwork/lobby-hub-rs ~/projects/lobby-hub-rs
cd ~/projects/lobby-hub-rs && ./install.sh

hermes-powerkit setup       # wire Hermes: SOUL, rules, skills, profiles, config
```

Checks: `littlebit --root ~/.local/share/littlebit packs verify` and
`curl -sS http://127.0.0.1:8790/health`.

### Local models per profile (LittleBit)

`hermes-powerkit littlebit-packs` (run automatically by `setup`) turns every kept profile — the
`default` profile plus each focused profile — into a verified LittleBit pack under
`~/.local/share/littlebit/packs/` (`<slug>.json` + `<slug>/skills/`). Packs are deterministic:
existing ones are kept unless `--force` (LittleBit archives the old pack to `attic/`).

The best way to use them:

```bash
hermes-powerkit littlebit-packs                 # packs for default + every kept profile
littlebit --root ~/.local/share/littlebit packs verify
littlebit --root ~/.local/share/littlebit packs install <slug>   # stage examples in the ledger
# teach / collect examples, then build a dataset and serve a local model:
littlebit --root ~/.local/share/littlebit reflex teach ...
littlebit --root ~/.local/share/littlebit distill build --out dataset.jsonl --packs <slug>
littlebit --root ~/.local/share/littlebit runtime start <model.gguf>
littlebit --root ~/.local/share/littlebit serve
```

One pack per profile gives each local model one job's skills and an ABSTAIN boundary, so the
local model stays small and says "not my job" instead of guessing. The `local-models` profile
owns training and serving; lobby workers run as those profiles (`lobby … --profile <name>`).

**Every new profile gets its pack automatically.** `new-profile` (CLI and the GUI button) and
`build-agents` build the profile's pack right after the profile exists, then run
`littlebit --root <root> packs verify`; the `local-model-pack` step is `ok` only when the verify
passes. When `littlebit` is not installed the step succeeds with `skipped (littlebit not installed)`.
Before using any local model, run the audit gate:

```bash
hermes-powerkit verify-models [--root DIR]
```

It runs `littlebit packs verify`, prints every per-profile pack from `packs list`, and exits
non-zero when any pack is not ok.

## All commands

| Command | What it does |
|---|---|
| `setup` | SOUL.md, AGENTS.md, shared skills, Hermes config tuning, plugins, tools, subscription wiring, LSP, context7 MCP, then **auto-consolidate** |
| `reset` | Back up `~/.hermes`, keep `model` / providers / `.env` / `auth.json`, archive the rest, write a clean config, re-run setup |
| `consolidate` | Merge profile skills into `~/.agents/skills`, archive duplicates (never delete), give the default profile every skill from every profile, file loose skills and plugins into category folders, fold `LESSONS.md` into skill bodies (Rust), write a report |
| `default-skills` | Merge every skill from every profile into the shared library the default profile reads (and make sure `skills.external_dirs` lists it) |
| `organize-skills [--dry-run]` | File every loose skill under `<category>/<skill>` in `~/.agents/skills` and every profile's `skills/`, and every loose plugin under `<category>/<plugin>` in `~/.hermes/plugins` and every profile's `plugins/`; re-file items a fresh rule sends elsewhere; collisions move to `.dupes/<timestamp>/` (never deleted) |
| `sync-souls` | Rebase every profile's `SOUL.md` on the default SOUL: fill missing profiles and upgrade Hermes/powerkit auto-seeded templates (generated `## Role —` kept), leave hand-written SOULs alone; also re-apply the Hermes host patch that seeds new profiles from the default SOUL (`.dupes`/attic copies kept) |
| `new-profile [NAME] [--purpose "..."]` | New-profile wizard: asks what the agent is for, creates the profile cloned from default, writes its SOUL (default SOUL + role), sets its description, and builds + verifies its LittleBit local-model pack (`local-model-pack` step; skipped ok when `littlebit` is not installed) |
| `build-agents [--apply] [--dry-run] [--keep-old]` | Build the specialized agent team from `assets/team.json`: 12 role profiles (local-models, red-team, web-builder, 3d-print-lab, game-dev, repo-engineer, researcher, arena-storefront, career, writer, sysadmin, orchestrator), each with default SOUL + role, focused skills copied into its own `skills/` folder (shared `~/.agents/skills` removed from its `external_dirs`), description set; archives every profile's SOUL to `~/.hermes/attic/profiles-souls-<ts>/`, then retires the old profiles listed in the manifest (entries in `keep_profiles` are never touched). Dry run unless `--apply`; `--keep-old` skips retirement. New profiles get their verified local-model pack after their focused skills are scoped in |
| `build-private-profiles [--apply] [--dry-run] [--force] [--manifest PATH] [--json]` | Rebuild local private profiles from a gitignored local manifest (default `~/.hermes/powerkit-private/profiles.json`): validate names, archive existing SOUL/config/.env under `<install-root>/attic/private-<name>-<ts>/`, write SOUL = default SOUL + role + `## Local build overlay` + overlay markdown (one heading, idempotent), copy the shared skill library (`skills: "all"`) or a focused list or keep cloned defaults, lock dir 700 and SOUL/config/.env 600, rebuild + verify the LittleBit pack with `--force`. Dry run unless `--apply`; never retires other profiles and never touches team-managed profiles; `setup` and the GUI run it when the manifest exists |
| `scan [--roots a,b] [--dry-run]` | Scan the backup drive, home and mounted volumes for skills, Hermes/AI builds, prompt files and knowledge bases; import missing skills into `~/.agents/skills`; stage knowledge-base docs into The Researcher's library as `powerkit/<slug>` sets (combined knowledge base) and run `researcher --sync`; write `scan-report.json` + `knowledge-base.md` |
| `verify-models [--root DIR]` | Local-model audit gate (SOUL rule 26): runs `littlebit --root <root> packs verify`, lists every per-profile pack (`packs list`), and exits non-zero when any pack is not ok. Run it before using any local model; appends a `tiny` summary (compound packs, seats, packs) |
| `littlebit-wire [--profile NAME \| --all] [--dry-run] [--json]` | Set the LittleBit seat alias `model.aliases.littlebit` (model `littlebit`, provider `custom`, base_url `http://127.0.0.1:8081/v1`, api_key `local`) on the default profile, every profile (`--all`) or one (`--profile NAME`) via `hermes config set` with a direct YAML fallback. Appends the `## Local seat — LittleBit` section to each `SOUL.md` when its marker is absent (idempotent; existing section text untouched). `setup` runs it for all profiles |
| `themes install [--profile NAME \| --all] [--dry-run] [--json]` | Copy the bundled black-purple skin (`skins/hermes-purple.yaml`) and dashboard theme (`dashboard-themes/hermes-purple.yaml`) into the default profile, every profile (`--all`) or one profile (`--profile NAME`). Sets `display.skin` and `dashboard.theme` to `hermes-purple` only when the current value is unset, empty or `default`; a user's chosen theme is never overridden. `setup` runs it for all profiles |
| `tiny status [--json]` | Best-effort status from `littlebit compound list --json` + `littlebit multi status --json` + `littlebit packs verify`: compound pack list (sources/counts/review), seat table (name/status/port/pid/url/model), pack verify summary |
| `tiny compound --name SLUG --packs a,b,c [--force]` | Build a compound pack from 2+ verified pack ids via `littlebit compound build` (timeout-bounded argv wrapper) |
| `tiny seats start --seat NAME=MODEL[:PORT] ...`, `stop [--name NAME]`, `plan --seat ...` | Multi-seat runtime wrappers over `littlebit multi start/stop/plan`; validates seat specs, enforces timeouts, clear error when `littlebit` is missing or llama-server fails (use `plan` for the dry-run plan) |
| `stack-status [--json]` | Whole-stack health: core binaries (`hermes-powerkit`, `littlebit`, `lobby`, `free-council`) + optional add-ons, user systemd units (`powerkit-hub`, `lobby-hub`, `free-council-serve`, only when a unit file exists), hub health (`/health` 200 on :8788/:8790, :37905 reachable), profile count, LittleBit packs. Used by `doctor` and `setup` summary |
| `knowledge ingest [--roots a,b] [--max-docs N]` | Compress local knowledge bases with gzip into `~/.local/share/powerkit/knowledge/docs/<sha256>.gz` + `index.json` (title, source, bytes, ratio, est. tokens, summary, tags); dedupes by content hash, idempotent, PDFs skipped with a note; defaults to The Researcher's staged `powerkit/` library + the backup-drive compression KB folders |
| `knowledge list`, `knowledge search <query>`, `knowledge stats`, `knowledge cat <id>` | List cards, case-insensitive search over title/summary/tags/source, original-vs-compressed totals and est. token savings, or decompress one document to stdout |
| `usage` | Collect local token/cost data (Hermes `state.db` session tables + The Researcher `usage.jsonl`), compute per-day totals for the last 14 days and knowledge savings, write `~/.local/share/powerkit/usage-report.json`, print a compact table. Reports zeros with a note when no source exists |
| `subscriptions list [--json]`, `subscriptions status` | Discover every known subscription/OAuth coding CLI (Claude Code, Codex, Gemini, OpenCode, Qwen Code, GitHub Copilot CLI, Cursor Agent, Amp, Goose, Crush, Aider, Ollama, plus user entries from `~/.hermes/subscriptions.json` and discovered binaries); show install path + version, auth file presence + mtime (never contents), and setup state |
| `subscriptions setup <id> [--run]` | Show a CLI's login command and docs; `--run` launches the interactive login in the terminal |
| `subscriptions use <id> [--profile NAME] [--model ID]` | Back up the profile's old model section to `~/.hermes/attic/model-backup-<ts>.json`, then set the CLI's native Hermes provider/model via `hermes config set` (`claude` → `anthropic`, `codex` → `openai-codex`, `qwen` → `qwen-oauth`, `ollama` → `custom` local endpoint). CLIs with no native provider print the exact delegation command and change nothing |
| `subscriptions providers [--json]` | Native Hermes OAuth/subscription providers with live `hermes auth status`, plus API-key providers from `hermes status --full` |
| `tokens status [--profile NAME]` | Token-usage switch state, current provider/model/base URL, marker path |
| `tokens off [--profile NAME] [--mode local\|off]` | Stop metered API calls: back up the model section to the attic, write `~/.hermes/token-switch.json`, switch to the local seat or a dead loopback endpoint, clear fallback and secondary provider pins |
| `tokens on [--profile NAME]` | Restore the backed-up model/fallback/delegation/auxiliary sections exactly |
| `backup-home` | Classify home folders (builds vs games / 3D / reinstallable) and copy builds to the backup drive; `--apply` copies, dry run by default |
| `doctor` | Check tools, config values, LSP, plugins, consolidation report, backup drive, tiny models and stack status |
| `gui` | egui front end (default with no subcommand) |

Global flags: `--dest <dir>` (asked interactively when omitted — never places files in a random folder), `--backup-root <dir>`, `--yes`.

## What setup installs

- **SOUL.md** — merged soul prompt: direct builder voice, lean mcomp output rules, build rules.
- **AGENTS.md** — shared working rules for Hermes, Claude Code and Codex: Rust only, egui, Ghidra, ask where it goes, no double-stacking, skills-evolve (`LESSONS.md`), money-math, never delete.
- **Skills** (`~/.agents/skills`, shared by every agent CLI): `powerkit-build-rules`, `powerkit-setup`, `prior-art-lookup`, `repo-context-packing`, `verified-build-loop`, plus The Researcher's `/researcher`, `/load-context`, `/mark`, `/topic`.
- **Tools**: `squeeze` (Rust repo packer), `atlas` (prior-art indexer) built from bundled crates; `researcher` (The Researcher) and `noname` downloaded from their latest Linux releases.
- **Hermes config** (all through `hermes config set`): larger tool-output/file-read windows, compaction threshold `0.55` → target ratio `0.2`, `protect_last_n 20`, LSP wait `25s`, shared skill dir in `skills.external_dirs`, plugin auto-apply, `auth.adopt_external_logins`.
- **Stock theme**: `skins/hermes-purple.yaml` and `dashboard-themes/hermes-purple.yaml` copied into every profile home; `display.skin` / `dashboard.theme` set to `hermes-purple` only when unset, empty or `default`.
- **Plugins**: `docs-drift`, `agent-checkpoint` — installed from the Hermes plugin catalog (`hermes plugins install <name> --yes`, fallback without `--yes`) when missing and enabled; the repo ships no Python plugin sources.
- **MCP**: `context7` via `hermes mcp install context7`.
- **LSP**: `hermes lsp install-all` + `rustup component add rust-analyzer`.

## No double-stacking

The soul and rules route heavy coding to the subscription CLIs already logged in on the machine — Claude Code (`claude -p`) and Codex (`codex exec`) — or Hermes's own `openai-codex` OAuth provider. Local LittleBit handles repeat skills. Metered API keys (OpenRouter) are the fallback, not the default. The `claude-code` and `codex` skills carry the delegation recipes.

## Subscription CLIs — `subscriptions`

`hermes-powerkit subscriptions` is a generic registry, not a fixed shortlist:

```bash
hermes-powerkit subscriptions list            # human table; --json for scripts
hermes-powerkit subscriptions status          # counts + Hermes default + token switch
hermes-powerkit subscriptions providers       # native Hermes providers + live auth
hermes-powerkit subscriptions setup claude    # print login command; add --run to launch it
hermes-powerkit subscriptions use codex       # set Hermes default provider/model (backs up first)
hermes-powerkit subscriptions use claude --profile work --model claude-sonnet-4-6
```

Built-in catalog ids: `claude` (Claude Code), `codex` (ChatGPT/Codex CLI), `gemini`, `opencode`, `qwen`, `copilot`, `cursor-agent`, `amp`, `goose`, `crush`, `aider`, `ollama`.
Discovery adds:

- binaries resolved on `PATH`, in `~/.local/bin`, and candidates from each entry;
- CLI-looking executables in `~/.local/bin` (`*-agent`, `*-code`, `*-ai`, known vendor prefixes);
- `cli:` / `command:` / `bin:` fields in `~/.hermes/plugins/**/plugin.yaml`;
- user entries in `~/.hermes/subscriptions.json`, as an array, `{"subscriptions": [...]}`, or one object:

```json
[
  {
    "id": "mycli",
    "name": "My CLI",
    "bin": ["mycli"],
    "vendor": "Vendor",
    "auth_paths": ["~/.mycli/auth.json"],
    "login_cmd": "mycli login",
    "docs_url": "https://example.com/docs",
    "provider": "custom",
    "model": "my-local-model",
    "base_url": "http://127.0.0.1:9000/v1",
    "delegate_cmd": "mycli run"
  }
]
```

- **Auth status** = credentials file exists plus its mtime. File contents are never read or printed. A CLI with no path configured shows `auth: no (checked: no path configured)`.
- **Installed** = resolved binary path plus its `--version` first line (short timeout, empty output skipped).
- **Wiring** uses only Hermes config keys verified in the host source:
  - OAuth/borrowed login: `claude` → provider `anthropic` (Hermes borrows `~/.claude/.credentials.json`), `codex` → `openai-codex` (`~/.codex/auth.json`), `qwen` → `qwen-oauth`. `use` sets `model.provider`, `model.default`, unsets stale `model.base_url` / `model.api_mode` / `model.api_key`, and sets `auth.adopt_external_logins true` where Hermes borrows a CLI login.
  - Local custom endpoint: `ollama` → `model.provider custom`, `model.base_url http://127.0.0.1:11434/v1`, `model.api_key local`, `model.api_mode chat_completions`; the default model comes from `ollama list`, else `local` (override with `--model`).
  - No native Hermes provider: `gemini`, `opencode`, `copilot`, `cursor-agent`, `amp`, `goose`, `crush`, `aider` are marked **CLI delegate only** with their exact command (`gemini -p`, `opencode run`, `copilot -p`, `cursor-agent -p`, `amp -x`, `goose run -t`, `crush run`, `aider --message`). Hermes has `delegation.provider`/`delegation.model`/`delegation.base_url`, but **no `delegation.cli` key**, so `use` never invents one and changes nothing for delegate-only CLIs.
- `use` backs up the profile's old model section to `~/.hermes/attic/model-backup-<ts>.json` (named profiles get `<profile>` in the filename) before writing anything. The GUI **Subscriptions** panel lists every entry with bin/auth marks and a **Set as Hermes default** button plus **Refresh**.

## Token usage ON/OFF switch — `tokens`

Hermes has no native token or spend cap key (`agent.max_turns` and `agent.run_budget_seconds` cap turns/wall-clock time, not metered tokens). The switch works at the resolved model route:

```bash
hermes-powerkit tokens status
hermes-powerkit tokens off                  # auto: local seat if found, else dead loopback
hermes-powerkit tokens off --mode local     # local OpenAI-compatible seat (default 127.0.0.1:8081/v1)
hermes-powerkit tokens off --mode off       # dead loopback endpoint (127.0.0.1:9/v1): nothing can call out
hermes-powerkit tokens off --local-url http://127.0.0.1:8081/v1 --local-model tiny
hermes-powerkit tokens on                   # restore the backed-up config exactly
```

- **Local seat discovery**: `HERMES_LOCAL_BASE_URL` / `HERMES_LOCAL_MODEL` / `HERMES_LOCAL_API_KEY` (loopback URLs only), then the target profile's `model.aliases.local`, the default profile's alias, then any profile's `local` or other loopback custom alias (sorted, deterministic). If `--mode local` finds no alias it uses the default local endpoint `http://127.0.0.1:8081/v1` with model `local` and key `local`; auto mode falls back to `--mode off` when no seat exists.
- **OFF** snapshots the profile's pre-switch `model`, `fallback_providers`, and any touched `delegation` / `auxiliary` sections to `~/.hermes/attic/model-backup-<ts>.json` (mode 600), writes `~/.hermes/token-switch.json` (`state: off`, `at`, `profile`, `mode`, `backup`, plus per-profile `records`), then writes `config.yaml` (mode 600) with:
  - `model`: `provider: custom`, `default: <local model>`, `base_url: <local or dead endpoint>`, `api_key: local`, `api_mode: chat_completions`;
  - `fallback_providers: []` (no failover to a paid provider);
  - `delegation.provider/model/base_url/api_key/api_mode` redirected to the local endpoint only when they were explicitly pinned (other delegation settings kept);
  - `auxiliary.<task>.provider` switched to `auto` (and its model/base_url/api_key/api_mode cleared) only where it was not `auto`, so auxiliary tasks inherit the local main model.
- Re-running `tokens off` for an already-OFF profile reuses the original backup instead of snapshotting the switched config.
- **ON** restores the backed-up sections exactly (`serde_yaml` value equality in tests) and updates the marker.
- The CLI prints the exact config diff (no key values). Verified on a throwaway profile: `hermes config get model` showed `openrouter`/cloud model before OFF, `custom`/local model after OFF, and the original provider/model/base_url/fallback after ON.

The egui GUI draws a prominent **Token usage: ON/OFF** button at the top with the current provider/model label; clicking switches OFF/ON and logs the diff.

## Consolidation

`setup` always finishes with `consolidate`:

- Every profile's first-party skills merge into `~/.agents/skills`; byte-identical duplicates are archived under `.dupes/<timestamp>/` (never deleted).
- **The default profile gets every skill from every profile.** `consolidate` (and `default-skills`) copies anything still missing — vendor bundles included — into `~/.agents/skills`, which the default profile reads via `skills.external_dirs`. Every profile created later by cloning default inherits that config, so it sees the whole default library too.
- `~/.agents/skills/.evolve/consolidate.py --apply` folds `LESSONS.md` into skill bodies (done natively in Rust; the Python script is only a fallback).
- **Everything is filed by category, never loose.** Loose skills and plugins are sorted into their category folder (`security/`, `website-builder/`, `3d-printing/`, `creative/`, `software-development/`, `research/`, `autonomous-ai-agents/`, `cloudflare/`, `huggingface/`, `vercel/`, `azure/`, `data/`, `gamedev/`, `email/`, `finance/`, `legal/`, `productivity/`, `desktop-ops/`, `linux-desktop-apps/`). Hermes discovers both recursively (`SKILL.md`, `plugin.yaml`), so nested categories stay loadable. Collisions archive the losing copy under `.dupes/<timestamp>/`. A skill whose name equals its category (`cloudflare` → `cloudflare/cloudflare`) becomes a child of that category.
- **Default SOUL carries the repo standard.** Rules 14–15 encode The Researcher's layout (README, ARCHITECTURE, SECURITY, CI with fmt/clippy `-D warnings`/doc `-D warnings`/tests, `install.sh`, release on version tag with `SHA256SUMS`) and the categorized skill/plugin placement, so every profile cloned from default builds repos that way.
- Writes `consolidation-report.json` (with `default_shared_skill_count`, `default_copied`, `skills_categorized`, `plugins_categorized`) and `knowledge-base.md` in the install root.

## New profiles — one agent, one job

```bash
hermes-powerkit new-profile            # asks the name, then: what is this agent for?
hermes-powerkit new-profile triage --purpose "Handle support tickets. Escalate legal ones."
```

- Creates the profile with `hermes profile create <name> --clone-from default --no-alias` (config, `.env`, SOUL, skills; `skills.external_dirs` points at the shared library, so it reads every default skill), then sets its description.
- **Every new SOUL file is built off the default SOUL.** `new-profile` writes default SOUL + `## Role —`. Hermes's own profile seeding (`hermes_cli/profiles_initialization.py`) is patched so CLI/desktop-created profiles seed from `~/.hermes/SOUL.md` instead of the generic Hermes template; `setup`, `consolidate` and `sync-souls` re-apply that patch after a Hermes update (set `HERMES_AGENT_DIR` if Hermes is not at `~/.hermes/hermes-agent`). `sync-souls` fills missing profile SOULs, upgrades auto-seeded/powerkit templates (keeping generated roles), and leaves hand-written SOULs alone.
- **App-created profiles get the same treatment (host patch #2).** Every desktop/phone/web UI create (`POST /api/profiles` → `ProfileCreateRequest` → `provision_profile`) and `hermes profile create --description` now builds SOUL = root default SOUL (`~/.hermes/SOUL.md` via `hermes_constants.get_default_hermes_root()`) + the same role/scope-lock section (`## Role — <Display> (<name>)`, duties, how-this-role-works, scope lock with the refusal line) when `soul` is empty and `description` has text; an empty description falls through to the default-SOUL seeding patch. The patch also scopes skills: a builder-created profile loses `~/.agents/skills` from its `config.yaml` `skills.external_dirs`, its kept `keep_skills` (or a description-matched subset when no keep list is sent) are copied into its own `skills/<category>/<skill>/` folder, and `keep_skills=("*",)` is the explicit "keep the full shared library" opt-in. The patch is idempotent, refusals on an unknown file shape, and re-applied by `setup`, `consolidate` and `sync-souls`.
- **SOUL = the default profile's SOUL + a role section built from the answer**: who the agent is, its duties (the answer's sentences), how the role works, and a scope lock — off-topic requests are refused with "make a new session (or a new profile) for that", and the agent is told not to change topic mid-conversation.
- Skills built for the agent live in that profile's own `skills/` folder; the default's library is read-only reference from the shared directory. Each agent accumulates its own skills.
- In the GUI: the "New Hermes profile" section has the same name + purpose fields and a **Create profile + SOUL** button; **Sync default skills** runs the merge.

## Agent team — `build-agents`

```bash
hermes-powerkit build-agents            # dry run: shows the plan and skill counts
hermes-powerkit build-agents --apply    # archive old SOULs, retire old profiles, build the team
hermes-powerkit build-agents --apply --keep-old   # keep old profiles in place
```

`assets/team.json` is the manifest (12 profiles; each has a name, a 1-2 sentence purpose and skill
rules: `category`, optional substring `include`/`exclude`, optional exact `names`). For each
profile `build-agents --apply`:

- clones from default (`hermes profile create <name> --clone-from default --no-alias`), writes
  `SOUL.md` = default SOUL + role (`build_soul`), sets the description;
- copies the resolved focused skills (20–150 per profile, checked; deduped by skill name) from
  `~/.agents/skills` into the profile's own `skills/<category>/<skill>/` folder, moving any stale
  profile skills to the attic (never deletes);
- removes the shared `~/.agents/skills` entries from that profile's `config.yaml`
  `skills.external_dirs`, so the profile only reads its focused set;
- archives every existing profile's `SOUL.md` into
  `~/.hermes/attic/profiles-souls-<timestamp>/<name>/SOUL.md` (outside git; contents never printed),
  then retires the old profiles listed in the manifest (`hermes profile delete <name> --yes`,
  falling back to moving the dir into `~/.hermes/attic/profiles-removed-<timestamp>/<name>/`).
  `keep_profiles` entries are protected and never touched.
- verifies each profile: SOUL starts with the default SOUL, has `## Role —` and the refusal line,
  has >0 skills with no duplicate names, no shared external_dirs, and a description.

Team: `local-models`, `red-team`, `web-builder`, `3d-print-lab`, `game-dev`, `repo-engineer`,
`researcher`, `arena-storefront`, `career`, `writer`, `sysadmin`, `orchestrator`.

## Local private profiles — `build-private-profiles`

Extra private profiles — a role SOUL, a local markdown overlay and the full shared skill library —
are declared in a local-only manifest at `~/.hermes/powerkit-private/profiles.json` (optional
folder; listed in `.gitignore`, lives outside the repo, never committed or printed). The manifest
is plain JSON; an example with a fixture name:

```json
{
  "version": 1,
  "private_profiles": [
    {
      "name": "example-private",
      "purpose": "One or two sentences describing the role.",
      "overlay": "overlay.md",
      "skills": "all"
    }
  ]
}
```

`overlay` is a markdown filename relative to the manifest (rejects absolute paths and `..`).
`skills` is `"all"` (copy the shared library), a comma-separated list of shared skill names
(focused), or `"default"` (keep the profile's cloned skills).

```bash
hermes-powerkit build-private-profiles --dry-run   # plan only; writes nothing, prints no prompt text
hermes-powerkit build-private-profiles --apply     # archive, rebuild SOUL/skills, lock, verify pack
hermes-powerkit build-private-profiles --apply --force   # recopy every shared skill even if counts match
hermes-powerkit build-private-profiles --manifest /tmp/fixture/profiles.json --dry-run --json
```

For each manifest entry `--apply`:

- validates the name/purpose/overlay/skills selection; refuses names owned by the team manifest and
  duplicate names; never retires any other profile and never touches a team-managed profile;
- archives an existing profile's `SOUL.md`, `config.yaml` and `.env` into
  `<install-root>/attic/private-<name>-<ts>/` before rewriting (new profiles are created through
  the same `profiles::create_profile` path, then archived before the overlay rewrite);
- writes `SOUL.md` = default SOUL + `## Role —` section from the purpose + `## Local build overlay`
  + the overlay file's markdown. Every run rebuilds the SOUL fresh, so the overlay heading appears
  exactly once;
- copies shared skills (skipping hidden folders such as `.dupes`/`.evolve`; overwrites only changed
  files; skips when the profile already has at least as many skills) and strips the shared
  `skills.external_dirs` entry when skills live in the profile;
- locks the profile: directory `700`, `SOUL.md`/`config.yaml`/`.env` `600` (SOUL rule 27);
- rebuilds the profile's LittleBit pack with `--force` and verifies it (`local-model-pack` step is
  ok only when `littlebit packs verify` passes; skipped ok when `littlebit` is not installed).

Dry run is the default; `--json` prints `{ok, dry_run, manifest, steps}`. `hermes-powerkit setup`
runs the command automatically when the local manifest exists, and the GUI has a **Build private
profiles** button.

## Scanning the PC + backup drive into the knowledge base

`hermes-powerkit scan` walks the backup drive (the backup drive (e.g. `/media/<user>/Backup`)), `~/.hermes`'s home, and
every removable/mounted volume listed in `/proc/mounts` (depth 9, skipping `node_modules`,
`target`, `.git`, caches, `attic`). It collects:

- **Skills** — every `SKILL.md` directory; names from the frontmatter `name:` (slugified) or the
  folder name. Anything missing from `~/.agents/skills` is copied there, so the default profile
  and every new profile reads it.
- **Knowledge bases** — folders with `knowledge` in the name and `knowledge-base.md` files. Their
  `.md/.txt/.html/.pdf` docs (≤5 MB, up to 120 each) are copied into The Researcher's library
  under `powerkit/<slug>/`, `[sets.<slug>]` and a combined `[sets.knowledge-bases]` are appended
  to `~/.config/researcher/config.toml`, and `researcher --sync` builds the clean-text copies.
  That is the combined knowledge base: the compression libraries' docs are loaded through The
  Researcher's squeezed text (raw HTML costs 1.7x, PDF 2.2x, clean text 1x).
- **Prompt files** — `SOUL.md`, `AGENTS.md`, `CLAUDE.md`.
- **Builds** — `Cargo.toml` counts, directories named like Hermes, and `packs/` folders.

Writes `scan-report.json` and a `## Scan findings` section in `knowledge-base.md` (replaced on
re-run, never duplicated). In the GUI: **Scan PC + backup for skills**.

## Compressed knowledge base and token graph

`knowledge` builds a Powerkit-owned compressed library under
`~/.local/share/powerkit/knowledge/`:

```bash
hermes-powerkit knowledge ingest                 # default roots, 200 docs max
hermes-powerkit knowledge ingest --roots /path/a,/path/b --max-docs 100
hermes-powerkit knowledge stats
hermes-powerkit knowledge list
hermes-powerkit knowledge search "local models"
hermes-powerkit knowledge cat <id-or-prefix>
```

- **Roots** default to The Researcher's staged `powerkit/` library (or its library folder when
  nothing is staged) plus the backup drive's `01 Projects/AI/Compression & Knowledge Bases` and
  `* Compression` folders under `01 Projects/AI` when present. `--roots` overrides them;
  nothing in the roots is modified.
- **Documents**: `.md`, `.txt` and `.html`/`.htm` (HTML is reduced to plain text; `<title>` or
  the first markdown heading is the card title). `.pdf` is counted and skipped with a note.
  Files over 5 MB are ignored.
- **Storage**: each document is gzipped (`flate2`) to `docs/<sha256>.gz`; `index.json` holds one
  card per document with `id`/`hash`, `title`, `source`, `kind`, `original_bytes`,
  `compressed_bytes`, `ratio`, `est_tokens` (chars / 4), a 200-char `summary` and `tags`.
  Duplicate content is deduped by content hash, a re-run skips already-indexed documents, and
  the index is written atomically (`.tmp` + rename) — nothing is deleted.

`usage` collects what exists locally and never fabricates numbers:

```bash
hermes-powerkit usage
```

- **Hermes**: every `state.db` (root `~/.hermes/state.db` + `~/.hermes/profiles/*/state.db`)
  contributes per-day `input_tokens`, `output_tokens` and cost from the `sessions` table
  (`actual_cost_usd` when set, else `estimated_cost_usd`) via read-only SQLite.
- **The Researcher**: `~/.local/share/researcher/usage.jsonl` contributes per-day estimated
  tokens (`tk`), document counts and characters.
- **Knowledge savings**: original vs compressed bytes from the knowledge index and estimated
  tokens saved (`saved_bytes / 4`).
- Writes `~/.local/share/powerkit/usage-report.json` with `daily` (last 14 days, local time),
  `all_time` totals, `knowledge`, `sources` and `notes` (zeros plus a clear note when no source
  exists).

The egui GUI has a **Knowledge & tokens** section with **Ingest knowledge bases (compressed)**
and **Refresh token graph** buttons and a `ui.painter()` bar/line chart: daily token usage
(blue bars), daily cost (orange line) and knowledge savings (green bar), with a KB stats line.

## Requirements

- **Linux** (x86_64 tested). The binary uses Unix file modes and `/proc/mounts`; no Windows installer is published.
- **`hermes`** on `PATH` for config wiring (`hermes config set`) and profile creation.
- **Rust stable** with `clippy` and `rustfmt` to build from source; `git` and `curl` for `setup` to clone and fetch companion tools.
- Optional: `littlebit` for local-model packs and `verify-models`, `researcher` for knowledge staging, `bwrap` + `git` for `sandbox-check`.

## Tests

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --document-private-items
sh -n install.sh
```

CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) runs the same gates on every push and
pull request; [`.github/workflows/audit.yml`](.github/workflows/audit.yml) runs `cargo audit` weekly
and on demand; [`.github/workflows/release.yml`](.github/workflows/release.yml) publishes a
`hermes-powerkit-<version>-x86_64-linux.tar.gz` and `SHA256SUMS` on `v*` tags matching `Cargo.toml`.

## Credits

- **The Researcher** and **noname** by [@LudaLunizz](https://github.com/LudaLunizz) — tick-what-loads research loading (`LudaLunizz/the-researcher`) and the Rust terminal front end (`noname-tools/noname`). The Researcher's agreement skills are installed via `~/.agents/skills`.
- **squeeze** and **atlas** from Hermes Build Powerkit 1.0 (MIT).
- **mcomp** — Master Compression Kit, lean-voice rules.

## License

MIT

README presentation inspired by [@noname-tools/noname](https://github.com/noname-tools/noname). Not affiliated.
