# Troubleshooting

Start with the health check — it tells you which of the sections below applies:

```powershell
ymc doctor
```

Healthy output (your paths will differ) exits with code `0`:

```text
[ok] mpv -> C:\...\mpv.exe
[ok] yt-dlp
config dir: C:\Users\you\.youtube-music-cli
[ok] config.json
[info] not signed in
downloads indexed: 0
```

`[info] not signed in` is normal until you log in (see
[configuration.md](configuration.md#cookie-login)); it does not fail the check.
Anything marked `[missing]`, `[warn]`, or `[error]` makes `ymc doctor` exit `1`.

## `mpv` is missing

```text
[missing] mpv (failed to find mpv (is mpv installed?). Set mpvPath in config.json. Searched N locations ...)
```

Playback and the GUI player need mpv. Install it (see
[windows-install.md](windows-install.md#4-install-mpv-and-yt-dlp)), then **open a new
terminal** — installers update the user `PATH`, but already-open shells keep the old
one. Verify:

```powershell
mpv --version
ymc doctor
```

`ymc` searches, in order: `mpvPath` in `config.json`, `PATH`, Scoop
(`$SCOOP` or `%USERPROFILE%\scoop`, including the `mpv-git` package and shims),
`where.exe mpv`, then WinGet Links. If mpv exists but is not found, set it
explicitly:

```json
{
  "mpvPath": "C:\\path\\to\\mpv.exe"
}
```

## `yt-dlp` is missing

```text
[missing] yt-dlp
```

Stream resolution and downloads need yt-dlp. With pip:

```powershell
python -m pip install --user yt-dlp
```

`pip` installs `yt-dlp.exe` into `%APPDATA%\Python\Python312\Scripts` and warns if
that folder is not on your `PATH` — add it, restart the terminal, then confirm with
`yt-dlp --version` and `ymc doctor`. Winget (`yt-dlp.yt-dlp`) and Scoop
(`scoop install yt-dlp`) work too.

## The GUI opens instead of running my command

Headless mode skips leading global flags, then looks for a known subcommand:

- `ymc -v 80 play <id>` runs headless `play` with volume 80.
- `ymc --volume 80` with no subcommand still opens the GUI.
- `ymc play -v 80` fails with a parse error (exit `2`): "unexpected argument '-v'".
  Put global flags before the subcommand.
- A typo'd command such as `ymc serach` still opens the GUI instead of erroring.

Details: [cli.md](cli.md#global-options).

## Nothing plays / playback is silent

1. Run `ymc doctor` — mpv must resolve and answer `--version`.
2. Check the log tail:

   ```powershell
   ymc logs
   ```

3. Try controlling the session from a terminal — `ymc pause`, `ymc resume`,
   `ymc skip`. These reattach to the running mpv session via
   `player-state.json`; if they fail, no session is running (start one with
   `ymc play <id>` or from the GUI).
4. Still stuck? Note the exact `mpv ->` path from `ymc doctor` and run that exe with
   `--version` yourself; a broken/shim install shows up there first.

## Login problems

| Symptom                                                           | Fix                                                                                                   |
| ----------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| `Not signed in. Run ...` from `ymc whoami`                        | You are logged out. Run `ymc login ...` (see below) or ignore — public playback needs no login.       |
| `Sign in first: ymc login --cookies-file cookies.txt` (`library`) | Login required for library features.                                                                  |
| `You must be signed in to sync playlists.` (`sync`)               | Login required for sync.                                                                              |
| `Use: ymc login --cookies-file <path>`                            | `login` was called without a flag. Pass `--cookies-file <path>` or `--cookies-from-browser <name>`.   |
| `Could not parse cookies from <path>`                             | The file is empty or in an unsupported format. Use a Netscape export or a raw `name=value; ...` line. |
| `Could not read cookies from <browser>...`                        | Close the browser (its cookie database is locked) and retry, or export a cookies file instead.        |
| `unsupported browser '<name>'`                                    | Use one of: chrome, firefox, edge, brave, opera, vivaldi, chromium.                                   |

After `ymc logout` (which deletes `credentials.json`) or when cookies expire, just
log in again. Never share `credentials.json` or a cookies file — see
[configuration.md](configuration.md#security-notes).

## Downloads are disabled

```text
Downloads are disabled. Set downloadsEnabled in config.json, then retry.
```

Downloads are opt-in. Set `"downloadsEnabled": true` in
`%USERPROFILE%\.youtube-music-cli\config.json` (optionally also
`downloadDirectory` and `downloadFormat`), then retry `ymc download`. If a
download still fails, the yt-dlp error text is printed; check `yt-dlp --version`
and your network/region restrictions first.

## Timestamp / config warnings

```text
[warn] timestamps are not ISO-8601; run `ymc config doctor --fix`
[error] volume 150
[error] theme neon
```

Shared JSON files must use ISO-8601 UTC timestamps (the TypeScript app writes the
same files). Repair everything in one go:

```powershell
ymc config doctor --fix
```

`--fix` rewrites legacy timestamps, resets out-of-range volume to `70` and unknown
themes to `dark`, and recreates a default `config.json` if the current one is
unreadable. If your config is customized and just broken, restore the newest backup
instead:

```powershell
ymc config backup --backup-list
ymc config backup --backup-restore config.json.bak.<timestamp>
```

## Web companion problems

- **Port already in use / bind error on startup:** another `ymc` (or app) holds the
  port. Stop it or pick another: `ymc --web-only --port 3001`.
- **`/` returns 404 but `/health` works:** the UI is missing from this build.
  Official release zips embed the web app in `ymc.exe`. From a source checkout,
  build it (`cd web; bun install; bun run build`) or rebuild `ymc` so the embed
  picks up `web\dist`. See [configuration.md](configuration.md#web-companion).
- **`401 web auth required`:** you started the server with `--web-auth` and the
  client sent no/wrong token. Browsers get a sign-in form at `/` (or open
  `http://<host>:<port>/?token=<token>` once to set the session cookie);
  scripts/curl can send `Authorization: Bearer <token>` or `?token=<token>`
  on `/health`, `/audio`, and `/ws`. See
  [configuration.md](configuration.md#auth---web-auth-and-origins).
- **`403 origin not allowed`:** the page origin is not loopback. Open the UI from
  `http://localhost:<port>` / `http://127.0.0.1:<port>`, not from a LAN IP or a
  proxied hostname.
- **Windows Firewall prompt:** allow **Private** networks only. With the default
  `--host 0.0.0.0` anyone on your LAN can reach the companion — prefer
  `--host 127.0.0.1` unless you deliberately want remote access.

## GUI does not start or looks blank

1. Run `ymc doctor` and fix any `[missing]`/`[error]` lines first.
2. Launch from a terminal (`ymc`) and read any error output instead of
   double-clicking, so messages stay visible.
3. If `ymc.exe` was just downloaded, re-verify its hash
   ([windows-install.md](windows-install.md#2-verify-the-download)) — SmartScreen
   warnings on a mismatched/corrupt download mean "download again", not "run anyway".
4. Broken settings? Restore a config backup as shown above, or temporarily rename
   `%USERPROFILE%\.youtube-music-cli\config.json` to test with defaults (your
   favorites/history files stay untouched).

## `ymc update` does not update anything

By design in v0.3.21: `ymc update [--check|--dry-run]` only **reports** the latest
GitHub release (`No files were changed.`). To update, download the new release zip,
verify `SHA256SUMS.txt`, and replace `ymc.exe` — your config directory is preserved.
Step-by-step: [windows-install.md](windows-install.md#update).

## Reporting a bug

Include:

- `ymc --version` and `ymc doctor` output (doctor never prints secrets),
- the failing command and its full error text,
- the last lines of `ymc logs`.

**Never attach** `credentials.json`, a cookies file, or screenshots showing them.
If in doubt, redact cookie values — maintainers will ask if they need more.
