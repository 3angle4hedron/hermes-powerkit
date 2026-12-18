# Examples

```bash
# one-shot setup into the repo folder, no prompts
hermes-powerkit --dest ~/projects/hermes-powerkit --yes setup

# keep everything filed by category (safe dry run first)
hermes-powerkit organize-skills --dry-run
hermes-powerkit organize-skills

# create an agent that only does triage
hermes-powerkit new-profile triage-bot --purpose "Handle support tickets. Escalate legal ones."

# every profile SOUL rebased on the default SOUL, Hermes seeding patch re-applied
hermes-powerkit sync-souls

# public benchmark on this host -> docs/BENCHMARKS.md (cold start, council plan, est tokens)
./examples/smoke.sh
```

`setup` finishes with `consolidate`, so the default profile reads every skill from every profile
(no duplicate names) and the shared library stays sorted by category.
