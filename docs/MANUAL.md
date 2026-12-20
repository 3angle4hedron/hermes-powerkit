# hermes-powerkit manual

`hermes-powerkit` sets up and operates a Hermes Agent machine: writes the merged SOUL and working
rules, consolidates skills across profiles, builds focused profiles with verified LittleBit packs,
wires subscription CLIs, switches metered API usage off and on, installs the stock theme, and ships
a hub (:8788) plus an egui window.

## Install

```sh
git clone https://github.com/Lobotomy-Labs/hermes-powerkit ~/projects/hermes-powerkit
cd ~/projects/hermes-powerkit
cargo build --release
install -m755 target/release/hermes-powerkit ~/.local/bin/hermes-powerkit
```

`./install.sh` builds the binary, installs `~/.local/bin/hermes-powerkit`, copies the in-app Hermes
plugin into `~/.hermes/plugins/powerkit/` + `~/.hermes/desktop-plugins/powerkit/` (and every
profile's `plugins/` dir) and enables it. `./install-stack.sh` builds this repo plus the companion
Rust repos into `~/.local/bin`, runs `hermes-powerkit setup`, installs the `powerkit`, `lobby` and
`free-council` plugins, enables them, and verifies the stack.

## Hermes plugins (inside the official desktop & phone apps)

No standalone apps — everything installs into the official Hermes desktop and phone apps.

Source layout in this repo: `hermes/plugin.yaml`, `hermes/__init__.py`,
`hermes/dashboard/{manifest.json,plugin_api.py,dist/index.js}`, `hermes/desktop/plugin.js`.
Copy to `~/.hermes/plugins/powerkit/` (and `~/.hermes/profiles/*/plugins/powerkit/`), copy the
desktop half to `~/.hermes/desktop-plugins/powerkit/plugin.js`, enable `powerkit`, `lobby` and
`free-council` in `plugins.enabled` of `~/.hermes/config.yaml` and every profile config, then
restart Hermes (the gateway caches the dashboard plugin list until restart).

The Powerkit tab shows **Status**, **Knowledge**, **Tokens & usage**, **Tiny models** (LittleBit
packs list/verify/teach, compound build/quant estimate, multi-seat plan/start/stop, distill
build), **Subscriptions** and **Free council** seats/daily. `dashboard/plugin_api.py` is thin
glue: it validates fixed inputs, runs installed Rust binaries via argv with timeouts (no shell)
and returns JSON. The JS UI uses SDK components with plain-element fallbacks and calls
`/api/plugins/powerkit/*` on the same origin.

On the phone, use the official Hermes app (`ai.nousresearch.hermes.mobile`): enable plugins under
**Settings → Agents → Plugins**; the plugin tabs appear after the gateway restart. No companion
APK and no external browser page.

## Global flags

Every command accepts:

| Flag | Meaning |
|---|---|
| `--dest <dir>` | Where reports, attic and backups land (`HERMES_POWERKIT_ROOT` overrides; asked interactively when omitted) |
| `--backup-root <dir>` | Backup drive root (default derived from the login user as `/media/<user>/Backup`) |
| `--yes` | Non-interactive: use defaults |

## First run

```sh
hermes-powerkit setup          # asks where things go, then installs and consolidates
hermes-powerkit doctor         # tools, config, LSP, plugins, backup drive, stack status
hermes-powerkit stack-status   # binaries, services, hubs, profiles, LittleBit packs
```

`setup` writes `~/.hermes/SOUL.md`, `~/AGENTS.md`, bundled skills under `~/.agents/skills`, Hermes
config keys, plugins, stock theme files, tools, LSP and `context7` MCP, then consolidates every
profile's skills and wires the LittleBit seat alias.

## Commands

| Command | Summary |
|---|---|
| `setup` | Full install or repair, ending with consolidation and theme installation |
| `reset` | Back up `~/.hermes`, keep providers and keys, archive the rest, write a clean config, re-run setup |
| `consolidate` | Merge profile skills into `~/.agents/skills`, categorize, dedupe, fold `LESSONS.md`, sync souls, patch Hermes, write a report |
| `default-skills` | Copy any skill missing from `~/.agents/skills` out of every profile; ensure `skills.external_dirs` lists the library |
| `organize-skills [--dry-run]` | File loose skills and plugins under `<category>/<name>` and archive collisions to `.dupes/<ts>/` |
| `sync-souls` | Rebase every profile's `SOUL.md` on the default SOUL; keep generated roles and custom SOULs |
| `new-profile [NAME] [--purpose "..."]` | Clone default, write default SOUL + role section, set description, build + verify its LittleBit pack |
| `build-agents [--apply] [--dry-run] [--keep-old] [--souls-only]` | Build the 12-profile stock team from `assets/team.json` (rich role SOUL sections: identity, triggers, procedure, default skills, output, hand-off, guardrails, voice, examples); archive old SOULs, retire old profiles; `--souls-only` refreshes SOUL + description only and leaves skills/plugins untouched |
| `build-private-profiles [--apply] [--dry-run] [--force] [--manifest PATH] [--json]` | Rebuild local private profiles from the gitignored manifest; lock dir 700 and files 600 |
| `littlebit-packs [--force] [--dry-run]` | Build a verified LittleBit pack for default and every kept profile under `~/.local/share/littlebit/packs` |
| `littlebit-wire [--profile NAME\|--all] [--dry-run] [--json]` | Set `model.aliases.littlebit` and append the `## Local seat — LittleBit` SOUL section |
| `themes install [--profile NAME\|--all] [--dry-run] [--json]` | Copy the bundled black-purple skin + dashboard theme and set `display.skin` / `dashboard.theme` when unset, empty or `default` |
| `tiny status [--json]` | Compound packs, multi-seat runtime and pack verify summary |
| `tiny compound --name SLUG --packs a,b,c [--force]` | Build one compound pack from 2+ verified packs |
| `tiny seats start --seat NAME=MODEL[:PORT] ...` / `stop [--name NAME]` / `plan --seat ...` | Timeout-bounded wrappers over `littlebit multi start/stop/plan` |
| `verify-models [--root DIR]` | Audit gate: `littlebit --root <root> packs verify` plus per-profile pack list; exits non-zero on any not-ok |
| `stack-status [--json]` | Binaries, user services, hub `/health`, profile count, pack verify |
| `knowledge ingest [--roots a,b] [--max-docs N]` | Gzip local KB docs into `~/.local/share/powerkit/knowledge/docs/<sha>.gz` + `index.json` |
| `knowledge list \| search <query> \| stats \| cat <id>` | Print cards, search, compression savings, or decompress one document |
| `usage` | Per-day token/cost table from Hermes `state.db` and Researcher `usage.jsonl` plus knowledge savings |
| `subscriptions list [--json] \| status \| providers [--json]` | Subscription CLI registry, auth file presence + mtime, Hermes native providers |
| `subscriptions setup <id> [--run]` | Print the login command; `--run` runs it as separate argv tokens without a shell |
| `subscriptions use <id> [--profile NAME] [--model ID]` | Back up the old model section and set a native Hermes provider/model |
| `tokens status \| on \| off [--profile NAME] [--mode local\|off]` | Token ON/OFF switch with exact backup and restore |
| `scan [--roots a,b] [--dry-run] [--max-depth N]` | Scan backup drive, home and mounts; import skills, stage knowledge bases for The Researcher |
| `backup-home [--apply] [--move-originals]` | Classify home folders and copy builds to the backup drive; dry run by default |
| `doctor` | Check tools, config, SOUL/AGENTS, skills, LSP, plugins, report, backup drive, tiny + stack status |
| `sandbox-check --workspace DIR` | Disposable Linux containment pilot; leaves live settings untouched |
| `gui` | egui window over the same operations (default with no subcommand) |

## Theme install

`themes install` copies `assets/themes/hermes-purple/skin.yaml` to
`<home>/skins/hermes-purple.yaml` and `dashboard.yaml` to
`<home>/dashboard-themes/hermes-purple.yaml`. For each target home (`default`, `--all`, or
`--profile NAME`) it edits `config.yaml` only when the current value is missing, empty or
`default`:

```yaml
display:
  skin: hermes-purple
dashboard:
  theme: hermes-purple
```

A chosen value such as `display.skin: dracula` is kept. `--dry-run` reports planned changes
without writing; `--json` prints the per-profile report.

## Knowledge and usage

```sh
hermes-powerkit knowledge ingest                 # default roots, 200 docs max
hermes-powerkit knowledge ingest --roots /path/a,/path/b --max-docs 100
hermes-powerkit knowledge search "local models"
hermes-powerkit usage
```

Default ingest roots are The Researcher's staged `powerkit/` library plus compression folders
under `<backup>/01 Projects/AI` when present. Documents are gzipped by content hash; duplicates
are skipped and the index is replaced atomically.

## Sandbox pilot

```sh
hermes-powerkit sandbox-check --workspace /absolute/path/to/pilot
```

The workspace must be absolute and its parent must already exist. The pilot needs `/usr/bin/bwrap`,
unprivileged user namespaces and `/usr/bin/git`. It fails rather than running the workload on the
host when containment setup fails. Synthetic evidence is retained under the workspace only.

## Exit codes

- `0` every requested step succeeded.
- `1` at least one step failed or a gate reported an error.
- `2` missing or invalid arguments (for example a missing workspace).

## Security notes

The binary reads and writes `~/.hermes`, `~/.agents/skills`, `~/AGENTS.md`, `~/.local/bin`,
`~/.config/researcher` and the chosen backup root. It never stores API keys and never writes
`.env` or `auth.json`. See [SECURITY.md](../SECURITY.md) for the host patch and reporting process.
