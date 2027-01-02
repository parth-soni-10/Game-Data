<p align="center">
  <img src="assets/icon-256.png" width="96" alt="Game Hours icon">
</p>

# Game Hours

A lightweight native Windows tray app that works out how long you played, without
any start/stop buttons. Every few seconds it looks at running processes and
starts a session when a game appears; when the process is gone, the session ends
at the last sighting. Sessions are stored locally in a SQLite database
(`sessions.db`).

No account, Python runtime or webview is required. Tracking and the local
dashboard work offline. The private dashboard key, poster search, leaderboard
and extra sync modes are optional.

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
data next to the exe when that folder is writable, otherwise it reuses an
existing `%LOCALAPPDATA%\GameHours` data folder and then `%APPDATA%\GameHours`.
The only system change it can make is the optional
"Start with Windows" entry under `HKCU\...\CurrentVersion\Run`.

For Microsoft Store packaging, build the x64 MSIX with
`packaging/msix/build-msix.ps1`. A packaged build uses Store-managed updates
instead of the GitHub self-updater. See `packaging/msix/README.md`.

For a per-user install (copy to `%LOCALAPPDATA%\GameHours`, Start Menu and
Desktop shortcuts, optional autostart), use `install.ps1`. The release zip
contains `gamehours-windows-x64.exe`, `install.ps1` and `uninstall.ps1`, so
extract it and run:

```powershell
.\install.ps1 -StartWithWindows
```

From a source checkout after `cargo build --release`, run
`.\installer\install.ps1 -StartWithWindows`; the script also checks for
`gamehours-windows-x64.exe` next to itself and `target\release\gamehours.exe`.
It stops a running Game Hours copy and waits for it to exit before replacing
the installed exe.

> **Vendored dependency:** `vendor/tray-icon` is tray-icon 0.28.0 with a small
> Windows patch. Upstream drops all tray click events when `Shell_NotifyIconGetRect`
> does not return `S_OK` (common for icons kept in the notification-area
> overflow), which made the tray icon unresponsive. The patch still delivers the
> click and falls back to the cursor position.

## Embeddable player card

An opted-in public profile has a small SVG card at
`https://gamehours.pages.dev/api/card?name=<username>`. It shows the public
display name, total play time and top game, follows the light and dark system
theme, and links back to `gamehours.pages.dev/profile?name=<username>`.
Private profiles and unknown names get a neutral card with no stats. The
same endpoint with `&kind=week` returns a small "Played this week" card from
the real last seven UTC days in `playDays`; `weekSeconds` is also included
in the read-only public JSON at `GET https://gamehours.pages.dev/api/profile?name=<username>`.
The JSON is public only when the profile is opted in, and privacy flags hide
hours, library and wrapped sections before the response is built.

```md
[![Game Hours player card](https://gamehours.pages.dev/api/card?name=USERNAME)](https://gamehours.pages.dev/profile?name=USERNAME)
```

The card reads only the same public profile data as `/api/profile`; it never
exposes private profiles or changes the downloads counter.
The profile page also shows shared notes and reviews written from the signed-in
dashboard. A review can mark its notes as a spoiler; the public page blurs them
until the reader presses **Reveal spoiler**. Reviews are saved with the account
key through `POST /api/review` (`list`, `save`, `delete`) into the optional
`gamehours.shared_reviews` table from `web/supabase/reviews.sql`. They are
hidden when the profile is private or library visibility is off, and the
endpoint says honestly when the migration has not been run instead of faking
reviews.
The Manage games page shows a synced device list from the real `devices` rows
(name, desktop PC or web/phone, and last sync time). A desktop upload refreshes
its row's `last_seen`; adding a manual web session refreshes the single
`Game Hours Web` row instead of creating a new device each time.
The dashboard **Year report** button opens a clean printable A4 report from
the loaded year recap (real total, sessions, finished count, streak, rating,
months and top games) and calls the browser print dialog so it can be saved as
a PDF. `web/js/year-report.js` holds the pure data builder, HTML and print
opener with no network calls or invented rows.

Two more card kinds use the same opt-in public profile and its real library:

```md
<!-- Beat-it card for one finished game -->
[![Game Hours beat-it card](https://gamehours.pages.dev/api/card?name=USERNAME&kind=beat&game=GAME%20NAME)](https://gamehours.pages.dev/profile?name=USERNAME)

<!-- Top 10 games grid card -->
[![Game Hours top 10 grid card](https://gamehours.pages.dev/api/card?name=USERNAME&kind=top10)](https://gamehours.pages.dev/profile?name=USERNAME)
```

