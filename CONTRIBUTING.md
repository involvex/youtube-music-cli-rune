# Contributing

Thanks for helping with the Rust/Rune port of youtube-music-cli. This repo
(`involvex/youtube-music-cli-rune`) contains the `ymc` binary: a Rune desktop GUI
plus the headless CLI, sharing `%USERPROFILE%\.youtube-music-cli` JSON with the
TypeScript app in
[involvex/youtube-music-cli](https://github.com/involvex/youtube-music-cli).

## Prerequisites

- **Rust nightly** (workspace edition 2024) — e.g. via
  [rustup](https://www.rust-lang.org/tools/install):
  `rustup toolchain install nightly`
- **Rune CLI**, pinned to the same revision as CI and `.rune-pin.json`:

  ```powershell
  cargo install rune-cli --git https://github.com/anomalyco/rune --rev 9f71d74bd2dd36fa965c77f3b776a83069e5f039 --locked
  ```

- **mpv** and **yt-dlp** on `PATH` for playback/download testing (see
  [docs/windows-install.md](docs/windows-install.md)). Tests themselves do not
  need them.
- **Bun** for the web companion frontend (`web/`).
- On Windows, building needs the MSVC toolchain (Visual Studio 2017+ or the
  Build Tools with the C++ workload) so `link.exe` is available; CI uses
  `windows-latest` runners with it preinstalled.

## Local setup and checks

```powershell
cargo test --workspace        # unit/integration tests (same command as CI)
cargo fmt --all               # format before committing
rune check --pins-only        # verify Rune pins
rune check                    # full Rune project check
rune doctor                   # environment sanity (dx fallback warning is expected)
```

Web companion frontend (optional; output goes to `web/dist`, which is gitignored):

```powershell
cd web
bun install
bun run build                 # production build served by `ymc --web-only`
bun run typecheck             # type-check the frontend
bun run dev                   # Vite dev server while working on the UI
```

## Run it

```powershell
ymc.exe                       # GUI (no subcommand)
cargo run -p ymc -- --help    # headless CLI from source
cargo run -p ymc -- doctor
cargo run -p ymc -- search "daft punk"
cargo run -p ymc -- login --cookies-from-browser chrome
rune dev                      # GUI with hot patching of crates/app views
```

To package a local Windows zip for testing:

```powershell
rune bundle --package ymc --bin ymc --format win-zip
```

## Layout

| Path                | What lives there                                                           |
| ------------------- | -------------------------------------------------------------------------- |
| `src/main.rs`       | `ymc` binary entry: headless CLI first, otherwise the Rune GUI             |
| `src/cli.rs`        | clap commands and headless command implementations                         |
| `crates/app`        | Rune UI only (`view.rs` is hot-patchable)                                  |
| `crates/ymc-core`   | Pure types, queue/shuffle/seek/parse/stats logic                           |
| `crates/store`      | `~/.youtube-music-cli` JSON stores shared with the TypeScript app          |
| `crates/ytmusic`    | Innertube API client + yt-dlp-backed `MusicApi`, cookies, downloads, LLM   |
| `crates/player`     | Detached mpv session/IPC, mpv resolution                                   |
| `crates/web-server` | axum + WebSocket web companion                                             |
| `crates/plugins`    | Boa plugin spike and plugin management                                     |
| `web/`              | React web companion frontend (Vite)                                        |
| `packaging/`        | Scoop and WinGet manifests pinned to the release zip                       |
| `assets/`           | App/tray icons (`powershell -File scripts/generate-icons.ps1` regenerates) |

## Conventions

- Keep UI in `crates/app`; playback and network stay in the sibling crates.
  GUI views read cached state — refresh album art/history/downloads in
  background `poll` work (`Latest` + `AppSpec::poll`), not inside `view`.
- Stay compatible with the TypeScript app's JSON: tolerate unknown fields,
  keep timestamps ISO-8601 UTC (`2026-07-26T03:52:45.931Z`), and run
  `ymc config doctor --fix` logic if you touch shared files.
- Cookie auth only (`credentials.json`); no TV OAuth. Stream URLs come from
  mpv/yt-dlp, never from Innertube deciphering.
- Small, focused changes. Match existing naming/formatting; run
  `cargo fmt --all` and format Markdown with Prettier
  (`npx prettier --write <files>` — no new repo dependencies for formatting).
- **Never commit secrets**: no cookies, `credentials.json`, tokens, or config
  directories. Docs and screenshots must use placeholders/redaction.

## Pull requests

1. Branch from `main`, keep the change focused (docs-only PRs are welcome —
   `README.md` + `docs/` need no code changes).
2. Run the checks above (`cargo test --workspace`, `cargo fmt --all`,
   `rune check`) and mention what you ran in the PR description.
3. For user-visible changes, update the matching docs (`README.md`,
   `docs/cli.md`, `docs/configuration.md`, screenshots under
   `docs/screenshots/`) in the same PR.
4. Describe **what** changed, **why**, which Windows/manual checks you ran,
   and anything you deliberately did not test (e.g. real cookie login or mpv
   playback) under an “open points” heading.

CI (`.github/workflows/ci.yml`) runs `cargo test --workspace`, `rune check`,
and `rune doctor` on Windows, plus tests on Linux.

## Releasing

Bump `version` in the root `Cargo.toml` **and every crate's `Cargo.toml` plus
the `packaging/` manifests (including the pinned SHA-256)** so they all match,
then tag and push:

```powershell
git tag -a v0.3.20 -m "v0.3.20"
git push origin v0.3.20
```

`.github/workflows/release.yml` verifies the tag matches `Cargo.toml`, tests,
bundles with `rune bundle --format win-zip`, repacks the exe flat as
`ymc-windows-x64.zip` with `SHA256SUMS.txt`, and creates the GitHub release.
Do not create tags/releases from ordinary feature PRs.
