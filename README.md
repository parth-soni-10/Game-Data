<p align="center">
  <img src="assets/icon-256.png" width="96" alt="Game Hours icon">
</p>

# Game Hours

A lightweight native Windows tray app that works out how long you played, without
any start/stop buttons. Every few seconds it looks at running processes and
starts a session when a game appears; when the process is gone, the session ends
at the last sighting. Sessions are stored locally in a SQLite database
(`sessions.db`).

No account, social feed, store search, Python runtime, database, webview or cloud
connection is required.

Changes to `main` go through a pull request, and the `check` CI job must pass before merge.

## Authors

Game Hours is a two-person project.

- **Aarson13 (Aaradhya)** is a co-author. He worked on the project with Parth
  Soni, he wrote the original Python version of the app, and he keeps write
  access to this repository.
- **Parth Soni** ([parth-soni-10](https://github.com/parth-soni-10)) is a
  co-author. He built and keeps the Rust version.

## Build

The build needs Rust 1.95 or newer.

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

For a per-user install (copy to `%LOCALAPPDATA%\GameHours`, Start Menu and
Desktop shortcuts, optional autostart), use `installer\install.ps1`:

```powershell
.\installer\install.ps1 -StartWithWindows
```

> **Vendored dependency:** `vendor/tray-icon` is tray-icon 0.20.1 with a small
> Windows patch. Upstream drops all tray click events when `Shell_NotifyIconGetRect`
> does not return `S_OK` (common for icons kept in the notification-area
> overflow), which made the tray icon unresponsive. The patch still delivers the
> click and falls back to the cursor position.

> **Pinned dependency:** `eframe` stays on 0.31.1. The 0.32 and later updates
> remove `SidePanel` and `TopBottomPanel`, change `App::update` to `App::ui`,
> and move context style and screen APIs. Moving to them would need a UI-wide
> migration, so Dependabot ignores every version above 0.31.1 until that work
> is planned.

## Security

`cargo audit` runs in the `check` job on every pull request and on `main`. The
step fails the job when `Cargo.lock` holds a vulnerability that is not in
`.cargo/audit.toml`. That file holds only advisories that have no fix today,
with a date and a reason, so the next advisory cannot pass unseen.

The audit also lists warnings. A warning is not a vulnerability and does not
fail the job. The current warnings are `chrono` (unmaintained; we only format
and parse our own ISO timestamps), crates inside the egui/GTK tree (`paste`,
`proc-macro-error`, `ttf-parser`, yanked `owned_ttf_parser`, `zbus_names`,
`zvariant`, `zvariant_derive`, and the unsound `glib` iterator), and `windows`
0.24 behind the toast API (`winrt-notification`), which lacks a `Send` bound on
its delegates. They need an egui or toast-crate update, not a patch today.

### Fixed in 2.6.9

`libsqlite3-sys` 0.28.0 bundled SQLite before 3.54.0. Such a build can return
uninitialized page-cache memory when it opens a database with a `-wal` file
whose page size does not match the database (RUSTSEC-2026-0459,
CVE-2026-119375, medium). Game Hours writes `sessions.db` in WAL mode and reads
it back, so a crafted `sessions.db` and `sessions.db-wal` pair in the data
folder could copy stale bytes of the process memory into a session record and
then into an export. The chain was `gamehours -> rusqlite 0.31 ->
libsqlite3-sys 0.28`; rusqlite 0.41 bundles SQLite 3.54.1. The writer needed
write access to the data folder, so the reach was small, but one bump closes it.

### Open, with a reason

`quick-xml` 0.30.0 stays on the ignore list. No code of ours calls it. It comes
in only on Linux and the BSDs, through the accessibility bridge:
`eframe 0.31.1 -> egui-winit -> accesskit_winit -> accesskit_unix -> atspi ->
zbus_xml -> quick-xml`. The Windows build does not contain it.

- RUSTSEC-2026-0194: quadratic run time on duplicate attribute names (7.5 high).
- RUSTSEC-2026-0195: unbounded namespace allocation (7.5 high).

Both are denial of service while zbus_xml reads D-Bus introspection XML. A
hostile peer on the same session bus could make a Linux build slow or use
memory. It cannot read or change session data. quick-xml 0.41 cannot replace
0.30 because zbus_xml 4 needs `^0.30`, and a newer zbus_xml needs a newer
atspi, which needs eframe newer than 0.31.1. That is the pinned UI migration.
Review the entry by 2027-03-31, or remove it when eframe is updated.

## Any Windows PC

Game Hours does not use a fixed list from the developer's PC. It reads what
Windows and the stores record: Windows uninstall keys, Steam
`steamapps/libraryfolders.vdf` and app manifests, Epic `.item`
manifests, GOG, Ubisoft and EA records, and Xbox `MicrosoftGame.config` files.
A program is a game when a store owns it or its folder contains a store
manifest or app id. The name and publisher are the last fallback for a copied
game.

If the scan misses a game, open **Add a game…**. Pick the running `.exe`, or use
**Browse…** to add its install folder. A typed path works too. The folder picker
uses the same game rule as the scan; a folder with an `.exe` but no game record
is added from its name, and a folder with no `.exe` is refused with the reason.
Then open **Library → Scan**. The next scan reads that folder. A folder
with a store manifest or `steam_appid.txt` is recognized as a store game.

## What it does

- **Tray-first:** starts hidden in the tray by default, closes/minimizes to the
  tray, and opens the dashboard on a left click (or double-click). Right-click
  the icon for the menu; Quit is in the tray menu.
- **Notifications:** on first run a Start Menu shortcut is created with the
  `GameHours` app id, so toasts are attributed to Game Hours. If the shortcut
  cannot be created, notifications fall back to the PowerShell app id.
- **Local dashboard:** open it from the tray's **Open dashboard** item, by
  double-clicking the tray icon, or by launching the app again. It re-reads
  `sessions.json` and `games.json` from disk every time it opens, and the
  **Refresh** button reloads them while it is open. Weekly/monthly/yearly charts,
  time totals, session history and a live "currently playing" card. It works
  offline.
- **Detection:**
  - Steam libraries from `steamapps/libraryfolders.vdf` and app manifests.
  - Store install records and app ids: Epic, GOG, Ubisoft, EA and Xbox.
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
  sighting. Focus-only and idle-pause modes stop counting while a game is in the
  background or the machine is idle.
- **Stats & goals:** a 12-week heatmap, store breakdown, week-over-week delta,
  optional daily goal with streak, and a copyable text summary.
- **Library scan:** open **Library** (or Ctrl+L) to scan the PC for installed
  games — Steam, Epic, GOG, Xbox, Ubisoft and EA libraries, the programs
  Windows lists as installed, configured folders, plain game folders one or
  two levels deep on every fixed disk, and games running now. Each row shows
  the source, the install folder and the main exe. The same game is never
  listed twice, and Epic/GOG/Xbox/Ubisoft/EA installs are followed
  automatically. Store app ids and folder manifests are checked before the
  name. A copied game with no store entry is still found when its name and
  publisher look like a game. Results are also listed by `--probe`, with a
  count per source.
- **Not games:** browsers, media players (including VLC), chat, launchers
  (Steam, Epic, GOG, Xbox, Ubisoft, EA), Discord, OBS, antivirus, drivers and
  helpers are never tracked. The one list in `src/nongames.rs` also holds
  common media and codec tools, databases, torrent clients, VPNs, git clients
  and editors. It is not built from one PC. The
  detector, the scan and the history cleanup all use it. On first launch the
  saved sessions of known non-games are removed once; `non-games-removed.txt`
  reports what was removed, and any title that only looked like a non-game is
  listed as kept.
- **Hide any title:** Settings → **Titles** switches a title off, which hides
  it from the charts and stops tracking. Switch it back on at any time; no
  session is deleted.
- **Optional sync:** `local` by default (no network worker is started). Set
  `sync_mode` to `github`, `cloud`, or `folder` only if you want it. Tokens are
  encrypted with Windows DPAPI in `config.json`. `folder` syncs `sessions.json`
  to a shared folder (e.g. a OneDrive/Dropbox path) via `sync_folder`. If the
  same session was edited differently on two devices, sync pauses and asks you
  in Settings → Sync conflicts which version to keep.
- **Freebuff is not a game:** it is excluded from detection by name and window
  title, and any already-recorded Freebuff sessions are tombstoned on load.
- **Game covers:** session lists show cached cover art in `covers/`. Steam
  games use their app id. Any other game — including a cracked copy with no
  store entry — is matched on its own title against the Steam store catalogue
  and gets the largest poster Steam offers (1200x1800). The match is strict:
  the title must be the same after edition and version words are removed, so
  a sequel or a DLC never shows another game's art. An unmatched game shows a
  plain box with its initials. Lookups and misses are remembered in
  `covers/titles.json`.
- **Platforms:** Windows is fully supported. macOS/Linux builds share the
  tracker, dashboard and sync; autostart (LaunchAgent/XDG), notifications, and
  foreground/idle detection are best-effort there, and universal window/module
  scoring degrades gracefully (manual, SteamLibrary and folder games still
  track).
- **Updates:** a background check against GitHub Releases, SHA-256 verification,
  and a one-click **Install** button in Settings → Updates.
- **Settings:** start with Windows, start minimized, notifications, universal
  detection, Steam scan, aggressive detection, focus-only tracking, idle pause,
  daily goal, store switches, open the data folder, and Dark/Light/System theme.
- **Keyboard:** `Ctrl+D` dashboard, `Ctrl+S` settings, `Ctrl+F` sessions and
  search, `Ctrl+L` library scan, `Ctrl+R` refresh, `Ctrl+Q` quit.
- **Single instance:** launching the exe again focuses the existing dashboard
  instead of starting a second tracker.

## Local files

Data lives next to the executable when that folder is writable, otherwise in
`%APPDATA%\GameHours` (or `%LOCALAPPDATA%\GameHours`). Set `GAMEHOURS_HOME` to
force a folder. Debug builds use `data/` in the project folder.

| File | Purpose |
|---|---|
| `config.json` | local settings (tokens DPAPI-encrypted) |
| `games.json` | manual process name → display name |
| `sessions.db` | session ledger (SQLite, primary store) |
| `sessions.json` | JSON snapshot of the ledger (backups/exports/tools) |
| `active_sessions.json` | open sessions for crash recovery |
| `covers/<appid>.jpg` | Steam cover art cache |
| `covers/title-<hash>.jpg` | poster for a game matched by title |
| `covers/titles.json` | title -> Steam app id, including "no match" |
| `non-games-removed.txt` | result of the one-time non-game history cleanup |
| `logs/gamehours.log` | debug log (rotated at 2 MB, 3 kept) |
| `backups/sessions-YYYY-MM-DD.json` | daily snapshots (30 kept) |
| `sessions-export-*.json` / `*.csv` | exports from Settings → Data |
| `import.json` | drop a file here and use Settings → Data → Import JSON |

Writes are atomic. The SQLite database is the source of truth on disk;
`sessions.json` is rewritten alongside it as a snapshot, and a legacy
`sessions.json` is migrated into the database on first load.

## Configuration

`config.json` is created on first run. Important keys:

```json
{
  "sync_mode": "local",
  "sync_folder": "",
  "notifications": true,
  "poll_seconds": 5,
  "grace_seconds": 60,
  "detect_steam": true,
  "detect_all_games": true,
  "aggressive_detection": true,
  "count_only_focused": false,
  "idle_pause_seconds": 300,
  "daily_goal_minutes": 0,
  "disabled_stores": [],
  "theme_mode": "system",
  "start_minimized": true,
  "game_folders": [],
  "steam_ignored": [],
  "hidden_titles": [],
  "scan_all_disks": true,
  "non_game_purge_version": 1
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

`gamehours.exe --version` prints the version. `--check-update` checks GitHub
Releases for a newer build.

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

## Credits

This app began as a Python project by [Aarson13 (Aaradhya)](https://github.com/Aarson13). The Rust version is built and kept by Parth Soni (parth-soni-10).