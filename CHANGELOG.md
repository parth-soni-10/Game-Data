# Changelog

## 2.26.0

- **In-play overlay.** Settings → In-play overlay adds a small always-on-top click-through window that shows the running game, the current session time and today's total. It is off by default and works over windowed and borderless games. Exclusive full-screen games are not supported: drawing inside them needs DirectX hooks or admin rights, which Game Hours does not use.
- **Wrapped ready popup.** When you open Game Hours and have real 2026 sessions, a popup in the app's own dialog style says your Wrapped is ready: hours, sessions, games, top game and player type, all from your real story. Open Wrapped goes straight to the story; Later, the close button or Escape closes it and leaves your screen alone. It is remembered once per app build and wrap year in wrapped_notice.json, and it never appears when there are no 2026 sessions.
- **Linux x86_64 build.** Each new GitHub release also attaches `gamehours-linux-x64`, `gamehours-linux-x64.tar.gz` and `gamehours-linux-x64.sha256`, built on Ubuntu from the same source. The Linux release job installs the GTK 3, AppIndicator and librsvg libraries and runs the same locked tests and release build as Windows.
- **Comparison page facts.** The daily comparison refresh now updates the alternative pages too, so the compare page and its alternative pages share the same current facts.
- **Release checksum in `/api/status`.** The status endpoint now returns the real Windows executable SHA-256 from GitHub digests, baked release metadata or the published `.sha256` asset. A GitHub API rate limit no longer leaves the checksum empty.
- **Cloud-gaming sessions.** Sessions can record an optional named streaming client such as GeForce Now, Xbox Cloud Gaming or Steam Link. The flag is kept through storage, export, summaries and local API output, and streaming client processes are ignored by automatic local detection.
- **Finish-by plans in the local API.** The read-only local API now has `/api/finish-by`, which shows target dates, weekly hours and derived dates for the existing finish-by planner. The target fields also survive full export and import.
- **Separate local data for each Windows account.** On Windows, each account gets its own folder under the existing app data path, selected by the account SID with a domain and user-name fallback. Existing single-user data stays in place and is claimed by the first account that starts, so no data is lost. Sessions, settings, library, summaries, pace and local API output stay separate.
- **In-game save playtime.** A new off-by-default Settings option reads the newest save file of supported games, read-only, and shows real in-game playtime next to tracked hours in the game summary. Supported formats are Minecraft Java statistics and Stardew Valley main saves; unsupported or invalid saves show "not checked" with the reason. Saves are never written, moved or repaired.

## 2.25.0

- **Wrapped story.** The Wrapped screen now plays a 10-slide portrait story built only from your real 2026 sessions, in the paper-and-ink look: cover, hours played, leaderboard, top game, longest session, year by month, longest streak, player type, achievements and a share card. Tap to move on, hold to pause, Space plays or pauses, and unsupported slides are skipped instead of filled in. Save image writes a 1080 × 1350 PNG share card to Videos/GameHours, and the 32-second film stays one click away with its own clip and poster exports.

## 2.24.0

- **Wrapped film redesign.** The in-app 2026 wrapped film is now one printed paper page: a factual time-played label, the total counted in fixed-width digits with a lime marker stroke, your busiest game marked as the sentence lands, a receipt ledger with the top game's real hours and share of the year, ruled rows for real stats only, and an ink sign-off band built from real values. One ease family drives every entrance, and the finished page holds as the poster and the saved 1080 × 1920 PNG and MP4.

## 2.23.0

- **Wrapped in the app.** Every user can open their own 2026 wrapped from the Wrapped tab or the home "2026 in review" card. The 32-second film uses only real local sessions on the PC, plays in the app, and saves a 1080 × 1920 MP4 clip or a PNG poster to Videos/GameHours. Reduced motion opens on the poster, and light and dark themes, keyboard control and small windows all work. Also updates zbus 5.19.2 and zvariant 5.15.2 in the lock file for two new RustSec advisories.

## 2.22.0

- **Steam non-Steam shortcuts now import from real files.** The `shortcuts.vdf` reader now follows Valve's real binary VDF layout and no longer expects extra padding bytes, so real Steam shortcuts give entries instead of none. Malformed, cut-off and missing files keep the existing safe handling.

## 2.21.0

