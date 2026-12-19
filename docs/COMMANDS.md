# Commands

Every command takes global `--dest <dir>` (where reports/attic/backups land; asked interactively when
omitted), `--backup-root <dir>` (default `/media/<user>/Backup`) and `--yes` (no prompts).

| Command | Summary |
|---|---|
| `setup` | Write SOUL.md + AGENTS.md, install bundled skills + tools, set Hermes config keys, plugins, LSP, context7, consolidate, sync souls, apply the Hermes host patch |
| `reset` | Back up `~/.hermes`, keep `model`/providers/keys, archive the rest, write a clean config, re-run setup |
| `consolidate` | Merge all profile skills into `~/.agents/skills`, categorize, dedupe, fold `LESSONS.md`, sync souls, patch Hermes, write report |
| `default-skills` | Copy any skill missing from `~/.agents/skills` out of every profile + `~/.hermes/skills`; ensure `skills.external_dirs` lists the library |
| `organize-skills [--dry-run]` | Categorize skills + plugins across the shared library and every profile; re-file misfiled items; dedupe across categories; archive collisions to `.dupes/<ts>/` |
| `littlebit-packs [--force] [--dry-run]` | Build a verified LittleBit pack for `default` + every kept profile under `~/.local/share/littlebit/packs` (also run by `setup`); existing packs kept unless `--force` |
| `sync-souls` | Rebase every profile's `SOUL.md` on the default SOUL (fill missing, upgrade templates, keep roles, leave custom), archive old copies, re-apply the Hermes patch |
| `new-profile [NAME] [--purpose "..."]` | Create a profile cloned from default; write `SOUL.md` = default SOUL + role section; set description; build + verify its LittleBit pack (`local-model-pack` step, skipped ok when littlebit is missing) |
| `build-agents [--apply] [--dry-run] [--keep-old] [--souls-only]` | Build the 12-profile stock team from `assets/team.json`: default SOUL + rich role section (identity, when-to-use, operating procedure, default skill shortlist, output format, master-brain hand-off, guardrails, voice, example prompts), focused skills in each profile's own `skills/`, shared external_dirs stripped, description set; archive every profile SOUL to `~/.hermes/attic/profiles-souls-<ts>/`, retire old profiles (default profile kept), verify each profile; new profiles get their verified local-model pack after scoping. `--souls-only` refreshes only the manifest profiles' SOUL + description and leaves their skills and plugins untouched |
| `build-private-profiles [--apply] [--dry-run] [--force] [--manifest PATH] [--json]` | Rebuild local private profiles from the gitignored manifest (default `~/.hermes/powerkit-private/profiles.json`, never committed): validate names; archive existing SOUL/config/.env to `<install-root>/attic/private-<name>-<ts>/`; SOUL = default SOUL + role + `## Local build overlay` + overlay markdown; copy the shared skill library (`skills: "all"`), focused skill list, or keep default skills; lock dir 700 / SOUL-config-.env 600; rebuild + verify the LittleBit pack; dry run unless `--apply`; never retires other profiles or touches team-managed profiles |
| `verify-models [--root DIR]` | Audit gate: run `littlebit --root <root> packs verify`, list per-profile packs from `packs list`, exit non-zero on any not-ok; appends the tiny status summary |
| `themes install [--profile NAME \| --all] [--dry-run] [--json]` | Copy bundled black-purple skin + dashboard theme into each profile home (`skins/hermes-purple.yaml`, `dashboard-themes/hermes-purple.yaml`), set `display.skin` / `dashboard.theme` to `hermes-purple` only when unset/empty/`default`, keep any chosen theme; setup runs it for all profiles |
| `littlebit-wire [--profile NAME \| --all] [--dry-run] [--json]` | Set `model.aliases.littlebit` (model/provider/base_url/api_key) on default, all or one profile via `hermes config set` (YAML fallback), append the `## Local seat — LittleBit` SOUL section when its marker is missing (idempotent), report per profile; also run by `setup` |
| `tiny status [--json]` | Run `littlebit compound list --json`, `littlebit multi status --json` and `littlebit packs verify` best-effort; print compound packs, seat table, pack verify |
| `tiny compound --name SLUG --packs a,b,c [--force]` | Build a compound pack from verified profile packs (`littlebit compound build`) |
| `tiny seats start --seat name=path[:port] ...` \| `stop [--name]` \| `plan --seat ...` | Thin timeout-bounded wrappers over `littlebit multi start/stop/plan`; validates `NAME=MODEL[:PORT]`, exits with the LittleBit error when llama-server/model is missing |
| `stack-status [--json]` | Whole stack: binaries (core required, add-ons optional), user services active, hubs `/health` 200 (powerkit-hub :8788, lobby-hub :8790, free-council :37905 reachable), profile count, packs ok |
| `knowledge ingest [--roots a,b] [--max-docs N]` | Gzip local KB docs (`.md`/`.txt`/`.html`; PDFs skipped with note) into `~/.local/share/powerkit/knowledge/docs/<sha>.gz` + `index.json`; dedupe by content hash; idempotent; atomic index |
| `knowledge list \| search <query> \| stats \| cat <id>` | Print cards, search title/summary/tags/source, original vs compressed totals + token savings, or decompress one document |
| `usage` | Per-day token/cost table (last 14 days) from Hermes `state.db` sessions + Researcher `usage.jsonl`, knowledge savings, writes `~/.local/share/powerkit/usage-report.json`; zeros with note when no data |
| `subscriptions list [--json]` \| `status` | Discover known + user + discovered coding CLIs; install path/version, auth file presence + mtime (never contents), setup state; summary with Hermes default |
| `subscriptions setup <id> [--run]` | Print login command; `--run` launches the interactive login |
| `subscriptions use <id> [--profile NAME] [--model ID]` | Back up old model section, then set native Hermes provider/model via `hermes config set`; delegate-only CLIs print their exact command and change nothing |
| `subscriptions providers [--json]` | Native Hermes OAuth/subscription providers with live `hermes auth status` plus API-key providers from `hermes status --full` |
| `tokens status \| on` | Show token-switch state/provider/model, or restore the backed-up model config exactly |
| `tokens off [--profile NAME] [--mode local\|off] [--local-url URL] [--local-model ID]` | Back up model section to `~/.hermes/attic/`, write `~/.hermes/token-switch.json`, switch to local seat (or dead loopback endpoint), clear fallback and explicit delegation/auxiliary provider pins |
| `scan [--roots a,b] [--dry-run] [--max-depth N]` | Scan backup drive/home/mounts for skills, knowledge bases, prompt files, builds; import missing skills; stage knowledge-base docs into The Researcher (`powerkit/<slug>`) and run `researcher --sync`; write `scan-report.json` + `knowledge-base.md` |
| `backup-home [--apply] [--move-originals]` | Classify home folders; copy selected builds to `--backup-root` (dry run unless `--apply`), verify copies before any move |
| `doctor` | Check tools, config keys, SOUL/AGENTS, shared skill count, LSP, plugins, consolidation report, backup drive, tiny status, stack status |
| `gui` | egui window over the same operations (also the default when no subcommand is given) |
| `sandbox-check --workspace DIR` | Run a disposable Linux containment pilot with synthetic data; keep proof under the explicit workspace and leave all live settings untouched |

