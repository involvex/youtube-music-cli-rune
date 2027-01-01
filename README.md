# YouTube Music CLI (Rune) — `ymc`

A Rust rebuild of [youtube-music-cli](https://github.com/involvex/youtube-music-cli) with a
native Rune desktop GUI and the same headless `ymc` commands. Play music from YouTube Music
in a fast desktop app or straight from your terminal — playback runs through
[mpv](https://mpv.io), downloads through [yt-dlp](https://github.com/yt-dlp/yt-dlp).

This repo (`involvex/youtube-music-cli-rune`, currently **v0.3.21**) is the Rust/Rune port.
The original TypeScript/Ink app stays in
[involvex/youtube-music-cli](https://github.com/involvex/youtube-music-cli). Both apps share
the same data directory, so your config, favorites, history, and playlists carry over.

![Search view: query "daft punk" with song results](docs/screenshots/gui-search.png)

_The GUI (`ymc.exe` with no arguments) — search, queue, and player in one window. See the
[home view](docs/screenshots/gui-home.png) for the trending dashboard._

## Features

- **Desktop GUI** — Home/trending, Search (songs, albums, artists, playlists), Queue,
  Favorites, History, Playlists, Lyrics, Radio, Downloads, Stats, Settings, and Chat in one
  window, with a persistent player bar.
- **Headless CLI** — search, play, playlist, radio, discover, lyrics, stats, recap, sync,
  import, downloads, queue snapshots, plugins, logs, and more as `ymc` subcommands. Run
  `ymc` with no subcommand to open the GUI.
- **Playback via mpv** — detached mpv sessions with IPC; `pause`/`resume`/`skip`/`back` work
  from any terminal. Optional sleep timer (`ymc sleep <minutes>`).
- **Downloads via yt-dlp** — audio extraction with ID3 tags and album art, off by default
  (`downloadsEnabled` in `config.json`).
- **Cookie login** — sign in with a browser cookie export or directly from your browser;
  liked songs, library playlists, and playlist sync unlock after login.
- **Web companion** — serve the React web app and a WebSocket remote control
  (`ymc --web` beside the GUI, or `ymc --web-only`). The release zip embeds the UI
  in `ymc.exe`. Optional `--web-auth <token>` protects the UI, `/health`,
  `/audio`, and the WebSocket; open `http://<host>:<port>/?token=<token>` once
  (or use the login page) to sign in from a browser.
- **Shared data with the TypeScript app** — both read and write
  `%USERPROFILE%\.youtube-music-cli` (`config.json`, `player-state.json`, `favorites.json`,
  `history.json`, `credentials.json`, and friends, with ISO-8601 UTC timestamps).
- **Themes** — dark (default), light, midnight, matrix, dracula, nord, solarized,
  catppuccin, custom.

## Quick start (Windows)

1. Download [`ymc-windows-x64.zip`](https://github.com/involvex/youtube-music-cli-rune/releases/tag/v0.3.21)
   from the [v0.3.21 release](https://github.com/involvex/youtube-music-cli-rune/releases/tag/v0.3.21)
   and verify it against `SHA256SUMS.txt` (one-liner in
   [docs/windows-install.md](docs/windows-install.md)).
2. Install the two runtime dependencies: [`mpv`](https://mpv.io) and
   [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) — e.g. `winget install mpv-player.mpv-CI.MSVC`
   and `python -m pip install --user yt-dlp`, or via Scoop. Details:
   [docs/windows-install.md](docs/windows-install.md).
3. Extract the zip (it contains a single `ymc.exe`) and run it:
   - Double-click `ymc.exe` — or any shortcut to it — for the GUI.
   - From a terminal: `ymc --help`, `ymc doctor`, `ymc search "daft punk"`.

```powershell
ymc doctor                      # check mpv / yt-dlp / config
ymc search daft punk            # list matching songs
ymc play dQw4w9WgXcQ            # play a video ID (mpv starts detached)
ymc pause                       # control the running session from any terminal
```

Scoop and WinGet manifests for v0.3.21 live in [`packaging/`](packaging/) and point at the
same release zip; `mpv` and `yt-dlp` remain runtime dependencies either way.

## Documentation

- [Windows installation, verification, update, uninstall](docs/windows-install.md)
- [CLI reference — every command, flag, and example](docs/cli.md)
- [Configuration, cookie login, and the web companion](docs/configuration.md)
- [Troubleshooting](docs/troubleshooting.md)
- [Contributing](CONTRIBUTING.md)

## Requirements

- Windows 10/11 (the published build is `ymc-windows-x64.zip`)
- [`mpv`](https://mpv.io) and [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) on `PATH`
  (or set `mpvPath` in `config.json`)
- For building from source: Rust nightly (edition 2024) and the
  [Rune](https://github.com/anomalyco/rune) CLI — see [CONTRIBUTING.md](CONTRIBUTING.md)

## License

MIT — see `Cargo.toml`. GUI work is tracked in [ROADMAP.md](ROADMAP.md).
