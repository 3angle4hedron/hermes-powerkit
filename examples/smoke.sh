#!/bin/sh
# Reproduce the public benchmark on this host: measures binary cold start, lobby cold start,
# lobby group-ask dry-run plan wall time, and heuristic council token estimates. Writes
# docs/BENCHMARKS.md. No model calls, no network, no keys.
set -eu
cd "$(dirname "$0")/.."
cargo build --release
exec ./target/release/hermes-powerkit bench --samples 7 --markdown --redact --out docs/BENCHMARKS.md
