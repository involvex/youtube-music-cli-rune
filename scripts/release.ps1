# Bump the workspace version, write CHANGELOG.md, commit, tag, and push.
# Tag push triggers .github/workflows/release.yml.
#
# Recovery:
# - Nothing is committed before the confirm prompt. If you abort or a step
#   fails before commit, restore with: git checkout -- .
# - If a push fails after the commit and tag exist, finish manually with
#   git push. Do not re-run this script: the version/tag guards will refuse.
#
# Usage:
#   powershell -File scripts/release.ps1 -Version 0.3.21
#   powershell -File scripts/release.ps1 -Version 0.3.21 -DryRun
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [switch]$DryRun,
    [switch]$SkipTests,
    [switch]$NoEditor,
    [switch]$Yes,
    [string]$Branch = "main",
    [string]$Remote = "origin"
)

# Native git/cargo write progress to stderr. Windows PowerShell 5.1 turns that
# into a terminating error when ErrorActionPreference is Stop, so keep Continue
# and check $LASTEXITCODE after every native command.
$ErrorActionPreference = "Continue"
$root = Split-Path -Parent $PSScriptRoot
$utf8 = New-Object System.Text.UTF8Encoding $false

function Write-Utf8NoBom([string]$Path, [string]$Text) {
    [IO.File]::WriteAllText($Path, $Text, $utf8)
}

function Read-Utf8Text([string]$Path) {
    return [IO.File]::ReadAllText($Path)
}

function Get-NewLine([string]$Text) {
    if ($Text -match "`r`n") { return "`r`n" }
    return "`n"
}

function Invoke-Git {
    $output = & git @args 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE -ne 0) {
        $detail = ($output | Out-String).Trim()
        throw "git $($args -join ' ') failed with exit $LASTEXITCODE`n$detail"
    }
    return $output
}

function Invoke-GitAllowFail {
    $output = & git @args 2>&1 | ForEach-Object { "$_" }
    return @{
        Code = $LASTEXITCODE
        Output = $output
    }
}

function Get-WorkspacePackageVersion([string]$CargoTomlPath) {
    $lines = [IO.File]::ReadAllLines($CargoTomlPath)
    $inSection = $false
    $found = New-Object System.Collections.Generic.List[string]
    foreach ($line in $lines) {
        if ($line -match '^\[') {
            $inSection = ($line -eq '[workspace.package]')
            continue
        }
        if ($inSection -and $line -match '^version\s*=\s*"([^"]+)"') {
            $found.Add($Matches[1]) | Out-Null
        }
    }
    if ($found.Count -ne 1) {
        throw "expected exactly one version in [workspace.package] of Cargo.toml, found $($found.Count)"
    }
    return $found[0]
}

function Set-WorkspacePackageVersion([string]$CargoTomlPath, [string]$NewVersion) {
    $raw = Read-Utf8Text $CargoTomlPath
    $nl = Get-NewLine $raw
    $lines = $raw -split "`r?`n"
    $inSection = $false
    $replaced = 0
    for ($i = 0; $i -lt $lines.Length; $i++) {
        $line = $lines[$i]
        if ($line -match '^\[') {
            $inSection = ($line -eq '[workspace.package]')
            continue
        }
        if ($inSection -and $line -match '^version\s*=\s*"[^"]+"') {
            $lines[$i] = 'version = "' + $NewVersion + '"'
            $replaced++
        }
    }
    if ($replaced -ne 1) {
        throw "failed to replace [workspace.package] version in Cargo.toml (replaced $replaced)"
    }
    $text = [string]::Join($nl, $lines)
    if (-not $text.EndsWith($nl)) { $text += $nl }
    Write-Utf8NoBom $CargoTomlPath $text
}

function Get-RemoteWebUrl([string]$RemoteName) {
    $url = (Invoke-Git remote get-url $RemoteName | Select-Object -First 1)
    if ($url -match '^git@([^:]+):(.+?)(?:\.git)?$') {
        return "https://$($Matches[1])/$($Matches[2])"
    }
    if ($url -match '^https?://') {
        $url = $url -replace '^https?://[^/]*@', 'https://'
        $url = $url -replace '\.git$', ''
        return $url
    }
    return $null
}

function Get-ChangelogSubjects([string]$PrevTag) {
    $raw = Invoke-Git log "$PrevTag..HEAD" --no-merges --format='%s'
    if ($null -eq $raw) { return @() }
    if ($raw -is [string]) { return @($raw) }
    return @($raw)
}

