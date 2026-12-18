# Contributing

1. Build and install locally:

   ```bash
   cargo build --release
   install -m755 target/release/hermes-powerkit ~/.local/bin/hermes-powerkit
   ```

2. Before sending a change, run the same gates CI runs:

   ```bash
   cargo fmt --all -- --check
   cargo clippy --all-targets -- -D warnings
   cargo test
   RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --document-private-items
   sh -n install.sh
   ```

3. Rules:
   - Rust only for logic. Shell only as glue.
   - Never delete user files: archive to `attic/` or `.dupes/<timestamp>/`.
   - New behaviour comes with a unit test in the same module (`#[cfg(test)]`).
   - Keep the default SOUL (`assets/SOUL.md`) and `assets/skills/powerkit-setup/SKILL.md` in sync with new commands.
   - `hermes-powerkit setup` must stay safe to re-run: idempotent steps, no unbounded writes.

4. Commits: short imperative subject, body says what was measured (commands + results). Author `hunterlaidlawwork <281591963+hunterlaidlawwork@users.noreply.github.com>`.
