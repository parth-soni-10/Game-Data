use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chrono::Utc;
use log::{info, warn};
use serde_json::Map;

use crate::autostart;
use crate::config::{AppPaths, Config, GameList};
use crate::detector::{DetectionEngine, LiveSession};
use crate::gamedetect::{AutoDetector, AutoGame};
use crate::library::{Game, LibraryStore, ShelfList};
use crate::notify;
use crate::procs;
use crate::steam;
use crate::store::{Session, SessionStore};
use crate::sync::SyncHandle;
use crate::timeutil::{format_iso, local_date, utcnow};

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub live: Vec<LiveSession>,
    pub tracked: BTreeMap<String, String>,
    pub detected: Vec<AutoGame>,
}

pub struct Shared {
    pub paths: AppPaths,
    pub config: Arc<Mutex<Config>>,
    pub games: Arc<Mutex<GameList>>,
    pub sessions: Arc<SessionStore>,
    pub library: Arc<LibraryStore>,
    pub snapshot: Arc<Mutex<Snapshot>>,
    pub sync: SyncHandle,
    pub revision: AtomicU64,
    pub stop: AtomicBool,
    pub steam_dirty: AtomicBool,
}

impl Shared {
    pub fn new(
        paths: AppPaths,
        config: Config,
        games: GameList,
        sessions: SessionStore,
        library: LibraryStore,
    ) -> Arc<Self> {
        let config = Arc::new(Mutex::new(config));
        let sessions = Arc::new(sessions);
        let library = Arc::new(library);
        let sync = SyncHandle::start(sessions.clone(), library.clone(), config.clone());
        Arc::new(Self {
            paths,
            config,
            games: Arc::new(Mutex::new(games)),
            sessions,
            library,
            snapshot: Arc::new(Mutex::new(Snapshot::default())),
            sync,
            revision: AtomicU64::new(1),
            stop: AtomicBool::new(false),
            steam_dirty: AtomicBool::new(false),
        })
    }

