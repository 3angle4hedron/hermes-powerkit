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
- Optional: **Tailscale** for reaching the hub pages and the Android app from a phone on the
  tailnet. Without it, use the same LAN and the machine's LAN IP.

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
restarts any existing user service units (`powerkit-hub`, `lobby-hub`, `free-council-serve`),
and prints a verification summary.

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

## 3. Desktop plugins

- **Hermes Desktop** auto-loads plugins placed in
  `~/.hermes/desktop-plugins/{powerkit,lobby}/plugin.js`. Copy or link the plugin folders
  there if your checkout ships them; restart Hermes Desktop if the sidebar rows do not appear.
- **Hermes web dashboard** plugins need `plugins.enabled` to list them in
  `~/.hermes/config.yaml`:

  ```yaml
  plugins:
    enabled: [powerkit, lobby]
  ```

  Restart Hermes after editing `plugins.enabled`. The default-scope plugin list cache refreshes
  on restart or a plugin rescan, so a running process may keep showing the old list until then.

## 4. Phone

- **Hub pages (same LAN or Tailscale):** open `http://<host>:8788/` (Powerkit buttons) and
  `http://<host>:8790/` (Lobby Group). Health checks: `/health` on both.
- **Android companion:** build + install the native APK with
  `android/build-apk.sh` from the `powerkit-android` repo, or download a release APK from the repo
  releases page. Then `adb -s <serial> install -r android/build/powerkit-android.apk`. The app
  talks to `powerkit-hub` on port `8788`; set Host/Port to the machine's LAN or Tailscale IP.
- **Tiny models:** the hub's **Tiny models** status action and the phone page show compound packs
  and multi-seat state from `littlebit`. Start seats from the CLI when you have model files:
  `hermes-powerkit tiny seats start --seat name=/path/model.gguf[:port]`.
- **Hermes mobile app:** the per-agent **Plugins** screen lists each agent's plugins. Enable the
  plugins you want there; it reads the same profile plugin configuration.

## 5. Free Council key page token

`free-council serve` runs a token-gated phone page. The token lives at:

```sh
cat ~/.hermes/free-council/serve-token
```

Open `http://<host>:37905/t/<token>` on the phone. Treat the token like a password: it lets the
page write provider keys into `~/.hermes/.env`. Do not paste it into chats, issues or public docs.
