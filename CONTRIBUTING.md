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

Web companion frontend (optional for local GUI/CLI work; output goes to `web/dist`, which is gitignored). Release CI builds this bundle and embeds it in `ymc.exe`:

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

The workspace version lives in one place: `[workspace.package] version` in the
root `Cargo.toml`. Crates use `version.workspace = true`, and
`ymc --version` reads `CARGO_PKG_VERSION`.

Release from a clean, up-to-date `main` with an explicit `X.Y.Z`:

```powershell
powershell -File scripts/release.ps1 -Version 0.3.21
powershell -File scripts/release.ps1 -Version 0.3.21 -DryRun
```

The script:

- Requires a clean tree on `main`, a version greater than the current one, and
  an unused `vX.Y.Z` tag
- Bumps `[workspace.package]`, Scoop/WinGet version strings and download URLs,
  and version pins in `README.md` / `docs/`
- Inserts a `CHANGELOG.md` section grouped from conventional commits since the
  previous tag, then opens the changelog in `$env:EDITOR` (or Notepad)
- Runs `cargo test --workspace` unless `-SkipTests`
- Commits `chore(release): vX.Y.Z`, creates annotated tag `vX.Y.Z`, pushes the
  branch, then pushes the tag

Switches: `-DryRun` (print the plan, change nothing), `-SkipTests`,
`-NoEditor`, `-Yes` (skip the confirm prompt). `-Branch` and `-Remote`
override the defaults `main` / `origin`.

Scoop/WinGet SHA256 values are **not** updated at tag time: the zip hash only
exists after CI publishes `SHA256SUMS.txt`. After the GitHub release appears,
pin that hash in both `packaging/` manifests in a follow-up
`chore(packaging): pin vX.Y.Z release hashes…` commit.

`.github/workflows/release.yml` verifies the tag and `packaging/` manifests,
builds the web companion, tests, runs a full `rune check`, bundles with
`rune bundle --format win-zip`, repacks the exe flat as `ymc-windows-x64.zip`
with `SHA256SUMS.txt`, and creates the GitHub release.
Do not create tags/releases from ordinary feature PRs. If a push fails after
the release commit and tag already exist, `git push` the branch and tag by
hand; do not re-run the script.