`&kind=beat&game=<name>` shows the real finished date, play time, half-star
rating and one-line verdict when the game is marked beaten or completed in the
public profile's game details. `&kind=top10` lays out up to ten real games by
play time. `GET https://gamehours.pages.dev/api/profile?name=<username>&include=library`
adds those up to ten `topGames` and `finishedGames` to the read-only JSON.
Private profiles, unknown names, games that are not finished, and libraries
hidden by privacy settings get a neutral card with no stats, and a missing
`game_details` table never invents a finished game.

## Performance budget

Idle CPU and memory are measured from the real release executable with
`pwsh -File scripts/benchmark-idle.ps1`. The raw result lives in
`web/data/performance.json` and is published on the
[open-source page](https://gamehours.pages.dev/open-source) and in the app
under Settings -> Performance.

Measured 2026-12-28 on Windows 11 Home Insider Preview (10.0.26320),
AMD Ryzen 5 5600H, 12 logical cores, 21.9 GB RAM. The sample is 30 seconds
after a 10 second warmup, hidden in the tray on a fresh local-only profile
with no game running. Budget: at most 10% of one logical core and 250 MB
working set. Both profiles were within budget.

| Idle profile | CPU (one logical core) | CPU (all 12 threads) | Working set |
|---|---|---|---|
| Hidden in the tray | 8.59% | 0.716% | 226.9 MB |
| Low-memory tray mode | 1.46% | 0.121% | 165.5 MB |

These are real measurements from one PC; other Windows versions and hardware
are not checked and may differ.

## Security

`cargo audit` runs in the `check` job on every pull request and on `main`. The
step fails the job when `Cargo.lock` holds a vulnerability that is not in
`.cargo/audit.toml`. That file holds only advisories that have no fix today,
with a date and a reason, so the next advisory cannot pass unseen.

The audit also lists warnings. A warning is not a vulnerability and does not
fail the job. The current warnings are `chrono` (unmaintained; we only format
and parse our own ISO timestamps), crates inside the egui/GTK tree
(`proc-macro-error`, `ttf-parser`, yanked `owned_ttf_parser`, `zbus_names`,
`zvariant`, `zvariant_derive`). They need an egui or GTK-crate update, not a
patch today. Toast notifications use `tauri-winrt-notification` 0.8 with
`windows` 0.62.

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

### Fixed in 2.6.11

`quick-xml` 0.30.0 is gone. It came in only on non-Windows Unix targets,
through the accessibility bridge. eframe 0.38 moves that bridge to accesskit_winit 0.34,
atspi 0.29, zbus 5 and quick-xml 0.41, so RUSTSEC-2026-0194 (quadratic run time
on duplicate attribute names) and RUSTSEC-2026-0195 (unbounded namespace
allocation) no longer apply. The ignore list in `.cargo/audit.toml` is empty.

## Any Windows PC

Game Hours does not use a fixed list from the developer's PC. It reads what
Windows and the stores record:
- Steam: `steamapps/libraryfolders.vdf` and app manifests.
- Epic: `%PROGRAMDATA%\Epic\EpicGamesLauncher\Data\Manifests\*.item`, plus
  Heroic's `%APPDATA%\heroic\legendaryConfig\legendary\installed.json` on Windows.
- GOG: `HKLM\SOFTWARE\GOG.com\Games` (32-bit and 64-bit views) and
  `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games` values `path` and `gameName`, plus
  Heroic's `%APPDATA%\heroic\gog_store\installed.json` and GOG library cache.
- Ubisoft: `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>` value
  `InstallDir`.
- EA: `HKLM\SOFTWARE\WOW6432Node\Electronic Arts\EA Games\<name>` and
  `HKLM\SOFTWARE\WOW6432Node\Origin Games\<id>` value `Install Dir`.
- Windows registry scan: uninstall keys at
  `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall`,
  `HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall` and
  `HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall`; values
  `DisplayName`, `Publisher`, `InstallLocation`, `DisplayIcon` and `Steam AppId`.
- Xbox: `MicrosoftGame.config` files.

A program is a game when a store owns it or its folder contains a store
manifest or app id. The name and publisher are the last fallback for a copied
game.

**Battle.net:** there is no Battle.net reader yet. No Battle.net library file or
dedicated Battle.net registry path is read. Game Hours finds a Battle.net game
only through its Windows uninstall registry entry when the install folder is
under `Battle.net` and holds a main exe; it then shows source `Installed app`
and store `Battle.net`. The Battle.net launcher and its helper processes stay on
the non-game list. Any other Battle.net game can be added with **Add a game…** or
a configured folder.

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
  clicking the tray icon, or by launching the app again. It reloads the
  session ledger and games from disk every time it opens, and the **Refresh**
  button reloads them while it is open. It works offline.
- **Recap screen:** Home is a recap view for Week, Month or Year (Year bars
  are monthly). It shows hero artwork, total hours, period-at-a-glance totals
  (average rating, busiest day, top game), play-time stats (change from the
  previous period, games played, finished count), a play-time rhythm chart
  with the busiest bucket highlighted, a top-games share list and a poster
  grid of every game played. An empty period says so and explains how to
  start a session.
- **Track screen:** Start/Stop and the live timer sit on their own screen. A
  manual session pauses automatic detection while it runs and is saved to
  `active_manual.json`; after a restart, Track offers to save or discard it.
  The desktop app still starts and stops automatic sessions by itself.
- **Ratings and finished marks:** after a session, optionally give it 1–5
  stars and mark it finished. These fields are stored on the session (`rating`,
  `finished`) and all recap stats use only real entries. Old data is kept: no
  field means unrated and not finished.
- **Posters and artwork:** the poster picker cleans messy exe and folder names
  and searches through the web poster proxy (IGDB when Twitch keys are set,
  Steam's public store search otherwise). Pick a match when adding a game, or
  upload a JPG/PNG poster (cropped to 2:3, saved as 600x900). The
  choice is saved per game in `posters.json`, so it is not fetched again. A game
  with no choice shows a named placeholder until you pick one. Chosen IGDB art
  is downloaded into `covers/` for offline use; Steam art stays the fallback.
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
  - Known games come only from Discord's public detectable list
    (`applications/detectable`). A compact copy (25,804 games, about 1.9 MB)
    ships in `assets/known_games.json` and is compiled into the app, so checks
    never use the network. A window title that contains the whole list name as
    words, ignoring case and punctuation, matches even with extra words before
    or after it (for example `Euro Truck Simulator 2 Latest Version`). Partial
    names do not match. A known game never asks.
  - Unknown apps are tracked in memory while they run with no dialog during
    play. After the app closes, the app's own window asks whether detection was
    right. Yes remembers the app; No marks it not a game.
- **Store/operator switches:** exclude Steam, Epic, GOG, Xbox, etc. Disabled
  stores are not tracked and are omitted from charts and from the web dashboard.
- **Sessions:** 1-second polling (`poll_seconds` is clamped to 1 second),
  60-second grace for relaunches, and end time taken from the last sighting.
  Automatic active sessions write their start and a heartbeat to
  `session_journal.json` while they run, and recover on the next start up to the
  last heartbeat if the game, app or PC crashes; a clean stop removes the
  journal. Manual sessions recover through `active_manual.json`. Leftover
  `active_sessions.json.*` temp files from older versions are removed at startup. Focus-only and idle-pause modes stop counting while a game is in
  the background or the machine is idle.
- **Daily goal:** an optional daily playtime goal shows today's progress in the
  sidebar and on the web dashboard. It is off by default.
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
  it from the charts and from the web dashboard and stops tracking. Switch it
  back on at any time; no session is deleted.
- **Optional sync:** `local` by default. The app still uploads your hours to
  your private dashboard key. Set `sync_mode` to `github`, `cloud`, or `folder`
  only if you want the extra sync mode. Tokens are encrypted with Windows DPAPI
  in `config.json`. `folder` syncs `sessions.json` to a shared folder (e.g. a
  OneDrive/Dropbox path) via `sync_folder`. If the same session was edited
  differently on two devices, sync pauses and asks you in Settings → Sync
  conflicts which version to keep.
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
  track).
- **Updates:** a background check against GitHub Releases, SHA-256
  verification, an **Update now** button in Settings → Updates with a
  confirmation dialog, and automatic install after 3 days when no game is
  running.
- **Leaderboard:** a separate Leaderboard page in the sidebar, right below
  Recap, shows the all-time top games and top players. Its optional public
  profile (username and opt-in) lives on that page. The leaderboard is off by
  default, can be turned off at any time, and the server and data stay the
  same.
- **Friends:** a Friends page in the web dashboard adds friends by public
  username, accepts or removes requests, and shows which accepted friends are
  playing now and their current game. Only public profiles take part, and a
  private profile hides the list and live status. The desktop app sends a
  presence heartbeat with the tracked game name only while local-only mode is
  off. Needs `web/supabase/friends.sql`.
- **Screenshots:** off by default. When on, `Ctrl+Alt+S` captures only the
  focused window of the tracked game and saves it under
  `screenshots/<game>/` on this PC. The Sessions game summary shows the gallery
  and a Delete action. Shots are never uploaded.
- **Suggest:** a small Suggest pill at the bottom-right of the app opens a
  dialog that sends a note to the same suggestion service as the website. If
  the form is closed, it offers a pre-filled GitHub issue instead.
- **Settings:** start with Windows, start minimized, notifications, detection
  switches, focus-only tracking, idle pause, daily goal, store switches, title
  rules, updates, backups and restore, import/export, account key, sync
  conflicts, keyboard shortcuts, and Dark/Light/System theme.
- **Achievements and lengths (read-only):** Settings can show optional real achievement progress with a Steam Web API key and SteamID64 (never uploaded). HowLongToBeat lookups cache main story, main + extras and completionist times with source and date. No store is ever written and no password is asked.
- **Play tools:** Library has a Plan queue and saved Play history order (drag or Up/Down, saved in `play_order.json`). Settings → Missed hours reconciles real 6-hour to 7-day gaps by adding hours, ignoring or dismissing them. Settings → Software tracking lists tracked and ignored apps with the real reason from the built-in rules and your answers. A live counter bar sits at the top of every screen while a game runs. The screenshot hotkey (Ctrl+Alt+S by default) saves PNG or JPEG captures per game folder.
- **Insights and social on the dashboard:** a play-style archetype, weekly and monthly challenges, active-vs-recorded input time, per-section profile privacy and the Friends page with live status. The new SQL lives in `web/supabase/social.sql` and `web/supabase/session-active.sql`.
- **Keyboard:** `Ctrl+D` dashboard, `Ctrl+S` settings, `Ctrl+F` sessions and
  search, `Ctrl+L` library scan, `Ctrl+R` reload local data, `Ctrl+Q` quit.
- **Single instance:** launching the exe again focuses the existing dashboard
  instead of starting a second tracker.

## Web dashboard

The browser recap at `/dashboard.html` uses the same dark design and reads
`/api/summary`. It has no tracking controls; tracking stays in the desktop app.

Poster search runs on the server. It uses Steam's public store search and
Steam CDN art when no Twitch keys are set, and IGDB when they are. Twitch keys
are Cloudflare Pages environment variables and never go to the browser, the
desktop app, logs or the repository:

- `SUPABASE_URL` and `SUPABASE_SERVICE_KEY`: already used by the summary and
  upload Functions.
- `TWITCH_CLIENT_ID` and `TWITCH_CLIENT_SECRET` (optional): from a Twitch
  developer app, used only by `/api/posters` to get an app token and call IGDB.
  Without them, poster search uses Steam and needs no key or account.

Setup steps:

1. Run the migration files in `web/supabase/` once in the Supabase SQL editor:
   `recap.sql`, `downloads.sql`, `ignored-apps.sql`, `app-rule-key.sql`,
   `leaderboard.sql`, `friends.sql`, `public-profile.sql`, `social.sql` and
   `session-active.sql`. `social.sql` adds the private `profile_privacy`
   table and updates the public profile function to respect privacy flags. `session-active.sql` adds the optional
   `session_active` table for active input seconds. `recap.sql` adds the optional poster columns to
   `gamehours.games` and the optional `rating` and `finished` columns to
   `gamehours.sessions`. `leaderboard.sql` adds the opt-in, username and
   `username_locked_until` columns to `gamehours.profiles`. Existing rows keep
   their values. See **Web deploy** for the live migration checklist.
2. Optional: add `TWITCH_CLIENT_ID` and `TWITCH_CLIENT_SECRET` to the
   Cloudflare Pages project (Settings → Environment variables) and redeploy to
   use IGDB. Without them, `/api/posters` uses Steam's public store search.
3. The desktop poster picker accepts JPG or PNG, crops to 2:3 and saves a
   600x900 JPEG (up to 1.4 MB). The upload stores that small data URL or an
   `https` image URL. When a game has no stored cover, `/api/summary` looks up
   a real cover once (IGDB when Twitch keys are set, else Steam), saves it on
   the game row and keeps the plain placeholder when no source matches.

## Local files

Data lives next to the executable when that folder is writable, otherwise in
`%APPDATA%\GameHours` (or `%LOCALAPPDATA%\GameHours`). Set `GAMEHOURS_HOME` to
force a folder. Debug builds use `data/` in the project folder.

Each Windows account gets its own data root under `users/<account-key>/` in
that base folder, so two Windows accounts on one PC never share sessions,
totals, library rows, settings or the local API output. On first start after
this change, the first account to run keeps existing single-user data at the
base root in place (recorded in `users/legacy-owner.txt`); other accounts get
their own new folders and no play data is copied between them.

| File | Purpose |
|---|---|
| `config.json` | local settings (tokens DPAPI-encrypted) |
| `users/<account-key>/` | per-Windows-account data folder (same files as below; the first account keeps legacy base-root data in place) |
| `users/legacy-owner.txt` | account key that owns existing single-user data kept at the base root |
| `profiles.json` | shared PC profile names and the active profile; existing data stays in the default profile folder |
| `profiles/<id>/` | separate data folder for each extra shared PC profile (config, sessions, goals, extras, caches and sign-in files) |
| `games.json` | manual process name → display name |
| `sessions.db` | session ledger (SQLite, primary store) |
| `sessions.json` | JSON snapshot of the ledger (backups/exports/tools) |
| `session_journal.json` | crash-safe start and heartbeat of open automatic sessions; removed on clean stop |
| `active_sessions.json` | legacy open-session recovery file; read once at startup, then removed |
| `active_manual.json` | open manual session for recovery after a restart |
| `identity.json` | local device identity for uploads |
| `upload_queue.json` / `upload_deleted_games.json` | pending uploads for the dashboard |
| `posters.json` | chosen poster and artwork per game (keyed by lowercase name) |
| `covers/<appid>.jpg` | Steam cover art cache |
| `covers/title-<hash>.jpg` | poster for a game matched by title |
| `covers/titles.json` | title -> Steam app id, including "no match" |
| `covers/igdb-<id>.jpg` | chosen IGDB poster, downloaded for offline use |
| `covers/igdb-<id>-art.jpg` | chosen IGDB hero artwork |
| `covers/custom-<hash>.jpg` | uploaded poster, cropped to 600x900 |
| `screenshots/<game>/` | local screenshots from the optional `Ctrl+Alt+S` hotkey (never uploaded) |
| `non-games-removed.txt` | result of the one-time non-game history cleanup |
| `logs/gamehours.log` | debug log (rotated at 2 MB, 3 kept) |
| `imports.json` | cached local library rows kept for existing local audits and achievements |
| `achievements.json` | cached Steam achievement progress per app, with source and date |
| `lengths.json` | cached HowLongToBeat game lengths, with source and date |
| `play_order.json` | saved Plan queue and play-history order |
| `reconcile.json` | decisions for missed-hour gaps (ignored, dismissed, added) |
| `screenshots/` | default screenshot hotkey output, one folder per game (or `Other`) |
| `backups/sessions-YYYY-MM-DD.json` | daily snapshots (30 kept) |
| `backups/pre-restore-*.json` / `*.db` | safety copy made before a backup restore |
| `sessions-export-*.json` / `*.csv` | exports from Settings → Data |
| `import.json` | drop a file here and use Settings → Data → Use import.json (renamed to `import.done-*.json` after import) |

Writes are atomic. The SQLite database is the source of truth on disk;
`sessions.json` is rewritten alongside it as a snapshot, and a legacy
`sessions.json` is migrated into the database on first load.

## Configuration

`config.json` is created on first run. Important keys:

```json
{
  "sync_mode": "local",
  "sync_folder": "",
  "settings": [
    "aggressive_detection",
    "detect_all_games",
    "detect_steam",
    "notifications",
    "scan_all_disks",
    "start_minimized"
  ],
  "poll_seconds": 1,
  "grace_seconds": 60,
  "idle_pause_seconds": 300,
  "daily_goal_minutes": 0,
  "disabled_stores": [],
  "theme_mode": "system",
  "winter_theme": true,
  "game_folders": [],
  "steam_ignored": [],
  "hidden_titles": [],
  "non_game_purge_version": 2
}
```

`non_game_purge_version` is `0` on a new install and becomes `2` after the
one-time non-game history cleanup runs. Older config files with separate bool
switches (`notifications`, `detect_steam`, etc.) are converted to `settings` on
load.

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

The web Functions, pages and scripts have Node tests (Node.js 22 or newer):

```powershell
node --test tests/*.test.mjs
```

## Releases

Pushes to `main` that change the desktop app run `.github/workflows/release.yml`,
which tests and builds the Windows release, then publishes a GitHub Release.
The same workflow then runs a Linux release job on `ubuntu-latest`, installs
`libgtk-3-dev`, `libayatana-appindicator3-dev` and `librsvg2-dev`, runs the
locked tests and release build, and adds the Linux files to that release.
Website, docs and website-test-only pushes do not start this workflow. A manual
`workflow_dispatch` run with `force=true` can publish an urgent fix.

A release includes:

- `gamehours-windows-x64.exe`
- `gamehours-windows-x64.zip` (exe plus `install.ps1` and `uninstall.ps1`)
- `gamehours-windows-x64.sha256`
- `install.ps1`
- `uninstall.ps1`
- `gamehours-linux-x64`
- `gamehours-linux-x64.tar.gz`
- `gamehours-linux-x64.sha256`

The release tag is based on the `Cargo.toml` version and the workflow run
number, so each published release gets its own tag and download. After a
release is published, the workflow runs `scripts/prune-releases.mjs` to delete
older releases and their assets. The newest five releases stay, plus the
release just made and the build baked into the site fallback that the site and
its what's-new link point to, so those downloads are never deleted.

`GET /api/release` reads the latest release on every request and answers with
`Cache-Control: no-store`, so a browser, shared cache or edge isolate cannot
keep serving an older build after a new release is published. If GitHub fails,
it uses the deploy-baked `web/release.json` before the third-party reader,
whose cached list can lag. When all sources fail, the endpoint logs a loud
alarm and returns a 502 marked `alarm: true` (or serves the last good build as
stale with `x-release-alarm`, also with `no-store`). Set the optional
`RELEASE_ALARM_WEBHOOK` Pages secret to a webhook URL to also POST the failure
there.

## Web deploy

Pushes to `main` that change `web/`,
`scripts/check-supabase-schema.mjs` or `Cargo.toml` run
`.github/workflows/web-deploy.yml`. It triggers the Cloudflare Pages deploy in
`parth-soni-10/Irish-Visa-Tracker`. It also runs when the
Release workflow completes successfully on `main`, so a new GitHub release
refreshes the baked home page fallback without a manual step.

Migration checklist (run in the Supabase SQL editor before the first deploy or
when a file changes):

- `web/supabase/recap.sql`: poster columns on `gamehours.games` and `rating`,
  `finished` on `gamehours.sessions`. Uploads fail without these.
- `web/supabase/downloads.sql`: `gamehours.downloads`, its service role
  grants, and the `bump_download()` and `download_total()` functions.
- `web/supabase/ignored-apps.sql`: `gamehours.ignored_apps` and the app identity
  columns on `gamehours.games`.
- `web/supabase/app-rule-key.sql`: the `rule_key` column and primary key on
  `gamehours.ignored_apps`, so name-only rules for different apps stay apart.
- `web/supabase/leaderboard.sql`: `leaderboard_opt_in`, `username`,
  `username_key` and `username_locked_until` on `gamehours.profiles`, plus the
  two public leaderboard functions. The server refuses username changes while
  `username_locked_until` is in the future (15 days after a username is set).
- `web/supabase/public-profile.sql`: the public player search, profile and
  activity-count functions. Rerun it after any change; it drops and recreates
  `public_player_profile` so a new return column (such as `play_days`) applies.
- `web/supabase/friends.sql`: `gamehours.friendships` and `gamehours.presence`,
  private to the service key. The Friends page and `/api/friends` fail without
  these tables.

The `Irish-Visa-Tracker` deploy workflow runs
`scripts/check-supabase-schema.mjs` before it deploys. It reads the columns from
the migration files, checks them on the live database with the existing
`GHWEB_SUPABASE_URL` and `GHWEB_SUPABASE_KEY` secrets, and fails with the
missing column and migration file name when one is absent.

Add a repository secret `GAMEHOURS_DEPLOY_TOKEN`: a GitHub token with Actions
read and write access to `parth-soni-10/Irish-Visa-Tracker` (or a classic
token with `repo` scope).

## Credits

This app began as a Python project by [Aarson13 (Aaradhya)](https://github.com/Aarson13). The Rust version is built and kept by Parth Soni (parth-soni-10).

The landing film on the website uses “Backbeat” from FreePD, released under CC0 1.0. The site's 3D device images use “MacBook Pro M3 16 inch 2024” by jackbaeten and “Samsung Galaxy S21 Ultra” by DatSketch, both CC BY 4.0 on Sketchfab.