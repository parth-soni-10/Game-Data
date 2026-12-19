use super::*;

/// Start and end must both land inside five seconds. A one-second loop leaves
/// room for the process scan and the detector work on every tick.
const MAX_POLL_SECONDS: u64 = 1;

fn poll_interval(config: &Config) -> Duration {
    Duration::from_secs(config.poll_seconds.clamp(1, MAX_POLL_SECONDS))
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
    let mut failed_confirms: HashSet<String> = HashSet::new();
    let mut prompts = crate::confirm::UnknownAppPrompts::new();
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
        // Answers from a question opened on a worker thread. Polling never
        // waits, so the tracker keeps ticking while a dialog is open.
        for (game, answer) in prompts.poll() {
            apply_prompt_answer(&shared, &mut failed_confirms, &game, answer);
        }
        let config = shared.config();
        engine.set_rules(
            config.grace_seconds as i64,
            config.enabled(Setting::CountOnlyFocused),
            config.idle_pause_seconds as i64,
        );
        // A manual Stop/Start session pauses automatic detection while it
        // runs. The tracker keeps its active map, but does not tick it.
        if shared.manual_active().is_some() {
            shared.touch_manual();
        }
        if let Some(manual) = shared.manual_active() {
            // Automatic sessions keep their history but stop counting while the
            // manual session runs, so the same minutes cannot be saved twice.
            engine.pause_all();
            if let Ok(mut snapshot) = shared.snapshot.lock() {
                snapshot.live = vec![LiveSession {
                    game: manual.game.clone(),
                    start: manual.start.clone(),
                }];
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
            .filter(|_| !disabled_stores.contains("Manual"))
            .filter(|(_, name)| !config.is_hidden_title(name))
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
                    && !config.is_app_ignored(&game.name, "", &folder)
                    && !config.is_app_removed(&game.name, "", &folder)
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
            let install = std::path::Path::new(&game.exe_path)
                .parent()
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_default();
            !disabled_stores.contains(&game.store)
                && !config.is_hidden_title(&game.name)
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
        });
        let confirm_plan = crate::confirm::screen_auto_games(
            &config,
            &mut auto_games,
            crate::confirm::ScreenContext {
                manual: &manual,
                steam_games: &steam_cache,
                snapshot: &snapshot,
                focus_only: config.enabled(Setting::CountOnlyFocused),
                idle_pause: config.idle_pause_seconds as i64,
                failed_keys: &failed_confirms,
            },
            |game| prompts.ask(game),
        );
        for game in &confirm_plan.allowed {
            let rule = crate::apprules::AppRule::new(
                &game.name,
                &game.exe_path,
                &crate::confirm::install_dir(&game.exe_path),
            );
            shared.update_config(|config| {
                config.set_app_allowed(rule);
            });
            info!(
                "unknown app confirmed as a game: {} ({})",
                game.name, game.exe_path
            );
        }
        for game in &confirm_plan.excluded {
            let dir = crate::confirm::install_dir(&game.exe_path);
            warn!(
                "unknown app excluded by user: {} ({})",
                game.name, game.exe_path
            );
            shared.mark_not_a_game(&game.name, &game.exe_path, &dir);
        }
        for (game, reason) in &confirm_plan.failed {
            warn!(
                "could not show confirmation dialog for {} ({}): {}; not tracking",
                game.name, game.exe_path, reason
            );
            failed_confirms.insert(game.key.clone());
        }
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
        let game_running = result.game_running;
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
            snapshot.game_running = game_running;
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
        finish_session(&shared, session);
    }
    if let Ok(mut snapshot) = shared.snapshot.lock() {
        snapshot.live.clear();
        snapshot.game_running = false;
    }
    info!("tracker stopped");
}

/// Applies a Yes, No or Failed answer from an unknown-app question. Yes adds
/// the app rule so the next tick starts its session like any known game.
fn apply_prompt_answer(
    shared: &Shared,
    failed_confirms: &mut HashSet<String>,
    game: &crate::gamedetect::AutoGame,
    answer: crate::confirm::DialogAnswer,
) {
    match answer {
        crate::confirm::DialogAnswer::Yes => {
            let rule = crate::apprules::AppRule::new(
                &game.name,
                &game.exe_path,
                &crate::confirm::install_dir(&game.exe_path),
            );
            shared.update_config(|config| {
                config.set_app_allowed(rule);
            });
            info!(
                "unknown app confirmed as a game: {} ({})",
                game.name, game.exe_path
            );
        }
        crate::confirm::DialogAnswer::No => {
            let dir = crate::confirm::install_dir(&game.exe_path);
            warn!(
                "unknown app excluded by user: {} ({})",
                game.name, game.exe_path
            );
            shared.mark_not_a_game(&game.name, &game.exe_path, &dir);
        }
        crate::confirm::DialogAnswer::Failed(reason) => {
            warn!(
                "could not show confirmation dialog for {} ({}): {}; not tracking",
                game.name, game.exe_path, reason
            );
            failed_confirms.insert(game.key.clone());
        }
        crate::confirm::DialogAnswer::Pending => {}
    }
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
    let config = shared.config();
    if config.is_hidden_title(&session.game) {
        log::info!("not saving hidden title: {}", session.game);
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
        log::info!("not saving ignored app session: {}", session.game);
        return;
    }
    let install_dir = session
        .extra
        .get("installDir")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    if config.is_app_removed(&session.game, exe_path, install_dir) {
        log::info!("not saving removed app session: {}", session.game);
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
