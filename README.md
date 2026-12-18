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
| `consolidate` | Merge profile skills into `~/.agents/skills`, archive duplicates (never delete), run `.evolve/consolidate.py --apply`, write a report |
| `backup-home` | Classify home folders (builds vs games / 3D / reinstallable) and copy builds to the backup drive; `--apply` copies, dry run by default |
| `doctor` | Check tools, config values, LSP, plugins, consolidation report, backup drive |
| `gui` | egui front end (default with no subcommand) |

Global flags: `--dest <dir>` (asked interactively when omitted — never places files in a random folder), `--backup-root <dir>`, `--persona powerkit|eni`, `--yes`.

## What setup installs

- **SOUL.md** — merged soul prompt: direct builder voice, lean mcomp output rules, build rules. `--persona eni` uses the ENI soul instead.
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
- Reinstallable vendor bundles (`openai-plugins`, `nvidia`, `anthropic-knowledge-work`, `microsoft`, `awslabs-cao`, `anthropic-skills`, `cloudflare`, `huggingface`, `vercel`) stay in their profile and are not merged — that keeps the shared library around 270 skills instead of 1,900 and keeps the skill index cheap.
- `~/.agents/skills/.evolve/consolidate.py --apply` folds `LESSONS.md` into skill bodies.
- Writes `consolidation-report.json` and `knowledge-base.md` in the install root.

## Credits

- **The Researcher** and **noname** by [@LudaLunizz](https://github.com/LudaLunizz) — tick-what-loads research loading (`LudaLunizz/the-researcher`) and the Rust terminal front end (`noname-tools/noname`). The Researcher's agreement skills are installed via `~/.agents/skills`.
- **squeeze** and **atlas** from Hermes Build Powerkit 1.0 (MIT).
- **mcomp** — Master Compression Kit, lean-voice rules.

## License

MIT
