# Game Hours

A small Windows tray app that works out how long you played, without any
start/stop buttons. Every 5 seconds it looks at the running processes, starts a
session when a game appears, and ends it when the process is gone. Steam games
are recognised automatically from the Steam library, and the universal detector
recognises *everything else* — Epic, GOG, Game Pass, emulators, repacks and
cracked copies — from its window, engine DLLs, fullscreen state, path and
version metadata. Opening a game is enough; there is nothing to add by hand.
Sessions are written to a `sessions.json` that the web dashboard shares, and
synced to a private GitHub repo (with `library.json`) through the Contents API.

On top of the tracker sits a **game shelf**: eight statuses (Playing, Played,
Completed, Shelved, Dropped, Retired, Backlog, Wishlist), half-star ratings,
verdicts, spoiler-tagged reviews, genres, tags, platforms, favourites, custom
lists, Steam cover art, and a backlog picker. It also produces a monthly
wrapped card and a Spotify-style **Year in review** card.

---

## Game Hours vs Geecoz

| | Game Hours | Geecoz |
|---|---|---|
| **Time tracking** | Automatic: process/window/engine detection, sessions start and end by themselves | Manual logging (or Steam hours); no desktop process tracking |
| **Platforms** | Windows desktop, every store and every crack; manual sessions cover consoles | Mobile, every platform you own, but you log it |
| **Stats** | Real per-session hours, weekly/monthly/yearly charts, per-game breakdowns, longest session, monthly and yearly recap cards | Stat sheet (paid) with library/hours/taste charts |
| **Shelves** | Playing, Played, Completed, Shelved, Dropped, Retired, Backlog, Wishlist + custom ranked lists | Same eight statuses, lists, memoir journals |
| **Discovery** | Steam Store search with covers/trailers, add to backlog/wishlist | 200k+ IGDB catalogue, mood/genre browsing, trending |
| **Social** | Private by design; share exported cards and summaries | Follows, feed, friends, community lists, polls |
| **Data** | Local `sessions.json`/`library.json`; sync to your own GitHub repo or your own Cloudflare API | Account/cloud, free tier with optional Plus |
| **Price** | Free, no account, no ads, no subscription | Free + optional Geecoz Plus |

**What we do better:** nothing to log, no account, no subscription, real session
history (down to the minute), edit/delete/tombstones, a tray app that runs in
the background and starts with Windows, and you own every byte. Universal
detection means even a cracked game in `D:\\Games` appears by itself.

**What Geecoz has that we now cover too:** the diary (statuses, half-stars,
verdicts, reviews, spoiler tags, notes), shelves and backlog, wishlist release
dates, Steam library import with playtime, cover art, discovery search, mood +
time "Pick for me", custom lists, monthly wrapped, yearly recap, gamer
level/badges and shareable cards.

**What remains Geecoz-only:** a multi-user social graph (followers, feeds,
friend recommendations, community polls) and a 200k-game editorial catalogue.
Those need a server and an editorial data source; Game Hours stays local-first
and uses Steam's catalogue for discovery instead.

---

## Rust rewrite (lighter, local-first)

A complete Rust + egui implementation lives in [`rust/`](rust/README.md). It is a
single native binary (about **8.7 MB** in release), uses no Python runtime, no
database, no webview and no service. It reads and writes the same local JSON
files as the Python app, so the two can share the same folder.

- **Data stays local by default.** New configs use `"sync_mode": "local"`. Data
  lives next to the executable when that folder is writable, otherwise in
  `%APPDATA%\GameHours` (or `%LOCALAPPDATA%\GameHours`). Set `GAMEHOURS_HOME` to
  force a folder. `Open data folder` is in the tray and shelf.
- **Optional sync.** Set `sync_mode` to `github` or `cloud` only if you want it;
  otherwise the sync worker is never started and the app makes no data network
  calls.
- **Lightweight storage.** Plain JSON (`config.json`, `games.json`,
  `sessions.json`, `library.json`, `active_sessions.json`), a small cover cache
  and PNG exports. Sessions and covers are the only growing files.
