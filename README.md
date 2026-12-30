# youtube-music-cli-rune

Rust rebuild of [youtube-music-cli](https://github.com/involvex/youtube-music-cli) with a Rune desktop GUI and the same `ymc` headless commands. This repo is the Rust/Rune port; the TypeScript Ink app stays in [involvex/youtube-music-cli](https://github.com/involvex/youtube-music-cli). Both share `~/.youtube-music-cli` JSON (`config.json`, `player-state.json`, `favorites.json`, `history.json`, `credentials.json`, and related files). Timestamps in those files are ISO-8601 UTC.

## Requirements

- Rust nightly (edition 2024)
- [Rune](https://github.com/anomalyco/rune) (`rune` CLI)
- `mpv` and `yt-dlp` (Scoop is fine; optional `mpvPath` in `config.json`)

## Run

```bash
cargo run -p ymc -- config doctor --fix
cargo run -p ymc -- search "daft punk"
cargo run -p ymc -- play dQw4w9WgXcQ
cargo run -p ymc -- play --continue
cargo run -p ymc -- pause
cargo run -p ymc -- login --cookies-file cookies.txt
cargo run -p ymc -- login --cookies-from-browser chrome
rune dev
```

No subcommand launches the GUI.

GUI work is tracked in [ROADMAP.md](ROADMAP.md).

## Login

Cookie auth only:

```bash
ymc login --cookies-file cookies.txt
ymc whoami
```

## Web companion

```bash
ymc --web-only --port 3000
```

Serves the existing React app from `web/dist` when present and speaks the original WebSocket protocol on `/ws`. Defaults are host `0.0.0.0` and port `3000`. Pass `--web-auth <token>` to require a bearer token. `ymc --web` starts the same server beside the GUI.

## Package

```bash
rune bundle --package ymc --bin ymc --format win-zip
```

Scoop and WinGet manifests live in `packaging/` at version 0.3.20. `mpv` and `yt-dlp` remain runtime dependencies.

## Releasing

Bump `version` in `Cargo.toml` (and every crate's `Cargo.toml` plus the `packaging/` manifests) to match, then push a version tag:

```bash
git tag -a v0.3.20 -m "v0.3.20"
git push origin v0.3.20
```

`.github/workflows/release.yml` runs on the tag: it verifies the tag matches `Cargo.toml`, tests, bundles with `rune bundle --format win-zip`, repacks the exe flat as `ymc-windows-x64.zip` (the asset name the Scoop/WinGet manifests point at) with `SHA256SUMS.txt`, and creates the GitHub release.