- **Shelves and tier lists.** Library adds custom shelves and a tier list with S/A/B/C/D tiers, rename, delete, drag or Up/Down reorder, assign and unrank. They save in `extras.json`, upload with the profile layout and show on the web dashboard (SQL in `web/supabase/shelves.sql`).
- **Launcher, favourites and game details.** Library can launch a game's real executable or Steam URI, mark favourites, and show real game details (summary, rating, genres, first release date and platforms) fetched through `/api/posters` from IGDB and cached in `details.json`. Missing launch targets show a clear error. Live IGDB data and launching need server keys and a real account.
- **Wider emulator detection.** RetroArch, Ryujinx/yuzu, RPCS3, shadPS4, xemu, Xenia and Citra are recognised from their real config files, ROM folders and command lines, with game names cleaned from emulator titles. The discovered list is cached in `emulators.json`.
- **Manual web and phone sessions.** The dashboard can log sessions played away from the PC when manual logging is turned on. The key-authenticated page adds, edits and deletes rows with revision conflict checks and rate limits, stored in `manual_session_meta` (SQL in `web/supabase/manual-sessions.sql`).
- **Daily play limits and warnings.** Settings can set a daily play limit. Warnings arrive as neutral desktop notifications and in the tray tooltip, with state kept in `alerts.json`.
- **Screenshot markup and HDR capture.** The local screenshot gallery adds a markup editor with box, arrow and text tools, undo, clear and Save copy. Windows Graphics Capture requests HDR half-float frames with tone mapping and falls back to BGRA8 or PrintWindow. Captures stay on this PC.
- **Encrypted device pairing.** Settings can create a pairing invite URI and 6-digit code for a phone or second PC, using X25519, HKDF-SHA256 and AES-256-GCM. Paired devices are listed in `paired_devices.json` with one-click revoke. Live pairing needs a second device and was not run.
- **Away auto-pause.** When keyboard and mouse input stops for the configured idle limit, tracking pauses, splits the session and shows "Paused - no input" on Track, then resumes on input. Closing a game while away does not count the idle break.
- **Sleep, hibernate and lid guard.** A hidden Windows power listener catches suspend, hibernate, resume and lid-close events, trims the session at the last real sighting and pauses tracking until resume.
- **Crash-safe sessions.** An in-progress session is journaled to `session_journal.json` on ticks and at pause or power events. After a crash the Track screen offers to save or discard the recovered session without counting it twice.
- **Splash-screen game chaining.** Detection follows real parent and child process chains up to six levels and same-install-folder splash screens, so a launcher splash process inherits the real game's name and key instead of starting a second session.
- **Xbox, Microsoft Store, Game Pass and Amazon libraries.** Scan reads installed Xbox and Microsoft Store PC games that publish `MicrosoftGame.config`, Xbox library folders and Amazon Games installs, and Amazon Games is detected as a store. Older WindowsApps packages without a manifest and access-denied folders are honestly not auto-detected.
- **Launcher and helper exclusion.** Open launcher windows, mod managers and anti-cheat or setup helpers are ignored or not counted, including LaunchBox, Playnite, Vortex, Mod Organizer, r2modman, CurseForge and Thunderstore helpers, while a real game running beside a launcher is still tracked.
- **Per-game private mode.** Any game can be marked private per title. Its local sessions stay but are excluded from totals, stats, upload, shelves and sync pushes and pulls until turned off in Settings.
- **Hours from before Game Hours.** Imported past hours can carry a real date and show as "Before Game Hours" with that date, kept apart from tracked time and preserved across re-imports.
- **Recorded vs active input.** The app's Sessions table and the web dashboard show full recorded time side by side with active input time (keyboard or mouse input within the last minute) from real detection, with "Not recorded yet" for older sessions.
- **Detection log for bug reports.** Settings can copy a redacted detection log that shows what Game Hours saw and why an app was counted, ignored or not counted. Paths and usernames are removed and it is written to `detection-log.txt`, separate from the application and crash log.

## 2.20.0

- **Achievements.** Real Steam achievement progress per game is parsed and cached with its source and date; Settings shows cached progress and an honest empty state until a Steam Web API key and SteamID64 are configured.
- **Game lengths.** HowLongToBeat lookups show main story, main + extras and completionist times with source and date, cached in `lengths.json`. No times are invented.
- **Play order.** Library has a Plan queue and Play history order saved in `play_order.json`, reordered by dragging the handle or with Up/Down buttons.
- **Missed-hours reconcile.** Detects real 6-hour to 7-day gaps between saved sessions. Settings → Missed hours opens a small screen to add the real hours as a past session, ignore, or dismiss, saved in `reconcile.json`.
- **Challenges.** Weekly and monthly challenges (hours, sessions, finished games, different games) are computed from real recap data with progress and done state on the Insights page.
- **Per-section privacy.** Profile settings let each player choose what their public profile shows for hours, library, wrapped, feed and achievements. The server hides disabled sections; SQL is in `web/supabase/social.sql`.
- **Play-style archetype.** Insights shows a real play-style summary (Finisher, Marathoner, Focused, Sampler, Regular or Explorer) with the numbers that justify it.
- **Screenshot hotkey extras.** Configurable global screenshot hotkey (default Ctrl+Alt+S), save folder and PNG/JPEG format. While a game runs screenshots save under `<folder>/<Game name>/`; otherwise under `<folder>/Other/`.
- **In-play counters.** While a game runs, a live counter bar at the top of every screen shows the game, session elapsed time and today's total, matching the tray tooltip.
- **Software tracking page.** Settings → Software tracking lists running apps and saved rules with the real reason each app is tracked or ignored from the built-in non-game rules and the user's answers.
- **Android sync.** Not shipped: there is no real Android counterpart or native sync code to connect to. Existing cloud upload works in any browser, including Android, but no device sync was invented.
- **Active and idle split.** The tracker records active input time next to recorded time (input within the last minute); the Sessions table shows both numbers and the web Insights page shows active vs recorded from `session_active`. Older sessions show recorded time alone.
- **Save backups.** Daily automatic backups in `backups/` (30 kept) and one-click restore with a safety copy already existed; backup rotation now has an explicit unit test.

