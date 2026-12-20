# Positioning: the Lobotomy stack vs. the field

What this stack is, why it is a strong way to build with agents, where it is weaker than mature
competitors **today**, and the prioritized work that closes the difference.

- **Date of competitor pass:** 2026-12-18.
- **Method:** official docs, READMEs and product docs fetched directly (`curl` / `web_search`
  snippets). Links are inline. No competitor was benchmarked head-to-head here; ratings below are
  judgment calls from documented capabilities, not measurements.
- **Rule:** unknown is marked **unknown**, not guessed. Ratings are 0–5 and are deliberately harsh
  on this stack.

---

## 1. What this stack actually is

Five ideas, all Rust-first, wired into Hermes profiles:

1. **Profiles are the agents.** `hermes-powerkit` ships 12 stock focused Hermes profiles (plus local private seats; roles like
   `local-models`, `researcher`, `red-team`, `orchestrator`, `repo-engineer`) on one shared rule
   base: `assets/SOUL.md` carries the compressed rules (1–64) and every profile is rebased on it
   with `sync-souls`. Skills live in one category-filed library (`~/.agents/skills/<category>/`)
   and each profile sees only the skills for its job (see `src/consolidate.rs`, `src/team.rs`,
   `docs/RULES.md`).
2. **One local model per job.** `littlebit-hermes-rs` turns each profile's skills into a verified
   *pack* (its own tiny model + an ABSTAIN boundary), compounds packs, distills datasets and serves
   multi-seat local models. `hermes-powerkit` builds and verifies those packs automatically
   (`src/littlebit_packs.rs`, `littlebit-hermes-rs` README).
3. **A council, not a chat.** `lobby-multiplayer-rs` is a SQLite multi-agent board (atomic claims,
   fenced worktrees, one gate to `main`) plus `lobby group ask`: it scores Hermes profiles without
   an LLM, selects the relevant experts, scales effort by active users and question complexity,
   routes `ASK <profile>:` peer questions, chairs synthesis with `default`, loops until done on
   round/token/time budgets, and writes receipts (`lobby-multiplayer-rs` README, `group.rs`).
4. **Own surfaces, own data.** Local hubs (`powerkit-hub` :8788, `lobby-hub` :8790), an egui
   desktop app, Hermes Desktop / web-dashboard plugins, and an Android companion
   (`powerkit-android`). Knowledge is gzipped and indexed locally; usage/cost comes from local
   Hermes state DBs (`src/knowledge.rs`, `src/usage.rs`).
5. **Cost control and self-improvement loops.** `tokens off` snapshots the model config and routes
   to a local seat or dead loopback; `tokens on` restores it exactly (`src/tokens.rs`).
   `free-council-rs` tracks free model providers daily and runs councils across free seats;
   `researcher-loop-rs` runs a free research cron (skills, arXiv, OpenAlex, Crossref, PubMed, HF,
   GitHub, Wikipedia) feeding LittleBit datasets. `audit-agent-rs` is the Rust QA gate before
   anything ships.

Everything is compiled Rust (`cargo`, edition 2021, egui for GUI). The Hermes host itself is
Python and the official Desktop plugin seam is JavaScript — the stack plugs into those, it does
not replace them (see §5).

---

## 2. Why it is powerful

- **Speed where it matters.** Rust binaries start in milliseconds: measured cold start on this
  host is **1.74 ms median** for `hermes-powerkit --version` and **1.34 ms** for `lobby --version`
  (`docs/BENCHMARKS.md`). Council *planning* (score 17 profiles, pick 3, assign effort) is
  **~241 ms median** on this host with no model call or network. Model latency still dominates any
  real answer — the point is the orchestration around it is free.
- **Cost control by construction.** The cheap default is local: pack-per-profile local seats,
  profile scoring without an LLM, effort tiers, capped digests, token/round/time budgets, and a
  hard config-level kill switch for metered APIs. Free tiers are discovered daily and researched
  on a cron instead of paid per query.
- **Verifiability.** Every council writes a receipt; lobby claims are atomic; integration is
  gated by `--verify`; `audit-agent` checks build, docs, license, Rust-only logic, secrets, git/CI
  hygiene and stack contracts. Rules 1–64 are in every profile's SOUL, not buried in a prompt.
