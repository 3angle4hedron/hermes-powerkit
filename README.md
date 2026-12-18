# Hermes Powerkit

One-shot Hermes Agent setup: a merged soul prompt, a consolidated skill library, lean-voice compression settings, semantic LSP diagnostics, subscription-CLI routing (no double-stacking), and the Rust build rules — Rust only, egui GUIs, Ghidra for reverse engineering, ask-where-before-you-build.

Single Rust binary. GUI in `egui`. Also runs headless.

## Quick start

```bash
git clone https://github.com/hunterlaidlawwork/hermes-powerkit ~/projects/hermes-powerkit
cd ~/projects/hermes-powerkit
cargo build --release
install -m755 target/release/hermes-powerkit ~/.local/bin/hermes-powerkit

hermes-powerkit setup      # asks where things go, then installs and consolidates
hermes-powerkit doctor     # verify tools, config, LSP, plugins, researcher, noname
```

Or `hermes-powerkit gui` for the egui window with a checkbox per step and a path field that asks where everything lands before writing a single file.

## Commands

| Command | What it does |
|---|---|
| `setup` | SOUL.md, AGENTS.md, shared skills, Hermes config tuning, plugins, tools, subscription wiring, LSP, context7 MCP, then **auto-consolidate** |
| `reset` | Back up `~/.hermes`, keep `model` / providers / `.env` / `auth.json`, archive the rest, write a clean config, re-run setup |
| `consolidate` | Merge profile skills into `~/.agents/skills`, archive duplicates (never delete), give the default profile every skill from every profile, file loose skills and plugins into category folders, fold `LESSONS.md` into skill bodies (Rust), write a report |
| `default-skills` | Merge every skill from every profile into the shared library the default profile reads (and make sure `skills.external_dirs` lists it) |
| `organize-skills [--dry-run]` | File every loose skill under `<category>/<skill>` in `~/.agents/skills` and every profile's `skills/`, and every loose plugin under `<category>/<plugin>` in `~/.hermes/plugins` and every profile's `plugins/`; re-file items a fresh rule sends elsewhere; collisions move to `.dupes/<timestamp>/` (never deleted) |
| `sync-souls` | Rebase every profile's `SOUL.md` on the default SOUL: fill missing profiles and upgrade Hermes/powerkit auto-seeded templates (generated `## Role —` kept), leave hand-written SOULs alone; also re-apply the Hermes host patch that seeds new profiles from the default SOUL (`.dupes`/attic copies kept) |
| `new-profile [NAME] [--purpose "..."]` | New-profile wizard: asks what the agent is for, creates the profile cloned from default, writes its SOUL (default SOUL + role), sets its description |
| `scan [--roots a,b] [--dry-run]` | Scan the backup drive, home and mounted volumes for skills, Hermes/AI builds, prompt files and knowledge bases; import missing skills into `~/.agents/skills`; stage knowledge-base docs into The Researcher's library as `powerkit/<slug>` sets (combined knowledge base) and run `researcher --sync`; write `scan-report.json` + `knowledge-base.md` |
| `backup-home` | Classify home folders (builds vs games / 3D / reinstallable) and copy builds to the backup drive; `--apply` copies, dry run by default |
| `doctor` | Check tools, config values, LSP, plugins, consolidation report, backup drive |
| `gui` | egui front end (default with no subcommand) |

Global flags: `--dest <dir>` (asked interactively when omitted — never places files in a random folder), `--backup-root <dir>`, `--yes`.

## What setup installs

- **SOUL.md** — merged soul prompt: direct builder voice, lean mcomp output rules, build rules.
- **AGENTS.md** — shared working rules for Hermes, Claude Code and Codex: Rust only, egui, Ghidra, ask where it goes, no double-stacking, skills-evolve (`LESSONS.md`), money-math, never delete.
- **Skills** (`~/.agents/skills`, shared by every agent CLI): `powerkit-build-rules`, `powerkit-setup`, `prior-art-lookup`, `repo-context-packing`, `verified-build-loop`, plus The Researcher's `/researcher`, `/load-context`, `/mark`, `/topic`.
- **Tools**: `squeeze` (Rust repo packer), `atlas` (prior-art indexer) built from bundled crates; `researcher` (The Researcher) and `noname` downloaded from their latest Linux releases.
- **Hermes config** (all through `hermes config set`): larger tool-output/file-read windows, compaction threshold `0.55` → target ratio `0.2`, `protect_last_n 20`, LSP wait `25s`, shared skill dir in `skills.external_dirs`, plugin auto-apply, `auth.adopt_external_logins`.
- **Plugins**: `docs-drift`, `agent-checkpoint` (bundled sources).
- **MCP**: `context7` via `hermes mcp install context7`.
- **LSP**: `hermes lsp install-all` + `rustup component add rust-analyzer`.

## No double-stacking

The soul and rules route heavy coding to the subscription CLIs already logged in on the machine — Claude Code (`claude -p`) and Codex (`codex exec`) — or Hermes's own `openai-codex` OAuth provider. Local LittleBit handles repeat skills. Metered API keys (OpenRouter) are the fallback, not the default. The `claude-code` and `codex` skills carry the delegation recipes.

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
- **SOUL = the default profile's SOUL + a role section built from the answer**: who the agent is, its duties (the answer's sentences), how the role works, and a scope lock — off-topic requests are refused with "make a new session (or a new profile) for that", and the agent is told not to change topic mid-conversation.
- Skills built for the agent live in that profile's own `skills/` folder; the default's library is read-only reference from the shared directory. Each agent accumulates its own skills.
- In the GUI: the "New Hermes profile" section has the same name + purpose fields and a **Create profile + SOUL** button; **Sync default skills** runs the merge.

## Scanning the PC + backup drive into the knowledge base

`hermes-powerkit scan` walks the backup drive (`/media/hunter/Backup`), `~/.hermes`'s home, and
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

## Credits

- **The Researcher** and **noname** by [@LudaLunizz](https://github.com/LudaLunizz) — tick-what-loads research loading (`LudaLunizz/the-researcher`) and the Rust terminal front end (`noname-tools/noname`). The Researcher's agreement skills are installed via `~/.agents/skills`.
- **squeeze** and **atlas** from Hermes Build Powerkit 1.0 (MIT).
- **mcomp** — Master Compression Kit, lean-voice rules.

## License

MIT
