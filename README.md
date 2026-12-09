# Game Hours

A small Windows tray app that works out how long you played, without any
start/stop buttons. Every few seconds it looks at running processes and starts a
session when a game appears; when the process is gone, the session ends at the
last sighting. Sessions are stored in a local `sessions.json`.

There are two implementations in this repo:

- **`rust/`** — the recommended app: a single lightweight native Windows
  executable with a tray icon, a local dashboard and no runtime dependencies.
- **`gamehours/`** — the original Python tracker, kept as the reference
  implementation.

Both are tracker-only apps. There is no account, shelf, social feed, store
search, or cloud requirement.

---

## Rust app (recommended)

Build and run:

```powershell
cd rust
cargo build --release
.\target\release\gamehours.exe
```

The release binary is a single native `.exe`. It starts in the tray by default;
double-click the tray icon to open the dashboard. Closing or minimizing the
window returns it to the tray, and choosing **Quit** exits.

What it does:

- Tracks games automatically from the process list, Steam libraries,
  configured game folders, and a universal detector for other stores,
  launchers, emulators, repacks and cracked copies.
- Has an optional aggressive fallback for small/2D/unknown games, enabled by
  default and configurable in Settings. False positives can be removed from
  the tray and are remembered.
- Shows a local dashboard with weekly/monthly/yearly charts, per-game totals,
  a live "currently playing" card, and editable session history.
- Optionally syncs sessions to your own GitHub repo or cloud endpoint. The
  default is `sync_mode: "local"`, which makes no network calls.
- Starts with Windows (optional), starts minimized (optional), has
  notifications, Dark/Light/System themes, and per-store tracking switches.
- Keeps one instance only; launching it again opens the existing dashboard.

Local files (next to the executable when writable, otherwise in
`%APPDATA%\GameHours`; override with `GAMEHOURS_HOME`):

| File | Purpose |
|---|---|
| `config.json` | local settings |
| `games.json` | manual process name → display name |
| `sessions.json` | the session ledger |
| `active_sessions.json` | open sessions for crash recovery |
| `logs/gamehours.log` | debug log |

See [`rust/README.md`](rust/README.md) for detection and configuration details.

---

## Python reference app

The original Python tracker is still in `gamehours/`:

```bat
py -3 -m venv .venv
.venv\Scripts\python -m pip install -r requirements.txt
.venv\Scripts\pythonw run_gamehours.py
```

It uses the same local session format and supports Steam library detection,
manual process tracking, the local dashboard, notifications and optional
GitHub/cloud sync. Configuration is described in `config.example.json`.

---

## How tracking works

- **Poll:** every `poll_seconds` (5) the process list is read. Matching is
  case-insensitive on the executable name.
- **Per game:** each tracked game gets its own session; multiple games can run
  at once.
- **Steam:** every `steamapps/libraryfolders.vdf` library is scanned. A process
  running under a game's install folder is recorded with the game's name.
- **Other stores/folders:** add a process manually, or point `game_folders` at
  install folders for non-Steam games.
- **Universal detection:** window/fullscreen state, engine DLLs, game files,
  path hints and version metadata catch games without a launcher or manifest.
  Aggressive fallback records any visible non-denylisted windowed app; remove
  false positives from the tray.
- **60 s grace:** a disappeared process is not closed immediately. If it
  returns within `grace_seconds`, it is the same session.
- **End time = last sighting:** sessions end at the last poll where the game was
  seen, not when the app noticed.
- **Crash recovery:** open sessions are mirrored to `active_sessions.json` on
  every poll and resumed/closed correctly on the next start.

The tray menu shows the running game and elapsed time while tracking, turns the
icon green, and updates the tooltip.

### games.json

```json
{
  "valorant.exe": "Valorant",
  "GTA5.exe": "GTA V"
}
```

This list is only for games that detection does not find on its own. Track the
game's own executable, not a launcher.

---

## Configuration

`config.json` is created on first run. The important fields are:

- `sync_mode`: `local` (default), `github`, or `cloud`.
- `notifications`: session start/end balloons.
- `poll_seconds` / `grace_seconds`: poll cadence and crash window.
- `detect_steam`, `detect_all_games`, `aggressive_detection`: detection toggles.
- `disabled_stores`: operators to exclude (for example `["Epic"]`).
- `game_folders`: install folders of games outside Steam.
- `steam_ignored`: Steam appids excluded from detection.
- `theme_mode`: `system`, `dark`, or `light`.
- `start_minimized`: start hidden in the tray.
- `github` / `cloud`: optional sync credentials.

`config.json` is git-ignored. Keep tokens private.