## 2.19.0

- **Copied sessions no longer land on a new account.** When a reinstall or a new key uploads old local sessions, the server now drops a new session when the same game, start time, end time and length already exist under another profile. Old play time no longer appears on the new account. Sessions already owned by the account are kept as they are.
- **Leaderboard sharing banner.** The public leaderboard page now shows signed-in players a banner that says whether leaderboard sharing is off or on, with one button to turn it on or off. The change saves through the existing account endpoint and refreshes the public lists in place. A failed request shows a real error and keeps the previous state. Signed-out visitors see no banner, and only opted-in players appear on the leaderboard.

## 2.18.0

- **UI details pass.** The account menu opens from the click point, the theme toggle wipes the theme change out as a circle where View Transitions exist, and theme and film icons blur-swap. Dashboard period tabs slide, download clicks pulse, leaderboard rows stagger in, the Suggest toast draws a checkmark, and the sign-in and Suggest fields shake on error. Every motion is short and turns off with reduced motion.
- **Friends and live presence.** The web dashboard Friends page adds friends by public username, accepts or removes requests, and shows accepted friends who are playing now and their current game, with live refresh. Only public profiles take part; private profiles hide the list and live status. The desktop app sends a heartbeat with the tracked game name only while local-only mode is off.
- **Local game screenshots.** Screenshot capture is off by default. When on, Ctrl+Alt+S captures only the focused window of the tracked game and saves it under `screenshots/<game>/` on this PC. The Sessions game summary shows a per-game gallery and a Delete action. Screenshots are never uploaded.
- **Local-only mode.** A new switch in Settings keeps everything on this PC. New installs start with it off. When it is on, the app sends nothing to the Game Hours server: no key hash, device, game names, sessions, ratings, rules, goals or deletes, and there is no queue retry. Poster search, the leaderboard and web sign-in are off and say why. Tracking, library, stats, charts, reviews, goals, export and Plan keep working on local data. Turning local-only mode off lets the app sync to the web dashboard again. Existing profiles keep their current sync behaviour after the update, so nothing stops or is lost; turn local-only mode on in Settings to stop uploads. The website privacy page now matches this.

## 2.17.0

- **Plan screen: past hours, backlog, goals and milestones.** A new Plan item in the sidebar keeps imported past hours in `extras.json`, apart from tracked sessions. Add, edit or remove hours per game and platform, import Steam local play time with one click (re-import replaces the same rows, never doubles), and see tracked, imported and total time per game. Epic and GOG local files carry no play time, so they are not read. Backlog games have a status (backlog, playing, finished, dropped), an expected length and a finish date from your real 28-day pace, or a plain note when there is not enough recent play. Set a yearly goal for finished games. Milestones (first session, 1h, 10h and 100h per game, 7-day streak, finished games, completed year) come only from real data. Game notes and platform tags live in the same place, and platform tags and imported hours show in the Library rows. Per-game deaths and bosses totals show in Plan.
- **Session counters in the review dialog.** Rate a session, mark it finished, and use minus and plus to count deaths and bosses. Counters are saved with the session and sync with it.
- **Emulator detection.** Dolphin, PCSX2, PPSSPP, DuckStation, mGBA and Cemu sessions are named after the game in the window title or ROM path, not the emulator. The session is the game.
- **Per-game leaderboards on the website.** Top games on the leaderboard open a board for that game with the same opt-in, visibility and delete rules. The API reads only opted-in profiles and positive sessions.
- **Pause when idle** stays next to manual pause in Settings → Tracking.
- **Icons and website basics.** English web strings now come from one shared catalogue, so more languages can be added without touching page scripts. Only English is checked and shipped so far.

## 2.16.0

- **Graph colour setting.** Settings → Appearance has a colour wheel and a hex colour field that stay in sync. Pick any colour and every graph in the app uses it: the recap rhythm chart, top games and yearly bars, daily bars, weekday and hour charts, the leaderboard heatmap, goal bars, the sidebar week chart and the small KPI sparklines.
- **Winter theme.** December wears an icy palette: cool night blues on the dark theme, snow whites with a frost-blue accent on the light theme. Every screen uses it, including charts and dialogs, and small snowflakes drift down the window. Snow also settles on the top edge of some cards, in random sizes, with icy drips that hang below. Settings → Appearance has a **Winter theme** switch, on by default. It leaves by itself on New Year's Day.

## 2.15.0

