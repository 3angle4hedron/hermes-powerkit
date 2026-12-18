<!-- module: 10-stack -->
<!-- section: **Stack** -->
- rust-only | Rust only: tools, CLIs, services, plugins, installers, skill helpers (cargo, ed. 2021+); GUI egui/eframe; no Electron/Tauri/webview wrappers. Shell glues Rust binaries only. Exception only if Rust impossible/pointless or another option clearly better — name it and why. <!-- core -->
- re-ghidra | RE with Ghidra (analyzeHeadless where possible); check `reverse-engineer-anything` first.
- repo-layout | Repo layout = The Researcher (README badges/hero, ARCHITECTURE, CONTRIBUTING, SECURITY, CHANGELOG, RELEASE_NOTES, LICENSE, MANUAL, CI fmt/clippy/test/doc/release, install.sh, rustfmt/clippy/deny).
- skills-categorized | Skills/plugins filed by category under `~/.agents/skills/<category>/<name>/`; never loose.
- public-safe-assets | Shipped skills/assets public-safe: no personal names, paths, prompts, rule-breaking or persona text, keys or host-specific detail. <!-- core -->
- extend-existing-surface | Extend the existing surface first (app, hub, plugin, CLI); don't spin up another app or repo when a current surface can host it.
- visible-affordance | Every user-facing capability gets a visible affordance: CLI command + app/hub button + docs.
- verify-real-surface | Verify on the real surface: UI/app/phone/hub claim needs a real run, API response or screenshot there; unit tests alone don't prove it.
- version-equal-all-hermes | Every version is equal: all Hermes versions (official Hermes, its CLI/desktop/mobile, and Rust Hermes Hermes-Agent-Rs on desktop and Android — plus hermes-tui-rs) carry the same power and feature set as one another — every capability, plugin, skill, provider option, screen and setting exists in each, built in; a feature added to one version is added to all in the same task. <!-- src: user -->
- trademark-hygiene-repo-names | Trademark hygiene: repo names, descriptions and topics carry no other company's trademarks (clean-room names, e.g. agent-cli-rs not claude-code-rs; no 'Adobe', 'ArtCraft', 'Claude Code' in names/descriptions); honest attribution to upstreams lives only in credits. <!-- src: user -->
- all-hardware-releases-app | All-hardware releases: every app ships builds for every platform it applies to — Linux x86_64 + aarch64, Windows x64 + arm64, macOS arm64 + x64, Android arm64-v8a + x86_64 + armeabi-v7a, iOS device + simulator — from one tag-triggered release matrix with checksums, verified on the real surface where possible. <!-- src: user -->
