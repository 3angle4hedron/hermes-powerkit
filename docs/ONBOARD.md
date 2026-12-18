# Use someone else's setup on your Hermes

Why this stack exists and how it compares with Claude Code, Codex, Cursor, LangGraph and local
runtimes: **[POSITIONING.md](POSITIONING.md)**.

Onboard a fresh machine onto an existing Hermes stack (Powerkit + LittleBit + Lobby +
Free Council) without hand-editing profile configs. All paths below are placeholders for your
own user and host.

## Prerequisites

- **Linux** (x86_64 tested).
- **Hermes Agent** installed and on `PATH` (`hermes --version` works).
- **Rust stable** (`cargo`, `clippy`, `rustfmt`) — install with `rustup` if missing.
- **git** and **curl**.
- Optional: **Tailscale** for reaching the machine's Hermes gateway from the official phone app
  when away from the LAN.
- **No standalone apps.** Everything installs into the official Hermes desktop and phone apps
  (`ai.nousresearch.hermes.mobile`). Do not build or install a separate Powerkit/LittleBit app.

## 1. Clone + build the whole stack

```sh
git clone https://github.com/hunterlaidlawwork/hermes-powerkit ~/projects/hermes-powerkit
cd ~/projects/hermes-powerkit
./install-stack.sh --dir ~/projects/hermes-powerkit
```

`install-stack.sh` clones/pulls the four core repos from latest `main`
(`hermes-powerkit`, `littlebit-hermes-rs`, `lobby-multiplayer-rs`, `free-council-rs`), plus the
optional add-ons (`lobby-hub-rs`, `researcher-loop-rs`, `hermes-tui-rs`) when available. It builds
release binaries into `~/.local/bin`, runs `hermes-powerkit setup`, runs
`hermes-powerkit littlebit-wire --all` (seat alias + local-seat SOUL section for every profile),
copies the **first-class Hermes plugins** (`powerkit`, `lobby`, `free-council`) into
`~/.hermes/plugins/<name>/` + `~/.hermes/desktop-plugins/<name>/` + every profile's `plugins/`
dir, enables them in `plugins.enabled`, restarts any existing user service units, and prints a
verification summary.

## 2. Confirm the stack

```sh
hermes-powerkit stack-status       # binaries, services, hubs, profiles, packs
hermes-powerkit verify-models      # LittleBit packs verify + tiny status summary
hermes-powerkit tiny status        # compound packs + multi-seat runtime status
hermes-powerkit littlebit-wire --all --dry-run   # every profile wired, idempotent
```

Every profile config carries the seat alias:

```yaml
model:
  aliases:
    littlebit:
      model: littlebit
      provider: custom
      base_url: http://127.0.0.1:8081/v1
      api_key: local
```

Every profile's `SOUL.md` carries the `## Local seat — LittleBit` section. To add a profile by
hand later, run `hermes-powerkit littlebit-wire --profile NAME`.

## 3. Hermes plugins (desktop + web dashboard + phone)

**No standalone apps — everything installs into the official Hermes desktop and phone apps.**
Each plugin is one folder with `plugin.yaml`, `dashboard/{manifest.json,plugin_api.py,dist/index.js}`
and a native `desktop/plugin.js` (no iframe, no external browser page):

| Plugin | What it puts inside Hermes |
|---|---|
| `powerkit` | Status, Knowledge, Tokens & usage, Tiny models (LittleBit packs/verify/compound/quant/multi-seat/distill/teach), Subscriptions, Free council |
| `lobby` | Lobby Group form (question, users, effort, profiles, until done) → plan, answers, peer asks, chair verdict, stop reason, receipt, recent receipts |
| `free-council` | Ready/missing free seats, today's digest, receipts, daily refresh |

Install copies + enable (root and every profile config):

```yaml
plugins:
  enabled: [powerkit, lobby, free-council]
```

```sh
hermes plugins enable powerkit
hermes plugins enable lobby
hermes plugins enable free-council
```

Plugin source lives in each repo under `hermes/`; `install.sh` / `install-stack.sh` copies it to
`~/.hermes/plugins/<name>/`, every `~/.hermes/profiles/*/plugins/<name>/`, and
`~/.hermes/desktop-plugins/<name>/plugin.js`. The backend `plugin_api.py` is thin argv glue over
the installed Rust binaries (`hermes-powerkit`, `littlebit`, `lobby`, `free-council`); the
JavaScript is presentation only.

Restart Hermes after enabling plugins. The gateway caches the dashboard plugin list until
restart; Hermes Desktop hot-reloads its desktop plugins within seconds (⌘K → **Reload desktop
plugins** if needed).

- **Desktop:** sidebar **Powerkit**, **Lobby**, **Free Council** open the in-app pages.
- **Web dashboard:** tabs **Powerkit**, **Lobby**, **Free Council** appear after the plugin list
  refreshes; check `GET /api/dashboard/plugins` lists all three.

## 4. Phone (official Hermes app only)

Use the official **Hermes mobile app** (`ai.nousresearch.hermes.mobile`) — no companion app:

- Enable each plugin in the app under **Settings → Agents → Plugins** (it reads the same
  `plugins.enabled` list).
- The app's **Dashboard UI** / plugin tabs then show the same Powerkit, Lobby and Free Council
  pages as desktop; they call `/api/plugins/<name>/*` on the gateway, so there is no separate hub
  page to open in a browser.
- Gateway restart is required once after installing/enabling plugins so `/api/dashboard/plugins`
  and the plugin API routes are live.
- **Tiny models:** the in-app **Powerkit → Tiny models** section lists packs, verifies them,
  builds compounds, estimates GGUF size, plans/starts/stops multi-seat models, builds distill
  datasets and teaches packs from a profile. The CLI remains available to agents:
  `hermes-powerkit tiny seats start --seat name=/path/model.gguf[:port]`.

Do not build, ship or install a standalone Powerkit / LittleBit APK. Keep `powerkit-android` and
`littlebit-hermes` Android sources as archive only.

## 5. Free Council key page token

`free-council serve` runs a token-gated phone page. The token lives at:

```sh
cat ~/.hermes/free-council/serve-token
```

Open `http://<host>:37905/t/<token>` on the phone. Treat the token like a password: it lets the
page write provider keys into `~/.hermes/.env`. Do not paste it into chats, issues or public docs.