- **Morning auto-update at 08:00.** When Game Hours is running and no game session is being tracked, it checks GitHub at 08:00 local time each morning. If a newer release is there, it installs it quietly and restarts into the new build. If a game is being tracked at 08:00, the update waits and runs as soon as that session ends, or the next morning. It tries at most once a day, and the existing checksum, install, restart, notice, What's new dialog and 3-release prune rules are reused.
- **Automatic updates setting.** One new switch in Settings → Updates turns automatic updates off. When it is off, nothing installs by itself, and Check now and Update now still work as before.

## 2.14.0

- **Tracked apps switch, search and groups.** Settings and the Tracked apps list now give every app one on/off switch: on tracks it as a game, off marks it not a game, with the same sync and one-click restore. The Tracked apps list has a search box, three groups (games, not a game, never answered), sort by time, name or last played, and shows the last played date and the rule that matched.
- **More tracking controls.** Pause tracking from the tray for one hour or until you turn it back on, or use the Ctrl+Alt+P shortcut. Start playing a game from the tray when its window is not detected, add a game yourself by picking an exe, and see the game now playing and its time in the tray tooltip. There is a gentle break note after a long session (off by default).
- **Ask once and only after 2 minutes.** Unknown apps under 2 minutes are dropped with no prompt, answered apps are never asked again, and the session review prompt only shows for sessions of 10 minutes or more. The review dialog can edit start and end times, has Remind me later, and can rate any past session.
- **Sessions and library tools.** Merge two sessions of the same game, split a session at an idle gap, add a short note on a session, add a past session by hand, and get the same Undo toast (with a link to Tracked apps) for not-a-game marks and session deletes. The library has search, sort by name, play time or last played, bulk select to mark not a game or delete, and hide without deleting sessions.
- **Dashboard and stats.** A 7 or 30 day daily bar chart, weekly playtime goal with a progress bar and one quiet notice, playtime by weekday and hour, a Year in review card, CSV or JSON playtime export, data folder size in Settings, a text size setting, and game tiles that open the real Steam store page when a Steam app id is known.
- **Leaderboard player popup and website.** Clicking a player on the leaderboard opens a popup with their details, top games, recent play and a play-day heatmap; it closes with X, Escape or a click outside and works from search too. The leaderboard has week, month and all time filters, the dashboard can share a year recap image and export or delete account data, and game tiles open real store pages in a new tab.
- **First-run tip.** A one-time tip points at the tray, the pause switch and the privacy note.

## 2.13.0

- **Tracked apps list.** A new Tracked apps item in the dashboard sidebar and
  the tray menu lists every app Game Hours has recorded, with its session count
  and total play time. Each row has Not a game, Delete all sessions and Remove
  from list (list only).
- **Not a game and delete all sessions in the session review.** The How did it
  feel? dialog now has a Not a game action that ignores the app and stops
  tracking it, and a Delete all sessions for this app action that asks for
  confirmation naming the app and its session count. It never deletes another
  app's sessions.
- **No tray or background tracking.** Processes with no visible window, and
  windows whose title is clearly not a game (settings, update, installer,
  service, helper and similar), no longer start a session. A tray app such as
  BatteryHub is no longer tracked.
- **One question for unknown apps.** After an unknown app closes, the review
  dialog carries the Was this a game? choice, so the question is asked once.
  The session stays unconfirmed and out of totals, charts and streaks until it
  is answered, and unknown tracks under 2 minutes are dropped with no prompt.
- **Sibling helpers and Undo.** Marking an app not a game suggests helper files
  in the same folder (updater, service, helper) to ignore too. Undo is offered
  after Not a game and after Delete all sessions. Ignored apps can still be
  restored to a game in one click, and the screen says that restoring does not
  bring back sessions already deleted.

## 2.12.0

- **What's new dialog after an update.** When the running build is newer than
  the last build you saw, the dashboard opens a What's new dialog once with the
  changes for this build. The X button or Escape closes it, and the build is
  saved as seen in `whats_new.json`. It waits while a game runs.
- **Clean sidebars on the web and desktop.** Both sidebars now share one clean
  pattern: a logo row at the top, grouped links with small uppercase grey
  section labels, one line icon per link, a filled rounded pill for the active
  page, small counts only where real data exists, and a bottom profile or
  status row with the real account name or account key state. No page or
  setting is added, the leaderboard stays optional and off by default, and the
  phone menu stays on narrow web widths.
- **Suggest pill in the desktop app.** A small Suggest pill sits at the
  bottom-right of the app window. It opens a suggestion dialog that sends the
  note to the same Game Hours suggestion endpoint as the website, with the same
  field, 2000 character limit, wording and GitHub issue fallback when the
  suggestion form is closed. No new page or setting is added.

## 2.11.0

- **Leaderboard page.** The public leaderboard moved out of Settings into its
  own Leaderboard page in the sidebar, right below Recap. It shows the all-time
  top games and top players and holds the username and opt-in controls. The
  leaderboard stays optional and off by default, its opt-out stays in place,
  and the username and playtime rules are unchanged.

## 2.10.0

- **No detection dialog mid-game.** Unknown apps are tracked in memory while
  they run. After one closes, the app's own window asks whether it was a game;
  Yes remembers it and saves the session, No marks it not a game. The Windows
  message box that could take focus from a running game is gone.
