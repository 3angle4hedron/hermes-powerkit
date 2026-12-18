# Architecture

`hermes-powerkit` is a single Rust binary (plus an `egui` GUI in the same crate) that sets up, repairs and keeps a Hermes Agent install in shape.

```
src/
  main.rs          clap CLI — every command maps to one module call
  setup.rs         SOUL.md, AGENTS.md, bundled skills, Hermes config keys, plugins, MCP, LSP, consolidate
  consolidate.rs   merge profile skills into the shared library, file by category, dedupe, fold LESSONS.md
  categories.rs    skill/plugin categorisation rules, collision + duplicate archiving (.dupes/<ts>/)
  profiles.rs      default-skill sync, new-profile wizard (default SOUL + role), sync-souls
  team.rs          build-agents: manifest team profiles, focused skills in profile skills/, retire old
  hermes_patch.rs  idempotent host patches: default-SOUL seeding + role SOUL and focused skills in provision_profile
  lessons.rs       Rust fold of LESSONS.md into SKILL.md (replaces the shared Python consolidator)
  scan.rs          PC + backup-drive scan: import skills, stage knowledge bases into The Researcher
  knowledge.rs     compressed knowledge store: gzip docs + index.json cards, search/stats/cat
  usage.rs         token/cost report (Hermes state.db sessions + Researcher usage.jsonl) + savings
  subscriptions.rs subscription/OAuth coding CLI catalog, discovery (PATH, ~/.local/bin, plugins,
                   ~/.hermes/subscriptions.json), auth file/mtime checks, Hermes default wiring
  tokens.rs        token-usage ON/OFF switch: attic backup, marker, local/dead endpoint switch,
                   exact restore of model/fallback/delegation/auxiliary sections
  littlebit_packs.rs  LittleBit packs per profile, auto-build/verify on new profile, verify-models gate
  backup.rs        classify home folders, copy builds to the backup drive (copy verified before move)
  doctor.rs        environment checks (tools, config, SOUL/AGENTS, skills, LSP, plugins, backup drive)
  sidebar_plugin.rs  stock Sidebar plugin: agent half -> plugins/sidebar/, standalone desktop
                   plugin -> desktop-plugins/sidebar/plugin.js (no opt-in marker), plugins.enabled
  reset.rs         backup, keep keys/providers, archive the rest, clean config, re-run setup
  gui.rs           eframe/egui front end over the same functions
  util.rs          paths, shell helpers, Step type, copy_dir_all, archive_path, ask
crates/
  atlas/           prior-art indexer (bundled Rust crate)
  squeeze/         repo packer (bundled Rust crate)
assets/
  SOUL.md          default SOUL written to ~/.hermes/SOUL.md
  AGENTS.md        shared working rules written to ~/AGENTS.md
  team.json        build-agents manifest: 12 specialized team profiles + skill rules + retire list
  sidebar/         stock Sidebar plugin (agent half + desktop-plugin.js), compiled in with include_str!
  skills/          bundled skills compiled into the binary (include_str!), deployed to ~/.agents/skills/<category>/
```

## Data flow

- **Default profile** = `~/.hermes` (root). It reads `~/.agents/skills` through `skills.external_dirs`.
- **Shared library** = `~/.agents/skills/<category>/<skill>/SKILL.md`. Every profile's skills are merged in by `default-skills` / `consolidate`; duplicates are archived under `.dupes/<timestamp>/`, never deleted.
- **Plugins** = `~/.hermes/plugins/<category>/<plugin>/plugin.yaml` and per-profile `plugins/`. The
  Powerkit ships one stock plugin asset (`assets/sidebar/`, the Sidebar plugin); every other
  plugin is installed from the Hermes catalog (`hermes plugins install <name> --yes`, fallback
  without `--yes`), then enabled. The Sidebar desktop half is installed standalone in
  `desktop-plugins/sidebar/` (no `.hermes-package.json` marker, no `plugins/sidebar/desktop/`
  copy) because Hermes desktop's reconcile stamps the marker on unified desktop halves and
  treats a marked folder as opt-in (`defaultEnabled: false`).
- **The Researcher** (`~/.config/researcher/`) receives knowledge-base docs staged under `powerkit/<slug>/` by `scan`.
- **Knowledge store** = `~/.local/share/powerkit/knowledge/docs/<sha256>.gz` + `index.json`; written by `knowledge ingest`, read by `knowledge list/search/stats/cat` and the GUI.
- **Usage report** = `~/.local/share/powerkit/usage-report.json`; written by `usage` / the GUI Refresh button.
- **Reports** (`consolidation-report.json`, `scan-report.json`, `knowledge-base.md`) are written to the path given by `--dest` (asked interactively when omitted).

## Invariants

- No destructive deletes: replacements archive to `attic/` or `.dupes/<timestamp>/`.
- Every step returns a `Step { name, ok, detail }` and the CLI exits non-zero when a step fails.
- Classification is deterministic: token/prefix on the name first, then body text; a re-run is a no-op.
- The Hermes patch only touches the known stock seeding line and detects its own marker, so re-running is safe.
