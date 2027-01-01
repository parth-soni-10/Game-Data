use super::*;

/// Start and end must both land inside five seconds. A one-second loop leaves
/// room for the process scan and the detector work on every tick.
const MAX_POLL_SECONDS: u64 = 1;

fn poll_interval(config: &Config) -> Duration {
    Duration::from_secs(config.poll_seconds.clamp(1, MAX_POLL_SECONDS))
}

/// A game in the recent detected list counts as running now only when its
/// real executable is in this tick's process list.
fn auto_game_running(game: &crate::gamedetect::AutoGame, snapshot: &procs::Snapshot) -> bool {
    if game.exe_path.starts_with("<protected>") {
        let name = std::path::Path::new(&game.exe_path)
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        snapshot.by_name.contains_key(&name)
    } else {
        crate::detector::exe_running_now(snapshot, &game.exe_path)
    }
}

fn supervisor_loop(shared: Arc<Shared>) {
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        let run = shared.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tracker_loop(run)));
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        match result {
            Ok(()) => break,
            Err(payload) => {
                let message = payload
                    .downcast_ref::<&str>()
                    .map(|text| (*text).to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "unknown panic".into());
                log::error!("tracker panicked: {message}; restarting in 5s");
                thread::sleep(Duration::from_secs(5));
            }
        }
    }
    log::info!("tracker supervisor stopped");
}

