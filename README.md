# Game Hours

A small Windows tray app that works out how long you played, without any
start/stop buttons. Every 5 seconds it looks at the running processes, starts a
session when a tracked game appears, and ends it when the process is gone.
Games installed in Steam are recognised automatically from the Steam library, so
opening one is enough — nothing to add by hand. Sessions are written to a `sessions.json` that the web dashboard shares,
and synced to a private GitHub repo through the Contents API.

It also has its own dashboard window (Weekly / Monthly / Yearly) with charts,
per-game breakdowns, stat cards, a live "currently playing" card, and a session
history you can edit or delete.

---

## Install (Windows, from source)

```bat
cd gaming-hours
py -3 -m venv .venv
.venv\Scripts\python -m pip install -r requirements.txt
.venv\Scripts\pythonw run_gamehours.py
```

`pythonw` starts it without a console window. The app lives in the tray; there
is no main window unless you open one.

On first run it creates, next to itself (or next to the `.exe` when packaged):

| File | Purpose | In .gitignore |
|---|---|---|
| `config.json` | GitHub credentials, dashboard URL, toggles | yes |
| `games.json` | process name → display name | no — safe to commit |
| `sessions.json` | the shared session ledger | yes |
| `active_sessions.json` | open sessions, mirrored every poll for crash recovery | yes |
| `logs/gamehours.log` | rotating debug log (1 MB × 3) | yes |

Copy `config.example.json` to `config.json` the first time, or let the app write
the empty one and fill it in.

---

## How detection works

- **Poll:** every `poll_seconds` (5) the process list is read with psutil.
  Matching is case-insensitive on the image name, so `valorant.exe` matches
  `VALORANT.exe`.
- **Per game:** each tracked game has its own session; several games at once is
  fine, and several instances of one exe are still one session.
- **Steam games need no setup.** Every library folder listed in
  `steamapps/libraryfolders.vdf` is read (all drives), and each game's
  `appmanifest_<appid>.acf` gives its name and install folder. Any process
  started from `<library>/steamapps/common/<game>` is that game, so `cs2.exe` is
  recorded as *Counter-Strike 2*. If Steam left the folder but lost the
  manifest, the folder name is used. Set `"detect_steam": false` to turn this
  off; remove a single auto-detected game from the tray's **Remove a game**
  menu (it is remembered in `steam_ignored`).
- **60 s grace:** when the process disappears the session is not closed
  immediately. If it comes back within `grace_seconds` (60), it is the *same*
  session — that covers crashes, launcher restarts, and a quick relaunch.
- **End time = last sighting:** a session always ends at the last poll where the
  game was seen, never when the app noticed. Closing the app or shutting down
  mid-session therefore saves the right end time.
- **Crash recovery:** open sessions are mirrored to `active_sessions.json` on
  every poll. On the next start they are resumed if they were seen in the last
  60 s, otherwise closed at their last-seen time. A restart that happens hours
  later never stretches the session.

The tray menu shows `Game · 1h 02m 05s` while a game runs; the icon turns green
and the tooltip updates.

### games.json

```json
{
  "valorant.exe": "Valorant",
  "GTA5.exe": "GTA V"
}
```

This list is only for games that Steam did not install. Track the game's own
executable, not a launcher (Steam, Epic, Riot Client keep running after you quit
the game, and would inflate the hours). The exact image name is in Task Manager
→ Details, or in the tray's **Add a game…** dialog.

- **Add a game…** lists currently running processes (system processes hidden,
  de-duplicated, with a filter box), and lets you type the display name.
- **Remove a game** opens a small list; removal stops tracking but keeps all
  past sessions. Removing a game while it is running closes that session at the
  last sighting.

---

## config.json

```json
{
  "github": {
    "username": "your-github-username",
    "repo": "your-private-repo",
    "branch": "main",
    "path": "sessions.json",
    "token": "github_pat_…",
    "api_url": "https://api.github.com"
  },
  "sync_mode": "cloud",
  "cloud": {
    "api_url": "https://game-hours.pages.dev",
    "token": "the value you set as SYNC_TOKEN"
  },
  "dashboard_url": "https://game-hours.pages.dev/",
  "notifications": true,
  "poll_seconds": 5,
  "grace_seconds": 60,
  "detect_steam": true,
  "game_folders": ["E:\\ELDEN RING"],
  "steam_ignored": []
}
```

