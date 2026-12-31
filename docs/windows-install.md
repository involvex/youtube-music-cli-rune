# Windows installation

This page covers downloading, verifying, installing, updating, and removing
**YouTube Music CLI (Rune)** — `ymc` — on Windows 10/11. The current release is
**v0.3.20**.

You need two runtime dependencies before playback or downloads work:

- [`mpv`](https://mpv.io) — audio playback
- [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) — stream resolution and downloads

Everything else (GUI, CLI, history) is self-contained in a single `ymc.exe`.

## 1. Download

From the [v0.3.20 release page](https://github.com/involvex/youtube-music-cli-rune/releases/tag/v0.3.20)
download both assets:

- `ymc-windows-x64.zip` — the app (a single `ymc.exe`)
- `SHA256SUMS.txt` — the checksum of that zip

Or with PowerShell:

```powershell
$dir = "$env:USERPROFILE\Downloads\ymc-0.3.20"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Invoke-WebRequest "https://github.com/involvex/youtube-music-cli-rune/releases/download/v0.3.20/ymc-windows-x64.zip" -OutFile "$dir\ymc-windows-x64.zip"
Invoke-WebRequest "https://github.com/involvex/youtube-music-cli-rune/releases/download/v0.3.20/SHA256SUMS.txt" -OutFile "$dir\SHA256SUMS.txt"
```

## 2. Verify the download

Compare the zip's SHA-256 hash with `SHA256SUMS.txt`:

```powershell
(Get-FileHash "$dir\ymc-windows-x64.zip" -Algorithm SHA256).Hash.ToLower()
Get-Content "$dir\SHA256SUMS.txt"
```

For v0.3.20 the expected line is:

```text
ffa641a3d6cf8066dd07ca2e2e1045287aeaf30362d10b50f34425749e0ff025  ymc-windows-x64.zip
```

If the hashes differ, delete the zip and download it again — do not run an
`ymc.exe` whose hash does not match. (The Scoop and WinGet manifests in
`packaging/` pin this same hash.)

## 3. Extract and run

The zip contains one flat file, `ymc.exe`. Extract it anywhere, e.g.:

```powershell
Expand-Archive "$dir\ymc-windows-x64.zip" -DestinationPath "$env:USERPROFILE\Apps\ymc" -Force
& "$env:USERPROFILE\Apps\ymc\ymc.exe" --version   # ymc 0.3.20
```

- Double-click `ymc.exe` (or a shortcut to it) — with no arguments it opens the GUI.
- To use the CLI from any terminal, add the folder to your user `PATH`:

```powershell
$ymcDir = "$env:USERPROFILE\Apps\ymc"
[Environment]::SetEnvironmentVariable("PATH", "$ymcDir;" + [Environment]::GetEnvironmentVariable("PATH", "User"), "User")
```

Open a new terminal afterwards so the updated `PATH` takes effect.

## 4. Install `mpv` and `yt-dlp`

Pick one way per tool. Restart your terminal after installing so `PATH` changes apply.

### mpv

```powershell
winget install --id mpv-player.mpv-CI.MSVC --source winget   # official CI build
# or: scoop install mpv        (Scoop package mpv-git works too)
```

If `mpv` is not on `PATH`, point `ymc` at it directly. `mpvPath` is the first
location `ymc` searches (then `PATH`, Scoop apps/shims including `mpv-git`,
`where.exe`, and WinGet Links):

```json
{
  "mpvPath": "C:\\Users\\you\\scoop\\apps\\mpv-git\\current\\mpv.exe"
}
```

### yt-dlp

```powershell
python -m pip install --user yt-dlp   # provides yt-dlp.exe in the Python Scripts folder
# or: winget install yt-dlp.yt-dlp
# or: scoop install yt-dlp
```

Make sure the folder that receives `yt-dlp.exe` is on your user `PATH`
(`pip` prints a hint if it is not).

## 5. First-run check

```powershell
ymc doctor
```

A healthy setup looks like this (paths will differ):

```text
[ok] mpv -> C:\Users\you\AppData\Local\Microsoft\WinGet\Packages\mpv-player.mpv-CI.MSVC_...\mpv.exe
[ok] yt-dlp
config dir: C:\Users\you\.youtube-music-cli
[ok] config.json
[info] not signed in
downloads indexed: 0
```

`ymc doctor` exits `0` when everything is fine and `1` when something is
missing (see [troubleshooting.md](troubleshooting.md)). It also creates the
config directory `%USERPROFILE%\.youtube-music-cli` if needed.

## Package managers (Scoop / WinGet)

Manifests for v0.3.20 are in [`packaging/`](../packaging/) in this repo
(`packaging/scoop/ymc.json`, `packaging/winget/involvex.youtube-music-cli-rune.yaml`).
Both install the same `ymc-windows-x64.zip` and declare `mpv` + `yt-dlp` as
dependencies, so you still need section 4 taken care of. The manifests point at
the GitHub release assets; publish/submission state can lag the repo manifest.

## Update

`ymc update` only **reports** — it never modifies files:

```powershell
ymc update --check     # prints the latest upstream release tag
```

To update:

1. Download the new `ymc-windows-x64.zip` + `SHA256SUMS.txt` and verify the hash
   (sections 1–2).
2. Replace the old `ymc.exe` with the extracted one.
3. Your data in `%USERPROFILE%\.youtube-music-cli` is untouched by updates.

## Uninstall

1. Delete the folder containing `ymc.exe` (and remove it from `PATH` if you
   added it). With Scoop/WinGet, use `scoop uninstall ymc` /
   `winget uninstall involvex.youtube-music-cli-rune` instead.
2. Optionally delete your data and settings:

```powershell
Remove-Item -Recurse -Force "$env:USERPROFILE\.youtube-music-cli"
```

Keep that folder if you want to return later or share data with the
TypeScript app — both apps use it.