- **Tray-first dashboard.** Starts minimized in the tray by default, with the
  Dashboard built into the app reading the local ledger. Double-click the tray
  icon to open it. The Dashboard works fully offline; internet is only used by
  optional sync, Steam Store search and cover downloads.
- **Every game, including cracked/repacked games.** Aggressive window fallback
  records visible games even without engine DLLs, Steam manifests or a
  recognised install folder. It is on by default and can be disabled in
  Settings; remove false positives from the tray.
- **Shareable summaries.** Build a PNG filtered by period (weekly/monthly/
  yearly/all-time/custom month), game and store/operator, then copy it for
  WhatsApp or save it anywhere.
- **Settings.** Start with Windows, start minimized, notifications, and
  include/exclude stores such as Steam, Epic, GOG, Xbox, Riot, Ubisoft and EA.
- **Build:**

```powershell
cd rust
cargo build --release
# target\release\gamehours.exe
```

The Rust rewrite is complete and self-contained. The Python implementation below
remains as the original reference; both use the same local JSON shapes, and you
can point them at the same folder with `GAMEHOURS_HOME` if you want to migrate.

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
| `library.json` | game shelf, ratings, reviews, lists | yes |
| `active_sessions.json` | open sessions, mirrored every poll for crash recovery | yes |
| `covers/` | cached Steam cover art | yes |
| `exports/` | wrapped cards and player cards you save | yes |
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

### Universal detection (every game, including cracked ones)

Set `"detect_all_games": true` (the default). A second scanner looks at every
non-system process with a visible window and scores the evidence:

| Signal | Score |
|---|---|
| Inside a games folder (`Steam`, `Epic`, `GOG`, `XboxGames`, `Riot`, `Games`, …) | +5 |
| Inside a repack/crack folder (`FitGirl`, `CODEX`, `RUNE`, `OnlineFix`, …) | +4 |
| Game files next to the `.exe` (Unity `_Data`, `Content`/`Binaries`, `.pak`, `.uasset`, `.pck`, Steamworks DLLs) | +3 |
| Fullscreen / borderless-fullscreen window | +4 |
| Game window class (Unity, Unreal, SDL, GLFW, CryEngine…) | +3 |
| 3D engine DLL (D3D9/11/12, Vulkan, OpenGL, DXGI) | +4 |
| Game engine / runtime DLL (UnityPlayer, UE4/5, Steamworks, FMOD, Wwise, SDL) | +2 |
| Anti-cheat module | +5 |
| Memory, CPU, product metadata, executable size, foreground window | +1…+4 |

A score of 8 or more starts a session (6 for an unknown app in the foreground).
It does **not** need a launcher, a manifest, a crack-specific executable name, or
any configuration. A repack in `D:\\Games\\Some Repack` and a Game Pass title in
`XboxGames` are caught the same way as a Steam game. Microsoft Store/Game Pass
games are identified by the `MicrosoftGame.config` marker in their package
folder.

The scanner is deliberately generous because the goal is every game. To keep
it honest:

- Known non-games are excluded by name, path, company, window class and
  runtime (browsers, Discord, Spotify, OBS, Office, IDEs, Electron/Chromium
  apps, launchers, anti-cheat services, headless emulators…).
- UWP/WindowsApps packages are only considered when Windows marks them as a
  game (`MicrosoftGame.config`), which removes the To Do / Photos / Widgets
  false positives.
- Remove a false positive from **tray → Remove a game**. Its executable path
  goes into `ignored_paths` and it is never tracked again. Protected processes
  are ignored by name instead.

A game that is running but has no window (a dedicated server, a headless
emulator) is not counted as play time.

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

## The game shelf

Tray → **Open game shelf**. Everything you play joins the shelf automatically
(set `auto_add_games: false` to keep it manual), and every Steam install can be
imported in one click with its Steam playtime.

- **Eight statuses:** Playing, Played, Completed, Shelved, Dropped, Retired,
  Backlog, Wishlist. The tracker never overwrites a status you set.
- **Half-star ratings** with a one-line verdict, a long review, a spoiler flag,
  favourite, platform, genres, tags, release year, release date, typical
  session length, mood tags, notes and custom cover art.