function New-ChangelogSection([string]$NewVersion, [string[]]$Subjects) {
    $groups = [ordered]@{
        Features = New-Object System.Collections.Generic.List[string]
        'Bug fixes' = New-Object System.Collections.Generic.List[string]
        Performance = New-Object System.Collections.Generic.List[string]
        Refactoring = New-Object System.Collections.Generic.List[string]
        Documentation = New-Object System.Collections.Generic.List[string]
        Tests = New-Object System.Collections.Generic.List[string]
        'Build & Chores' = New-Object System.Collections.Generic.List[string]
        Other = New-Object System.Collections.Generic.List[string]
    }
    $typeToGroup = @{
        feat = 'Features'
        fix = 'Bug fixes'
        perf = 'Performance'
        refactor = 'Refactoring'
        docs = 'Documentation'
        test = 'Tests'
        build = 'Build & Chores'
        ci = 'Build & Chores'
        chore = 'Build & Chores'
    }

    foreach ($subject in $Subjects) {
        if ([string]::IsNullOrWhiteSpace($subject)) { continue }
        $entry = $subject.Trim()
        $groupName = 'Other'
        if ($entry -match '^(?<type>feat|fix|perf|refactor|docs|test|build|ci|chore)(?:\((?<scope>[^)]+)\))?!?:\s+(?<rest>.+)$') {
            $groupName = $typeToGroup[$Matches['type']]
            if ($Matches['scope']) {
                $entry = '**' + $Matches['scope'] + ':** ' + $Matches['rest']
            } else {
                $entry = $Matches['rest']
            }
        }
        $groups[$groupName].Add('- ' + $entry) | Out-Null
    }

    $date = Get-Date -Format 'yyyy-MM-dd'
    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add("## [$NewVersion] - $date") | Out-Null
    foreach ($name in $groups.Keys) {
        if ($groups[$name].Count -eq 0) { continue }
        $lines.Add('') | Out-Null
        $lines.Add("### $name") | Out-Null
        $lines.Add('') | Out-Null
        foreach ($item in $groups[$name]) {
            $lines.Add($item) | Out-Null
        }
    }
    return [string]::Join("`n", $lines)
}

function Set-ChangelogSection([string]$Path, [string]$Section) {
    $header = "# Changelog`n`nAll notable changes to this project are documented in this file.`n`nThe format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),`nand this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).`n`n## [Unreleased]`n"
    if (-not (Test-Path $Path)) {
        Write-Utf8NoBom $Path ($header + "`n" + $Section + "`n")
        return
    }

    $raw = Read-Utf8Text $Path
    $nl = Get-NewLine $raw
    $normalized = $raw -replace "`r`n", "`n"
    if ($normalized -notmatch '(?m)^## \[Unreleased\]\s*$') {
        if ($normalized -match '(?m)^# Changelog\s*$') {
            $normalized = $normalized -replace '(?m)^# Changelog\s*$', "# Changelog`n`n## [Unreleased]"
        } else {
            $normalized = "## [Unreleased]`n`n" + $normalized
        }
    }

    $unreleased = [regex]::Match($normalized, '(?m)^## \[Unreleased\]\s*$')
    if (-not $unreleased.Success) {
        throw "CHANGELOG.md is missing a ## [Unreleased] heading"
    }
    $after = $unreleased.Index + $unreleased.Length
    $rest = $normalized.Substring($after)
    $next = [regex]::Match($rest, '(?m)^## ')
    $before = $normalized.Substring(0, $after).TrimEnd() + "`n`n"
    if ($next.Success) {
        $tail = $rest.Substring($next.Index)
        $normalized = $before + $Section + "`n`n" + $tail.TrimStart()
    } else {
        $normalized = $before + $Section + "`n"
    }
    if ($nl -eq "`r`n") {
        $normalized = $normalized -replace "`n", "`r`n"
    }
    if (-not $normalized.EndsWith($nl)) { $normalized += $nl }
    Write-Utf8NoBom $Path $normalized
}

function Update-DocsVersion([string]$OldVersion, [string]$NewVersion) {
    $files = @(
        "README.md",
        "docs\cli.md",
        "docs\configuration.md",
        "docs\troubleshooting.md",
        "docs\windows-install.md"
    )
    foreach ($relative in $files) {
        $path = Join-Path $root $relative
        if (-not (Test-Path $path)) { throw "missing $path" }
        $raw = Read-Utf8Text $path
        $nl = Get-NewLine $raw
        $next = $raw.Replace("v$OldVersion", "v$NewVersion").Replace($OldVersion, $NewVersion)
        if ($next -eq $raw) { throw "$relative did not contain version $OldVersion" }
        if ($nl -eq "`r`n") { $next = $next -replace "(?<!`r)`n", "`r`n" }
        Write-Utf8NoBom $path $next
    }
}

