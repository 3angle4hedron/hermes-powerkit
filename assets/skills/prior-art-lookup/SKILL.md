---
name: prior-art-lookup
description: "Use before any build. Check the collection for prior art."
version: 1.0.0
author: Hermes Powerkit
license: MIT
metadata:
  hermes:
    tags: [atlas, prior-art, reuse, index, dedupe, build]
---

# Prior Art Lookup

## When to Use

- LO asks for a tool, script, engine, parser or format handler that sounds
  buildable in a few hours.
- A build is about to touch a domain the collection already covers: 3D printing,
  Blender/Rust ports, game engines, compression, audio, agents.
- Two or more project folders look like they do the same thing.
- Before writing a new skill, check whether one already covers it.

Building a thing that already exists three folders over is the most expensive
mistake available here, and the cheapest to avoid.

## The check (under a minute)

```bash
atlas find <subject> --index ~/.atlas/ai.tsv     # which projects touch it
atlas dupes --index ~/.atlas/ai.tsv --min 3      # what is already duplicated
```

No index yet? Build one in one pass:

```bash
atlas index "/media/hunter/Backup/01 Projects/AI" -o ~/.atlas/ai.tsv
```

(`atlas` lives in `~/.local/bin`; source and notes in the Powerkit folder under
`03-Atlas/`.)

## Reading the answer

- **Hit in a project folder** — read that project's manifest and entrypoint
  before deciding. Reuse beats rebuild; extending beats forking.
- **Hits only in `06-Previous/` or a vendored tree** — that is third-party code,
  not prior work. Check the licence before lifting anything.
- **No hits** — the query may be wrong. Try the concept, not the product name:
  `raycast`, `pathfinding`, `stl`, `mixer`, not `HoverJets-v2`.
- **Duplicate groups** — identical files in several projects mean a shared
  library is missing. Name it once instead of fixing the same bug three times.

## What atlas cannot tell you

- It matches text and symbol names, not behaviour. Two unrelated projects can
  both contain the word `decoder`.
- The index is a snapshot. After large moves, re-run `atlas index`.
- It sees files, not history. For "when did this change" use git in that project.

## Pairing

- Found the project? Pack it — see the `repo-context-packing` skill.
- About to build? Close it with the `verified-build-loop` skill.
