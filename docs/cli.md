# CLI reference

`ymc` is one binary with three modes:

- **No subcommand** → the desktop GUI.
- **A subcommand** (after any leading global flags) → headless CLI commands; playback runs
  in a detached mpv session that other `ymc` invocations can control.
- **`--web-only`** → only the web companion server (no GUI).
  **`--web`** → GUI plus web companion side by side.

Every command below was verified against `src/cli.rs` and the `--help` output of the
v0.3.21 release binary. Exit codes: `0` success, `1` runtime error (message on stderr),
`2` argument parse error. `ymc doctor` exits `1` when a check fails.

> **Global flags:** `-v/--volume`, `-s/--shuffle`, `-r/--repeat`, `-t/--theme`,
> `-c/--continue`, and `--stdin` are top-level options. Put them **before** the
> subcommand (`ymc -v 80 play <id>`). Flags-only invocations (`ymc --volume 80`) still
> open the GUI. Putting a global flag after the subcommand is a parse error
> (`ymc play -v 80` → exit `2`). An **unknown** command (a typo such as `ymc serach`)
> still opens the GUI rather than printing an error.

Run `ymc <command> --help` for the terse built-in help of any command.

## Global options

Shown by `ymc --help`:

| Option                  | Meaning                                                                                                                      |
| ----------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| `-v, --volume <VOLUME>` | Playback volume (place before the subcommand)                                                                                |
| `-s, --shuffle`         | Shuffle on for `play` (place before the subcommand)                                                                          |
| `-r, --repeat <REPEAT>` | `off`, `all`, or `one` for `play` (place before the subcommand)                                                              |
| `-t, --theme <THEME>`   | Theme name saved to `config.json` by `play` (before subcommand)                                                              |
| `--web`                 | Also start the web companion next to the GUI. Ignored with a headless subcommand unless `--web-only` is used                 |
| `--web-only`            | Start only the web companion (headless)                                                                                      |
| `--web-auth <TOKEN>`    | Require this token for the web companion (UI, `/health`, `/audio`, `/ws`); browsers sign in via login page or `?token=` link |
| `--host <HOST>`         | Web companion bind host (default `0.0.0.0`)                                                                                  |
| `--port <PORT>`         | Web companion port (default `3000`)                                                                                          |
| `--stdin`               | Read play/download targets from stdin (place before subcommand)                                                              |
| `-c, --continue`        | Resume playback instead of starting `TARGET` (before subcommand)                                                             |
| `-h, --help`            | Print help                                                                                                                   |
| `-V, --version`         | Print version (`ymc 0.3.21`)                                                                                                 |

Examples:

```powershell
ymc --version
ymc --web-only --port 3000                       # web companion only
ymc --web --host 127.0.0.1 --port 3000           # GUI + companion, this machine only
ymc --web-only --web-auth my-token               # companion requiring a token
```

