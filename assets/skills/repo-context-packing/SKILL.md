---
name: repo-context-packing
description: "Use when entering a repo. One squeeze call beats 40 reads."
version: 1.0.0
author: Hermes Powerkit
license: MIT
metadata:
  hermes:
    tags: [context, repo, token-budget, squeeze, survey, orientation]
---

# Repo Context Packing

## When to Use

- The task lands in a repository this session has not read yet.
- The tree is larger than about 40 files, or the file layout is unknown.
- The user names a feature and expects changes across several files.
- The context window is filling with `search_files` / `read_file` results.

Skip it for a single known file, or for a repo already packed this session.

Reading a foreign repository one file at a time burns the context window on
`ls`, `grep` and `read_file` before a single line of code is written. Pack it
first, then work.

## The rule

Before the third exploratory tool call in an unfamiliar tree, run `squeeze`.

```bash
squeeze . --map -b 40000              # what exists, what lives where
squeeze . -b 120000 -o /tmp/ctx.md    # full bodies, budgeted
squeeze . -i rs,toml -b 60000         # one language only
squeeze . -b 200000 -o ctx.md         # large model, deeper pack
```

Output is one markdown document: header, directory tree, then file bodies in a
fixed order — manifests, entrypoints, then remaining files by size. The tail
lists what did not fit, so nothing is silently dropped.

## Which mode

| Goal | Command |
|---|---|
| Orientation on a large tree | `--map` — paths, line counts, symbol list per file, no bodies |
| Read the key files | bodies mode with a budget near the model window |
| Locate a symbol before editing | `--map` first, then `read_file` on the hit |
| Cross-language port | `-i` with the source and target extensions |

## Budget sizing

Roughly 4 characters per token. Leave half the window for the conversation.

- 32k window: `-b 40000`
- 128k window: `-b 150000`
- 200k+ window: `-b 300000`

The tool never exceeds the budget: a single file is capped, the tree gets one
fifth, and every byte past the cap is reported rather than truncated silently.

## Reading the pack

1. Tree first — the shape tells you what kind of project this is.
2. Manifests second — dependency list and scripts are the real build contract.
3. Entrypoints third — follow `main`, `lib`, `index` outward, not inward.
4. `… [squeeze: N of M lines shown]` means the cut file is bigger; read the
   rest only if the task touches it.
5. `## Not included` is a to-do list, not an absence. Never claim a file does
   not exist because it is missing from the pack.

## Pitfalls

- A pack is a snapshot. Re-run after large edits instead of trusting a stale
  file, and never edit from a pack without confirming on disk.
- Vendored, generated and build directories are excluded by name. If the task
  targets one of those, run `squeeze` on that directory directly.
- `.gitignore` is honoured. A file ignored by git is invisible to the pack —
  confirm it exists with `rg --files --no-ignore` before assuming it is gone.
- Symbol lists are heuristic, not a parser. Use `ast-grep` or the LSP for real
  structure.

## Companion tools

The pack tells you what is there. These tell you what is true:

```bash
rg -n 'symbol' --type rust          # exact text, fast
fd -e rs -x wc -l                  # file inventory by size
ast-grep -p 'fn $F($$$) { $$$ }'   # structural search, not text
tokei .                            # LOC by language
```
