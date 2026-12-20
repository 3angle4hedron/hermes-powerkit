#!/usr/bin/env bash
# Install lobotomy-powerkit (Rust) and its Lobotomy plugin. Builds locally, installs to ~/.local/bin,
# copies the in-app plugin into ~/.lobotomy/plugins/powerkit (+ desktop-plugins) and enables it.
set -euo pipefail
REPO="https://github.com/Lobotomy-Labs/powerkit.git"
DEST="${1:-$HOME/projects/lobotomy-powerkit}"
LOBOTOMY_PLUGIN_HOME="${LOBOTOMY_PLUGIN_HOME:-$HOME/.lobotomy}"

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
install -m755 "$DEST/target/release/lobotomy-powerkit" "$HOME/.local/bin/lobotomy-powerkit"
install -m755 "$DEST/target/release/lobotomy-rules" "$HOME/.local/bin/lobotomy-rules"
echo "installed: $HOME/.local/bin/lobotomy-powerkit, $HOME/.local/bin/lobotomy-rules"

# Lobotomy plugin — works inside the official Lobotomy desktop and phone apps (no standalone app).
plugin_src="$DEST/hermes"
if [ -f "$plugin_src/plugin.yaml" ]; then
  plugin_dst="$LOBOTOMY_PLUGIN_HOME/plugins/powerkit"
  mkdir -p "$plugin_dst/dashboard/dist" "$plugin_dst/desktop" "$LOBOTOMY_PLUGIN_HOME/desktop-plugins/powerkit"
  cp "$plugin_src/plugin.yaml" "$plugin_dst/"
  install -m644 "$plugin_src/__init__.py.in" "$plugin_dst/__init__.py"
  cp "$plugin_src/dashboard/manifest.json" "$plugin_dst/dashboard/"
  install -m644 "$plugin_src/dashboard/plugin_api.py.in" "$plugin_dst/dashboard/plugin_api.py"
  cp "$plugin_src/dashboard/dist/index.js" "$plugin_dst/dashboard/dist/index.js"
  cp "$plugin_src/desktop/plugin.js" "$plugin_dst/desktop/plugin.js"
  cp "$plugin_src/desktop/plugin.js" "$LOBOTOMY_PLUGIN_HOME/desktop-plugins/powerkit/plugin.js"
  for pdir in "$LOBOTOMY_PLUGIN_HOME"/profiles/*/plugins; do
    [ -d "$(dirname "$pdir")" ] || continue
    mkdir -p "$pdir/powerkit/dashboard/dist" "$pdir/powerkit/desktop"
    cp "$plugin_src/plugin.yaml" "$pdir/powerkit/"
    install -m644 "$plugin_src/__init__.py.in" "$pdir/powerkit/__init__.py"
    cp "$plugin_src/dashboard/manifest.json" "$pdir/powerkit/dashboard/"
    install -m644 "$plugin_src/dashboard/plugin_api.py.in" "$pdir/powerkit/dashboard/plugin_api.py"
    cp "$plugin_src/dashboard/dist/index.js" "$pdir/powerkit/dashboard/dist/index.js"
    cp "$plugin_src/desktop/plugin.js" "$pdir/powerkit/desktop/plugin.js"
  done
  echo "installed plugin: $plugin_dst (+ desktop-plugins/powerkit)"
  if command -v lobotomy >/dev/null 2>&1; then
    LOBOTOMY_HOME="$LOBOTOMY_PLUGIN_HOME" lobotomy plugins enable powerkit >/dev/null 2>&1 || true
  fi
fi

echo "next: lobotomy-powerkit setup   (asks where things go, then installs + consolidates); restart Lobotomy after enabling plugins"
