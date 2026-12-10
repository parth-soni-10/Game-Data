# Changelog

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