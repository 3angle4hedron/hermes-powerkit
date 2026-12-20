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
