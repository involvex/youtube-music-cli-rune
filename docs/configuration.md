# Configuration, login, and the web companion

## Data directory

All state lives in one folder, shared with the TypeScript
[youtube-music-cli](https://github.com/involvex/youtube-music-cli):

```text
%USERPROFILE%\.youtube-music-cli\
```

(on non-Windows builds: `~/.youtube-music-cli`.) Treat this folder like your
browser profile: it contains your library data and your sign-in cookie.

| File / folder          | Contents                                                 |
| ---------------------- | -------------------------------------------------------- |
| `config.json`          | Settings and local playlists (see below)                 |
| `credentials.json`     | Cookie sign-in (see [Cookie login](#cookie-login))       |
| `player-state.json`    | Current playback session (queue, position, mpv IPC path) |
| `favorites.json`       | Favorited tracks                                         |
| `history.json`         | Play history entries with ISO-8601 UTC timestamps        |
| `downloads-index.json` | Index of downloaded files                                |
| `downloads\`           | Default download folder (`downloadDirectory` config key) |
| `queue-snapshots.json` | Named queue snapshots (`ymc queue snapshot ...`)         |
| `radio-history.json`   | Recently played radio stations                           |
| `sleep.json`           | Sleep-timer deadline (`ymc sleep <minutes>`)             |
| `album-art\`           | Cached artwork                                           |
| `logs\ymc.log`         | Activity log (rotates at ~1 MB, 5 generations)           |
| `log-path.json`        | Custom log path override (`ymc logs --set-path`)         |
| `plugins-state.json`   | Plugin enable/disable state                              |
| `recap-<year>.html`    | Yearly recap pages (`ymc recap`)                         |
| `config.json.bak.<ts>` | Automatic `config.json` backups (keep 5)                 |

Unknown JSON fields are preserved, so files written by the TypeScript app (or
future versions) round-trip safely. Timestamps must be ISO-8601 UTC
(`2026-07-26T03:52:45.931Z`); `ymc config doctor --fix` repairs leftovers.

## `config.json`

Created on first save (by the GUI, a `--fix` doctor run, or any command that
writes settings). Keys (camelCase, with defaults):

| Key                                       | Default                  | Meaning                                                                                          |
| ----------------------------------------- | ------------------------ | ------------------------------------------------------------------------------------------------ |
| `theme`                                   | `"dark"`                 | Theme name — valid values listed below                                                           |
| `volume`                                  | `70`                     | Playback volume `0`–`100`                                                                        |
| `playlists`                               | `[]`                     | Local playlists (also imports/smart playlists land here)                                         |
| `history`, `searchHistory`                | `[]`                     | Recent history/search strings                                                                    |
| `repeat`                                  | `"off"`                  | `off`, `all`, `one`                                                                              |
| `shuffle`                                 | `false`                  | Shuffle on                                                                                       |
| `streamQuality`                           | `"high"`                 | `low`, `medium`, or `high` — yt-dlp audio format for playback and downloads                      |
| `audioNormalization`                      | `false`                  | mpv loudness normalization                                                                       |
| `gaplessPlayback`                         | `true`                   | Gapless transitions                                                                              |
| `crossfadeDuration`, `volumeFadeDuration` | `0.0`                    | Fade lengths in seconds                                                                          |
| `equalizerPreset`                         | `"flat"`                 | `flat`, `bass_boost`, `bright`, `vocal`, or `warm` (legacy `bass`/`treble`/`custom` still apply) |
| `notifications`                           | `false`                  | Desktop notifications                                                                            |
| `discordRichPresence`                     | `false`                  | Discord presence integration                                                                     |
| `proxy`                                   | —                        | Proxy URL for network calls                                                                      |
| `cookiesFile`                             | —                        | Default cookies file for downloads                                                               |
| `cookiesFromBrowser`                      | —                        | Default browser for download cookies (e.g. `"chrome"`)                                           |
| `downloadsEnabled`                        | `false`                  | **Must be `true` before `ymc download` works**                                                   |
| `downloadDirectory`                       | `<config dir>\downloads` | Where downloads are written                                                                      |
| `downloadFormat`                          | `"mp3"`                  | `mp3`, `flac`, `ogg`, or `m4a`                                                                   |
| `preferLocalPlayback`                     | `true`                   | Play downloaded files locally when available                                                     |
| `mpvExtraArgs`                            | —                        | Extra arguments passed to mpv                                                                    |
| `mpvPath`                                 | —                        | Explicit mpv executable (searched first — see below)                                             |
| `subtitlesEnabled`                        | `false`                  | Show subtitles                                                                                   |
| `llmEnabled`                              | `false`                  | Enable LLM features                                                                              |

Valid `theme` values: `dark`, `light`, `midnight`, `matrix`, `dracula`,
`nord`, `solarized`, `catppuccin`, `custom`. `ymc config doctor --fix` resets
an unknown theme to `dark` and an out-of-range volume to `70`.

Minimal example:

```json
{
  "theme": "dark",
  "volume": 70,
  "mpvPath": "C:\\Users\\you\\scoop\\apps\\mpv-git\\current\\mpv.exe",
  "downloadsEnabled": true
}
```

### Chat / LLM settings

`ymc chat` reads a nested `llm` object from `config.json` (the same shape the
TypeScript app writes): `llm.apiKey`, `llm.endpoint`, `llm.baseUrl`,
`llm.model`, `llm.provider` (`openai` default, `gemini` supported). Flat
fallbacks `llmApiKey` / `openaiApiKey`, `llmBaseUrl`, and `llmProvider` are
also recognized. Without an API key, `chat` does not call a model — it
generates a local playlist from search results instead and saves it as an
`ai-<n>` playlist.

### Where `mpv` is searched

`ymc` resolves the mpv executable in this order (`ymc doctor` prints the
winner):

1. `mpvPath` in `config.json`
2. `PATH` (`mpv.exe`, `mpv.com`, `mpv`, `mpv.cmd`)
3. Scoop — `$SCOOP` or `%USERPROFILE%\scoop`: `apps\mpv*\current\` (including
   the `mpv-git` package) and `shims\`
4. `where.exe mpv`
5. WinGet Links (`%LOCALAPPDATA%\Microsoft\WinGet\Links\mpv.exe`)

`.cmd` shims are launched through `cmd /C` automatically.

## Cookie login

Sign-in is cookie-based only (no password or TV OAuth). Login unlocks
`ymc library`, playlist `sync`, and personalized results. You do **not** need
an account to search, play public tracks, use the GUI, or run downloads of
public content.

### Option A — cookies file

Export your YouTube cookies in either format, then:

```powershell
ymc login --cookies-file cookies.txt
ymc whoami
```

Accepted formats:

- **Netscape `cookies.txt`** (tab-separated, 7+ columns) — what browser
  "export cookies" extensions produce, e.g. a line like
  `.youtube.com<TAB>TRUE<TAB>/<TAB>TRUE<TAB>0<TAB>SID<TAB><value>`.
- **Raw cookie header string** — a single `name=value; name=value` line as
  copied from your browser's network tools.

### Option B — read cookies from your browser

```powershell
ymc login --cookies-from-browser chrome
```

Supported browsers: `chrome`, `firefox`, `edge`, `brave`, `opera`, `vivaldi`,
`chromium`. Extraction goes through yt-dlp first; on Windows, Chromium
browsers additionally fall back to reading the browser's local cookie store
(DPAPI-decrypted) directly. **Close the browser first** if it reports a
locked database.

### What gets stored

`credentials.json` is written atomically with this shape (values shown as
placeholders — never commit or share a real one):

```json
{
  "schemaVersion": 1,
  "method": "cookie",
  "cookie": "<your cookie header string>",
  "signedInAt": "2026-01-01T00:00:00.000Z",
  "accountName": "<your account name, optional>"
}
```

`ymc logout` deletes the file. `ymc whoami` prints the account name (when
resolvable) and sign-in time.

### Security notes

- `credentials.json` is **plaintext** and equivalent to a session password for
  your Google account. Anyone with this file can act as you.
- Never commit the config directory, paste cookies into issues/PRs, or show
  them in screenshots. The docs and examples in this repo deliberately use
  placeholders only.
- If a cookies file may have leaked, sign out globally: change your Google
  password / revoke sessions in your Google Account, then `ymc logout` and
  log in again with fresh cookies.

## Web companion

The web companion serves the React web app (`web/`) and a WebSocket remote
protocol on the same port.

### Starting it

```powershell
ymc --web-only                                  # server only (headless)
ymc --web-only --port 3000                      # default port is 3000
ymc --web                                       # GUI + server side by side
ymc --web-only --host 127.0.0.1 --port 3100     # this machine only
ymc --web-only --web-auth <token>               # require a bearer token (see below)
```

Defaults: host `0.0.0.0`, port `3000`. On start it prints
`Web companion listening on http://<host>:<port>`.

Endpoints:

- `GET /health` → `ok` (auth-guarded when `--web-auth` is set)
- `GET /ws` → WebSocket; sends `{"type":"event","event":"connected"}` then
  `state-update` payloads (current track, queue, volume, progress, …) about
  once per second, and accepts `command`, `search-request`,
  `favorites-request`, radio, config, and import messages.
- `GET /audio?id=<videoId>` → yt-dlp-resolved audio proxy for the web player
  (auth-guarded when `--web-auth` is set; `v=` and the older `videoId=` alias
  are also accepted).
- Everything else → the web UI. A local `web\dist` (current working directory
  or next to `ymc.exe`) is served when present; otherwise the UI embedded in
  `ymc.exe` is used. Release builds embed the production `web/` bundle, so `/`
  works from any working directory. Contributors can rebuild with:

```powershell
cd web
bun install
bun run build
cd ..
ymc --web-only
```

### Auth (`--web-auth`) and origins

With `--web-auth <token>`, every endpoint — the bundled UI, `/health`,
`/audio`, and the `/ws` WebSocket — requires that token. A token is accepted
from any of these sources:

| Source                                               | Used by                                             |
| ---------------------------------------------------- | --------------------------------------------------- |
| `Authorization: Bearer <token>` header               | API/script clients (also on `/health` and `/audio`) |
| `?token=<token>` query parameter                     | Browser sign-in links, `<audio>` playback, curl     |
| `ymc-token.<base64url(token)>` WebSocket subprotocol | Bundled browser UI (browsers cannot set headers)    |
| `ymc_web_token` cookie                               | Browser session after a `?token=` visit or login    |

| Situation                                                   | Result                                 |
| ----------------------------------------------------------- | -------------------------------------- |
| No/wrong token on `/health`, `/audio`, `/ws`, or UI assets  | `401 web auth required`                |
| Browser navigation to a page without a token                | `401` with a sign-in form (login page) |
| Correct token via any source above                          | Request proceeds; WebSocket connects   |
| Origin is not localhost-family (valid token, `/ws` upgrade) | `403 origin not allowed`               |

Browser flow: open `http://<host>:<port>/?token=<token>` once (or use the
login page served at `/` when no token is present). The server sets an
`HttpOnly`, `SameSite=Strict` session cookie (12 h), the web app captures
the token from the URL into `sessionStorage`, strips it from the address
bar, and then offers it on the WebSocket handshake as the
`ymc-token.<base64url>` subprotocol and on `/audio` requests as `?token=`.
A `#token=<token>` fragment link works the same way client-side; the server
never sees fragments. The server keeps no access log, so tokens in query
strings or subprotocols are not written to server logs — still prefer the
subprotocol/cookie paths and treat the token like a password.

Only loopback origins are accepted on the WebSocket upgrade
(`http://localhost:*`, `http://127.0.0.1:*`, `http://[::1]:*`, or the same
host as the `Host` header); CORS follows the same rule, and CORS preflight
(`OPTIONS`) requests are exempt from the token check. Without `--web-auth`,
all endpoints stay open exactly as before — prefer `--host 127.0.0.1` when
only you should reach the UI.

### Network warnings

- The default bind `0.0.0.0` makes the companion reachable from your whole
  local network (and, with port forwarding/VPNs, potentially beyond). Anyone
  who can reach it can control playback, change volume/theme, toggle
  favorites, and import playlists. On shared networks always use
  `--host 127.0.0.1`, and add `--web-auth` if other devices must connect.
- Windows Firewall may prompt the first time `ymc.exe` listens on a network
  interface; only allow **Private** networks, never Public.
- The `/audio` proxy only serves validated YouTube video IDs and only
  follows stream URLs on Google video/content hosts; it refuses loopback
  targets. It is not a general-purpose proxy.