function Update-PackagingVersion([string]$OldVersion, [string]$NewVersion) {
    $scoopPath = Join-Path $root "packaging\scoop\ymc.json"
    $wingetPath = Join-Path $root "packaging\winget\involvex.youtube-music-cli-rune.yaml"
    if (-not (Test-Path $scoopPath)) { throw "missing $scoopPath" }
    if (-not (Test-Path $wingetPath)) { throw "missing $wingetPath" }

    $scoop = Read-Utf8Text $scoopPath
    $scoopNl = Get-NewLine $scoop
    $scoopNext = $scoop.Replace('"version": "' + $OldVersion + '"', '"version": "' + $NewVersion + '"')
    $scoopNext = $scoopNext.Replace("download/v$OldVersion/", "download/v$NewVersion/")
    if ($scoopNext -eq $scoop) { throw "Scoop manifest did not contain version $OldVersion" }
    if ($scoopNext -notmatch ('"version": "' + [regex]::Escape($NewVersion) + '"')) {
        throw "Scoop manifest version was not updated"
    }
    if ($scoopNl -eq "`r`n") { $scoopNext = $scoopNext -replace "(?<!`r)`n", "`r`n" }
    Write-Utf8NoBom $scoopPath $scoopNext

    $winget = Read-Utf8Text $wingetPath
    $wingetNl = Get-NewLine $winget
    $wingetNext = $winget.Replace("PackageVersion: $OldVersion", "PackageVersion: $NewVersion")
    $wingetNext = $wingetNext.Replace("download/v$OldVersion/", "download/v$NewVersion/")
    if ($wingetNext -eq $winget) { throw "WinGet manifest did not contain version $OldVersion" }
    if ($wingetNext -notmatch ('PackageVersion: ' + [regex]::Escape($NewVersion))) {
        throw "WinGet manifest version was not updated"
    }
    if ($wingetNl -eq "`r`n") { $wingetNext = $wingetNext -replace "(?<!`r)`n", "`r`n" }
    Write-Utf8NoBom $wingetPath $wingetNext
}

function Open-ChangelogEditor([string]$Path) {
    $editor = $env:EDITOR
    if ([string]::IsNullOrWhiteSpace($editor)) { $editor = "notepad" }
    Write-Host "Opening $Path in $editor"
    & $editor $Path
    if ($null -ne $LASTEXITCODE -and $LASTEXITCODE -ne 0) {
        throw "editor $editor exited with $LASTEXITCODE"
    }
}

# --- preflight (no edits) ---

Set-Location $root
$gitDir = Invoke-GitAllowFail rev-parse --is-inside-work-tree
if ($gitDir.Code -ne 0 -or ($gitDir.Output | Select-Object -First 1) -ne "true") {
    throw "not inside a git work tree"
}

if ($Version -notmatch '^\d+\.\d+\.\d+$') {
    throw "Version must be plain X.Y.Z (got '$Version')"
}

$porcelain = Invoke-Git status --porcelain
if ($porcelain) {
    throw "working tree is dirty; commit or stash changes before releasing"
}

$currentBranch = (Invoke-Git rev-parse --abbrev-ref HEAD | Select-Object -First 1)
if ($currentBranch -ne $Branch) {
    throw "current branch is '$currentBranch'; expected '$Branch'"
}

Invoke-Git fetch $Remote $Branch | Out-Null
$head = (Invoke-Git rev-parse HEAD | Select-Object -First 1)
$remoteHead = (Invoke-Git rev-parse "refs/remotes/$Remote/$Branch" | Select-Object -First 1)
if ($head -ne $remoteHead) {
    throw "HEAD ($head) is not up to date with $Remote/$Branch ($remoteHead)"
}

$cargoToml = Join-Path $root "Cargo.toml"
$currentVersion = Get-WorkspacePackageVersion $cargoToml
try {
    $currentParsed = [version]$currentVersion
    $newParsed = [version]$Version
} catch {
    throw "could not parse versions '$currentVersion' and '$Version' as X.Y.Z"
}
if ($newParsed -le $currentParsed) {
    throw "Version $Version must be strictly greater than current $currentVersion"
}

$tagName = "v$Version"
$localTag = Invoke-GitAllowFail rev-parse -q --verify "refs/tags/$tagName"
if ($localTag.Code -eq 0) {
    throw "tag $tagName already exists locally"
}
$remoteTag = Invoke-Git ls-remote --tags $Remote "refs/tags/$tagName"
if ($remoteTag) {
    throw "tag $tagName already exists on $Remote"
}

