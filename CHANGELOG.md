# Changelog

## 2.3.3

- Add an application icon (dark rounded square with the lime clock-ring
  mark), embedded in the exe and shown in the taskbar, Alt-Tab, Explorer and
  shortcuts. Regenerate with `python scripts/gen_icon.py`.

## 2.3.2

- Remove the decorative SIGNAL/INK/PAPER colour swatches from the
  Appearance card.

## 2.3.1

- UI polish from a full visual audit: stats heatmap now sits beside the
  store/goal columns instead of floating in empty space; chart and mini bars
  use the dark accent in the light theme (lime-on-white was washed out);
  empty heatmap cells are visible in the light theme; the Delete button is
  red; the Remove-a-game dialog explains its empty state; the Data card wraps
  its buttons instead of overflowing at small widths; scrollbars are visible
  when content overflows again; friendlier update-check errors.

## 2.3.0

- Add a Library screen that scans this PC for potential games (Steam
  libraries, configured folders, Windows registry installs, common game
  folders, and games detected running now) with a search box, rescan, and a
  per-game tracking switch. Toggling uses the existing mechanisms
  (`steam_ignored`, `game_folders`, manual games, ignored paths/processes).
  `--probe` now also lists scan results. Shortcut: `Ctrl+L`.

## 2.2.0

- Complete sync hardening: DPAPI token encryption, GitHub blob reads for
  files over 1 MB, and a Settings conflict-resolution UI that pauses pushing
  until you choose a version per session.
- Code signing in the release workflow (set `WINDOWS_CERT_PFX` /
  `WINDOWS_CERT_PASSWORD` secrets; the signature is verified after signing).
- SQLite session storage (`sessions.db`) with automatic migration from the
  legacy `sessions.json`, which is kept as a snapshot.
- Steam cover art: background download from the Steam CDN, local cache in
  `covers/`, thumbnails in the session lists.
- Cross-platform groundwork: target-gated Windows crates, macOS LaunchAgent
  and Linux XDG autostart, macOS/Linux notifications and foreground/idle
  detection, a Unix single-instance lock, portable data dirs, and a CI
  compile check on Ubuntu and macOS.
- Freebuff is excluded from detection and any recorded Freebuff sessions are
  tombstoned.
- Fix hover flicker: no widget animations, a static live dot, pixel-snapped
  grid lines, hidden scrollbars, and tray menu updates only on change.
- Add tests for focus/idle gating, export/import, DPAPI file round-trip,
  folder sync, autostart, SQLite migration, and conflict resolution.

## 2.1.0

- Fix tray clicks when the icon is in the Windows overflow area, and wake the
  dashboard from the tray even while the hidden UI is idle.
- Track elevated/protected games by process name.
- Add focus-only and idle-aware tracking.
- Add a Stats card with a 12-week heatmap, store breakdown, daily goal/streak,
  week-over-week delta and copyable summary.
- Add JSON/CSV export, `import.json` import, and daily session backups.
- Add folder sync (`sync_mode: "folder"`, `sync_folder`).
- Encrypt GitHub/cloud tokens with Windows DPAPI at rest.
- Add update checks, checksum verification, and one-click install from GitHub
  Releases.
- Add keyboard shortcuts, an accessibility tree, tracker supervision, log
  rotation, a panic hook, and cleaner shutdown.
- Create a Start Menu shortcut with a GameHours AUMID so notifications are
  attributed to Game Hours (PowerShell AUMID fallback).
- Add per-user install/uninstall scripts, a custom-install path for AUMID, and
  an optional code-signing step in the release workflow.
- Fix Start with Windows state message, period arrows, log clobbering, stale
  midnight caches, Steam cache invalidation, and >1 MB GitHub reads.
- Remove dead code, dedupe detection exclusions, add tests, and turn on
  `-D warnings` in CI.

## 2.0.1

- Fix tray clicks, elevate protected-game matching, and harden sync/data
  integrity. Vendored `tray-icon` with an overflow-click fix.

## 2.0.0

- Initial Rust/egui release of Game Hours.