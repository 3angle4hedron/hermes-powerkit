#!/usr/bin/env bash
# One-command install of the three-tool Rust stack:
#   hermes-powerkit  +  lobby-multiplayer-rs  +  littlebit-hermes-rs
# Builds powerkit, installs it to ~/.local/bin, then runs `hermes-powerkit setup`,
# whose tools step clones/builds lobby and littlebit into ~/.local/bin and files
# their skills into ~/.agents/skills/<category>/<skill>.
set -euo pipefail

PK_REPO="${PK_REPO:-https://github.com/hunterlaidlawwork/hermes-powerkit.git}"
DEST="${1:-$HOME/projects/hermes-powerkit}"
STACK_SRC="${STACK_SRC:-$HOME/.local/src}"

if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo not found. Install Rust: https://rustup.rs" >&2
  exit 1
fi

if [ -d "$DEST/.git" ]; then
  git -C "$DEST" pull --ff-only
else
  mkdir -p "$(dirname "$DEST")"
  git clone --depth 1 "$PK_REPO" "$DEST"
fi

cargo build --release --locked --manifest-path "$DEST/Cargo.toml"
mkdir -p "$HOME/.local/bin"
install -m755 "$DEST/target/release/hermes-powerkit" "$HOME/.local/bin/hermes-powerkit"

# Clone + build the sibling tools now so `setup` finds them present and wires their skills.
for repo in lobby-multiplayer-rs littlebit-hermes-rs; do
  src="$STACK_SRC/$repo"
  if [ ! -d "$src/.git" ]; then
    mkdir -p "$STACK_SRC"
    git clone --depth 1 --quiet "https://github.com/hunterlaidlawwork/$repo.git" "$src"
  fi
done

exec "$HOME/.local/bin/hermes-powerkit" --dest "$DEST" --yes setup
