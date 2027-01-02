# ROADMAP

GUI parity and polish for the Rust + Rune port. Playback, shared timestamps, Home, and the persistent player bar already ship.

## Now

## Next

## Later

- [ ] Share the Windows zip and Scoop/WinGet manifests once packaging SHA256 values are re-pinned after each published release. Draft: `SHARE.md`.
- [ ] Finish the Boa plugin runtime (persistent contexts, hook payloads, interrupt limits, native views).
- [ ] Web companion hotkeys matching the desktop map (Space/K, J/L seek, media keys).

## Done

- [x] Desktop media hotkeys (Space/K, J/L seek, mute, queue, hardware media keys) with a typing-focus guard, plus a pinned bottom status bar above which the player, navbar, and queue stay fixed.
- [x] `--web-auth` works with the bundled browser UI (token via query, WebSocket subprotocol, or session cookie with login page) and guards `/health`, `/audio`, `/ws`, and the static UI.
- [x] New front page with CLI parity: Quick Links menu (15 entries), Recently Played / Recent Favorites overview panels (5 each), capped Trending + New Releases sections, AI Playlist generator, Play Random Song/Favorite.
- [x] Web companion UI embedded in the release `ymc.exe`, Albums/Artists search chips, headless flag/sync/recap fixes, and Settings EQ/quality wiring.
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
