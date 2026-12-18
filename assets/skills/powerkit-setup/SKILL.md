---
name: powerkit-setup
description: "Use when setting up, resetting, checking or extending a Hermes Powerkit install."
---

# Hermes Powerkit

One binary sets up Hermes Agent the way this machine runs it best.

```bash
hermes-powerkit setup          # ask where things go, then install + consolidate
hermes-powerkit reset          # backup, keep keys/providers, rebuild everything else
hermes-powerkit consolidate    # merge skill libraries, give default every skill, fold LESSONS.md, write report
hermes-powerkit default-skills # merge every skill from every profile into the shared library default reads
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
- Default profile gets every skill from every profile: anything missing is copied into `~/.agents/skills` (the `skills.external_dirs` entry default reads); new profiles cloned from default inherit it.
- Runs `~/.agents/skills/.evolve/consolidate.py --apply` when present.
- Writes `consolidation-report.json` in the install root.

## New profiles

`hermes-powerkit new-profile [NAME] [--purpose "..."]` asks what the agent is for, runs `hermes profile create <name> --clone-from default --no-alias`, writes the profile's `SOUL.md` as the default SOUL plus a role section (duties, scope lock: unrelated requests get "make a new session (or a new profile) for that", no topic changes mid-conversation), and sets the profile description. Each agent's own new skills go in its profile's `skills/` folder; default's library stays read-only reference. The GUI has the same fields under "New Hermes profile".

## Credits

- **The Researcher** and **noname** by [@LudaLunizz](https://github.com/LudaLunizz) — tick-what-loads research loading and the quiet terminal front end.
- **mcomp** — Master Compression Kit.
- **squeeze** and **atlas** — Rust repo packer and prior-art indexer from Hermes Build Powerkit 1.0.
