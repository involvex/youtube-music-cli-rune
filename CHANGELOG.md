# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.21] - 2026-12-31

### Features

- **release:** add scripts/release.ps1 and CHANGELOG.md
- **gui:** add playlist manager, real thumbnails, and UI polish

### Bug fixes

- **release:** include replacement count in Cargo
- **release:** print a safe workflow URL after push
- **cli:** skip leading global flags in headless dispatch

### Refactoring

- **workspace:** inherit version from workspace.package

### Documentation

- document the release.ps1 workflow
- complete user documentation for v0.3.20

### Build & Chores

- **packaging:** pin v0.3.20 release hashes in Scoop/WinGet manifests

### Other

- Close v0.3.20 docs-vs-zip gaps for the next patch (#6)

## [0.3.20] - 2026-12-30

### Features

- **app:** GUI parity and polish — settings, stats, radio, icon/tray (#1)
- initial Rust + Rune port of youtube-music-cli
