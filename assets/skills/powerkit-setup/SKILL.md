---
name: powerkit-setup
description: "Use when setting up, resetting, checking or extending a Hermes Powerkit install."
---

# Hermes Powerkit

One binary sets up Hermes Agent the way this machine runs it best.

```bash
hermes-powerkit setup          # ask where things go, then install + consolidate
hermes-powerkit reset          # backup, keep keys/providers, rebuild everything else
hermes-powerkit consolidate    # merge skill libraries, fold LESSONS.md, write report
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
- Runs `~/.agents/skills/.evolve/consolidate.py --apply` when present.
- Writes `consolidation-report.json` in the install root.

## Credits

- **The Researcher** and **noname** by [@LudaLunizz](https://github.com/LudaLunizz) — tick-what-loads research loading and the quiet terminal front end.
- **mcomp** — Master Compression Kit.
- **squeeze** and **atlas** — Rust repo packer and prior-art indexer from Hermes Build Powerkit 1.0.