fn tracker_loop(shared: Arc<Shared>) {
    info!("tracker thread started");
    let config = shared.config();
    // A game that is minimized or has no focus is not counted, whatever the
    // old CountOnlyFocused switch says.
    let mut engine = DetectionEngine::new(
        shared.paths.active_file(),
        config.grace_seconds as i64,
        true,
        config.idle_pause_seconds as i64,
    );
    engine.set_journal_path(shared.paths.session_journal_file());
    let recovered = engine.recover();
    for session in recovered {
        finish_session(&shared, session);
    }
    let mut detector = AutoDetector::new();
    let mut unknown_keys: HashSet<String> = HashSet::new();
    let Ok(mut system) = sysinfo::System::new() else {
        warn!("could not create the process list; the tracker stops");
        return;
    };
    let mut steam_cache: Vec<steam::SteamGame> = Vec::new();
    let mut steam_loaded = Instant::now() - Duration::from_secs(1000);
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        let started = Instant::now();
        // Sleep, hibernate and lid close arrive from the Windows power window.
        // Trim active sessions (automatic and manual) before anything can
        // count the time across the sleep.
        for event in shared.take_power_events() {
            if crate::power::pauses_tracking(event) {
                engine.on_power_event(event, utcnow());
                if shared.manual_active().is_some() {
                    shared.trim_manual_on_power();
                }
                log::info!("power event {event:?}: active session trimmed");
            }
        }
        let config = shared.config();
        engine.set_rules(
            config.grace_seconds as i64,
            true,
            config.idle_pause_seconds as i64,
        );
        // While tracking is paused nothing is recorded: no session time
        // grows and no new session starts. On resume the next tick opens a
        // new segment, so the paused time is not counted.
        if shared.is_tracking_paused() {
            crate::notify::set_do_not_disturb(false);
            // No play time grows while paused, but a game that closes now
            // must still end its session instead of staying open.
            let process_snapshot = procs::scan(&mut system);
            for session in engine.finish_exited(&process_snapshot) {
                finish_or_ask(&shared, &unknown_keys, session);
            }
            engine.pause_all();
            if let Ok(mut snapshot) = shared.snapshot.lock() {
                snapshot.live.clear();
                snapshot.detected_running.clear();
                snapshot.game_running = false;
                snapshot.paused = true;
                snapshot.idle_paused = false;
                snapshot.tracking_ready = true;
            }
            let elapsed = started.elapsed();
            let poll = poll_interval(&config);
            let mut remaining = poll.saturating_sub(elapsed);
            while remaining > Duration::ZERO && !shared.stop.load(Ordering::SeqCst) {
                let slice = remaining.min(Duration::from_millis(200));
                thread::sleep(slice);
                remaining = remaining.saturating_sub(slice);
            }
            continue;
        }
        // A manual Stop/Start session pauses automatic detection while it
        // runs. The tracker keeps its active map, but does not tick it.
        if shared.manual_active().is_some() {
            shared.touch_manual();
        }
        if let Some(manual) = shared.manual_active() {
            crate::notify::set_do_not_disturb(false);
            // Automatic sessions keep their history but stop counting while the
            // manual session runs, so the same minutes cannot be saved twice.
            engine.pause_all();
            if let Ok(mut snapshot) = shared.snapshot.lock() {
                snapshot.live = vec![LiveSession {
                    game: manual.game.clone(),
                    start: manual.start.clone(),
                    session_id: manual.id.clone(),
                    exe: String::new(),
                    exe_path: String::new(),
                }];
                snapshot.detected_running.clear();
                snapshot.tracking_ready = true;
            }
            let elapsed = started.elapsed();
            let poll = poll_interval(&config);
            let mut remaining = poll.saturating_sub(elapsed);
            while remaining > Duration::ZERO && !shared.stop.load(Ordering::SeqCst) {
                let slice = remaining.min(Duration::from_millis(200));
                thread::sleep(slice);
                remaining = remaining.saturating_sub(slice);
            }
            continue;
        }
        let disabled_stores = config
            .disabled_stores
            .iter()
            .map(|store| crate::stores::normalize(store))
            .collect::<HashSet<_>>();
        let manual = shared
            .games
            .lock()
            .map(|games| games.normalized())
            .unwrap_or_default()
            .into_iter()
            .map(|(key, name)| (key, config.display_title(&name)))
            .filter(|_| !disabled_stores.contains("Manual"))
            .filter(|(_, name)| !config.is_hidden_title(name))
            .filter(|(_, name)| !config.is_game_private(name))
            .filter(|(key, name)| {
                !config.is_app_ignored(name, key, "") && !config.is_app_removed(name, key, "")
            })
            .collect::<BTreeMap<_, _>>();
        let steam_timer_due = steam_loaded.elapsed() >= Duration::from_secs(300);
        let steam_dirty = shared.steam_dirty.swap(false, Ordering::SeqCst);
        if steam_timer_due || steam_dirty {
            let mut games = Vec::new();
            if config.enabled(Setting::DetectSteam) {
                games.extend(steam::games(None));
            }
            games = steam::merge_games(games, steam::folder_games(&config.game_folders));
            games.retain(|game| {
                let folder = game.install_dir.to_string_lossy();
                !config.steam_ignored.contains(&game.appid)
                    && !disabled_stores.contains(&game.store)
                    && !config.is_hidden_title(&game.name)
                    && !config.is_game_private(&game.name)
                    && !config.is_app_ignored(&game.name, "", &folder)
                    && !config.is_app_removed(&game.name, "", &folder)
            });
            for game in &mut games {
                game.name = config.display_title(&game.name);
            }
            steam_cache = games;
            steam_loaded = Instant::now();
        }
        let snapshot = procs::scan(&mut system);
        let mut auto_games = if config.enabled(Setting::DetectAllGames) {
            detector.games(
                &snapshot,
                &config.ignored_processes,
                &config.ignored_paths,
                config.enabled(Setting::AggressiveDetection),
                &config.user_game_rules,
            )
        } else if config.user_game_rules.iter().any(|rule| !rule.paused) {
            // User rules are explicit, so they still apply when universal
            // detection is turned off.
            crate::gamedetect::apply_user_rules(&snapshot, Vec::new(), &config.user_game_rules)
        } else {
            Vec::new()
        };
        auto_games.retain(|game| {
            let install = std::path::Path::new(&game.exe_path)
                .parent()
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_default();
            !disabled_stores.contains(&game.store)
                && !config.is_hidden_title(&game.name)
                && !config.is_game_private(&game.name)
                && !config.is_ignored_path(&game.exe_path)
                && !config.is_app_ignored(&game.name, &game.exe_path, &install)
                && !config.is_app_removed(&game.name, &game.exe_path, &install)
                && !config.is_ignored_process(
                    std::path::Path::new(&game.exe_path)
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default()
                        .as_str(),
                )
                && !crate::nongames::helper_process(
                    game.exe_path.rsplit(['/', '\\']).next().unwrap_or_default(),
                )
        });
        for game in &mut auto_games {
            game.name = config.display_title(&game.name);
        }
        crate::notify::set_do_not_disturb(crate::notify::fullscreen_dnd(&auto_games));
        let confirm_plan =
            crate::confirm::screen_auto_games(&config, &mut auto_games, &manual, &steam_cache);
        // `auto_games` keeps recently closed games for 15 minutes. This list
        // holds only games whose process is running on this tick, so the
        // Library does not show RUNNING NOW after the game closed.
        let auto_running: Vec<crate::gamedetect::AutoGame> = auto_games
            .iter()
            .filter(|game| auto_game_running(game, &snapshot))
            .cloned()
            .collect();
        unknown_keys.clear();
        unknown_keys.extend(confirm_plan.unknown.iter().map(|game| game.key.clone()));
        let mut store_map: HashMap<String, String> = HashMap::new();
        for key in manual.keys() {
            store_map.insert(key.clone(), "Manual".into());
        }
        for game in &steam_cache {
            store_map.insert(game.key(), game.store.clone());
        }
        for game in &auto_games {
            store_map.insert(game.key.clone(), game.store.clone());
        }
        let mut result = engine.tick(
            &snapshot,
            &manual,
            &steam_cache,
            &auto_games,
            &store_map,
            utcnow(),
        );
        // Close any session whose process is gone even if the detector kept
        // the game in its recent list or the key changed during exit.
        result.finished.extend(engine.finish_exited(&snapshot));
        let game_running = result.game_running;
        let idle_paused =
            config.idle_pause_seconds > 0 && snapshot.idle_seconds >= config.idle_pause_seconds;
        for session in result.started {
            crate::detlog::record(
                &session.game,
                "",
                &session.exe_path,
                crate::detlog::Action::Tracker,
                "session started by tracker",
            );
            info!(
                "session started: {} ({}) at {}",
                session.game,
                session.exe,
                format_iso(session.start)
            );
            shared.bump();
            if config.enabled(Setting::Notifications) {
                notify::notify("Game Hours", &format!("{} — session started", session.game));
            }
        }
        for session in result.finished {
            finish_or_ask(&shared, &unknown_keys, session);
        }
        let mut tracked = manual.clone();
        for game in &steam_cache {
            tracked.insert(game.key(), game.name.clone());
        }
        for game in &auto_games {
            tracked.insert(game.key.clone(), game.name.clone());
        }
        if let Ok(mut snapshot) = shared.snapshot.lock() {
            snapshot.live = engine.live();
            snapshot.tracked = tracked;
            snapshot.detected = auto_games;
            snapshot.detected_running = auto_running;
            snapshot.steam_appids = steam_cache
                .iter()
                .filter(|game| {
                    !game.appid.is_empty() && game.appid.chars().all(|ch| ch.is_ascii_digit())
                })
                .map(|game| (game.name.to_lowercase(), game.appid.clone()))
                .collect();
            snapshot.game_running = game_running;
            snapshot.paused = false;
            snapshot.idle_paused = idle_paused;
            snapshot.tracking_ready = true;
        }
        let elapsed = started.elapsed();
        let poll = poll_interval(&config);
        let mut remaining = poll.saturating_sub(elapsed);
        while remaining > Duration::ZERO && !shared.stop.load(Ordering::SeqCst) {
            let slice = remaining.min(Duration::from_millis(200));
            thread::sleep(slice);
            remaining = remaining.saturating_sub(slice);
        }
    }
    let finished = engine.stop(true);
    for session in finished {
        finish_or_ask(&shared, &unknown_keys, session);
    }
    if let Ok(mut snapshot) = shared.snapshot.lock() {
        snapshot.live.clear();
        snapshot.detected_running.clear();
        snapshot.game_running = false;
    }
    info!("tracker stopped");
}

