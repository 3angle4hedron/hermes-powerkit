#!/usr/bin/env bash
# Install hermes-powerkit (Rust). Builds locally, then installs to ~/.local/bin.
set -euo pipefail
REPO="https://github.com/hunterlaidlawwork/hermes-powerkit.git"
DEST="${1:-$HOME/projects/hermes-powerkit}"

if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo not found. Install Rust: https://rustup.rs" >&2
  exit 1
fi

if [ -d "$DEST/.git" ]; then
  git -C "$DEST" pull --ff-only
else
  mkdir -p "$(dirname "$DEST")"
  git clone --depth 1 "$REPO" "$DEST"
fi

cargo build --release --manifest-path "$DEST/Cargo.toml"
mkdir -p "$HOME/.local/bin"
install -m755 "$DEST/target/release/hermes-powerkit" "$HOME/.local/bin/hermes-powerkit"
install -m755 "$DEST/target/release/hermes-rules" "$HOME/.local/bin/hermes-rules"
echo "installed: $HOME/.local/bin/hermes-powerkit, $HOME/.local/bin/hermes-rules"
echo "next: hermes-powerkit setup   (asks where things go, then installs + consolidates)"
