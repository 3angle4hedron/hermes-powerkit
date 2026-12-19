# hermes-rules — SOUL rules that build themselves

Canonical SOUL rules live in `rules/modules/*.md`. `hermes-rules build` renders them (plus
`rules/auto/*.md`) into `assets/SOUL.md`; `hermes-rules deploy` writes the default SOUL at
`~/.hermes/SOUL.md` and every profile SOUL. Nothing in a deployed SOUL is hand-edited.

## Module files

Fixed modules live in `rules/modules/`, auto rules in `rules/auto/`:

| File | Contents |
|---|---|
| `00-preamble.md` | preamble paragraph + `## Rules (…)` heading (raw, `preamble: true`) |
| `10-stack.md` | `**Stack**` rules |
| `20-process.md` | `**Process**` rules |
| `30-security.md` | `**Security & privacy**` rules |
| `40-agents-cost.md` | `**Agents, memory, cost**` rules |
| `50-output.md` | `**Output & voice**` rules |
| `60-run.md` | councils / YOLO / run metrics (continues the previous block, `section: none`) |
| `70-stack-parts.md` | stack part rules (continues the previous block) |
| `80-rules-system.md` | rule 71 — this system |
| `95-environment.md` | `## Environment` section (raw, `tail: true`, after auto rules) |
| `auto/YYYY-MM-DD-<slug>.md` | auto-built rules (`section: **Auto-built**`, source metadata) |

Module format:

```markdown
<!-- module: 10-stack -->
<!-- section: **Stack** -->
- rust-only | Rust only: tools, CLIs, services, …
```

- `<!-- preamble: true -->` — raw head block (preamble + `## Rules` heading).
- `<!-- tail: true -->` — raw tail block placed after the auto modules (`## Environment`).
- `<!-- section: <header> -->` — starts a new block with that header; `none` appends to the
  previous block with no blank line.
- Rule lines are `- slug | text`; `slug` is lowercase kebab-case (unique across all modules);
  a trailing `<!-- src: ... -->` comment is stripped from the rendered SOUL.

Numbering is sequential across fixed rules, then auto rules, then the tail. The build is
deterministic: same modules in, same bytes out.

## Commands

Global flags: `--repo <dir>` (default: `$HERMES_RULES_REPO`, host config, cwd if it has
`rules/modules`, then `~/projects/hermes-powerkit`) and `--home <dir>` (default `$HOME`; all
paths hang off it, which also makes tests hermetic).

| Command | Behaviour |
|---|---|
| `hermes-rules build [--check]` | assemble `assets/SOUL.md`; `--check` exits 1 when the asset differs from the modules |
| `hermes-rules add "<rule>" [--slug S] [--section S] [--source S] [--deploy] [--dry-run]` | append a rule to a fixed module (`stack`, `process` (default), `security`, `agents-cost`, `output`, `run`, `stack-parts`), refuse exact and ≥0.55-Jaccard near-duplicates, rebuild, optionally deploy |
| `hermes-rules auto [--apply] [--dry-run] [--max-new N] [--budget-chars N] [--json]` | scan candidates, condense, dedupe, budget-trim, write `rules/auto/` modules and rebuild; dry-run by default |
| `hermes-rules lint [--json] [--strict] [--budget-chars N]` | dupes, near-dupes (warning; `--strict` fails), over-budget (error), missing sections, numbering gaps, auto-rule shape (≤160 chars), public-safe scan (no `/home/…`, no host user name) |
| `hermes-rules deploy [--dry-run] [--quiet] [--json]` | root SOUL = built default + preserved `## Local seat — LittleBit` section; every profile SOUL = built default + preserved `## Role —` tail (role, overlays, Local seat); 0600; backups under `~/attic/rule-deploy-<ts>/`; idempotent |
| `hermes-rules check [--json]` | modules → assets → deployed root → every profile; exit 1 on drift |
| `hermes-rules status [--json]` | modules, built asset, budget, deploy drift, auto history, timer and post-commit hook |

## Guarding the guarantee

`hermes-powerkit guard` wraps `build` + `deploy` + `check` with the rest of the agent-lessons
promise (shared skills, plugins, sidebar membership, stack-sync). It runs at gateway start and
(cheap mtime pre-check) at session start; `hermes-powerkit guard --after-lesson` is the check an
agent calls after adding a rule, skill or plugin. `rules.guard.enabled: false` turns it off.

## auto — where candidates come from

`auto` reads three sources and writes one file per accepted rule:

1. **Lessons** — new or edited bullets in `~/.agents/skills/**/LESSONS.md` (hidden dirs like
   `.dupes` skipped). Seen bullets are tracked by hash in
   `~/.local/share/hermes-rules/state.json`.
2. **Audit blockers** — `severity == "blocker"` findings in the latest non-empty, parseable
   JSON report under `~/.local/share/audit-agent/reports/`. Known codes map to generic rule
   text via the builtin map (`BUILD.*`, `SEC.*`, `GIT.*`, `DOC.*`, `LIC.*`, `NONRUST.UI_SHIM`);
   unknown codes are skipped as `unmapped-audit-code`. Majors are ignored.
3. **User corrections** — `*.md` files in `~/.hermes/rule-candidates/` (bullets, or the whole
   paragraph per file). Edited files are re-read by content hash; originals are left in place.

Condensing: the leading `YYYY-MM-DD —` date is stripped, inline dates are dropped,
`/home/<user>` / `/Users/<user>` paths become `~`, private non-dot `~/…` paths, the host login
name, `localhost`/`127.0.0.1` and `/media/` cause a skip, parenthetical examples are removed,
the text is cut at clause boundaries to ≤160 chars, and the first clause must be a directive
(imperative verb or `must`/`never`/`always`/`do not`). Each accepted candidate is checked for
exact and near-duplicate similarity (token Jaccard ≥ 0.55) against every existing rule and every
already-accepted candidate; `--max-new` caps accepted rules per run (default 8 or host config).

Budget: the assembled SOUL must stay ≤ `budget_chars` (default **9500**, override with
`--budget-chars`, `$HERMES_RULES_BUDGET`, or host config
`~/.config/hermes-rules/config.json` `{"budget_chars": 25000}`). When over budget, `auto` retires
the oldest auto rules first (moved to `~/attic/rules-retired/<ts>/`, logged in
`~/.local/share/hermes-rules/auto.log`). If the fixed core alone exceeds the budget, no new auto
rule is accepted and the skip reason says so. Each run appends a history record to the state
file; `--dry-run` writes nothing.

Note: the shipped fixed core is ~23k chars, above the 9500 default. Hosts therefore set
`budget_chars` in the config file (this install uses 25000, below the 30000 lint-test ceiling);
`lint` reports over-budget as an error until the core shrinks or the budget is raised.

## Wiring — builds without being asked

- `hermes-powerkit setup` and `hermes-powerkit consolidate` run
  `hermes-rules auto --apply` then `hermes-rules deploy --quiet` before touching the SOUL
  (best-effort; the old direct-write path is the fallback when the binary is missing).
- `assets/systemd/hermes-rules.timer` (hourly) + `.service` run
  `hermes-rules auto --apply && hermes-rules deploy --quiet`; `setup` installs and enables them.
- `assets/hooks/post-commit` runs `hermes-rules build --check`; `setup` installs it into this
  repo's `.git/hooks` when no foreign hook is present. Other repos can copy it.
- Lesson bullets written by `skill-evolution` are picked up by the next timer run.