- **Known-games list from Discord.** The app ships a local copy of Discord's
  public detectable list (25,804 games, names, aliases, Windows exe names) and
  matches window titles by whole words, ignoring case, punctuation and extra
  version or repack words. Known games never ask, non-games stay excluded, and
  checks never use the network.
- **No `active_sessions.json` disk spam.** Automatic active sessions stay in
  memory while the app runs, so the timer no longer rewrites the file through
  temp files. Leftover `active_sessions.json.*` temp files are cleaned at
  startup (only that exact prefix), legacy active files are read once and
  removed, and sessions still save when they end and on exit.

## 2.9.0

- **Dashboard covers match the app Library.** Each upload now sends the Steam
  app id and poster URL the desktop app already resolved for a game, from the
  Steam library or its saved title lookup. The dashboard shows that cover when
  the game comes from the summary, and `/api/posters` remains the backup lookup.
- **Cover name matching follows the app.** The poster lookup and the dashboard
  now handle edition and version suffixes, repack words, punctuation and case
  the same way as the desktop Library, while still refusing sequels and DLC.
  A renamed folder or a title such as "Euro Truck Simulator 2 Latest" finds
  the same cover as the app.
- **Old placeholder caches refresh.** The browser poster cache now carries a
  version and replaces a cached placeholder when a sync sends a new cover or
  a fresh lookup finds one. A game with no cover anywhere keeps its initials
  placeholder.

## 2.8.0

- **Suggest box on the website.** Home, dashboard and the other web pages now
  have a small Suggest pill at the bottom right. It sends the note to the same
  Google Form as Herbarium through `/api/suggest`, with a pre-filled GitHub
  issue fallback when the form is closed or a send fails. Only the note, page
  path, site version and browser are sent.
- **Totals match after a sync.** Local deletes now always go to the server as
  tombstones, and a full sync tells the server which sessions this device
  still has, so stale rows left by a lost delete queue are removed. Other
  devices on the same account keep their sessions.
- **Track clears at once after manual Stop.** Stopping a manual session clears
  its live snapshot immediately, so the card no longer flashes
  "TRACKING NOW · AUTOMATIC" before going idle.
- **Readable labels on Windows.** Session rows and their Edit/Delete actions
  now expose the game, date and duration to screen readers under unique
  labels. The bottom bar says `LOCAL + DASHBOARD` instead of `SYNC LOCAL ONLY`,
  and micro-type in Settings tags, store chips, sidebar kickers and action
  pills is raised, with a stronger light-theme faint label colour.

## 2.7.1

- **Dashboard sign-in on a fresh install.** The Windows app now creates the
  dashboard account on its first empty upload, using the install's device id.
  Before, a new key was refused until a game session was uploaded, so signing
  in right after install showed "That key did not work." Junk-only uploads and
  uploads without a valid device id still do not create a profile.

## 2.7.0

- **New recap screen.** The desktop Home screen and the browser dashboard now
  follow the same dark recap design for Week, Month and Year: hero background
  art, big total hours, period totals (average rating, busiest day, top game),
  the change from the previous period, games played, finished count, one bar
  per day (months for the year view) with the busiest bucket highlighted, a
  play-time rhythm chart, a top-games share list and a poster grid of every
  game played. An empty period says so and explains how to start a session.
- **Tracking on its own screen.** Start/Stop and the live timer moved to the
  Track screen. A manual session pauses automatic detection while it runs, and
  finished sessions open an optional review prompt. The desktop app still
  starts and stops automatic sessions by itself.
- **Optional session ratings and finished marks.** After a session, rate it
  1–5 and mark it finished. Recap stats use only these entries. Old data is
  kept: existing sessions become unrated and not finished, and `sessions.json`
  keeps its format.
- **Poster and artwork choices.** Poster matching cleans exe and folder names,
  searches IGDB through the web poster proxy, and lets you pick a match or
  upload a JPG/PNG poster. Choices are saved per game in `posters.json` so they
  are not fetched again; uploaded posters are cropped to 2:3 and saved as
  600x900 JPEG. A game with no choice shows a named placeholder.
- **IGDB stays server-side.** `/api/posters` calls IGDB with Twitch Client ID
  and Client Secret stored only as Cloudflare Pages environment variables.
  Desktop poster search uses that proxy too. Run `web/supabase/recap.sql` once
  to add the optional columns.
- **Reliability and hardening fixes.** Sleep and resume gaps no longer count as
  play time, manual sessions pause automatic detection without double counting,
  DST changes keep totals and recaps aligned, corrupt active or snapshot files
  are kept as backups instead of losing history, backup copies include WAL
  data, the updater restart loop is bounded, the installer finds the release
  exe name and stops a running copy first, uploads cap body and list sizes,
  all upstream calls have timeouts, downloads reject non-JSON POSTs, legacy
  `?key=` login links are stripped without signing in, and the privacy page
  matches the stored fields and public leaderboard.

