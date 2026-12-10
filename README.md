# Game Hours

A lightweight native Windows tray app that works out how long you played, without
any start/stop buttons. Every few seconds it looks at running processes and
starts a session when a game appears; when the process is gone, the session ends
at the last sighting. Sessions are stored in a local `sessions.json`.

No account, social feed, store search, Python runtime, database, webview or cloud
connection is required.

## Build

```powershell
cargo build --release
.\target\release\gamehours.exe
```

The release profile uses `opt-level = "s"`, LTO, one codegen unit, stripped
symbols and `panic = "abort"`. The result is one small `gamehours.exe`.

`gamehours.exe` is a portable **runner**, not an installer. There is no setup
step, no service and no admin prompt: double-click it and it runs. It keeps its
data next to the exe when that folder is writable, otherwise in
`%APPDATA%\GameHours`. The only system change it can make is the optional
"Start with Windows" entry under `HKCU\...\CurrentVersion\Run`.

> **Vendored dependency:** `vendor/tray-icon` is tray-icon 0.20.1 with a small
> Windows patch. Upstream drops all tray click events when `Shell_NotifyIconGetRect`
> does not return `S_OK` (common for icons kept in the notification-area
> overflow), which made the tray icon unresponsive. The patch still delivers the
> click and falls back to the cursor position.

## What it does

- **Tray-first:** starts hidden in the tray by default, closes/minimizes to the
  tray, and opens the dashboard on a left click (or double-click). Right-click
  the icon for the menu; Quit is in the tray menu.
- **Local dashboard:** open it from the tray's **Open dashboard** item, by
  double-clicking the tray icon, or by launching the app again. It re-reads
  `sessions.json` and `games.json` from disk every time it opens, and the
  **Refresh** button reloads them while it is open. Weekly/monthly/yearly charts,
  time totals, session history and a live "currently playing" card. It works
  offline.
- **Detection:**
  - Steam libraries from `steamapps/libraryfolders.vdf` and app manifests.
  - Configured non-Steam game folders.
  - Manual process tracking via **Add a game…**.
  - Universal detection for Epic, GOG, Game Pass, emulators, repacks and cracked
    copies using window/fullscreen state, engine DLLs, game files, paths and
    version metadata.
  - Optional aggressive fallback records any visible, non-denylisted windowed
    app, catching small 2D and unknown games. False positives are removed from
    the tray and remembered.
- **Store/operator switches:** exclude Steam, Epic, GOG, Xbox, etc. Disabled
  stores are not tracked and are omitted from charts.
- **Sessions:** 5-second polling by default, 60-second grace for relaunches,
  crash recovery via `active_sessions.json`, and end time taken from the last
  sighting.
- **Optional sync:** `local` by default (no network worker is started). Set
  `sync_mode` to `github` or `cloud` only if you want it.
- **Settings:** start with Windows, start minimized, notifications, universal
  detection, Steam scan, aggressive detection, store switches, open the data
  folder, and Dark/Light/System theme.
- **Single instance:** launching the exe again focuses the existing dashboard
  instead of starting a second tracker.

## Local files

Data lives next to the executable when that folder is writable, otherwise in
`%APPDATA%\GameHours` (or `%LOCALAPPDATA%\GameHours`). Set `GAMEHOURS_HOME` to
force a folder. Debug builds use `data/` in the project folder.

| File | Purpose |
|---|---|
| `config.json` | local settings |
| `games.json` | manual process name → display name |
| `sessions.json` | session ledger |
| `active_sessions.json` | open sessions for crash recovery |
| `logs/gamehours.log` | debug log |

Writes are atomic. No cover cache, export folder or auxiliary database is
created.

## Configuration

`config.json` is created on first run. Important keys:

```json
{
  "sync_mode": "local",
  "notifications": true,
  "poll_seconds": 5,
  "grace_seconds": 60,
  "detect_steam": true,
  "detect_all_games": true,
  "aggressive_detection": true,
  "disabled_stores": [],
  "theme_mode": "system",
  "start_minimized": true,
  "game_folders": [],
  "steam_ignored": []
}
```

`games.json` maps an executable name to a display name:

```json
{
  "valorant.exe": "Valorant",
  "GTA5.exe": "GTA V"
}
```

Use the game's own executable, not its launcher.

## Diagnostics

`gamehours.exe --probe` writes the detected config, Steam games, running
tracked games, and universal detection candidates to `probe.txt` in the data
folder (debug builds also print it to stdout). It does not start the tray or
tracker.

## Tests

```powershell
cargo test
```

## Releases

Pushes to `main` run `.github/workflows/release.yml`, which tests and builds the
Windows release, then publishes a GitHub Release with:

- `gamehours-windows-x64.exe`
- `gamehours-windows-x64.zip`
- `gamehours-windows-x64.sha256`

The release tag is based on the `Cargo.toml` version and the workflow run
number, so every update to `main` gets its own downloadable release.