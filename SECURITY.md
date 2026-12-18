# Security

## What this tool touches

- `~/.hermes` (config.yaml keys via `hermes config set`, SOUL.md, plugins, profiles' `SOUL.md`/`plugins`/`skills`)
- `~/.agents/skills`, `~/AGENTS.md`, `~/.local/bin`
- `~/.config/researcher` (staged knowledge-base docs)
- the backups directory chosen with `--backup-root` (default derived from the login user as `/media/<user>/Backup`, or `$HOME`-relative when set)

It never stores API keys, never writes `.env`/`auth.json`, and never makes outbound requests except to install `researcher`/`noname` from their GitHub releases and run `hermes` subcommands.

## The Hermes host patch

`hermes_patch.rs` replaces one known line in `<hermes-agent>/hermes_cli/profiles_initialization.py`
(`_seed_file_if_missing(profile_dir / "SOUL.md", DEFAULT_SOUL_MD)`) so new profiles seed `SOUL.md`
from `~/.hermes/SOUL.md`. It refuses to touch the file if the stock line is absent, and it detects
its own marker so it applies once. If `hermes update` restores the stock line, the next
`setup`/`consolidate`/`sync-souls` re-applies the patch.

## Reporting

Open a private issue or contact the maintainer (Hunter) before disclosing anything that could
affect a live Hermes install. Do not include API keys, tokens, or `config.yaml` secrets in reports.

## Supported versions

Latest `main`. Rust toolchain: stable (tested with 1.100.0).