/// Unknown-app tracks shorter than this are dropped without a prompt.
pub(super) const UNKNOWN_MIN_SECONDS: i64 = 120;
/// A session review prompt is offered only for sessions this long (10 minutes).
pub(super) const REVIEW_MIN_SECONDS: i64 = 600;

/// Known games save at once. An unknown app waits in memory until the user
/// answers the in-app question shown after the app closes. A short unknown
/// track under two minutes is dropped with no prompt.
pub(super) fn finish_or_ask(shared: &Shared, unknown_keys: &HashSet<String>, session: Session) {
    let key = session
        .extra
        .get("exe")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    if unknown_keys.contains(key) {
        if session.duration < UNKNOWN_MIN_SECONDS {
            log::info!(
                "dropped short unknown app track: {} ({}s)",
                session.game,
                session.duration
            );
            return;
        }
        // Once answered, the same app is never asked again: yes is an allowed
        // rule and saves at once, no is an ignore rule and is dropped above.
        let config = shared.config();
        let exe_path = session_exe_path(&session);
        let exe_key = session_exe_key(&session);
        let install_dir = {
            let saved = session_install_dir(&session);
            if saved.is_empty() {
                crate::confirm::install_dir(&exe_path)
            } else {
                saved
            }
        };
        if config.is_app_allowed(&session.game, &exe_path, &install_dir)
            && !config.is_session_ignored(&session.game, &exe_path, &exe_key)
        {
            finish_session(shared, session);
        } else {
            shared.queue_unknown_app(session);
        }
    } else {
        finish_session(shared, session);
    }
}

