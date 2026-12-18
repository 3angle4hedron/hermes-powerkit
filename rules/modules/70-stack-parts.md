<!-- module: 70-stack-parts -->
<!-- section: none -->
- one-stack-parts-separate | **One stack, parts separate:** every new part repo is added to the consolidated stack repo (`hermes-stack`) as a git submodule + manifest entry + README/install order in the same task; bump submodule pointers after commits; keep parts independent repos, never copy code between them.
- stack-manifest-truth | **Stack manifest is truth:** install/order/health derive from the manifest; update it on every new part; verify submodule SHAs match each part's pushed HEAD.
- consolidate-related-repos | **Consolidate related repos:** if the user builds several repos that work together, keep the parts separate and visible but consolidate them under one stack repo with submodules, manifest and one installer.
- stack-part-explains-itself | **Each stack part explains itself:** every part ships `stack-part.json` + README What/Why/interface/health/deps; keep it truthful when the interface changes; `hermes-stack` mirrors it.
- stack-how-it-works | **The stack explains how it works together:** `hermes-stack` `HOW-IT-WORKS.md` maps components, flows, ports/files, contracts, failure modes; fact-check every claim against code/real output; update it whenever a part or interface changes.
- stack-part-change-sync | **A part change updates the stack:** bump `stack-part.json` + `hermes-stack` submodule, run `stack-sync apply` so every part's generated stack block (paradigm/why-better, parts, HOW-IT-WORKS link, version) stays live; never leave drift.
- credit-git-repo-used | Credit every git repo used: list each repo and dependency with its link and thank its creators in the project README or CREDITS. <!-- src: user -->
- rebuild-right-git-rebuild | Rebuild into the right git: a rebuild of an existing tool becomes a Rust repo (egui for GUI), added to hermes-stack as a submodule + stack.json entry + stack-part.json; never rewrite inside the old Python/JS tree. <!-- src: user -->