See [configuration.md](configuration.md#web-companion) for bind/auth/network notes.

## Playback

Playback needs `mpv` (see [windows-install.md](windows-install.md)); run `ymc doctor` if
anything fails. Commands print `Playing`/`Resumed` on success.

### `play [TARGET]`

```powershell
ymc play dQw4w9WgXcQ                             # video ID
ymc play "https://music.youtube.com/watch?v=dQw4w9WgXcQ"
ymc play PLxxxxxxxxxxxxxxxx                        # playlist ID -> play its tracks
ymc play daft punk                               # free text -> first search hit
ymc play                                         # resume the previous session
```

- `TARGET` may be a video ID/URL, a playlist ID/URL, or free text (first search result
  is played). With no target — or `-c/--continue` — the previous session resumes.
- With `--stdin` (top-level flag; put it before `play`) targets are read from
  stdin, one per line/URL.

### `pause` / `resume` / `skip` / `back`

Control the detached session started by `play` (or the GUI) from any terminal:

```powershell
ymc pause
ymc resume
ymc skip
ymc back
```

These reattach via `player-state.json`; they fail if nothing is playing.

### `sleep <MINUTES>`

Arms the persistent sleep timer (stored in `sleep.json`); playback pauses when it
expires:

```powershell
ymc sleep 30
```

## Discovery and library

### `search [QUERY]...`

Searches YouTube Music and prints numbered songs — no login needed:

```powershell
ymc search daft punk
#  1. Harder, Better, Faster, Stronger — Song • 3:47 [JhulBGMA7G4]
#  2. Instant Crush (feat. Julian Casablancas) — Song • 5:38 [khnokW3Mw24]
```

### `playlist [ID] [--name <NAME>]`

```powershell
ymc playlist                                     # list local playlists (config.json)
ymc playlist list                                # same
ymc playlist PLxxxxxxxxxxxxxxxx                  # fetch playlist and play it
ymc playlist --name "Evening Mix"                # play a local playlist by name
```

### `suggestions`

Prints suggestions for the currently playing track. Fails with `Nothing is playing`
when idle.

### `radio <ID>`

Starts a radio/queue from a video ID or URL:

```powershell
ymc radio dQw4w9WgXcQ
```

### `discover`

Builds a radio from your most recently played track and plays it. Fails with
`No history yet for discovery` when history is empty.

### `stations [QUERY]`

Lists radio stations (listing only — nothing plays yet):

```powershell
ymc stations                                     # built-in stations
ymc stations jazz                                # Radio Browser search results
```

### `live`

Lists built-in live streams (`name — url` per line).

### `trending`

Prints trending tracks; no login required.

### `library`

Requires sign-in (see `login` below). Prints liked songs (first 20) and library
playlists. Without login it fails with
`Sign in first: ymc login --cookies-file cookies.txt`.

### `lyrics`

Prints synced (line-timed) or plain lyrics for the current track, or
`No lyrics found`. Timed lines print as `[mm:ss] text`. Fails with
`Nothing is playing` when idle.

### `chat [PROMPT]...`

Chat with the configured LLM (`llm.apiKey` / `llm.endpoint` in `config.json`, shared
with the TypeScript app). Without an API key it does not call a model — it generates
a local playlist from search results, saves it as an `ai-<n>` playlist, and lists it:

```powershell
ymc chat give me a focus playlist
```

## Queue

### `queue export [FORMAT] [PATH]`

Exports the current queue. `FORMAT` is `json` (default) or `m3u8`; output goes to
`PATH` or stdout. An empty queue exports as `{"tracks": []}` / `#EXTM3U`:

```powershell
ymc queue export
ymc queue export m3u8 queue.m3u8
```

### `queue import <PATH>`

Replaces the current queue with the tracks parsed from a JSON/M3U8 queue file and
prints `Imported <n> tracks`.

### `queue snapshot save <NAME>` / `list` / `load <NAME>`

Named queue snapshots, stored in `queue-snapshots.json`:

```powershell
ymc queue snapshot save before-party
ymc queue snapshot list
ymc queue snapshot load before-party
```

## Account

Cookie auth only — there is no password/OAuth login. See
[configuration.md](configuration.md#cookie-login) for how to obtain cookies safely.

### `login --cookies-file <path>` / `--cookies-from-browser <browser>`

```powershell
ymc login --cookies-file cookies.txt
ymc login --cookies-from-browser chrome
```

- `--cookies-file` accepts a Netscape `cookies.txt` export or a raw cookie header
  string.
- `--cookies-from-browser` accepts `chrome`, `firefox`, `edge`, `brave`, `opera`,
  `vivaldi`, or `chromium` (via yt-dlp, with a Windows SQLite/DPAPI fallback for
  Chromium browsers; close the browser if it reports a locked database).
- With neither flag it fails with `Use: ymc login --cookies-file <path>`.

### `logout`

Deletes `credentials.json` and prints `Signed out`.

### `whoami`

Prints `Account: <name>` and `Signed in: <ISO-8601 time>`, or
`Not signed in. Run \`ymc login --cookies-file cookies.txt\`.` when logged out.

## Downloads and stats

### `download [TARGET] [--stdin]`

Downloads audio with yt-dlp (requires `downloadsEnabled: true` in `config.json`;
otherwise it fails with
`Downloads are disabled. Set downloadsEnabled in config.json, then retry.`).

```powershell
ymc download dQw4w9WgXcQ            # video ID / URL
ymc download PLxxxxxxxxxxxxxxxx     # playlist (local or remote)
ymc download --stdin                # targets from stdin, one per line
ymc --stdin download                # same, using the global --stdin flag
```

`TARGET` may be a video ID/URL, a playlist ID, or a local playlist name/ID. Files are
written as `<Artist> - <Title>.<ext>` into `downloadDirectory` (default
`%USERPROFILE%\.youtube-music-cli\downloads`) in `downloadFormat` (`mp3` default;
`flac`, `ogg`, `m4a` possible), tagged with title/artist/album/artwork, and indexed in
`downloads-index.json`. Prints `Downloaded <path>` per file; exits `1` if any failed.

### `stats [--share] [--export <PATH>]`

Prints your listening summary (plays, unique tracks, top lists):

```powershell
ymc stats
ymc stats --export stats.txt        # also write the summary to a file
ymc stats --share                   # also copy it to the clipboard (clip.exe)
```

### `recap [--year <YEAR>] [--all] [--no-open]`

Writes an HTML recap (`recap-<year>.html`, defaulting to the current UTC year, or
`recap-all.html` with `--all`) into the config directory, prints its path, and opens
it in the default browser unless `--no-open` is given.

## Playlists: sync, import, smart playlists

### `sync [TARGET] [QUERY] [--on-conflict <MODE>] [--name <NAME>]`

Requires sign-in (otherwise:
`You must be signed in to sync playlists.`). Depending on `TARGET`:

```powershell
ymc sync list                       # local playlists with their syncedAt stamps
ymc sync search lofi                # find remote playlists by query
ymc sync PLxxxxxxxxxxxxxxxx         # pull a remote playlist locally
ymc sync 1                          # pull by 1-based local index
ymc sync push 1 --on-conflict abort # push local -> remote (abort|remote|local, default abort)
```

### `import [SOURCE] [URL] [--name <NAME>]`

Imports a playlist into your local `config.json` playlists:

```powershell
ymc import youtube https://music.youtube.com/playlist?list=PL...
ymc import spotify <spotify-playlist-url-or-id>
ymc import <url>                    # one argument defaults SOURCE to youtube
```

With neither form it prints `Usage: ymc import <youtube|spotify> <url-or-id>`.

### `smart-playlist [COMMAND]`

```powershell
ymc smart-playlist                  # prints usage
ymc smart-playlist list             # built-in rules with track counts
ymc smart-playlist refresh          # rebuild all smart playlists
ymc smart-playlist refresh top_tracks_7d
ymc smart-playlist refresh --all
```

Rule IDs: `top_tracks_7d`, `top_tracks_all`, `rediscover`, `top_artist_deep_dive`.
Refreshed playlists are stored like regular local playlists in `config.json`.

## Configuration, logs, plugins, health

### `config doctor [--fix]`

Alias of `doctor` (below) plus repairs with `--fix`: rewrites legacy Unix-second
timestamps in shared JSON files to ISO-8601, resets an out-of-range `volume` to `70`,
an unknown `theme` to `dark`, and writes a default `config.json` if it is unreadable.

### `doctor`

Checks `mpv` resolution (prints the path it would use), `yt-dlp`, the config
directory, `config.json` sanity (volume range, known theme), timestamp format,
cookie sign-in state, and the downloads index. Exits `0` if all good, `1` otherwise:

```powershell
ymc doctor
# [ok] mpv -> C:\...\mpv.exe
# [ok] yt-dlp
# config dir: C:\Users\you\.youtube-music-cli
# [ok] config.json
# [info] not signed in
# downloads indexed: 0
```

### `config backup [--backup-list | --backup-restore <NAME> | --backup-clean] [--backup-keep <N>]`

Backs up `config.json` to `config.json.bak.<timestamp>` next to it:

```powershell
ymc config backup                                # create a backup (prints its path)
ymc config backup --backup-keep 10               # keep the 10 newest backups
ymc config backup --backup-list                  # list backup files
ymc config backup --backup-restore config.json.bak.1798693817808
ymc config backup --backup-clean --backup-keep 5 # delete all but the 5 newest
```

`--backup-restore` accepts a backup file name or a full path and copies it over
`config.json`. Every `config.json` save also rotates a backup automatically
(keep = 5).

### `logs [--open | --get-path | --set-path <PATH>]`

```powershell
ymc logs                          # print log path + last 50 lines
ymc logs --get-path               # only the path (%USERPROFILE%\.youtube-music-cli\logs\ymc.log)
ymc logs --open                   # open the log file in the default app
ymc logs --set-path D:\logs\ymc.log
```

The log rotates at ~1 MB keeping 5 generations. `--set-path` persists the override
in `log-path.json`.

### `plugins [COMMAND]`

```powershell
ymc plugins                       # same as `plugins list`
ymc plugins list                  # id, name, enabled/disabled per plugin
ymc plugins spike                 # run the built-in Boa plugin spike
ymc plugins load <id>
ymc plugins install <source>
ymc plugins remove <id>
ymc plugins update <id>
ymc plugins enable <id>
ymc plugins disable <id>
```

Plugin filesystem access is sandboxed to `plugins/<id>/data` under the config
directory; React plugin views are not supported.

### `completions <SHELL>`

Prints shell completions (`bash`, `elvish`, `fish`, `powershell`, `zsh`) to stdout:

```powershell
ymc completions powershell > ymc-completions.ps1
```

### `update [VERSION] [--check] [--dry-run]`

Report-only in v0.3.21: prints the current version and the latest GitHub release
tag, then tells you to install that release or rebuild. `--check` and `--dry-run`
both guarantee `No files were changed.` See
[windows-install.md](windows-install.md#update) for the manual update steps.