$prevTag = (Invoke-Git describe --tags --abbrev=0 | Select-Object -First 1)
if (-not $prevTag) {
    throw "no previous tag found"
}

$subjects = Get-ChangelogSubjects $prevTag
$nonEmpty = @($subjects | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
if ($nonEmpty.Count -lt 1) {
    throw "nothing to release: no non-merge commits in $prevTag..HEAD"
}

if (-not $DryRun) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "cargo is required on PATH to refresh Cargo.lock"
    }
}

$section = New-ChangelogSection $Version $nonEmpty
$commitMessage = "chore(release): $tagName"

Write-Host "Current version: $currentVersion"
Write-Host "New version:     $Version"
Write-Host "Previous tag:    $prevTag"
Write-Host "Release tag:     $tagName"
Write-Host "Commit:          $commitMessage"
Write-Host "Push:            $Remote $Branch then $Remote $tagName"
Write-Host ""
Write-Host "Planned edits:"
Write-Host "  Cargo.toml [workspace.package] version $currentVersion -> $Version"
Write-Host "  packaging/scoop/ymc.json version + download URL"
Write-Host "  packaging/winget/involvex.youtube-music-cli-rune.yaml PackageVersion + InstallerUrl"
Write-Host "  CHANGELOG.md insert section for $Version"
Write-Host "  README.md and docs version pins $currentVersion -> $Version"
Write-Host "  Cargo.lock refreshed by cargo"
Write-Host "  packaging SHA256 hashes stay unchanged (pin after the GitHub release publishes)"
Write-Host ""
Write-Host $section
Write-Host ""

if ($DryRun) {
    Write-Host "Dry run: no files changed."
    exit 0
}

# --- edits ---

Set-WorkspacePackageVersion $cargoToml $Version
Update-PackagingVersion $currentVersion $Version
Update-DocsVersion $currentVersion $Version
Set-ChangelogSection (Join-Path $root "CHANGELOG.md") $section

if ($SkipTests) {
    Write-Host "Refreshing Cargo.lock with cargo metadata"
    & cargo metadata --format-version 1 | Out-Null
    if ($LASTEXITCODE -ne 0) {
        Write-Host "cargo metadata failed. Restore with: git checkout -- ."
        exit 1
    }
} else {
    Write-Host "Running cargo test --workspace"
    & cargo test --workspace
    if ($LASTEXITCODE -ne 0) {
        Write-Host "cargo test --workspace failed. Restore with: git checkout -- ."
        exit 1
    }
}

$lockedVersion = Get-WorkspacePackageVersion $cargoToml
if ($lockedVersion -ne $Version) {
    throw "Cargo.toml version is $lockedVersion after bump; expected $Version"
}

if (-not $NoEditor) {
    Open-ChangelogEditor (Join-Path $root "CHANGELOG.md")
}

Write-Host ""
Invoke-Git diff --stat
Write-Host ""

if (-not $Yes) {
    $answer = Read-Host "Release $tagName? [y/N]"
    if ($answer -notmatch '^[Yy]$') {
        Write-Host "Aborted before commit. Restore with: git checkout -- ."
        exit 1
    }
}

$paths = @(
    "Cargo.toml",
    "Cargo.lock",
    "CHANGELOG.md",
    "README.md",
    "docs/cli.md",
    "docs/configuration.md",
    "docs/troubleshooting.md",
    "docs/windows-install.md",
    "packaging/scoop/ymc.json",
    "packaging/winget/involvex.youtube-music-cli-rune.yaml"
)
Invoke-Git add -- $paths | Out-Null
$staged = Invoke-Git diff --cached --name-only
if (-not $staged) {
    throw "nothing staged for the release commit"
}
Invoke-Git commit -m $commitMessage | Out-Null
Invoke-Git tag -a $tagName -m $tagName | Out-Null

Invoke-Git push $Remote $Branch | Out-Null
Invoke-Git push $Remote $tagName | Out-Null

$web = Get-RemoteWebUrl $Remote
Write-Host ""
Write-Host "Pushed $Branch and $tagName."
if ($web) {
    Write-Host "Release workflow: $web/actions"
} else {
    Write-Host "Release workflow: tag push to $Remote ($tagName)"
}
Write-Host ""
Write-Host "WARNING: Scoop/WinGet SHA256 hashes were left unchanged."
Write-Host "After $tagName publishes SHA256SUMS.txt, pin the hash in both packaging manifests"
Write-Host "in a follow-up commit, for example:"
Write-Host "  chore(packaging): pin $tagName release hashes in Scoop/WinGet manifests"