- **Composability without a framework rewrite.** Agents are just Hermes profiles; tools are
  ordinary CLIs and HTTP hubs; `group ask` works with any `--hermes` binary. A new profile gets
  its SOUL, scoped skills and verified model pack from one command. No Python graph DSL to own.
- **Owned data and no platform lock-in.** Profiles, skills, packs, receipts, knowledge indexes,
  token/cost history and keys stay on the machine (`~/.hermes`, `~/.local/share/littlebit`,
  `~/.local/share/powerkit`). Models and providers are swappable; free seats and subscription
  CLIs are registries, not gates.
- **Self-improving loop.** Skills evolve (`LESSONS.md` folded by `consolidate`), packs are
  rebuilt from the skills, research replenishes datasets, audit catches regressions. The stack
  feeds itself without a vendor in the middle.
- **Privacy default.** Local-first storage, local models available for repeat skills, public-safe
  shipped skills (no personal paths/prompts/keys), private profiles locked 700/600.

---

## 3. Comparison matrix (0–5, judgment, documented capabilities only)

Column keys: **MO** multi-agent orchestration · **LM** local tiny models distilled from own
skills · **APP** in-app/phone surfaces · **QA** audit/QA agent · **RES** free-research loop ·
**COST** cost/token switch or budget control · **PRIV** privacy/local-first · **INST** install
simplicity · **DOCS** docs/community/benchmarks.

| Tool / stack | MO | LM | APP | QA | RES | COST | PRIV | INST | DOCS |
|---|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| **This stack (Hermes + Powerkit/Lobby/LittleBit/FreeCouncil)** | 4 | **5** | 3 | 4 | **5** | 4 | **5** | 2 | 1 |
| Claude Code (Agent Teams, subagents, hooks, plugins) | 4 | 0 | 2 | 2 | 0 | 2 | 1 | 5 | 5 |
| OpenAI Codex CLI + Agents SDK | 3 | 0 | 4 | 2 | 0 | 2 | 1 | 5 | 5 |
| Cursor (Cloud/Background agents, subagents, hooks) | 3 | 1 | 3 | 2 | 0 | 2 | 2 | 5 | 4 |
| GitHub Copilot coding agent | 3 | 0 | 4 | 2 | 0 | 1 | 1 | 5 | 5 |
| Cline | 2 | 3 | 3 | 1 | 0 | 2 | 3 | 4 | 4 |
| Windsurf / Devin Desktop | — | — | — | — | — | — | — | — | — |
| LangGraph | 5 | 1 | 0 | 0 | 0 | 1 | 3 | 2 | 4 |
| CrewAI | 4 | 1 | 0 | 0 | 0 | 1 | 3 | 2 | 3 |
| AutoGen (archived) | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 2 |
| OpenAI Swarm (superseded) | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 1 |
| OpenClaw | 2 | 2 | **5** | 0 | 0 | 1 | 4 | 3 | 4 |
| Ollama / LM Studio / llama.cpp | 0 | 3 | 2 | 0 | 0 | 1 | 4 | 4 | 4 |
| LiteLLM + Langfuse | 0 | 2 | 0 | 1 | 0 | **5** | 3 | 3 | 4 |

**Windsurf row is `—`**: this pass could not fetch primary docs (the old
`Exafunction/Windsurf` README 404s and search results describe the product as changing names).
Not rated rather than guessed.

### What each competitor documents (and where it gaps)

