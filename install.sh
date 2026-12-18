#!/usr/bin/env bash
# Install hermes-powerkit (Rust) and its Hermes plugin. Builds locally, installs to ~/.local/bin,
# copies the in-app plugin into ~/.hermes/plugins/powerkit (+ desktop-plugins) and enables it.
set -euo pipefail
REPO="https://github.com/hunterlaidlawwork/hermes-powerkit.git"
DEST="${1:-$HOME/projects/hermes-powerkit}"
HERMES_PLUGIN_HOME="${HERMES_PLUGIN_HOME:-$HOME/.hermes}"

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

# Hermes plugin — works inside the official Hermes desktop and phone apps (no standalone app).
plugin_src="$DEST/hermes"
if [ -f "$plugin_src/plugin.yaml" ]; then
  plugin_dst="$HERMES_PLUGIN_HOME/plugins/powerkit"
  mkdir -p "$plugin_dst/dashboard/dist" "$plugin_dst/desktop" "$HERMES_PLUGIN_HOME/desktop-plugins/powerkit"
  cp "$plugin_src/plugin.yaml" "$plugin_dst/"
  install -m644 "$plugin_src/__init__.py.in" "$plugin_dst/__init__.py"
  cp "$plugin_src/dashboard/manifest.json" "$plugin_dst/dashboard/"
  install -m644 "$plugin_src/dashboard/plugin_api.py.in" "$plugin_dst/dashboard/plugin_api.py"
  cp "$plugin_src/dashboard/dist/index.js" "$plugin_dst/dashboard/dist/index.js"
  cp "$plugin_src/desktop/plugin.js" "$plugin_dst/desktop/plugin.js"
  cp "$plugin_src/desktop/plugin.js" "$HERMES_PLUGIN_HOME/desktop-plugins/powerkit/plugin.js"
  for pdir in "$HERMES_PLUGIN_HOME"/profiles/*/plugins; do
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
  if command -v hermes >/dev/null 2>&1; then
    HERMES_HOME="$HERMES_PLUGIN_HOME" hermes plugins enable powerkit >/dev/null 2>&1 || true
  fi
fi

echo "next: hermes-powerkit setup   (asks where things go, then installs + consolidates); restart Hermes after enabling plugins"