    pub fn bump(&self) {
        self.revision.fetch_add(1, Ordering::SeqCst);
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    pub fn config(&self) -> Config {
        self.config
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn save_config(&self, next: Config) {
        if let Ok(mut guard) = self.config.lock() {
            *guard = next.clone();
        }
        let _ = next.save(&self.paths.config_file());
        self.bump();
    }

    pub fn update_config(&self, update: impl FnOnce(&mut Config)) {
        let mut config = self.config();
        update(&mut config);
        self.save_config(config);
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn live(&self) -> Vec<LiveSession> {
        self.snapshot().live
    }

    pub fn tracked_games(&self) -> BTreeMap<String, String> {
        self.snapshot().tracked
    }

    pub fn games(&self) -> Vec<Game> {
        self.library.games(false)
    }

    pub fn lists(&self) -> Vec<ShelfList> {
        self.library.lists(false)
    }

    pub fn sessions(&self) -> Vec<Session> {
        self.sessions.records()
    }

    pub fn included_sessions(&self) -> Vec<Session> {
        let records = self.sessions.records();
        let disabled = self
            .config()
            .disabled_stores
            .iter()
            .map(|store| crate::stores::normalize(store))
            .collect::<HashSet<_>>();
        if disabled.is_empty() {
            return records;
        }
        let games = self.library.games(false);
        records
            .into_iter()
            .filter(|record| !disabled.contains(&session_store(record, &games)))
            .collect()
    }

    pub fn store_for_session(&self, record: &Session) -> String {
        session_store(record, &self.library.games(false))
    }

    pub fn upsert_game(&self, game: Game) -> Option<Game> {
        let result = self.library.upsert(game);
        self.bump();
        self.sync.request_push();
        result
    }

    pub fn remove_library_game(&self, id: &str) -> bool {
        let result = self.library.remove_game(id);
        if result {
            self.bump();
            self.sync.request_push();
        }
        result
    }

    pub fn save_list(&self, list: ShelfList) -> Option<ShelfList> {
        let result = self.library.save_list(list);
        self.bump();
        self.sync.request_push();
        result
    }

    pub fn remove_list(&self, id: &str) -> bool {
        let result = self.library.remove_list(id);
        if result {
            self.bump();
            self.sync.request_push();
        }
        result
    }

    pub fn add_to_list(&self, list_id: &str, game_id: &str) -> bool {
        let result = self.library.add_to_list(list_id, game_id, "");
        if result {
            self.bump();
            self.sync.request_push();
        }
        result
    }

    pub fn set_status(&self, id: &str, status: &str) {
        if let Some(mut game) = self.library.get(id) {
            game.status = crate::library::normalize_status(status);
            self.upsert_game(game);
        }
    }

    pub fn add_manual_session(
        &self,
        game: &str,
        start: &str,
        end: &str,
        platform: &str,
    ) -> Option<Session> {
        let mut extra = Map::new();
        extra.insert("platform".into(), serde_json::Value::String(platform.into()));
        extra.insert("source".into(), serde_json::Value::String("manual".into()));
        extra.insert("store".into(), serde_json::Value::String("Manual".into()));
        let record = Session {
            id: uuid::Uuid::new_v4().simple().to_string(),
            game: game.trim().to_string(),
            start: start.to_string(),
            end: end.to_string(),
            duration: 0,
            deleted: false,
            extra,
        };
        let saved = self.sessions.add_session(record)?;
        self.library.ensure_game(game, "played", "auto", "Manual");
        self.bump();
        self.sync.request_push();
        if self.config().notifications {
            notify::notify("Game Hours", &format!("{} — manual session saved", game));
        }
        Some(saved)
    }

    pub fn edit_session(&self, id: &str, game: &str, start: &str, end: &str) -> bool {
        let result = self.sessions.update_session(
            id,
            Some(game.to_string()),
            Some(start.to_string()),
            Some(end.to_string()),
        );
        if result {
            self.bump();
            self.sync.request_push();
        }
        result
    }

    pub fn delete_session(&self, id: &str) -> bool {
        let result = self.sessions.delete_session(id);
        if result {
            self.bump();
            self.sync.request_push();
        }
        result
    }

    pub fn toggle_notifications(&self) -> bool {
        let mut enabled = false;
        self.update_config(|config| {
            config.notifications = !config.notifications;
            enabled = config.notifications;
        });
        enabled
    }

    pub fn toggle_startup(&self) -> bool {
        if !autostart::supported() {
            return autostart::is_enabled();
        }
        let next = !autostart::is_enabled();
        if autostart::set_enabled(next) {
            next
        } else {
            autostart::is_enabled()
        }
    }

    pub fn remove_tracking(&self, key: &str) {
        if key.starts_with("steam:") {
            let appid = key.trim_start_matches("steam:").to_string();
            self.update_config(|config| {
                if !config.steam_ignored.contains(&appid) {
                    config.steam_ignored.push(appid.clone());
                }
            });
            self.steam_dirty.store(true, Ordering::SeqCst);
            return;
        }
        if key.starts_with("auto:") {
            let detected = self.snapshot().detected;
            let game = detected.iter().find(|game| game.key == key);
            if let Some(game) = game {
                if game.exe_path.starts_with("<protected>") {
                    let name = std::path::Path::new(&game.exe_path)
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default();
                    self.update_config(|config| {
                        if !config.ignored_processes.iter().any(|item| item.eq_ignore_ascii_case(&name)) {
                            config.ignored_processes.push(name.clone());
                        }
                    });
                } else {
                    let path = game.exe_path.clone();
                    self.update_config(|config| {
                        if !config.ignored_paths.contains(&path) {
                            config.ignored_paths.push(path.clone());
                        }
                    });
                }
            }
            return;
        }
        if let Ok(mut games) = self.games.lock() {
            games.remove(key);
        }
        self.bump();
    }

    pub fn sync_status(&self) -> String {
        self.sync.status()
    }

    pub fn open_data_folder(&self) {
        let _ = open::that(&self.paths.root);
    }

    pub fn add_tracked_game(&self, process: &str, display: &str) -> Result<(), String> {
        if let Ok(mut games) = self.games.lock() {
            games.add(process, display)?;
            self.bump();
            Ok(())
        } else {
            Err("games.json is busy".into())
        }
    }

    pub fn wishlist_check(&self, seen: &mut HashSet<(String, String)>) {
        let config = self.config();
        if !config.wishlist_alerts || !config.notifications {
            return;
        }
        let today = local_date(Utc::now());
        for game in self.library.games(false) {
            if game.status != "wishlist" || game.released.is_empty() {
                continue;
            }
            let Ok(released) = chrono::NaiveDate::parse_from_str(&game.released, "%Y-%m-%d") else {
                continue;
            };
            let days = (released - today).num_days();
            if !(0..=7).contains(&days) {
                continue;
            }
            let key = (game.id.clone(), game.released.clone());
            if !seen.insert(key) {
                continue;
            }
            let when = if days == 0 {
                "today".to_string()
            } else {
                format!("in {days} day{}", if days == 1 { "" } else { "s" })
            };
            notify::notify("Wishlist", &format!("{} releases {when}", game.name));
        }
    }

    pub fn spawn_tracker(self: &Arc<Self>) -> JoinHandle<()> {
        let shared = self.clone();
        thread::Builder::new()
            .name("tracker".into())
            .spawn(move || tracker_loop(shared))
            .expect("tracker thread")
    }
}

pub fn spawn_tracker(shared: Arc<Shared>) -> JoinHandle<()> {
    shared.spawn_tracker()
}

fn tracker_loop(shared: Arc<Shared>) {
    info!("tracker thread started");
    let config = shared.config();
    let mut engine = DetectionEngine::new(shared.paths.active_file(), config.grace_seconds as i64);
    let recovered = engine.recover();
    for session in recovered {
        finish_session(&shared, session);
    }
    let mut detector = AutoDetector::new();
    let mut system = sysinfo::System::new();
    let mut steam_cache: Vec<steam::SteamGame> = Vec::new();
    let mut steam_loaded = Instant::now() - Duration::from_secs(1000);
    let mut seen_wishlist = HashSet::new();
    let mut last_wishlist = Instant::now() - Duration::from_secs(6 * 60 * 60 + 1);
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        let started = Instant::now();
        let config = shared.config();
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
            .collect::<std::collections::BTreeMap<_, _>>();
        if steam_loaded.elapsed() >= Duration::from_secs(300)
            || shared.steam_dirty.swap(false, Ordering::SeqCst)
        {
            let mut games = Vec::new();
            if config.detect_steam {
                games.extend(steam::games(None));
            }
            games.extend(steam::folder_games(&config.game_folders));
            games.retain(|game| {
                !config.steam_ignored.contains(&game.appid)
                    && !disabled_stores.contains(&game.store)
            });
            steam_cache = games;
            steam_loaded = Instant::now();
        }
        let snapshot = procs::scan(&mut system);
        let mut auto_games = if config.detect_all_games {
            detector.games(
                &snapshot,
                &config.ignored_processes,
                &config.ignored_paths,
                config.aggressive_detection,
            )
        } else {
            Vec::new()
        };
        auto_games.retain(|game| {
            !disabled_stores.contains(&game.store)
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
            info!("session started: {} ({}) at {}", session.game, session.exe, format_iso(session.start));
            if config.auto_add_games {
                shared.library.ensure_game(&session.game, "playing", "auto", &session.store);
                shared.bump();
                shared.sync.request_push();
            }
            if config.notifications {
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
            snapshot.live = engine.live(Utc::now());
            snapshot.tracked = tracked;
            snapshot.detected = auto_games;
        }
        if last_wishlist.elapsed() >= Duration::from_secs(6 * 60 * 60) {
            shared.wishlist_check(&mut seen_wishlist);
            last_wishlist = Instant::now();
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

pub fn session_store(record: &Session, games: &[Game]) -> String {
    if let Some(store) = record.extra.get("store").and_then(|value| value.as_str()) {
        if !store.trim().is_empty() {
            return crate::stores::normalize(store);
        }
    }
    if let Some(game) = games
        .iter()
        .find(|game| game.name.eq_ignore_ascii_case(&record.game))
    {
        if !game.store.trim().is_empty() {
            return crate::stores::normalize(&game.store);
        }
        if !game.steam_appid.trim().is_empty() || game.source == "steam" {
            return "Steam".into();
        }
    }
    "Other".into()
}

fn finish_session(shared: &Shared, session: Session) {
    let name = session.game.clone();
    let duration = session.duration;
    let store = session
        .extra
        .get("store")
        .and_then(|value| value.as_str())
        .map(crate::stores::normalize)
        .unwrap_or_else(|| "Other".into());
    match shared.sessions.add_session(session) {
        Some(_) => {
            let config = shared.config();
            if config.auto_add_games {
                shared.library.ensure_game(&name, "played", "auto", &store);
                shared.bump();
            }
            shared.sync.request_push();
            if config.notifications {
                notify::notify(
                    "Game Hours",
                    &format!("{} — {} tracked", name, crate::format::fmt_duration(duration, false)),
                );
            }
        }
        None => warn!("could not save session for {name}"),
    }
}

pub fn probe(
    paths: &AppPaths,
    config: &Config,
    games: &GameList,
    store: &SessionStore,
    library: &LibraryStore,
) -> String {
    let mut lines: Vec<String> = Vec::new();
    macro_rules! say {
        ($($arg:tt)*) => {
            lines.push(format!($($arg)*))
        };
    }
    say!("app dir: {}", paths.root.display());
    say!("data: sessions.json, library.json, config.json, covers/, exports/ (all local)");
    say!("log file: {}", paths.log_file().display());
    say!("config: {}", paths.config_file().display());
    say!("shelf: {} ({} game(s))", paths.library_file().display(), library.games(false).len());
    say!("games tracked: {}", games.normalized().len());
    say!("universal detection: {}", if config.detect_all_games { "on" } else { "off" });
    say!("aggressive fallback: {}", if config.aggressive_detection { "on" } else { "off" });
    let snapshot = procs::current_snapshot();
    say!("processes visible: {}", snapshot.entries.len());
    let manual = games.normalized();
    let matches = manual
        .keys()
        .filter(|key| snapshot.by_name.contains_key(key.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    say!("tracked games running now: {}", if matches.is_empty() { "none".into() } else { matches.join(", ") });
    let steam_games = steam::games(None);
    say!("steam: {} installed game(s) auto-detected", steam_games.len());
    if !steam_games.is_empty() {
        say!("steam games: {}", steam_games.iter().map(|game| game.name.as_str()).collect::<Vec<_>>().join(", "));
    }
    let playtime = steam::read_playtime(None);
    say!("steam playtime: {} app(s) in localconfig.vdf", playtime.len());
    let lower_paths = snapshot.paths.iter().map(|path| path.to_lowercase()).collect::<Vec<_>>();
    let steam_running = steam_games
        .iter()
        .filter(|game| lower_paths.iter().any(|path| path.starts_with(&game.prefix())))
        .map(|game| game.name.as_str())
        .collect::<Vec<_>>();
    say!("steam games running now: {}", if steam_running.is_empty() { "none".into() } else { steam_running.join(", ") });
    let mut detector = AutoDetector::new();
    let auto = detector.games(
        &snapshot,
        &config.ignored_processes,
        &config.ignored_paths,
        config.aggressive_detection,
    );
    if auto.is_empty() {
        say!("detected games: none");
    } else {
        for game in &auto {
            say!(
                "detected game: {} [{}] {} ({})",
                game.name,
                game.score,
                game.exe_path,
                game.reasons.join(", ")
            );
        }
    }
    let records = store.records();
    say!(
        "sessions: {} live / {} total (tombstones included)",
        records.iter().filter(|session| !session.deleted).count(),
        records.len()
    );
    say!("sync mode: {}", config.sync_mode);
    say!("github sync: {}", if config.github.configured() { "configured" } else { "not configured" });
    say!("cloud sync: {}", if config.cloud.configured() { "configured" } else { "not configured" });
    say!("gui modules: ok");
    let report = lines.join("\n");
    println!("{report}");
    report
}
