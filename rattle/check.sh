#!/bin/bash
# Builds the Rattle decision core and runs the shared vectors + differential sweep against the
# pure-Rust twin over the same wire protocol. Needs RATTLE_HOME (see build.sh).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
"$here/build.sh"
cd "$here/.."
HERMES_RULES_RATTLE_BIN="$here/build/hermes-rules-rattle" cargo test --locked -p hermes-rules --test rattle_twin </dev/null
