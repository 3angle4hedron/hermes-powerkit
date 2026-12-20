#!/usr/bin/env bash
# One-command install of the Lobotomy stack from latest main of the core repos:
#   lobotomy-powerkit + littlebit-rs + lobby-multiplayer-rs + free-council-rs
# plus optional add-ons when present (lobby-hub-rs, researcher-loop-rs, lobotomy-tui-rs).
# Builds release binaries into ~/.local/bin, runs `lobotomy-powerkit setup`,
# wires every profile's LittleBit seat alias (`littlebit-wire --all`), restarts existing
# user systemd units, then prints a verification summary.
#
# Usage: ./install-stack.sh [--dir DIR] [DIR]
set -euo pipefail

PK_REPO="${PK_REPO:-https://github.com/Lobotomy-Labs/powerkit.git}"
ORG="${STACK_ORG:-Lobotomy-Labs}"
DEST="${DEST:-$HOME/projects/lobotomy-powerkit}"
STACK_SRC="${STACK_SRC:-$HOME/.local/src}"

while [ $# -gt 0 ]; do
  case "$1" in
    --dir)
      DEST="${2:-}"
      shift 2
      ;;
    --dir=*)
      DEST="${1#--dir=}"
      shift
      ;;
    -h|--help)
      echo "usage: $0 [--dir DIR] [DIR]"
      echo "  builds lobotomy-powerkit, littlebit-rs, lobby-multiplayer-rs, free-council-rs"
      echo "  (+ lobby-hub-rs, researcher-loop-rs, lobotomy-tui-rs when available) and wires Lobotomy"
      exit 0
      ;;
    *)
      DEST="$1"
      shift
      ;;
  esac
done

if [ -z "$DEST" ]; then
  echo "install-stack: --dir needs a path" >&2
  exit 2
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo not found. Install Rust: https://rustup.rs" >&2
  exit 1
fi
mkdir -p "$HOME/.local/bin" "$STACK_SRC"

# canonical GitHub repo name for a local part folder (several folders were renamed)
canonical_repo() {
  case "$1" in
    lobotomy-powerkit) echo "powerkit" ;;
    lobotomy-tui-rs) echo "tui-rs" ;;
    lobotomy-littlebit-rs) echo "littlebit-rs" ;;
    *) echo "$1" ;;
  esac
}

clone_or_pull() {
  local repo="$1" dir="$2"
  if [ -d "$dir/.git" ]; then
    git -C "$dir" pull --ff-only --quiet || {
      echo "install-stack: pull failed in $dir (local changes?)" >&2
      return 1
    }
  elif [ -d "$dir" ]; then
    echo "install-stack: $dir exists without .git — using it as-is"
  else
    if [ "$repo" = "lobotomy-powerkit" ]; then
      git clone --depth 1 --quiet "$PK_REPO" "$dir"
    else
      git clone --depth 1 --quiet "https://github.com/$ORG/$(canonical_repo "$repo").git" "$dir"
    fi
  fi
}

# build_install <repo> <crate dir> <binary>. Fails on error.
build_install() {
  local repo="$1" dir="$2" bin="$3"
  cargo build --release --locked --manifest-path "$dir/Cargo.toml"
  install -m755 "$dir/target/release/$bin" "$HOME/.local/bin/$bin"
  echo "✓ $repo -> $HOME/.local/bin/$bin"
}

# --- core: powerkit lives at DEST ---------------------------------------------------------
clone_or_pull lobotomy-powerkit "$DEST"
build_install lobotomy-powerkit "$DEST" lobotomy-powerkit

# --- core: littlebit, lobby, free-council into STACK_SRC ---------------------------------
for pair in \
  "littlebit-rs:littlebit" \
  "lobby-multiplayer-rs:lobby" \
  "free-council-rs:free-council"; do
  repo="${pair%%:*}"
  bin="${pair##*:}"
  src="$STACK_SRC/$repo"
  clone_or_pull "$repo" "$src"
  build_install "$repo" "$src" "$bin"
done

# --- optional add-ons (skip cleanly when not cloned/published) ----------------------------
for pair in \
  "lobby-hub-rs:lobby-hub" \
  "researcher-loop-rs:research-worker" \
  "lobotomy-tui-rs:lobotomy-tui"; do
  repo="${pair%%:*}"
  bin="${pair##*:}"
  src="$STACK_SRC/$repo"
  if [ -d "$src" ] && [ -f "$src/Cargo.toml" ]; then
    : # local checkout present
  elif [ -d "$HOME/Projects/$repo" ] && [ -f "$HOME/Projects/$repo/Cargo.toml" ]; then
    src="$HOME/Projects/$repo"
  elif ! git clone --depth 1 --quiet "https://github.com/$ORG/$(canonical_repo "$repo").git" "$src" 2>/dev/null; then
    echo "- $repo not available — skipped"
    continue
  fi
  if build_install "$repo" "$src" "$bin"; then
    :
  else
    echo "- $repo build failed — skipped add-on"
  fi
done