- **Claude Code — Agent Teams / subagents / hooks / skills / plugins.**
  Agent Teams are *experimental and disabled by default*
  (`CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1`), with a lead, teammates in their own context
  windows, shared task list, direct inter-agent messaging, and known limitations around session
  resumption, task coordination and shutdown
  (<https://code.claude.com/docs/en/agent-teams>). Subagents are single-session delegated workers
  with their own context and configurable model/tools/effort
  (<https://code.claude.com/docs/en/sub-agents>). Hooks run deterministic commands on lifecycle
  events with exit-code/JSON decision control — closer to real enforcement than prose rules
  (<https://code.claude.com/docs/en/hooks>). **Gaps:** no per-profile local models distilled from
  your skills, no free-research loop, no cost kill switch, cloud-model-centric privacy, teams are
  experimental. **Borrow:** hook-enforced hard gates and permission modes; shared task list UX.
- **OpenAI Codex CLI + Agents SDK.**
  Codex CLI is a local coding agent distributed as native binaries for macOS/Linux (installer,
  npm, Homebrew) with IDE, desktop, cloud and SDK paths
  (<https://github.com/openai/codex>, <https://learn.chatgpt.com/docs/codex-sdk>). Codex CLI can
  run as an MCP server so an orchestrator can call it
  (<https://developers.openai.com/cookbook/examples/codex/codex_mcp_agents_sdk/building_consistent_workflows_codex_cli_agents_sdk>).
  The Agents SDK has handoffs, guardrails, sessions, human-in-the-loop, tracing and sandbox agents
  (<https://openai.github.io/openai-agents-python/>); Swarm is explicitly replaced by it
  (<https://github.com/openai/swarm>). **Gaps:** no skill-distilled local tiny models, no
  free-research loop, no local hubs/phone companion, hosted/cloud orientation. **Borrow:** SDK
  tracing + explicit handoff/guardrail abstractions; sandboxed execution.
- **Cursor.** Cloud agents run on isolated Ubuntu machines with a full desktop, browser/computer
  use, MCP restriction controls and background long-running tasks
  (<https://cursor.com/docs/cloud-agent/setup>,
  <https://cursor.com/docs/cloud-agent/capabilities>,
  <https://cursor.com/help/ai-features/background-agents>). Docs list subagents, hooks, plugins,
  skills, rules and self-hosted machines. **Gaps:** no own-skill distillation, no free research
  automation, no token kill switch; privacy depends on cloud VMs for cloud agents. **Borrow:**
  isolated cloud VM execution and the background-agent UX.
- **GitHub Copilot coding agent.** Cloud agent with model picker, self-review, built-in security
  scanning, custom agents, CLI handoff; connected cloud experience across github.com, GitHub
  Mobile, Copilot CLI/app, VS Code, Slack and Teams
  (<https://github.blog/ai-and-ml/github-copilot/whats-new-with-github-copilot-coding-agent>,
  <https://github.blog/changelog/2026-10-28-work-from-anywhere-with-a-new-connected-copilot-cloud-experience>).
  **Gaps:** GitHub/cloud lock-in, no local-first stack, no tiny models from your skills, no
  free-research loop. **Borrow:** mobile/Slack entry points and inline security scanning.
- **Cline.** Open-source coding agent in IDE, terminal (headless), native macOS/Windows desktop,
  JetBrains and an SDK; MCP servers and human-in-the-loop approval
  (<https://github.com/cline/cline>). **Gaps:** single-agent focus, no per-profile councils or
  receipts, no research loop, no phone hub. **Borrow:** headless CLI + SDK distribution and
  human-in-the-loop approval UX.
- **LangGraph.** Low-level stateful orchestration: durable execution, human-in-the-loop
  interrupts, short/long-term memory, LangSmith debugging, Python/JS
  (<https://github.com/langchain-ai/langgraph>). **Gaps:** it is a library — you build agents,
  tools, UI, storage and governance yourself; no local model distillation or research loop.
  **Borrow:** durability/checkpointing and first-class interrupt/approval semantics.
- **CrewAI.** Python framework with role-based autonomous **Crews** and event-driven **Flows**;
  commercial AMP control plane for deployment/observability/governance
  (<https://github.com/crewAIInc/crewAI>). **Gaps:** Python runtime, no local model factory,
  no free-research loop, app surfaces are yours to build. **Borrow:** event-driven Flows and a
  clear autonomy-vs-control split.
- **AutoGen — archived.** Microsoft archived the repo in favor of Agent Framework; the README
  advises against production use (<https://github.com/microsoft/autogen>). Not a live competitor;
  its Core/AgentChat layering is historical reference only.
- **OpenAI Swarm — superseded.** Educational, replaced by the Agents SDK
  (<https://github.com/openai/swarm>). Not a live competitor.
- **OpenClaw.** MIT-licensed self-hosted personal assistant: one Gateway, 20+ chat channels
  (WhatsApp, Telegram, Slack, Discord, iMessage, Teams…), native apps for macOS/iOS/Android/
  Windows/Linux, state/memory/credentials on your hardware, models and harnesses as swappable
  plugins, and a shared "multiplayer claw" mode (<https://github.com/openclaw/openclaw>,
  <https://docs.openclaw.ai/>); requires Node 24.16.0+ on 24.x (`docs.openclaw.ai`). **Gaps:**
  no profile-specialized council with auto-selection/effort/peer-asks/receipts (open question
  whether multiplayer claw coordinates expert answers — **unknown**), no audit gate, no
  skill→tiny-model factory, no free-research loop. **Borrow:** channel ubiquity, native mobile
  apps, and the install story.
- **Local runtimes: Ollama / LM Studio / llama.cpp.** Ollama serves local models with an
  OpenAI-compatible API and `ollama launch` integrations for Claude Code, Codex, Copilot CLI,
  OpenCode, OpenClaw and others (<https://github.com/ollama/ollama>); LM Studio exposes a local
  OpenAI-compatible server plus Anthropic-compatible endpoints, headless/service mode and MCP via
  API (<https://lmstudio.ai/docs/developer/core/server>); llama.cpp is the common GGUF engine
  underneath. **Gaps:** they run models; they do not scope skills per job, build/verify packs,
  abstain outside a job, or coordinate agents. **Borrow:** model compatibility breadth and
  one-command install.
- **LiteLLM + Langfuse.** LiteLLM is a self-hosted gateway/SDK for 100+ providers with virtual
  keys, budgets, spend tracking, load balancing, fallbacks, guardrails and logging
  (<https://github.com/BerriAI/litellm>, <https://docs.litellm.ai/docs/simple_proxy>). Langfuse
  is open-source observability/evals: traces, costs, evaluation, self-host or cloud, now part of
  ClickHouse (<https://github.com/langfuse/langfuse>). **Gaps:** infrastructure, not agents — no
  orchestration, profiles, local tiny models or research loop. **Borrow:** per-key/team budgets,
  provider fallback, trace/eval depth.

---

## 4. Where this stack falls short today (plainly)

1. **No published head-to-head benchmarks or quality evals.** `docs/BENCHMARKS.md` measures only
   local plumbing (cold start, dry-run planning, heuristic token estimate). There is no
   task-success/cost/wall comparison against Claude Code, Codex or Cursor. Anyone can claim
   "faster/cheaper"; we have not proved it on outcomes.
2. **Tiny model quality is below frontier APIs.** LittleBit packs are verified *structurally*
   (`verify-models`), not scored for answer quality in public. Expect lower accuracy and weaker
   reasoning than frontier models; the design bets on narrow jobs + ABSTAIN, not parity.
3. **Onboarding is heavy.** Eight-plus repos, several user systemd units, multiple hubs
   (:8788, :8790, :37905), Desktop/web plugins and an Android build. `install-stack.sh` and
   `docs/ONBOARD.md` reduce it, but a newcomer still needs Linux, Rust, Hermes and patience. An
   umbrella `lobotomy-stack` repo with submodules and `stack-part.json` manifests is in flight.
4. **Official mobile/desktop plumbing is fragile.** Hermes mobile app per-agent plugin lists and
   the default-scope plugin cache can require a restart/plugin rescan; Desktop auto-loads from
   `~/.hermes/desktop-plugins/` and needs a restart when sidebar rows do not appear
   (`docs/ONBOARD.md`).
5. **Linux-first.** `docs/ONBOARD.md` tests Linux x86_64. Windows build/install gaps remain for
   Powerkit; Android requires a separate APK build (`powerkit-android`).
6. **No hosted relay, cloud sandbox, or polished web dashboard.** Everything is LAN/Tailscale and
   local systemd. Competitors give isolated cloud VMs, mobile/Slack entry points and polished
   dashboards out of the box.
7. **Thin docs, community and web presence.** No website, no public leaderboard, no external
   contributor guide beyond repo docs, no known external user base (**unknown**, likely none), no
   tutorial/video content.
8. **Release packaging is thin.** CI runs fmt/clippy/test/doc; `install.sh` builds from source.
   Prebuilt multi-platform binaries with checksums are not uniformly published/release-tested.
9. **Integration relies on host glue.** Rust tools are glued to a Python Hermes host and
   Electron JavaScript plugins (`~/.hermes/desktop-plugins/{powerkit,lobby}/plugin.js`). Bugs in
   host plugin loading are outside our code; "Rust-only" covers our logic, not the host.
10. **Safety posture is YOLO by default.** There is a sandbox check (`src/sandbox.rs`) and audit
    gates, but no SOC-style approval workflow, per-tool permission modes, or enforced hook gates
    comparable to Claude Code's hooks/permission system. YOLO is fast, not auditable enough for
    regulated teams.
11. **Orchestration durability is weaker than LangGraph.** Lobby has SQLite board state, claims
    and receipts; `group ask` until-done loops are local processes, without a general durable
    checkpoint/resume engine or distributed workers.
12. **No cost gateway.** `tokens off/on` is a config kill switch and `usage` reads local DBs;
    there is no virtual-key budget enforcement, provider fallback or spend quota per team like
    LiteLLM.
13. **No trace/eval platform.** Receipts and local usage exist, but no trace explorer, dataset
    evaluation UI, prompt versioning or OpenTelemetry export like Langfuse.

---

## 5. Fix plan (prioritized, owner-ready)

Each item is sized to be handed to one worker/profile. Acceptance is measurable.

### P0 — next, highest leverage

**P0-1. Publish an outcome benchmark (task suite + harness).**
- Scope: new `benchmarks/tasks/` (10–20 small repo tasks with objective verifiers), a Rust runner
  that executes the same tasks via Hermes council, `claude -p`, `codex exec` under fixed models
  and records pass/fail, wall ms, real billed tokens/cost from local logs.
- Files: `src/bench.rs` extension or `crates/bench/`; `docs/EVALS.md` generated from raw JSON.
- Acceptance: `hermes-powerkit bench --suite tasks --out docs/EVALS.md`; raw results committed
  with model IDs, dates, pass rates and failures. No cherry-picked tasks; publish losses.
- Owner: researcher + bench crate. Gate: fmt/clippy/test, no keys in repo.

**P0-2. One-command onboarding on a clean machine.**
- Scope: finish `lobotomy-stack` umbrella (submodules + `stack.json` + per-part `stack-part.json`),
  test `git clone --recurse-submodules && ./install.sh` in a fresh Linux VM/container; measure
  time-to-first-`lobby group ask`; fix failures found.
- Files: `docs/ONBOARD.md`, `install-stack.sh`, `lobotomy-stack/README.md`, `stack-part.json`.
- Acceptance: documented fresh-machine run with command log and timestamps; failure list closed or
  documented. Owner: powerkit + docs.

**P0-3. Plugin/mobile reliability pass.**
- Scope: add a `plugins rescan`/restart command in Powerkit (or document exact host command);
  verify Desktop sidebar, web dashboard plugin tab, official mobile Plugins screen and Android
  companion against the same hub endpoints. Add health checks for stale plugin list detection.
- Files: `src/stack.rs`/`src/hermes_patch.rs`, `docs/ONBOARD.md`, `powerkit-android`.
- Acceptance: fresh restart test on each surface with evidence (screenshots/log lines); cache
  quirk documented or fixed. Owner: powerkit + android.

**P0-4. Release binaries.**
- Scope: release workflow builds Linux x86_64 (musl or gnu) for powerkit, lobby, littlebit,
  free-council, audit-agent, researcher; checksums; `install.sh` prefers release binary and falls
  back to cargo. Windows/macOS either build or explicitly declare unsupported.
- Files: `.github/workflows/release.yml`, `install-stack.sh`, `install.sh`.
- Acceptance: tagged release downloadable and verified on a clean host. Owner: release/CI.

**P0-5. Non-YOLO approval mode.**
- Scope: `hermes-powerkit tokens`-style profile switch for approval policy; Powerkit installs
  Hermes hook equivalents for destructive commands and secret reads; document threat model and
  sandbox usage; default stays YOLO only after explicit consent.
- Files: `src/tokens.rs` or `src/setup.rs`, `docs/SECURITY.md`, `src/sandbox.rs`.
- Acceptance: an approval-on profile blocks a known-destructive command and logs the decision;
  test proves it. Owner: audit-agent + powerkit.

### P1 — quality and scale

**P1-1. LittleBit quality evals per pack.** Held-out Q/A per profile pack, report accuracy and
ABSTAIN calibration; publish `docs/TINY-EVALS.md`; compare against a small open-weight baseline.
Stop expanding packs until numbers exist. Owner: littlebit.

**P1-2. Council durability + receipts in UI.** Persist each `group ask` round/token accounting to
SQLite; expose round history and stop reason in lobby-hub; add resume from last round. Owner:
lobby + lobby-hub.

**P1-3. Cost gateway integration (optional).** Add LiteLLM-compatible budget headers/config and
export local usage as OpenTelemetry/Langfuse traces; keep local-only as default. Acceptance:
per-council token/cost visible per profile and provider; budget exhaustion stops `group ask`
before spending. Owner: powerkit usage + lobby.

**P1-4. Docs, site, community.** Landing page (static, from repo docs), quickstart GIF/screencast,
issue templates, `CONTRIBUTING.md` improvements, examples gallery, Discussions. Acceptance:
newcomer completes onboarding from website alone. Owner: docs.

**P1-5. Windows/Android breadth.** CI matrix for Windows build of core Rust crates or documented
Linux-only support; reproducible Android APK release. Acceptance: green CI or explicit support
statement. Owner: CI + android.

### P2 — long game

**P2-1. Public leaderboard.** Auto-run the P0-1 suite on pinned hardware monthly; publish raw
JSON + methodology; invite competitors to run the same tasks. Owner: research/CI.
**P2-2. Eval/observability platform.** Trace viewer over receipts, dataset versioning, optional
Langfuse export, prompt/skill regression tests. Owner: platform.
**P2-3. Team features.** Multi-user permissions, SSO/approval audit trail, hosted relay/cloud
sandbox (optional, self-hostable), per-user budgets. Owner: lobby-hub + infrastructure.

---

## 6. What was fixed today (already in the tree)

- **Rules 1–64 in every profile SOUL** — compressed, grouped, token-lean: `assets/SOUL.md`;
  provenance in `docs/RULES.md`. Rules 61–64 (budgeted parallel councils, until-done loop, YOLO,
  run metrics) landed in commit `5a12927`.
- **Audit agent** — `audit-agent-rs` (separate repo, `audit-agent` binary): Rust QA/audit CLI for
  build, docs, license, Rust-only logic, secrets, git/CI and stack contracts (`audit-agent repo`,
  `audit-agent stack`, `taste --llm`).
- **Themes** — black-purple skin + dashboard theme bundled and installed safely without
  overriding user choice (`src/themes.rs`, `assets/themes/`).
- **Bot avatars** — `bot-avatars-rs` (separate repo) for ink-style avatar generation.
- **YOLO councils with stops** — `lobby group ask --until-done/--done/--max-rounds/--budget-tokens
  /--fast/--max-seconds` with chair `VERDICT/GAPS/NEXT`, escalated next-round profiles, capped
  digests, per-round ms + estimated tokens + stop reason + savings (`lobby-multiplayer-rs` README;
  `group.rs`).
- **Onboarding docs** — `docs/ONBOARD.md` (fresh machine, hubs, plugins, phone, key page),
  `docs/COMMANDS.md`, `docs/MANUAL.md`.
- **Redacted profile names in `docs/BENCHMARKS.md`** — `bench --redact` replaces selected host
  profile names with `profile-1..N` so public docs carry no machine-specific names.
- **Public benchmark harness (new today)** — `hermes-powerkit bench` in `src/bench.rs`,
  integration tests `tests/bench_cli.rs`, example `examples/smoke.sh`, measured output in
  `docs/BENCHMARKS.md`. It measures binary/lobby cold start, `lobby group ask --dry-run` plan wall
  time, and a labelled heuristic token estimate; no model calls, no network, no keys.
- **This document** — `docs/POSITIONING.md`.

Measured today (`docs/BENCHMARKS.md`, 7 samples, Linux x86_64, 24 logical CPUs):

| Metric | Median | p95 | Min |
|---|---:|---:|---:|
| `hermes-powerkit --version` cold start | 1.74 ms | 1.87 ms | 1.63 ms |
| `lobby --version` cold start | 1.34 ms | 1.57 ms | 1.17 ms |
| `lobby group ask --dry-run` plan wall | 241.21 ms | 256.63 ms | 234.49 ms |

Council plan for `"How should we harden the Rust audit gate and test the local model pack?"`
(3 users): 17 candidates, global effort `high`, 3 profiles selected — one at `high` (score 26),
two at `medium` (scores 25 and 22). Heuristic token estimate: 581 input + 1600 output
= **2181** (not a tokenizer count; chair excluded). An earlier run on the same host showed a
transient 4.3–4.8 s p95 while parallel builds ran; the clean rerun above is the published number.
Numbers vary by host, load and build flags.

---

## 7. Bottom line

The stack's edge is not "better models". It is **ownership and orchestration around models**:
specialized profiles on shared enforced rules, skills that compile into verified local models,
councils that auto-pick experts and budget effort, free research and free seats feeding the loop,
and a Rust audit gate before anything ships — all local, all inspectable.

It loses today on **proof and polish**: no outcome benchmarks against frontier agents, lower tiny
model quality, heavy onboarding, Linux-first, thin release/community surface, and no durable
approval/observability layer. P0 items (outcome eval, one-command install, plugin/mobile
reliability, release binaries, non-YOLO approvals) are the shortest path from "powerful personal
stack" to "defensibly best-in-class". Until those numbers are published, treat the ratings above
as design judgment, not victory.

---

## Sources

- Claude Code Agent Teams: <https://code.claude.com/docs/en/agent-teams>
- Claude Code subagents: <https://code.claude.com/docs/en/sub-agents>
- Claude Code hooks: <https://code.claude.com/docs/en/hooks>
- Codex CLI: <https://github.com/openai/codex>
- Codex SDK: <https://learn.chatgpt.com/docs/codex-sdk>
- Codex CLI as MCP server / Agents SDK workflow:
  <https://developers.openai.com/cookbook/examples/codex/codex_mcp_agents_sdk/building_consistent_workflows_codex_cli_agents_sdk>
- OpenAI Agents SDK: <https://openai.github.io/openai-agents-python/>
- OpenAI Swarm (superseded): <https://github.com/openai/swarm>
- Cursor Cloud Agent setup: <https://cursor.com/docs/cloud-agent/setup>
- Cursor Cloud Agent capabilities: <https://cursor.com/docs/cloud-agent/capabilities>
- Cursor background agents: <https://cursor.com/help/ai-features/background-agents>
- GitHub Copilot coding agent: <https://github.blog/ai-and-ml/github-copilot/whats-new-with-github-copilot-coding-agent>
- GitHub Copilot connected cloud experience:
  <https://github.blog/changelog/2026-10-28-work-from-anywhere-with-a-new-connected-copilot-cloud-experience>
- Cline: <https://github.com/cline/cline>
- LangGraph: <https://github.com/langchain-ai/langgraph>
- CrewAI: <https://github.com/crewAIInc/crewAI>
- AutoGen (archived): <https://github.com/microsoft/autogen>
- OpenClaw: <https://github.com/openclaw/openclaw>, <https://docs.openclaw.ai/>
- Ollama: <https://github.com/ollama/ollama>
- LM Studio server: <https://lmstudio.ai/docs/developer/core/server>
- LiteLLM: <https://github.com/BerriAI/litellm>, <https://docs.litellm.ai/docs/simple_proxy>
- Langfuse: <https://github.com/langfuse/langfuse>
