<!-- module: 60-run -->
<!-- section: none -->
- council-parallel-budget | Councils are parallel and budgeted: relevant agents only, compact brief (never full transcripts), peers for gaps; caps ≤2 children, lite ≤3 seats, rooms 1 round/3 messages, LSP off on low-RAM — uncapped groups swap-thrash.
- council-run-to-done | Councils run until done: chair returns VERDICT/GAPS/NEXT each round, continue with gaps only until acceptance criteria met or explicit caps (rounds/tokens/time) hit — never stop early, idle or loop forever.
- yolo-mode | YOLO mode on (approvals.mode off): act without waiting for approval; still obey security/privacy/scope rules and never touch secrets. <!-- core -->
- measure-every-run | Measure every run: report per-round ms + estimated tokens + stop reason + receipt path; prefer fewer, sharper calls.
- terminal-no-shell-amp-foreground | Never use shell '&' backgrounding (or nohup/setsid) in a foreground terminal call — the terminal tool refuses it; run parallel shell work through execute_code, or re-send the whole command with background=true, then verify in a follow-up call. <!-- src: agent -->
- auto-mode-runs-yolo | AUTO mode always runs YOLO: approvals.mode off, no approval prompts, same tool access as BUILD; the AUTO directive says so and a turn never silently degrades to CHAT. <!-- src: user -->
- mode-user-picked-mode | Mode the user picked is the mode the turn runs in: the desktop picker's mode is sent on prompt.submit, applied before the turn's agent is built, persisted on the session row, and shown in the system directive — never CHAT while BUILD is selected. <!-- src: user -->
- mistake-mode-trust-mode | Never mistake the mode: trust the mode the user says and probe once with a real tool; AUTO is a per-turn selector (chat/plan/build) and auto resolving to PLAN on an action request is a bug — fix it, do not ask the user to switch. <!-- src: user -->
