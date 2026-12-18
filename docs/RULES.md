# SOUL rule provenance

Rules 30–36 were added after auditing the 2025–2026 primary guidance on agent
instruction files (AGENTS.md, CLAUDE.md, system prompts). Rules 1–29 were checked
against the same sources; only gaps were added.

## Primary sources

| Source | URL | Takeaway |
|---|---|---|
| Anthropic, Claude Code best practices | https://code.claude.com/docs/en/best-practices | Keep instruction files short and concrete; a prompt is not enforcement — use hooks, permissions, sandboxes for rules that cannot have exceptions; clear context between unrelated tasks. |
| Anthropic, Prompting best practices | https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/claude-4-best-practices | Read files before claiming what code does; confirm irreversible or shared actions; keep solutions minimal; track long-task state in files such as `progress.txt`/`tests.json` and git. |
| Anthropic, Effective context engineering | https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents | Context rot is real; find the smallest set of high-signal tokens; use compaction, file-based notes and focused subagents. |
| Anthropic, Claude memory docs | https://code.claude.com/docs/en/memory | CLAUDE.md/AGENTS.md are context, not enforced config; under ~200 lines; no conflicting instructions; AGENTS.md is the shared source. |
| OpenAI, Custom instructions with AGENTS.md | https://learn.chatgpt.com/docs/agent-configuration/agents-md | Layered AGENTS.md (global, repo, nested); 32 KiB combined cap; durable working agreements go in the file. |
| OpenAI, Codex best practices | https://developers.openai.com/codex/guides/best-practices | Put durable guidance in AGENTS.md; keep one concern per task; verify work before finishing. |
| OpenAI, GPT-5 prompting guide | https://cookbook.openai.com/examples/gpt-5/gpt-5_prompting_guide | Persist until resolved; gather context in parallel and stop early; decide and document assumptions; give plan/progress updates. |
| Google, Gemini prompt design strategies | https://docs.cloud.google.com/gemini/platform/models/prompts/prompt-design-strategies | Clear, specific instructions with constraints and structure; audit for conflicting/redundant instructions; guard untrusted input against prompt injection. |
| Google, Gemini system instructions | https://docs.cloud.google.com/gemini/platform/models/prompts/system-instruction-introduction | System instructions define persona, rules, format and tone; they do not stop adversarial prompts or leaks, so keep sensitive data out. |
| AGENTS.md spec | https://agents.md/ | A README for agents: commands, tests, style, security; closest file wins; user chat overrides; agents run listed checks. |
| GitHub, 2,500 AGENTS.md analysis | https://blog.github.com/ai-and-ml/github-copilot/how-to-write-a-great-agents-md-lessons-from-over-2500-repositories | Commands early, examples over prose, explicit boundaries, exact stack; six areas: commands, testing, structure, style, git workflow, boundaries. |
| 12-Factor Agents | https://github.com/humanlayer/12-factor-agents | Own the context window; compact errors into context instead of hiding them; small focused agents; launch/pause/resume; stateless reducer. |
| Manus, Context engineering | https://manus.im/blog/Context-Engineering-for-AI-Agents-Lessons-from-Building-Manus | Stable prompt prefix for cache; file system as context; recitation via `todo.md`; keep failed steps in context. |
| Chroma, Context Rot | https://www.trychroma.com/research/context-rot | Every tested model degrades as input length grows, before the window is full; distractors make it worse. |
| Simon Willison, coding agent tips | https://simonwillison.net/2025/Oct/25/coding-agent-tips/ | Fast tests, selective and full-suite runs, interactive verification, linters/type checkers, detailed error messages. |
| Simon Willison, AGENTS.md single source | https://simonwillison.net/2025/Oct/25/claude-docs/ | Import AGENTS.md into CLAUDE.md for one source of truth. |

## Added rules (30–36)

30. Read before write — open the file or definition before editing or describing it.
31. Scope every write — own paths only; never commit another worker's changes; report commit, push, checks.
32. Preview and preserve — idempotent changes; dry-run destructive/host-wide writes; merge and back up, never silent overwrite.
33. One source of truth — edit canonical, sync copies; no drifting forks.
34. Read the real error — no blind retries; keep error text; cap retries/time and blast radius; re-plan.
35. Least privilege — sandbox untrusted code; no private data sent out.
36. State survives context — plan file holds goal/done/next; reread it and git status after breaks.

## Covered already (no new rule)

- Exact commands, tests, definition of done — rules 5, 17, 23.
- Destructive/shared-state confirmation — rule 19; preview added in 32.
- Secrets kept out of context — rules 20, 25, 27; outbound exfiltration added in 35.
- Structural checks beat prose — rule 21.
- Short, stable, non-duplicated rule file — rules 8, 21, 24.
- Decide reversible defaults — rule 19.
- Context hygiene and restart between tasks — rules 8, 22; disk state added in 36.
- Prompt injection in tool output — rule 27.
- No over-engineering / smallest diff — Lean voice code bullet.

## Rejected as not worth a rule

- Tool-preamble narration (GPT-5 guide): conflicts with the lean-voice rule against narrating tool calls.
- KV-cache prefix stability (Manus): an implementation concern for the harness, not per-task agent behaviour.
- Few-shot examples and XML tag guidance (Anthropic/Gemini): applies to prompt authors, not the shared SOUL.
- Default-to-action persistence (GPT-5/Anthropic): already balanced by rule 19 (decide reversible things, ask at boundaries).
- Dedicated subagent/stateless-reducer factors (12-Factor): rule 22 delegates wide searches; rule 28 assigns chair duties. Framework architecture is out of scope for SOUL.

## Rule 71 — rules build themselves

Rule 71 makes the SOUL a build artifact: `hermes-powerkit/rules/modules/*.md` is canonical,
`rules/auto/*.md` holds auto-built rules, and `hermes-rules` renders `assets/SOUL.md`, deploys the
default + every profile SOUL (keeping `## Local seat — LittleBit` and each `## Role —` tail), and
retires over-budget auto rules to `~/attic/rules-retired/`. Candidate sources are new
`LESSONS.md` bullets, audit-agent blocker findings (mapped by fixed code, not raw message text),
and user corrections dropped in `~/.hermes/rule-candidates/`. `hermes-rules build --check` in the
post-commit hook and `hermes-rules check` catch hand edits to a deployed SOUL.
