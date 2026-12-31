# ROADMAP

GUI parity and polish for the Rust + Rune port. Playback, shared timestamps, Home, and the persistent player bar already ship.

## Now

## Next

## Later

- [ ] Share the Windows zip and Scoop/WinGet manifests once a release is published.

## Done

- [x] Playlist manager, real track thumbnails, and targeted GUI polish (Playlists nav, fetch-on-miss row art, list/detail CRUD, import, smart refresh, account library).
- [x] GUI polish: richer track rows (thumb, duration, favorite, queue actions), single-seek player bar, collapsible sidebar and queue pane, paged lists, real History and Downloads rows, search filters, empty/loading states.
- [x] Full Settings menu matching the CLI: playback, downloads, account and AI, mpv/proxy, backups, doctor, logs, and plugins, persisted through `config.json`.
- [x] Proper app and tray icon reused from the TypeScript artwork, wired into the window, tray, `rune bundle`, Scoop, and WinGet.
- [x] Full Stats overview: totals, listening time, top tracks and artists, range filters, share, export, and recap.
- [x] Radio browsing like the CLI: built-in and live catalogs, Radio Browser search, YouTube radio, suggestions, discover, and recent stations.
- [x] mpv launch via Scoop `mpv-git` and shared JSON ISO-8601 timestamps.
- [x] Home dashboard (trending, recently played, favorites) and player bar on every view.
- [x] Own repo `involvex/youtube-music-cli-rune`.
- [x] Tag-triggered GitHub release workflow (`.github/workflows/release.yml`) publishing `ymc-windows-x64.zip` + `SHA256SUMS.txt` on `v*.*.*` tags.
- [x] Headless CLI dispatch skips leading global flags so `ymc --volume 50 play <id>` runs the command; flags-only still opens the GUI.
- [x] Release helper `scripts/release.ps1` bumps the workspace version, writes CHANGELOG.md, tags, and pushes.
