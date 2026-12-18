---
name: powerkit-setup
description: "Use when setting up, resetting, checking or extending a Hermes Powerkit install."
---

# Hermes Powerkit

One binary sets up Hermes Agent the way this machine runs it best.

```bash
hermes-powerkit setup          # ask where things go, then install + consolidate
hermes-powerkit reset          # backup, keep keys/providers, rebuild everything else
hermes-powerkit consolidate    # merge skill libraries, give default every skill, file by category, fold LESSONS.md, write report
hermes-powerkit default-skills # merge every skill from every profile into the shared library default reads
hermes-powerkit organize-skills [--dry-run]  # file every loose skill/plugin into its category folder (security/, website-builder/, …)
hermes-powerkit sync-souls      # rebase every profile's SOUL.md on the default SOUL; re-apply the Hermes new-SOUL seeding patch
hermes-powerkit new-profile    # ask what the agent is for, create the profile + its SOUL
hermes-powerkit scan           # scan backup + home + mounts: import skills, stage knowledge bases for The Researcher
hermes-powerkit backup-home    # list (or --apply) home builds that belong on the backup drive
hermes-powerkit doctor         # verify tools, config, LSP, plugins, researcher, noname
hermes-powerkit gui            # egui window with checkboxes for every step
```

## What setup installs

- `SOUL.md` — merged soul prompt (direct + lean voice + build rules).
- `AGENTS.md` — shared working rules (Rust only, egui, Ghidra, ask-where, no double-stacking).
- Skills: `powerkit-build-rules`, `powerkit-setup`, `prior-art-lookup`, `repo-context-packing`, `verified-build-loop`, plus The Researcher's `/researcher`, `/load-context`, `/mark`, `/topic` skills.
- Tools: `squeeze`, `atlas`, `researcher` (LudaLunizz/the-researcher), `noname` (noname-tools/noname).
- Hermes config: bigger read/tool-output windows, compaction at 0.55 → 0.2, LSP wait 25 s, shared skill dir, plugin auto-apply.
- LSP servers, `docs-drift` + `agent-checkpoint` plugins, context7 MCP.
- Runs consolidation automatically at the end.

## Consolidation

- Merges every profile's skills into `~/.agents/skills`, archiving duplicates under `.dupes/<timestamp>/` (never deletes).
- **Files everything by category, never loose:** skills into `~/.agents/skills/<category>/<skill>` and every profile's `skills/`, plugins into `<plugins>/<category>/<plugin>` across `~/.hermes/plugins` and every profile's `plugins/`. Hermes discovers both recursively (`SKILL.md` / `plugin.yaml`). Collisions archive the loser to `.dupes/`; same-name copies across two categories keep the curated category (otherwise newest), archives the rest; a skill named like its category becomes `<cat>/<cat>/`.
- Default profile gets every skill from every profile: anything missing is copied into `~/.agents/skills` (the `skills.external_dirs` entry default reads); new profiles cloned from default inherit it.
- Folds `LESSONS.md` into skill bodies in Rust.
- **Every new SOUL is built off the default SOUL** (`~/.hermes/SOUL.md`, which carries build rules 14–15: The Researcher repo layout + category filing). `new-profile` writes default SOUL + `## Role —`; the Powerkit patches Hermes's own profile seeding (`hermes_cli/profiles_initialization.py`) so profiles created from the CLI/desktop also seed from the default SOUL, and `setup`/`consolidate`/`sync-souls` re-apply that patch after a Hermes update. `sync-souls` fills missing profile SOULs, upgrades auto-seeded templates, keeps generated roles, and leaves hand-written SOULs (ENI, custom agents) untouched. Set `HERMES_AGENT_DIR` if Hermes lives outside `~/.hermes/hermes-agent`.
- Writes `consolidation-report.json` in the install root.

## New profiles

`hermes-powerkit new-profile [NAME] [--purpose "..."]` asks what the agent is for, runs `hermes profile create <name> --clone-from default --no-alias`, writes the profile's `SOUL.md` as the default SOUL plus a role section (duties, scope lock: unrelated requests get "make a new session (or a new profile) for that", no topic changes mid-conversation), and sets the profile description. Each agent's own new skills go in its profile's `skills/` folder; default's library stays read-only reference. The GUI has the same fields under "New Hermes profile".

**Every new SOUL file is built off the default SOUL.** Profiles created by Hermes itself (CLI or desktop) get the default profile's SOUL patched into their seed path (not the generic Hermes template), and `sync-souls` upgrades existing auto-seeded templates while preserving generated `## Role —` sections and leaving hand-written SOULs untouched. Set `HERMES_AGENT_DIR` if Hermes lives outside `~/.hermes/hermes-agent`.

## Credits

- **The Researcher** and **noname** by [@LudaLunizz](https://github.com/LudaLunizz) — tick-what-loads research loading and the quiet terminal front end.
- **mcomp** — Master Compression Kit.
- **squeeze** and **atlas** — Rust repo packer and prior-art indexer from Hermes Build Powerkit 1.0.