pub(super) fn finish_session(shared: &Shared, session: Session) {
    finish_session_inner(shared, session, true);
}

/// Save an unknown app's session after the review dialog already asked about
/// it. No second review prompt is queued.
pub(super) fn finish_session_without_review(shared: &Shared, session: Session) {
    finish_session_inner(shared, session, false);
}

fn finish_session_inner(shared: &Shared, session: Session, ask_review: bool) {
    // A known non-game never reaches the ledger, whatever the detector thought.
    if crate::nongames::is_non_game_title(&session.game)
        || crate::nongames::is_non_game_process(&session.game)
        || crate::nongames::reason_for_install(&session.game, "", "").is_some()
    {
        crate::detlog::record(
            &session.game,
            "",
            &session_exe_path(&session),
            crate::detlog::Action::Ignored,
            "not saved: non-game title or process",
        );
        log::info!("not saving non-game session: {}", session.game);
        return;
    }
    let config = shared.config();
    if config.is_hidden_title(&session.game) {
        crate::detlog::record(
            &session.game,
            "",
            &session_exe_path(&session),
            crate::detlog::Action::Ignored,
            "not saved: hidden title",
        );
        log::info!("not saving hidden title: {}", session.game);
        return;
    }
    if config.is_game_private(&session.game) {
        crate::detlog::record(
            &session.game,
            "",
            &session_exe_path(&session),
            crate::detlog::Action::Ignored,
            "not saved: private game mode",
        );
        log::info!("not saving private game: {}", session.game);
        return;
    }
    let exe_path = session
        .extra
        .get("exePath")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    let exe_key = session
        .extra
        .get("exe")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    if config.is_session_ignored(&session.game, exe_path, exe_key) {
        crate::detlog::record(
            &session.game,
            "",
            exe_path,
            crate::detlog::Action::Ignored,
            "not saved: ignored app rule",
        );
        log::info!("not saving ignored app session: {}", session.game);
        return;
    }
    let install_dir = session
        .extra
        .get("installDir")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    if config.is_app_removed(&session.game, exe_path, install_dir) {
        crate::detlog::record(
            &session.game,
            "",
            exe_path,
            crate::detlog::Action::Ignored,
            "not saved: app removed from library",
        );
        log::info!("not saving removed app session: {}", session.game);
        return;
    }
    let name = session.game.clone();
    let duration = session.duration;
    let auto_closed = session
        .extra
        .get("autoClosed")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    match shared.sessions.add_session(session) {
        Some(saved) => {
            crate::detlog::record(
                &saved.game,
                "",
                &session_exe_path(&saved),
                crate::detlog::Action::Tracker,
                &format!(
                    "session saved: {} ({}s)",
                    crate::format::fmt_duration(saved.duration, false),
                    saved.duration
                ),
            );
            shared.note_tracked_app_visible(&saved);
            shared.record_last_tracked(&saved);
            if auto_closed {
                if let Ok(mut slot) = shared.last_app_undo.lock() {
                    *slot = Some(AppUndo::DeletedSessions {
                        ids: vec![saved.id.clone()],
                        name: saved.game.clone(),
                    });
                }
            }
            let _ = crate::trustlog::record(&shared.paths.root, &saved);
            shared.note_long_session(&saved.game, duration);
            shared.note_long_session_prompt(&saved);
            shared.bump();
            shared.sync.request_push();
            shared.upload.request_session(&saved.id);
            if ask_review && duration >= REVIEW_MIN_SECONDS {
                shared.queue_review(&saved.id);
            }
            if shared.config().enabled(Setting::Notifications) {
                notify::notify(
                    "Game Hours",
                    &format!(
                        "{} — {} tracked",
                        name,
                        crate::format::fmt_duration(duration, false)
                    ),
                );
            }
        }
        None => warn!("could not save session for {name}"),
    }
}