- **Views:** shelf filters with counts, favourites, full-text search, sorting
  by status/name/rating/hours/release/updated, cover grid or the session stats.
  A live green dot shows the game running right now.
- **Custom lists:** ranked or unranked, with a note per entry. Add a game from
  the right-click menu.
- **Import Steam:** `Import Steam` reads every installed game plus the playtime
  Steam stores in `userdata/*/config/localconfig.vdf`, so the shelf starts with
  real hours even for games this app never tracked. Games already on the shelf
  are left alone.
- **Discover:** search the Steam Store catalogue, see covers and prices, add to
  backlog/wishlist with one click. Details (genres, release date, description)
  are fetched from Steam. The Steam page opens in your browser.
- **Log a session:** add a console game, a LAN night, or a session the tracker
  missed. It goes into the same `sessions.json`, so the charts and recaps
  include it.
- **Pick for me:** choose a mood (Focused, Relaxed, Story, Challenge, Social,
  Spooky, Short & sweet) and how long you have. One pick comes from your
  backlog, weighted by favourite, rating, mood tags, typical session length,
  time since last played, and a little randomness.
- **Wishlist alerts:** a game with a `released` date within the next seven days
  (including today) fires a notification.
- **Metadata fields:** pace, effort, tone and focus are editable in the game
  editor (or `library.json`) and feed the picker's mood matching.
- **Backup and share:** export the whole shelf (games, ratings, reviews, lists)
  to one JSON file and import/merge it on another PC. Right-click a game →
  **Copy recommendation** to send a friend your rating, verdict, review and
  Steam link.

The cover grid downloads Steam capsules once and caches them in `covers/`; a
custom cover path/URL always wins. The shelf works offline; discovery and
cover downloads fail soft.

---

## Wrapped and the Year in review

- **Month wrapped** (tray/dashboard/shelf → Wrapped): hours, sessions, active
  days, longest session, best day, average per day, and the games the month
  went to. Saved as a PNG.
- **Year in review** (dashboard/shelf → Year in review): a Spotify-style
  1080×1920 story card: total hours, sessions, unique games, active days, best
  streak, best month, a month-by-month bar chart, your top games, genre/platform
  split, and a gaming personality (Night Owl, Completionist, Marathoner,
  Genre Nomad, One-Game Devotee, Weekend Warrior, Daily Regular…).
- **Player card:** level, XP, badges (Collector, Curator, Critic,
  Completionist, Marathon, Explorer, Tastemaker, Centurion), top-rated shelf
  and tracked hours.

All three are rendered locally with Pillow — no network, no account — and can
be saved to `exports/` or copied as text.

---

## config.json

```json
{
  "github": {
    "username": "your-github-username",
    "repo": "your-private-repo",
    "branch": "main",
    "path": "sessions.json",
    "library_path": "library.json",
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
  "detect_all_games": true,
  "detect_steam": true,
  "auto_add_games": true,
  "wishlist_alerts": true,
  "ignored_processes": [],
  "ignored_paths": [],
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
- `detect_all_games`: universal detection of every game-like process (repacks,
  cracks, Game Pass, emulators). On by default.
- `auto_add_games`: every game that runs joins the shelf automatically.
- `wishlist_alerts`: notify when a wishlist release is within seven days.
- `ignored_processes` / `ignored_paths`: false positives you removed from
  **tray → Remove a game**. They are never tracked again.
- `library_path` (under `github`): the second file the GitHub backend syncs
  alongside the session ledger.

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

`library.json` (the shelf) is synced to the same repo at `github.library_path`
(default `library.json`). It uses the same rules: union by id, newer `updated`
wins, tombstones win. The Cloudflare backend currently syncs sessions only;
the shelf is local and exportable there.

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
  running, the game's exe is not up yet. Universal detection is also shown as
  `detected game: name [score] path (reasons)`; if a game is missing there, add
  its install folder to `game_folders`, add the exe with **Add a game…**, or run
  `--probe` while it is on screen. A game with a window is required for
  universal detection.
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
