---
name: powerkit-build-rules
description: "Use when starting any build. Rust + egui + Ghidra, ask where it goes, no double-stacking."
---

# Powerkit build rules

Read this before writing code for a new project.

1. **Ask where it goes.** Get the target directory from the user. Never pick a random path.
2. **Rust only.** `cargo new <name>`; edition 2021 or 2024. No Python, Node, Go, C# or shell for new logic.
3. **GUI in egui.** `eframe` + `egui` for desktop UIs. Test that the window opens before claiming it works.
4. **Reverse engineering in Ghidra.** `analyzeHeadless <proj> <name> -import <bin> -postScript <script>` or the `reverse-engineer-anything` skill. Don't hand-roll a disassembler.
5. **No double-stacking.** Heavy coding goes to `claude -p` / `codex exec` (subscription CLIs) or Hermes's `openai-codex` OAuth provider. Local LittleBit endpoint for repeat skills. Metered API keys only as fallback.
6. **Compress first.** `squeeze <repo> -b 120000 -o /tmp/ctx.md` before reading a repo file by file. `/researcher <set>` before loading notes. `mcomp run -- <cmd>` for noisy output.
7. **Prior art.** `atlas find <term>` and `/researcher` before building anything.
8. **Verify.** Build release, run it, quote the output. A clean `write_file` lint is not a clean build.
9. **Record the lesson.** Append one dated rule to `~/.agents/skills/<name>/LESSONS.md`.