# --- wire Lobotomy --------------------------------------------------------------------------
"$HOME/.local/bin/lobotomy-powerkit" --yes --dest "$DEST" setup
"$HOME/.local/bin/lobotomy-powerkit" --yes --dest "$DEST" littlebit-wire --all

# --- Lobotomy plugins: first-class in the official desktop & phone apps (no standalone apps) --
lobotomy_home="${LOBOTOMY_PLUGIN_HOME:-$HOME/.lobotomy}"
install_plugin() {
  src="$1"; name="$2"
  [ -f "$src/plugin.yaml" ] || return 0
  dst="$lobotomy_home/plugins/$name"
  mkdir -p "$dst/dashboard/dist" "$dst/desktop" "$lobotomy_home/desktop-plugins/$name"
  cp "$src/plugin.yaml" "$dst/"
  install -m644 "$src/__init__.py.in" "$dst/__init__.py"
  cp "$src/dashboard/manifest.json" "$dst/dashboard/"
  install -m644 "$src/dashboard/plugin_api.py.in" "$dst/dashboard/plugin_api.py"
  cp "$src/dashboard/dist/index.js" "$dst/dashboard/dist/index.js"
  cp "$src/desktop/plugin.js" "$dst/desktop/plugin.js"
  cp "$src/desktop/plugin.js" "$lobotomy_home/desktop-plugins/$name/plugin.js"
  for pdir in "$lobotomy_home"/profiles/*/plugins; do
    [ -d "$(dirname "$pdir")" ] || continue
    mkdir -p "$pdir/$name/dashboard/dist" "$pdir/$name/desktop"
    cp "$src/plugin.yaml" "$pdir/$name/"
    install -m644 "$src/__init__.py.in" "$pdir/$name/__init__.py"
    cp "$src/dashboard/manifest.json" "$pdir/$name/dashboard/"
    install -m644 "$src/dashboard/plugin_api.py.in" "$pdir/$name/dashboard/plugin_api.py"
    cp "$src/dashboard/dist/index.js" "$pdir/$name/dashboard/dist/index.js"
    cp "$src/desktop/plugin.js" "$pdir/$name/desktop/plugin.js"
  done
  echo "✓ plugin $name -> $dst"
  if command -v lobotomy >/dev/null 2>&1; then
    LOBOTOMY_HOME="$lobotomy_home" lobotomy plugins enable "$name" >/dev/null 2>&1 || true
    for pcfg in "$lobotomy_home"/profiles/*/config.yaml; do
      [ -f "$pcfg" ] || continue
      LOBOTOMY_HOME="$(dirname "$pcfg")" lobotomy plugins enable "$name" >/dev/null 2>&1 || true
    done
  fi
}
install_plugin "$DEST/hermes" powerkit
if [ -f "$STACK_SRC/free-council-rs/hermes/plugin.yaml" ]; then
  install_plugin "$STACK_SRC/free-council-rs/hermes" free-council
elif [ -f "$HOME/Projects/free-council-rs/hermes/plugin.yaml" ]; then
  install_plugin "$HOME/Projects/free-council-rs/hermes" free-council
fi
if [ -f "$STACK_SRC/lobby-hub-rs/hermes/plugin.yaml" ]; then
  install_plugin "$STACK_SRC/lobby-hub-rs/hermes" lobby
elif [ -f "$HOME/Projects/lobby-hub-rs/hermes/plugin.yaml" ]; then
  install_plugin "$HOME/Projects/lobby-hub-rs/hermes" lobby
fi

# --- user systemd units: install/restart only when unit files exist ----------------------
if command -v systemctl >/dev/null 2>&1; then
  for unit in powerkit-hub.service lobby-hub.service free-council-serve.service; do
    unit_file="$HOME/.config/systemd/user/$unit"
    if [ -f "$unit_file" ]; then
      systemctl --user daemon-reload >/dev/null 2>&1 || true
      systemctl --user enable "$unit" >/dev/null 2>&1 || true
      systemctl --user restart "$unit" || echo "warn: could not restart $unit"
      echo "✓ restarted $unit"
    fi
  done
fi

# --- verification summary -----------------------------------------------------------------
rc=0
echo
echo "== verification summary"
echo "-- doctor"
"$HOME/.local/bin/lobotomy-powerkit" --yes --dest "$DEST" doctor || rc=1
echo "-- verify-models"
"$HOME/.local/bin/lobotomy-powerkit" --yes --dest "$DEST" verify-models || rc=1
echo "-- stack-status"
"$HOME/.local/bin/lobotomy-powerkit" --yes --dest "$DEST" stack-status || rc=1
echo "-- health endpoints"
if command -v curl >/dev/null 2>&1; then
  for url in http://127.0.0.1:8788/health http://127.0.0.1:8790/health; do
    if curl -fsS -m 3 "$url" >/dev/null 2>&1; then
      echo "✓ $url"
    else
      echo "✗ $url"
    fi
  done
fi

echo
if [ "$rc" -eq 0 ]; then
  echo "Stack install complete."
else
  echo "Stack install finished with warnings — see checks above."
fi
exit "$rc"
