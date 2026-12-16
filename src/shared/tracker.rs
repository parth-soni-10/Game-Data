use super::*;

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
    let mut engine = DetectionEngine::new(
        shared.paths.active_file(),
        config.grace_seconds as i64,
        config.enabled(Setting::CountOnlyFocused),
        config.idle_pause_seconds as i64,
    );
    let recovered = engine.recover();
    for session in recovered {
        finish_session(&shared, session);
    }
    let mut detector = AutoDetector::new();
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
        let config = shared.config();
        engine.set_rules(
            config.grace_seconds as i64,
            config.enabled(Setting::CountOnlyFocused),
            config.idle_pause_seconds as i64,
        );
        // A manual Stop/Start session pauses automatic detection while it
        // runs. The tracker keeps its active map, but does not tick it.
        if let Some(manual) = shared.manual_active() {
            if let Ok(mut snapshot) = shared.snapshot.lock() {
                snapshot.live = vec![LiveSession {
                    game: manual.game.clone(),
                    start: manual.start.clone(),
                }];
            }
            let elapsed = started.elapsed();
            let poll = Duration::from_secs(config.poll_seconds.max(1));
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
            .filter(|_| !disabled_stores.contains("Manual"))
            .filter(|(_, name)| !config.is_hidden_title(name))
            .collect::<BTreeMap<_, _>>();
        let steam_timer_due = steam_loaded.elapsed() >= Duration::from_secs(300);
        let steam_dirty = shared.steam_dirty.swap(false, Ordering::SeqCst);
        if steam_timer_due || steam_dirty {
            let mut games = Vec::new();
            if config.enabled(Setting::DetectSteam) {
                games.extend(steam::games(None));
            }
            games.extend(steam::folder_games(&config.game_folders));
            games.retain(|game| {
                !config.steam_ignored.contains(&game.appid)
                    && !disabled_stores.contains(&game.store)
                    && !config.is_hidden_title(&game.name)
            });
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
            )
        } else {
            Vec::new()
        };
        auto_games.retain(|game| {
            !disabled_stores.contains(&game.store)
                && !config.is_hidden_title(&game.name)
                && !config.is_ignored_path(&game.exe_path)
                && !config.is_ignored_process(
                    std::path::Path::new(&game.exe_path)
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default()
                        .as_str(),
                )
        });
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
        let result = engine.tick(
            &snapshot,
            &manual,
            &steam_cache,
            &auto_games,
            &store_map,
            utcnow(),
        );
        for session in result.started {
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
            finish_session(&shared, session);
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
            snapshot.steam_appids = steam_cache
                .iter()
                .filter(|game| {
                    !game.appid.is_empty() && game.appid.chars().all(|ch| ch.is_ascii_digit())
                })
                .map(|game| (game.name.to_lowercase(), game.appid.clone()))
                .collect();
        }
        let elapsed = started.elapsed();
        let poll = Duration::from_secs(config.poll_seconds.max(1));
        let mut remaining = poll.saturating_sub(elapsed);
        while remaining > Duration::ZERO && !shared.stop.load(Ordering::SeqCst) {
            let slice = remaining.min(Duration::from_millis(200));
            thread::sleep(slice);
            remaining = remaining.saturating_sub(slice);
        }
    }
    let finished = engine.stop(true);
    for session in finished {
        finish_session(&shared, session);
    }
    if let Ok(mut snapshot) = shared.snapshot.lock() {
        snapshot.live.clear();
    }
    info!("tracker stopped");
}

fn finish_session(shared: &Shared, session: Session) {
    // A known non-game never reaches the ledger, whatever the detector thought.
    if crate::nongames::is_non_game_title(&session.game)
        || crate::nongames::is_non_game_process(&session.game)
        || crate::nongames::reason_for_install(&session.game, "", "").is_some()
    {
        log::info!("not saving non-game session: {}", session.game);
        return;
    }
    if shared.config().is_hidden_title(&session.game) {
        log::info!("not saving hidden title: {}", session.game);
        return;
    }
    let name = session.game.clone();
    let duration = session.duration;
    match shared.sessions.add_session(session) {
        Some(saved) => {
            shared.bump();
            shared.sync.request_push();
            shared.upload.request_session(&saved.id);
            shared.queue_review(&saved.id);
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
        let shared = self.clone();
        match thread::Builder::new()
            .name("tracker".into())
            .spawn(move || supervisor_loop(shared))
        {
            Ok(handle) => Some(handle),
            Err(err) => {
                log::error!("could not start the tracker thread: {err}");
                None
            }
        }
    }
}
