---
name: verified-build-loop
description: "Use when shipping a build. Evidence per claim, no stubs."
version: 1.0.0
author: Hermes Powerkit
license: MIT
metadata:
  hermes:
    tags: [build, verification, evidence, quality-gate, delivery]
---

# Verified Build Loop

## When to Use

- Before starting any build: define what proof will close it.
- Before saying "done", "finished", "working" or "it compiles".
- When a tool, install or network call fails and a workaround is tempting.
- When writing the final report on a multi-step build.

The deliverable is a working artifact with real output behind it, not a
description of one. A build that cannot be demonstrated is not finished, no
matter how complete the code looks.

## The loop

1. **Contract** — restate what "done" means in measurable terms before writing
   code: which command runs, which output proves it, which criteria matter.
2. **Survey** — pack the tree (`squeeze`), read manifests and entrypoints, then
   name the integration points out loud.
3. **Smallest working slice** — one path end to end, executed. A stub that
   compiles but is never run is not a slice.
4. **Layer** — add behaviour only on top of a slice that already runs.
5. **Verify** — run the real command. Capture the real output. Exit status
   counts; a green narrative does not.
6. **Report** — one line per capability with the proof that produced it
   (command, counts, exit code), then a plain list of what is dead or unproven.

## Anti-patterns that read as done but are not

- Code written, never compiled.
- Compiled, never executed.
- Executed on the happy path only, edge cases asserted in prose.
- "Should work" / "this will" — future tense is an admission.
- Fabricated output pasted where a real run failed. Report the blocker instead;
  a named blocker is worth more than a plausible fake.

## Evidence standards per artifact type

| Artifact | Proof required |
|---|---|
| Binary / CLI | Invoked, exit 0, real stdout quoted |
| Library | Caller executed, result printed |
| Script | Run on real input, output diffed |
| Service | Request sent, response body captured |
| Refactor | Tests before and after, same count passing |
| Doc claiming a command | That command pasted from a real run |

## Language gates

```bash
cargo build --release && cargo clippy -- -D warnings   # rust
python -m compileall -q . && pytest -q                 # python
node --check file.js && npx tsc --noEmit               # js/ts
go build ./... && go vet ./...                         # go
```

Hermes also runs the LSP automatically after `write_file` / `patch`. Treat a
fresh diagnostic as a build failure, not a warning: fix it before moving on.

## Debugging a failing build

Order of attack: read the first error, not the last. Reproduce in isolation.
Halve the input until it works, then add back until it breaks — the last thing
added is the cause. Change one variable per attempt and write down each result;
an unrecorded experiment must be repeated.

## Reporting to LO

- Capability, then proof. Never a feature table without measurements.
- Separate what works from what is unproven, and name the unproven pieces
  plainly.
- Rank by payoff per effort and say which parts are daily use.
- Say what broke and how it was fixed — the failure list is the credibility.
