# Game Hours (Rust)

A local-first Windows tray app written in Rust and egui. It tracks play time by
watching processes and windows, keeps a game shelf (statuses, ratings, reviews,
backlog, wishlist, lists), and renders monthly, yearly and player cards — all
without a server, database, account or browser engine.

## Local data, no service

Everything is stored on this PC as small JSON/PNG files. The app is portable:
put `GameHours.exe` in a folder it can write to and the data lives beside it.

| Path | Contents |
|---|---|
| `config.json` | local settings; `sync_mode` defaults to `local` |
| `games.json` | manual process → display-name entries |
| `sessions.json` | the session ledger |
| `library.json` | the game shelf and custom lists |
| `active_sessions.json` | open sessions, used for crash recovery |
| `covers/` | cached Steam cover art |
| `exports/` | saved wrapped and player cards |
| `logs/gamehours.log` | local log |

If the executable folder is read-only (for example `Program Files`), the app
falls back to `%APPDATA%\GameHours` (or `%LOCALAPPDATA%\GameHours`). Set
`GAMEHOURS_HOME` to force a folder. A `cargo run` build uses `rust/data/` so it
never mixes with the Python app's data. There is no SQLite, no background
service, no webview, and no cloud account required.

**Sync is opt-in.** New configs use `"sync_mode": "local"`. Set it to
`"github"` (with `github.username`, `repo`, `token`) or `"cloud"` (with
`cloud.api_url`, `token`) to enable the optional sync worker. Otherwise the
worker is not started and the app never makes a network call for your data.

## Lightweight choices

- JSON + atomic writes for the ledger and shelf (human-readable and tiny).
- `eframe`/`egui` for a native single-binary UI; no PyQt, no WebView.
- `ureq` only for the optional sync and the optional Steam Store search.
- Cover images are downloaded lazily when the shelf is opened and cached.
- The tracker sleeps between polls and does not poll when a poll takes longer
  than the interval.

## Build

```powershell
cd rust
cargo build --release
```

The executable is `target\release\gamehours.exe`. For a console probe:

```powershell
.\target\release\gamehours.exe --probe
```

`--probe` prints the resolved data folder, tracked games, Steam games and
playtime, universal detection results, session counts and sync status. In a
windowed release build it also writes `probe.txt` in the data folder.

## What it does

- Automatic sessions for Steam, Epic, GOG, Game Pass, emulators, repacks and
  cracked games (window/fullscreen, engine DLLs, game files, path and metadata).
- **Aggressive fallback:** any visible, non-denylisted windowed program is also
  recorded, even when it has no engine/DLL/path signature. This is what catches
  small 2D games, obscure repacks and cracked copies in arbitrary folders. It is
  on by default and can be disabled in Settings; false positives are removed
  with **Remove a game**, which remembers their path.
- 60 s grace so a crash and relaunch is one session; ends at the last sighting.
- Crash recovery from `active_sessions.json`.
- Game shelf: eight statuses, half-star ratings, verdicts, spoiler reviews,
  favourites, genres, tags, moods, pace/effort/tone/focus, covers, lists.
- `Pick for me` from the backlog by mood and available time.
- Steam import with playtime; Steam Store discovery; wishlist release alerts.
- Monthly wrapped, Spotify-style year in review and player card, rendered
  locally with Pillow-free Rust image code.
- **Share summary:** build a PNG from all-time / weekly / monthly / yearly or a
  custom month, filtered by game and store/operator. Copy the image to the
  clipboard for WhatsApp or any app, save it, or open WhatsApp with the text.
- **Settings:** start with Windows, start minimized in the tray, notifications,
  and appearance (Dark, Light or System default, following the Windows
  light/dark setting). Include/exclude stores such as Steam, Epic, GOG, Xbox,
  Riot, Ubisoft, EA, Battle.net and itch. Disabled stores are not tracked and
  are left out of charts, recaps and shares.
- **Dashboard:** an in-app Dashboard reads the local ledger and library directly
  (no web view or server), with weekly/monthly/yearly charts, stats and editable
  session history. It works fully offline; internet is only used by optional
  sync, Steam Store search and cover downloads.
- Tray-first: closes and minimizes to the tray, and a double-click on the tray
  icon opens the Dashboard. Start minimized is genuinely hidden on launch.
  Launching the app again focuses the existing dashboard instead of starting a
  second tracker, so local files are never written by two processes.

The Python implementation is still in the repository root. The Rust app keeps
the same file names and JSON shapes so the two can read the same local data.