## 2.6.19

- Web layout: the footer sits at the bottom on short pages, game row actions
  have 44 px targets, the desktop gallery is a balanced 2x2 grid, the launch
  film has an English captions track, and the footer credit appears on every
  page.
- Privacy and login copy now match the real upload flow, key storage and
  delete behavior. The landing page has social metadata, download proof links,
  responsive images and a WebP poster.
- The download button starts the native download at once and counts clicks in
  the background. The counter says “download clicks” and the API limits POSTs
  per IP.
- Dashboard: clearer game action labels and order, a confirm before hiding an
  app, focus and status messages for states and actions, a truncated-data
  note, a neutral default profile name, an empty-state download link, and
  clean URLs.
- API: app rules and games read past 1,000 rows, the upload profile guard
  checks cleaned data, and the rule API returns a consistent 405.
- The icon script now writes the 256 px favicon; unused images are removed;
  tests cover the client, browser shell, responsive assets and API edge cases.

## 2.6.18

- The web dashboard keeps long profile and store names inside the page. They
  wrap instead of pushing the game rows past the right edge.
- Web controls now have a clear boundary in both themes. Input borders and
  quiet buttons meet the 3:1 non-text contrast rule, and the dark-theme delete
  action uses the error colour for readable hover and focus text.
- Error and empty states on the dashboard are announced to screen readers.
- A second click on **Download for Windows** while the first click is still
  starting is ignored, so the count is not added twice and the button label
  always returns to normal.

## 2.6.17

- **Sign in on a phone by QR code.** The account key card in Settings and the
  first-run key card have a **Show QR** button next to **Copy key**. It opens a
  plain dialog with a QR code for the web login link with the same account key.
  The QR code is made in the app with the small `fast_qr` crate.
- The web login page reads the key from the link, removes it from the address
  bar and history with `history.replaceState`, and signs in with the same
  `/api/summary` check and browser storage as the form. A typed key works   the same way as before.

## 2.6.11

- **The window runs on egui and eframe 0.38.** The move changes how the app
  builds its frame, not what it shows: the same sidebar, status bar, screens,
  dialogs and keyboard shortcuts at every window size. The panel API and the
  app entry point moved (`SidePanel`/`TopBottomPanel` to `Panel`, `App::update`
  to `App::ui`), and the page width now reads the context content rectangle.
- **The two quick-xml advisories are closed.** eframe 0.38 brings
  accesskit_winit 0.34, atspi 0.29, zbus 5 and quick-xml 0.41, so
  RUSTSEC-2026-0194 and RUSTSEC-2026-0195 no longer apply. The ignore list in
  `.cargo/audit.toml` is empty, and Dependabot tracks eframe again.

## 2.6.10

- **Add a game** now has a **Browse…** button next to the folder path field. It
  opens the native Windows folder dialog and puts the chosen folder in the
  field. A cancelled dialog changes nothing, and a typed path still works the
  same way.
- A folder with no `.exe` is refused with a clear message. Before, such a folder
  was added and could never track a game. A folder with an `.exe` but no store
  record is still added from its name.

## 2.6.9

- **SQLite** now comes from rusqlite 0.41 and bundles SQLite 3.54.1. SQLite
  before 3.54.0 could return uninitialized page-cache memory when a database
  is opened with a `-wal` file whose page size does not match the database
  (RUSTSEC-2026-0459, CVE-2026-119375). Game Hours writes `sessions.db` in WAL
  mode, so a crafted pair of files in the data folder could copy stale process
  memory into a session record. Only the dependency changed; the schema, the
  data and the app behavior are the same.
- **The security audit now fails the build.** `cargo audit` runs in CI without
  `continue-on-error`, so a new vulnerability stops the `check` job. Two
  quick-xml advisories stay on a dated ignore list in `.cargo/audit.toml`: that
  crate is compiled only for the accessibility bridge on non-Windows Unix
  targets, and its fix needs
  the planned eframe/accesskit update. The README Security section gives the
  reason and the risk.
- **serde** 1.0.230 replaces the yanked 1.0.229.

## 2.6.8

- The **Add a game** list uses the store app id as the merge key. A game that
  Windows lists and the store also lists now shows one row, not two, and the
  game's own exe wins over a console helper. A program in the same folder as a
  store row reads the same app id the scan reads.
- A Git command-line folder is a tool folder. A running `tail.exe` or another
  Git tool is no longer offered as a game.

## 2.6.7

- The app is general and not tied to one PC. The system-folder rule and the
  detector score no longer start with `C:`, so a Windows drive on another
  letter works the same. Steam libraries on any drive keep their own letter.
- The picker reads a store app id from a program folder the same way the
  Library scan does, so one rule matches both sources.
- New tests build a made-up second PC: a fake home folder, a fake registry
  list, a Steam library on a different drive letter and a user name that is
  not the developer's. The non-game rule still keeps VLC, antivirus and tools
  out.

## 2.6.6