### Linux sandbox pilot

Run `hermes-powerkit sandbox-check --workspace /absolute/path/to/pilot`. The parent directory must already exist; use a new or private directory under a trusted parent. The pilot needs `/usr/bin/bwrap`, unprivileged user namespaces, and `/usr/bin/git`. It fails instead of launching the workload on the host if sandbox setup fails.

The Rust probe reads a read-only input, writes a proof to an output directory, checks a host-only canary is hidden, and verifies a host-only TCP listener cannot be reached directly or with `git push`. The outer process checks the fixture contents and listener too. The check retains only synthetic data. It does not test Hermes core or Desktop Git IPC, launch a profile, enable YOLO, or authorize live traffic. Passes apply to this pilot on the tested host, not to a production runner.

Exit codes: `0` all steps ok, `1` a step failed (details printed), `2` missing non-interactive argument.

## `hermes-rules`

Global flags: `--repo <dir>` (default `$HERMES_RULES_REPO`, host config `repo`, cwd with
`rules/modules`, then `~/projects/hermes-powerkit`) and `--home <dir>` (default `$HOME`).

| Command | Summary |
|---|---|
| `hermes-rules build [--check]` | Assemble `assets/SOUL.md` from `rules/modules/*.md` + `rules/auto/*.md` (sequential numbering, deterministic); `--check` exits 1 when the asset differs from the modules |
| `hermes-rules add "<rule>" [--slug S] [--section S] [--source S] [--deploy] [--dry-run]` | Append one rule to a fixed module (`stack`, `process` default, `security`, `agents-cost`, `output`, `run`, `stack-parts`); refuses exact and ≥0.55-Jaccard near-duplicates; rebuilds; `--deploy` deploys |
| `hermes-rules auto [--apply] [--dry-run] [--max-new N] [--budget-chars N] [--json]` | Scan new `~/.agents/skills/**/LESSONS.md` bullets, latest audit-agent blocker findings (builtin code map) and `~/.hermes/rule-candidates/*.md`; condense to ≤160-char imperative rules (strip dates/paths/personal/host data); skip dupes/near-dupes/over-budget; write `rules/auto/YYYY-MM-DD-<slug>.md`; retire oldest auto rules to `~/attic/rules-retired/<ts>/` when over `budget_chars` (default 9500, host config/env override); rebuild `assets/SOUL.md`; dry-run unless `--apply`; state at `~/.local/share/hermes-rules/state.json`, log at `.../auto.log` |
| `hermes-rules lint [--json] [--strict] [--budget-chars N]` | Errors: duplicate slugs/texts, over budget, missing sections/preamble/tail, numbering gaps, auto rule over 160 chars, absolute home paths or host user name. Warnings: near-dupes (`--strict` fails) and auto module metadata |
| `hermes-rules deploy [--dry-run] [--quiet] [--json]` | Write `~/.hermes/SOUL.md` = built default + preserved `## Local seat — LittleBit` section; refresh every profile SOUL = built default + preserved `## Role —` tail (or replace the `## Rules (` block / append it when no role heading); 0600; backups under `~/attic/rule-deploy-<ts>/`; idempotent; `--quiet` prints nothing on success |
| `hermes-rules check [--json]` | Compare modules → `assets/SOUL.md` → deployed root → every profile SOUL; exit 1 on any drift |
| `hermes-rules status [--json]` | Modules/rules counts, built chars + sha256, budget + source, deploy drift, auto rules + history, timer state, post-commit hook |

Wiring: `setup` and `consolidate` run `hermes-rules auto --apply` + `deploy --quiet` before
touching the SOUL (fallback to the old direct write if the binary is absent); `setup` installs and
enables `hermes-rules.timer` (hourly `auto --apply && deploy --quiet` from
`assets/systemd/hermes-rules.service`/`.timer`) and the repo's `post-commit` hook
(`assets/hooks/post-commit`, `hermes-rules build --check`).
