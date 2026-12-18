# Benchmarks

Measured on this host by `hermes-powerkit bench` — only what the harness can prove. No model calls, no network, no API keys.

Host: linux x86_64 (24 logical CPUs) · tool version 1.0.0 · 7 sample(s) per metric.

| Metric | Median (ms) | p95 (ms) | Min (ms) | Samples |
|---|---:|---:|---:|---:|
| `hermes-powerkit --version` cold start | 1.74 | 1.87 | 1.63 | 7 |
| `lobby --version` cold start | 1.34 | 1.57 | 1.17 | 7 |
| `lobby group ask --dry-run` council plan wall | 241.21 | 256.63 | 234.49 | 7 |

## Council plan (dry run)

- Question: `How should we harden the Rust audit gate and test the local model pack?`
- Active users: 3
- Global effort: `high`
- Candidates scored: 17
- Selected profiles:
  - `profile-1` — effort `high`, score 26
  - `profile-2` — effort `medium`, score 25
  - `profile-3` — effort `medium`, score 22

Estimated council tokens (heuristic): input 581 + output 1600 = **2181** total.
Estimate basis: chars/4 heuristic + fixed header allowance; not a tokenizer count and not billed usage; chair prompt excluded

## Notes

- lobby version: lobby 0.1.0
- cold start includes process spawn; council plan is a dry run (no model calls); token figures are heuristic estimates

Reproduce: `./examples/smoke.sh` (or `hermes-powerkit bench --samples N --markdown`). Numbers vary by host, load and build flags; compare like-for-like.