- **sysinfo** 0.40 is now used. `System::new()` returns a `Result` in this
  version, so a process list that cannot be created is logged and the tracker
  stops, instead of a panic. No game rule or layout change.
- The minimum Rust version is now 1.95, because sysinfo 0.40 uses edition 2024
  and declares that `rust-version`.

## 2.6.5

- **windows** 0.101 is now used. The Start Menu shortcut code reads
  `PROPVARIANT` from its new `System::Com::StructuredStorage` location and
  enables the `Win32_System_Variant` / `StructuredStorage` features that
  `IPropertyStore::SetValue` needs. No app behavior change.

## 2.6.4

- The **Left out** card keeps every refused program, not only the newest 80.
  Rows are grouped by reason (tool, folder, publisher, no store record, other)
  with a count on every group. The first group opens by default; the other
  groups open on click. A list over 200 rows says how many are shown and adds
  **Show all**.

## 2.6.3

- **Add a game…** now has a **Choose folder…** button and a folder path field.
  A chosen or typed folder goes through the scan's game rule. A missing
  folder is refused; a folder with no game record is still added from its
  name. Long paths stay on one truncated line.

## 2.6.2

- Hash text is now formatted from the digest bytes. The sha1 0.11 and
  sha2 0.11 bumps compile and pass Clippy on Windows and on the portable
  targets. No game rule or layout change.

## 2.6.1

- The add-game picker and Library scan no longer depend on one person's
  paths, drive letters or installed programs. They read Windows uninstall
  records and each store's own manifests and folders: Steam library folders
  and app ids, Epic items, GOG, Ubisoft, EA and Xbox records.
- A program is a game when a store owns it or its folder holds a store
  manifest or app id. The name and publisher are the last fallback for a
  copied game. The picker now carries the same store app ids as the scan.
- The tool list is general: media and codec tools, databases, torrent clients,
  VPNs, git clients and editors share one list. The second-PC fixture shows
  store games come in and five tools stay out.

## 2.6.0

- Home fills the first screen at 900 tall. Poster rows flow without a fold
  gap, and the weekly cards start at the grid bottom at 1920.
- The Home header wraps at 1100 and 1280, and the 640 layout stacks the
  totals, side cards, week cards and header controls. Refresh keeps its full
  label.
- Poster titles shrink to fit. Settings puts Titles in view at 640 and in a
  short window, Sessions uses compact rows at 640, and Library and Settings
  text wraps. No page scrolls sideways. The window can now be 640 wide.

## 2.5.9

- The name test is looser. "Server", "editor" and "console" are no longer
  refused by themselves; they need a tool publisher or a tool folder. Short
  titles such as Raft, GTFO and R.E.P.O. pass.
- A Steam, Epic, GOG, Ubisoft, EA or Xbox folder, or a store app id, passes
  before the name test. The 2.5.8 hard tool list and folders are unchanged;
  the real picker still offers only CS2 and Euro Truck Simulator 2.

## 2.5.8

- The Add-game picker and the Library scan now need a positive game signal.
  A program is offered only when it is in a known game library or store, or
  when its name and publisher look like a game.
- Tools are refused by name and by folder: FFmpeg, GitHub Desktop, MySQL,
  PostgreSQL, qBittorrent, download clients, VPNs, editors, package managers,
  SDKs and similar. The known names, publishers and folders are in one list
  in `nongames.rs`.
- CS2, Euro Truck Simulator 2 and the ten library games stay offered. The
  refused programs keep a short reason in the Left out card.

## 2.5.7

- Checked with the real 11-game library at 1280x720 and 1100x720. Home keeps
  the first poster row whole and moves the next row under the fold, so no
  poster is cut at 720.
- Settings starts the Detection row on the first screen at 720 and the
  Advanced row at 900, with no blank strip. The Titles card previews five
  titles with Show all, so the card ends whole.
- The Left out card shows the count and five newest programs. Show all
  expands the full list from the top, Show less collapses it, and the reasons
  use a readable proportional font.

## 2.5.6

- The game rule now has hard stops and soft signals. The known non-game list
  (VLC, antivirus, browsers, media players, driver tools) and Windows system
  folders always refuse, even inside a game library.
- The publisher and tool-folder checks are soft. A game in a known game library
  with a game-style name is offered even when its publisher also makes tools.
  The same program in a plain tools folder is still refused, and a game-style
  name can clear a tool-folder name.
- The picker, the Library scan and the Titles reasons keep the same behavior
  for everything else.

## 2.5.5

- The Add-game picker now lists installed programs from the Windows uninstall
  keys (64-bit, 32-bit and per-user) and the known game folders. These merge
  with running programs, so a game does not have to run before it is added.
  One program path is listed once.
- The wider list uses the same four game checks. VLC, antivirus and driver
  tools stay out, and the Titles card keeps the reason for each refusal.
  The app skips its own program, entries without a program path, and Windows
  runtime, redistributable, update, SDK and driver packages.
- The registry and folder read runs on a worker thread when the picker opens.
  The main window does not wait for it.

## 2.5.4

