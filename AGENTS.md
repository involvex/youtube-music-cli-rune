# AGENTS.md

## Commands

- `cargo test --workspace`
- `cargo run -p ymc -- search "query"`
- `cargo run -p ymc -- play <video-id>`
- `cargo run -p ymc -- login --cookies-from-browser chrome`
- `cargo run -p ymc -- config doctor --fix`
- `rune check --pins-only`
- `rune doctor`
- `rune dev`
- `rune bundle --package ymc --bin ymc --format win-zip`
- `powershell -File scripts/release.ps1 -Version 0.3.21` — bumps `[workspace.package]` in `Cargo.toml`, writes `CHANGELOG.md`, commits, annotated-tags, and pushes; tag push triggers `.github/workflows/release.yml` (tests, bundles `ymc-windows-x64.zip` + `SHA256SUMS.txt`, creates the GitHub release); tag must match `Cargo.toml` version. Preview with `-DryRun`. After the zip publishes, pin the new SHA256 in `packaging/`
- `powershell -File scripts/generate-icons.ps1`

## Layout

- `src/main.rs` — `ymc` binary: headless CLI first, otherwise Rune GUI
- `src/cli.rs` — clap subcommands
- `crates/app` — Rune UI only (`view.rs` is hot-patchable)
- `crates/ymc-core` — pure types, shuffle/seek/parse/queue
- `crates/store` — `~/.youtube-music-cli` JSON compatible with the TypeScript app
- `crates/ytmusic` — Innertube + yt-dlp `MusicApi`
- `crates/player` — detached mpv IPC
- `crates/web-server` — axum + WebSocket companion
- `crates/plugins` — Boa spike and plugin listing

## Conventions

- Keep UI in `crates/app`; playback/network stay in sibling crates
- Workspace version lives only in root `Cargo.toml` `[workspace.package]`; crates use `version.workspace = true`
- Share config with the TypeScript app; tolerate unknown JSON fields
- Cookie auth only (`credentials.json`); no TV OAuth
- Stream URLs come from mpv/yt-dlp, not Innertube deciphering
- Background GUI work uses `Latest` + `AppSpec::poll`

## Gotchas

- `rune doctor` warns that stock `dx` 0.7.10 falls back to watch-and-restart on Windows
- mpv is resolved from `config.json` `mpvPath`, then PATH, Scoop apps named `mpv*` (including `mpv-git`) under `$SCOOP` or `%USERPROFILE%\scoop`, `where.exe`, and WinGet Links; `ymc doctor` prints the resolved path
- Shared JSON timestamps must be ISO-8601 (`2026-07-26T03:52:45.931Z`); `ymc config doctor --fix` rewrites leftover Unix-second strings
- Detached mpv uses Windows named pipes `\\.\pipe\mpvsocket-{pid}-{session}`
- Headless `pause`/`skip` reattach via `player-state.json` `ipcPath`
- GUI view reads cached `State`; album art, history, and downloads refresh in `poll`, not in `view`. `poll` must return true only on real changes: snapshot fields are equality-gated (progress quantized to 0.25s), history reloads only when `HistoryStore::signature` (mtime + len) changes, and playback schedules `tx.wake_after(250ms)` instead of a commit every frame
- End-of-track is detected in `poll_progress` via mpv `eof-reached` OR an `idle-active` fallback (was playing, progress within 1s of duration; mpv unloads to idle at EOF so `eof-reached` alone is missed between 250ms polls), exactly-once per track via `play_generation`/`ended_generation`; GUI wakes every 250ms while a current track is loaded, not only while `is_playing`
- Row thumbnails fetch via `ytmusic::fetch_album_art` in `row_art_job`; Innertube parsing fills square art when present, otherwise `Track::normalize` derives `i.ytimg.com` URLs. The in-memory `row_art` cache is capped at 512 with insertion-order eviction that keeps visible, queue, and current ids — never clear the whole cache (that flashes every thumb to its letter placeholder). Local playlists live in `config.json` and are edited through `store::PlaylistsStore`
- Sleep timer persists in `sleep.json`; player poll pauses when it expires
- Plugin filesystem APIs are sandboxed to `plugins/<id>/data`; React plugin views are unsupported
- Chat reads nested `config.json` `llm.apiKey` / `llm.endpoint` from the TypeScript app
- App/tray icons live in `assets/` (`icon.ico`, `icon-*.png`); regenerate with `powershell -File scripts/generate-icons.ps1`. Window icon uses `rune::set_app_icon`; `rune.toml` `[bundle] icon` is `assets/icon.ico`
- Headless dispatch (`should_run_headless`) skips leading global flags and their values, then matches a known subcommand, help, or version; flags-only (`ymc --volume 50`) still launches the GUI. Unknown commands and unknown leading flags still open the GUI; flags after a subcommand remain parse errors
- Release `ymc.exe` embeds the built web UI; a local `web/dist` still overrides the embed when present. `include_dir` uses a placeholder page when `web/dist` was not built
- `--web-auth` guards the UI, `/health`, `/audio`, and `/ws` in `require_web_auth` middleware; tokens arrive via `Authorization: Bearer`, `?token=`, the `ymc_web_token` cookie, or the `ymc-token.<base64url>` WebSocket subprotocol. Browser navigations without a token get the inline login page (`401`); never log tokens or request URIs
- CodeQL `rust/cleartext-logging` treats identifiers containing `account` as sensitive. Keep the credentials JSON key `accountName`, but use Rust names such as `display_name` / `parse_playlists` when those values are printed
- Home (`Nav::Home`) is a front page: Quick Links chips, 5-row Recently Played and Recent Favorites panels, Trending and New Releases capped at 10, and an AI Playlist generator. New Home row prefixes need arms in `tracks_for_prefix` and `visible_tracks`, or taps play search results and thumbs stay placeholders
- GUI hotkeys yield to a focused text field (`Tx::text_focused`); hardware media keys still apply and require `App::media_keys()` at launch. Title strip, toolbar, player bar, and the bottom status bar stay outside `content-scroll`. `l` seeks +10s; lyrics is Shift+L

## Current work

See root `ROADMAP.md`. Desktop hotkeys and the pinned status bar are the latest GUI item; remaining share work is under Later. GUI + headless CLI share `~/.youtube-music-cli`. Own repo: `involvex/youtube-music-cli-rune`.

## Learned preferences

- User runs ADB/device commands themselves
- Do not commit unless asked
- Do not launch mpv playback smokes from the agent
- mpv is installed via Scoop as the `mpv-git` package (`~\scoop\apps\mpv-git\current\mpv.exe`)

## Learned workspace facts

- Spec/oracle: `D:\repos\involvex\youtube-music-cli` (0.3.20)
- Config dir on Windows: `%USERPROFILE%\.youtube-music-cli`
- Rune pin: `anomalyco/rune` rev `9f71d74bd2dd36fa965c77f3b776a83069e5f039`
- Rust port lives in its own repo; TS app stays in `involvex/youtube-music-cli`