- `token`: a **fine-grained personal access token** scoped to that one repo with
  **Contents: Read and write** (GitHub → Settings → Developer settings →
  Personal access tokens → Fine-grained tokens). Nothing else is needed.
- `dashboard_url` is what **Open dashboard link** opens in the browser. Leave it
  empty to hide the point of that menu item.
- `sync_mode`: `github` (write `sessions.json` to a repo) or `cloud` (post to the
  web dashboard's API). `cloud` reads `cloud.api_url` + `cloud.token`; the token
  must equal the `SYNC_TOKEN` secret on the Pages project.
- `notifications`: session start/end balloon; also toggleable from the tray.
- `poll_seconds` / `grace_seconds`: the 5 s cadence and the 60 s crash window.
- `detect_steam`: track games installed in any Steam library automatically
  (matched by install folder, so it sees games Steam installed only).
- `game_folders`: install folders of games Steam did **not** install — another
  launcher, a disc, a repack. Any `.exe` running inside such a folder is that
  game, named after the folder. Example: `"game_folders": ["E:\\ELDEN RING"]`.
- `steam_ignored`: appids excluded from Steam detection (filled in by **Remove a
  game**); leave it empty.

`config.json` is listed in `.gitignore`. The token is stored in plain text in
your own file — keep the folder private, and never commit the file.

---

## GitHub sync

`gamehours/sync.py`, Contents API only:

- **On start:** `GET` the file, merge by session id, write locally.
- **After every finished session:** `GET` for the fresh `sha`, merge, `PUT`.
- **409 / 422 sha conflict:** someone else wrote first. Re-fetch, union-merge by
  id, retry (up to 3 attempts). Both writers' sessions survive.
- **Offline / 5xx / auth error:** the session is already on disk, the queue is
  marked dirty, and it is retried every 60 s. **Sync now** forces a pull + push.
- **Deletes** are tombstones — `"deleted": true` records are kept in the file
  and win over a live copy during a merge, so they do not come back on sync.
- **Unknown fields** written by the web dashboard are preserved verbatim.
- A corrupt/non-list remote file is never overwritten; the error goes to the log.

Pushes that would not change anything are skipped, so the repo does not get an
empty commit every time you stop playing.

---

## Cloud sync

Set `"sync_mode": "cloud"` to use the Cloudflare dashboard instead of GitHub:
`gamehours/cloudsync.py` pulls `GET /api/sessions` on start, then `POST`s the
whole ledger after every finished session (the server upserts by id and returns
the merged ledger, which is merged back locally). An offline machine keeps the
session on disk and retries every 60 s, exactly like the GitHub backend, and
**Sync now** forces a pull + push. Tombstones work the same way.

A 401 means `cloud.token` does not match `SYNC_TOKEN` on the Pages project; a
500 means the project is missing its D1 binding or that secret.

---

## Dashboard

Tray → **Open dashboard**. Closing the window hides it back to the tray;
tracking never stops.

**Why PyQt6 + matplotlib:** a native window needs no bundled browser engine
(QtWebEngine is another ~100 MB and a second process), the session table with
edit/delete is plain Qt widgets, and matplotlib draws the stacked bars and the
per-game bars with full control of the dark palette. A Chart.js web view would
have been simpler for charts but much heavier once packaged, and it would need a
bridge for editing sessions.

- **Weekly / Monthly / Yearly** buttons, `‹` `›` for the previous/next period.
- **Stacked bars:** days for weekly/monthly, months for yearly, one colour per
  game (stable across periods).
- **Per-game table:** game, hours, sessions, average session, % of total.
- **Time per game:** sorted horizontal bars (clearer than a pie once there are
  several games).
- **Stat cards:** total hours, average per day, longest session, most played.
- **Currently playing:** live game + elapsed, updated every second.
- **Session history:** sessions in the selected period; double-click or use
  **Edit selected** to change game/start/end (duration is recomputed) and
  **Delete selected** to tombstone a row.
- Sessions crossing midnight are split at local midnight in the charts; deleted
  sessions are ignored everywhere.
- Refreshes automatically when a session ends or a sync changes the file, and
  after your own edits.

---

## sessions.json

The list shared with the web dashboard:

```json
[
  {
    "id": "0b7c…",
    "game": "Valorant",
    "start": "2026-12-08T18:30:00Z",
    "end": "2026-12-08T19:45:00Z",
    "duration": 4500
  }
]
```

Times are ISO 8601 UTC (`Z`), `duration` is whole seconds, `id` is a UUID hex
string. A deleted row keeps every field and adds `"deleted": true`.

---

## Start with Windows

Tray → **Start with Windows** writes a value under
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (no admin required):

- packaged: `"C:\path\to\GameHours.exe"`
- from source: `"…\pythonw.exe" "…\run_gamehours.py"`

Toggle it off from the same menu item; it deletes the value.

---

## Package a single .exe

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

It creates the venv if needed, installs requirements + PyInstaller, regenerates
`assets/GameHours.ico`, and builds:

```
dist\GameHours.exe
```

Put `config.json` (copied from `config.example.json` and filled in) next to the
exe. `games.json` is copied on the first build and then left alone. A one-file
build unpacks itself on start, so the first launch takes a second or two; the
exe is unsigned, so SmartScreen may ask once.

---

## Debugging

- Log: `logs/gamehours.log` (DEBUG includes one `poll:` line per 5 s with the
  matching exes and open session count).
- `dist\GameHours.exe --probe` (or `.venv\Scripts\python -m gamehours --probe`)
  prints the resolved paths, how many tracked games are running, session counts,
  whether GitHub is configured, and whether the dashboard modules load.
- **Game not detected:** for Steam games run `--probe` and check the
  `steam games:` line — if the game is missing there its install folder has no
  executable (broken or moved install) and it has to be added by hand. For
  anything else the process name must match `games.json`; check Task Manager →
  Details, or use **Add a game…** while it runs. If only the launcher is
  running, the game's exe is not up yet.
- **Sync 401/403:** the token is expired or lacks Contents access on that repo.
  **404:** wrong owner/repo/path, or the token cannot see the repo.
- **Nothing in the tray after packaging:** run the exe from a terminal with the
  console build (`--console` instead of `--windowed`) to see the traceback, and
  check the log next to the exe.

---

## Other operating systems

Windows is the target and the tested path. The Python logic (detection, store,
sync, dashboard) is portable; these parts are Windows-specific:

1. **Autostart** — `gamehours/autostart.py` uses `winreg`. macOS needs a
   LaunchAgent plist in `~/Library/LaunchAgents`; Linux a `.desktop` file in
   `~/.config/autostart` with `Exec=`.
2. **Process names** — macOS runs apps from bundles; psutil usually reports the
   inner executable (e.g. `Celeste`), not `Celeste.exe`. Linux binaries rarely
   have `.exe`. Keep `games.json` keys as the names psutil actually reports, and
   the lower-case matching keeps working.
3. **Tray** — pystray on macOS should own the main thread (it currently runs on
   a background thread, which is fine on Windows); on Linux it needs GTK/
   AppIndicator (`python3-gi`, `libayatana-appindicator3`), and tray balloon
   notifications need a notification daemon.
4. **Write location** — the app writes next to itself. A macOS `.app` bundle
   and `Program Files` on Windows are read-only; set `GAMEHOURS_HOME` (or change
   `app_dir()`) to `~/Library/Application Support/GameHours` /
   `~/.local/share/gamehours`.
5. **Packaging** — PyInstaller builds per OS: `--onefile --windowed` produces a
   plain binary on Linux, and macOS needs an `.app` bundle (and code signing for
   reliable notifications). Build on each OS; you cannot cross-build.

---

## Limits worth knowing

- It counts wall-clock time while the process exists; a game paused, minimised
  or sitting in a menu still counts (that is what "running" means here).
- Nothing is tracked while the app is not running (except the crash-recovery
  rule, which closes an old session at its last sighting).
- The dashboard's history shows the selected period (up to 300 rows).
- `config.json` holds the token in plain text by design (local file, gitignored);
  protect the folder and use a token limited to that one repo.