- Home and Settings now scroll as one page from the header down. The Titles
  card no longer has small scroll lists inside it; the refused-program list is
  its own card below the settings.
- At 720 tall, no card is cut at the fold. Home keeps the live column to the
  cards that fit and puts the weekly bars and 12-week map under the games.
  Settings keeps the core cards on the first screen and moves the scan,
  tracking and data cards below. A short window can be 600 tall.
- Smaller gaps and tighter card padding do the work; text sizes are unchanged.
  The page has no sideways scroll.

## 2.5.3

- The Add-game picker offers every running program that passes the four
  non-game checks. A game installed under Program Files or AppData is offered
  again; only a hard refusal hides a program. The four checks are unchanged,
  so a media player, an antivirus and a driver tool stay out. The Titles card
  still shows each refusal with its reason.

## 2.5.2

- The top banner fits at every window size. The four totals no longer add
  hidden spacing that pushed the card past the right margin, and the home
  controls move to their own row when the title and the controls do not fit
  side by side. No control is clipped or covered.
- The home grid uses the full page width: more poster columns on a wide
  screen, a balanced last row when two even rows fit, and a side column that
  ends on the same right edge as the totals card. The page keeps its right
  margin, so no card is cut at the window edge.
- Settings cards are paired in rows, so both cards in a row start on the same
  line. The Titles card lists the programs the rule left out, with the reason
  for each one.
- The session table aligns GAME over the game names, PLAYED over the hours and
  ACTIONS over the buttons. Library store badges share one column. The Data
  card's Open folder button now opens the folder.
- Only games can appear in any list. The non-game rule checks the name, the
  app type (media player, antivirus, driver tool), the publisher and the
  install folder before a program can enter the library, the session ledger,
  the home screen or a picker. A known non-game cannot pass by moving to a
  game folder. The Add-game picker lists game-like programs only, and the
  Titles card shows every refused program with its reason.

## 2.5.1

- Keyboard reach for the hand-painted controls: left-bar items, switches,
  EDIT / DELETE and the poster tiles now take focus with Tab and respond to
  Enter or Space, like the buttons already did.

## 2.5.0

- New home screen. Game posters are the main thing: equal 3:4 tiles with the
  name under each poster and the hours on the poster, so the size of each game
  is easy to compare. A four-cell strip on top shows today, this week, the
  selected period and the session count. The right column shows what is
  running now, the most played games, the week and the last 12 weeks.
- One layout for the whole app: one spacing scale (4, 8, 12, 16, 24 px), one
  grid, the same row heights and text baselines, numbers right-aligned in
  fixed-width figures, and the same height and corner radius for every button,
  switch and input. The page keeps its right margin in scroll areas, so no
  screen scrolls sideways at 1280x720 or at 1920x1080.
- Sessions: a real table with aligned GAME / STORE / STARTED / PLAYED / ACTIONS
  columns; the hours column is right-aligned.
- Library: one row per game with its name, store, location and a switch, all on
  the same lines.
- Settings: two equal columns of cards; the Titles card shows whole rows.
- Games found in plain folders and in the programs Windows lists as installed
  are now tracked by default, because every game on the PC should be found.
  The tight marker test stays, and each row still shows where it came from, so
  a wrong find is easy to switch off.
- A non-game title with a trailing version or bitness tag is now caught:
  "VLC 3.0.20", "VLC 3.0.20 (64-bit)", "Google Chrome 131.0.6778.86",
  "... x64" and "... x86" are stripped before the non-game list is checked,
  for old sessions and for every new one.

## 2.4.0

- Cover art for every game, including cracked copies. A game that is not in
  the Steam library is matched on its own title against the Steam store
  catalogue, and the largest poster Steam offers (1200x1800) is cached in
  `covers/` for offline use. The match is strict: a title must be the same
  after edition and version words are removed, so a sequel or DLC never
  borrows another game's art. A game that cannot be matched shows a plain
  box with its initials. Lookups are remembered in `covers/titles.json`.
- Stop tracking programs that are not games. One list now lives in
  `nongames.rs` (browsers, players such as VLC, chat, launchers, antivirus,
  drivers and helpers), used by the detector, the library scan and the
  history cleanup. Utilities already in the ledger are soft-deleted once on
  first launch, and `non-games-removed.txt` lists what was removed and what
  was kept because the match was not exact.
- New **Titles** card in Settings: switch any title off to hide it from the
  charts and stop tracking it, and switch it back on at any time. Sessions
  are never deleted by hiding.
- The library scan now covers Epic, GOG, Xbox, Ubisoft and EA installs, the
  programs Windows lists as installed, and plain game folders one or two
  levels deep on every fixed disk. A game's name is read from its executable
  metadata and its folder, so a copy with no store entry is still found.
  Each result shows where it came from, the same game is only listed once,
  and Epic/GOG/Xbox/Ubisoft/EA installs are followed automatically.
- `--probe` reports the scan count per source, non-game sessions in the
  history, titles kept as unsure, and how many covers are cached.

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
- Portable data dirs and a single-instance lock.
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