impl Shared {
    pub fn spawn_tracker(self: &Arc<Self>) -> Option<JoinHandle<()>> {
        self.start_tracker_with(|job| thread::Builder::new().name("tracker".into()).spawn(job))
    }

    pub(super) fn start_tracker_with<F>(self: &Arc<Self>, spawn: F) -> Option<JoinHandle<()>>
    where
        F: FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>,
    {
        let shared = self.clone();
        let job: Box<dyn FnOnce() + Send> = Box::new(move || supervisor_loop(shared));
        match spawn(job) {
            Ok(handle) => Some(handle),
            Err(err) => {
                crate::shared::report_save_error(format!(
                    "The tracker could not start: {err}. Sessions are not being recorded."
                ));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_detected_game_is_not_running_from_an_empty_process_list() {
        let game = crate::gamedetect::AutoGame {
            key: "auto:truck".into(),
            name: "Euro Truck Simulator 2".into(),
            window_title: "Euro Truck Simulator 2".into(),
            has_visible_window: true,
            exe_path:
                r"C:\My_data\Games\Euro.Truck.Simulator.2.v1.62.4.2-P2P\bin\win_x64\eurotrucks2.exe"
                    .into(),
            score: 25,
            reasons: Vec::new(),
            store: "Other".into(),
        };
        let empty = procs::Snapshot::default();
        assert!(
            !auto_game_running(&game, &empty),
            "the recent detected list must not keep RUNNING NOW after exit"
        );
        let running = procs::Snapshot {
            paths: vec![game.exe_path.clone()],
            ..Default::default()
        };
        assert!(auto_game_running(&game, &running));
    }

    #[test]
    fn poll_interval_caps_old_configs_at_one_second() {
        let mut config = Config::default();
        assert_eq!(poll_interval(&config), Duration::from_secs(1));
        config.poll_seconds = 5;
        assert_eq!(
            poll_interval(&config),
            Duration::from_secs(1),
            "an old five-second config must still poll every second"
        );
        config.poll_seconds = 0;
        assert_eq!(poll_interval(&config), Duration::from_secs(1));
    }
}
