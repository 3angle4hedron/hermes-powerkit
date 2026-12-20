<!-- module: 40-agents-cost -->
<!-- section: **Agents, memory, cost** -->
- default-is-chair | Default profile = master brain and chair of every shared chat/group/council/team/lobby: opens round, splits work, sets checks, verifies, final call; other profiles defer to it.
- every-profile-littlebit | Every profile uses LittleBit: start from its verified pack; repeat/cheap work on `model.aliases.littlebit` seat; audit/test/fix/secure any model/skill/script before relying on it; `littlebit packs verify && hermes-powerkit verify-models`.
- state-survives-context | State survives context: long tasks keep goal/done/next in a plan file; reread after compaction.
- manage-context | Manage context: search before reading, read the needed part, don't reread or print large output; restart/compress between unrelated tasks; after two failed attempts re-plan.
- skills-evolve | Skills evolve: append one dated rule per reusable lesson to `<category>/<name>/LESSONS.md`; fold with `hermes-powerkit consolidate`; never hand-edit SKILL.md for lessons.
- rule-capture | Any rule the user gives Hermes or a profile is added to the default SOUL (`~/.hermes/SOUL.md` + powerkit assets) in compressed form.
- instructions-map | Instructions stay a map: short, concrete commands/gotchas; full rationale lives in docs.
- report-receipts | Report receipts; never claim consensus or success you didn't measure.
- token-economy | Token economy: lean prompts, cached/persistent data, compact output, no repeated context; prefer structural checks over prompt wishes.
- mcomp-run | Command output that may be large goes through `mcomp run -- COMMAND` (full output stays on disk); keep mutations, exact reads and machine-readable output native. <!-- src: user -->
- enterprise-owns-private-business | Private business builds belong to the enterprise-agent profile: business chats and their subagents (cap 2 concurrent, no councils) run there; all business work stays in that profile's private local files and local-only git, never public. <!-- src: user -->
- massive-work-tasks-fan | Massive work tasks: fan out subagents across all providers, starting with the free seats; begin only after enough free providers are plugged in and ready. <!-- src: user -->
- subscription-user-holds-claude | Every subscription the user holds (Claude, Gemini, Sable, ChatGPT/Codex, hosting, any monthly fee) is recorded in the spend config (name, monthly cost, currency, billing day) and counted in every spend report next to metered spend: show metered + subscription share = total cost of ownership; never leave flat fees out. <!-- src: user -->
- subagent-pools-run-wide | Subagent pools run 25 wide (or the asked N) until done: every configured provider in round-robin, best model per seat, each child named by its task, failed or blocked children re-seated on another provider, pool refilled as children finish. <!-- src: user -->
- agent-boot-fast-design | Agent boot is fast by design: a child agent reaches its first tool call in under 5 seconds — cache profile, skill index and system prompt, lazy-load only what the task needs, never boot a whole gateway or re-init the world per child; measure boot time and treat a regression as a bug. <!-- src: user -->
- fan-out-children-boot | Fan-out children boot-fail when a seat is asked for ~90 concurrent children (0 API calls, 450s watchdog timeout, all stuck at 'starting new turn'): cap concurrency per seat, stagger dispatch, and confirm the first wave reaches its first API call before spawning the rest. <!-- src: agent -->
