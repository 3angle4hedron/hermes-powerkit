# Commands

Every command takes global `--dest <dir>` (where reports/attic/backups land; asked interactively when
omitted), `--backup-root <dir>` (default `/media/hunter/Backup`) and `--yes` (no prompts).

| Command | Summary |
|---|---|
| `setup` | Write SOUL.md + AGENTS.md, install bundled skills + tools, set Hermes config keys, plugins, LSP, context7, consolidate, sync souls, apply the Hermes host patch |
| `reset` | Back up `~/.hermes`, keep `model`/providers/keys, archive the rest, write a clean config, re-run setup |
| `consolidate` | Merge all profile skills into `~/.agents/skills`, categorize, dedupe, fold `LESSONS.md`, sync souls, patch Hermes, write report |
| `default-skills` | Copy any skill missing from `~/.agents/skills` out of every profile + `~/.hermes/skills`; ensure `skills.external_dirs` lists the library |
| `organize-skills [--dry-run]` | Categorize skills + plugins across the shared library and every profile; re-file misfiled items; dedupe across categories; archive collisions to `.dupes/<ts>/` |
| `littlebit-packs [--force] [--dry-run]` | Build a verified LittleBit pack for `default` + every kept profile under `~/.local/share/littlebit/packs` (also run by `setup`); existing packs kept unless `--force` |
| `sync-souls` | Rebase every profile's `SOUL.md` on the default SOUL (fill missing, upgrade templates, keep roles, leave custom), archive old copies, re-apply the Hermes patch |
| `new-profile [NAME] [--purpose "..."]` | Create a profile cloned from default; write `SOUL.md` = default SOUL + role section; set description |
| `build-agents [--apply] [--dry-run] [--keep-old]` | Build the 12-profile specialized team from `assets/team.json`: default SOUL + role, focused skills in each profile's own `skills/`, shared external_dirs stripped, description set; archive every profile SOUL to `~/.hermes/attic/profiles-souls-<ts>/`, retire old profiles (never `eni`), verify each profile |
| `scan [--roots a,b] [--dry-run] [--max-depth N]` | Scan backup drive/home/mounts for skills, knowledge bases, prompt files, builds; import missing skills; stage knowledge-base docs into The Researcher (`powerkit/<slug>`) and run `researcher --sync`; write `scan-report.json` + `knowledge-base.md` |
| `backup-home [--apply] [--move-originals]` | Classify home folders; copy selected builds to `--backup-root` (dry run unless `--apply`), verify copies before any move |
| `doctor` | Check tools, config keys, SOUL/AGENTS, shared skill count, LSP, plugins, consolidation report, backup drive |
| `gui` | egui window over the same operations (also the default when no subcommand is given) |

Exit codes: `0` all steps ok, `1` a step failed (details printed), `2` missing non-interactive argument.
