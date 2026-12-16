use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use log::{info, warn};

use crate::autostart;
use crate::config::{AppPaths, Config, GameList, Setting};
use crate::detector::{DetectionEngine, LiveSession};
use crate::gamedetect::{AutoDetector, AutoGame};
use crate::notify;
use crate::procs;
use crate::steam;
use crate::store::{Session, SessionStore};
use crate::sync::SyncHandle;
use crate::timeutil::{format_iso, utcnow};
use crate::updater::{self, UpdateInfo};
use crate::upload::UploadHandle;

/// The last save that failed and was not shown yet. Saves run on the tracker
/// threads too, so they leave the reason here for the window to pick up.
static SAVE_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// Record a save that failed: log it and keep it for the window.
pub fn report_save_error(message: impl Into<String>) {
    let message = message.into();
    log::error!("{message}");
    if let Ok(mut slot) = SAVE_ERROR.lock() {
        *slot = Some(message);
    }
}

/// Take the pending save error, if one exists. The window calls this per frame.
pub fn take_save_error() -> Option<String> {
    SAVE_ERROR.lock().ok().and_then(|mut slot| slot.take())
}

/// Write the config, and keep it in memory only when the write worked, so the
/// window keeps showing the last saved values after a failure.
fn commit_config(slot: &Mutex<Config>, path: &Path, next: Config) -> bool {
    if next.save(path).is_err() {
        return false;
    }
    if let Ok(mut guard) = slot.lock() {
        *guard = next;
    }
    true
}

#[derive(Clone, Debug, Default)]
pub struct PurgeReport {
    pub removed: usize,
    pub removed_titles: Vec<String>,
    /// Titles that look like a non-game but were kept, because the code was
    /// not sure. They are listed here so nothing disappears by accident.
    pub kept: Vec<String>,
}

impl PurgeReport {
    pub fn text(&self) -> String {
        let mut lines = vec![
            format!("Non-game sessions removed: {}", self.removed),
            format!(
                "Titles kept because the match was not exact: {}",
                self.kept.len()
            ),
            String::new(),
        ];
        if !self.removed_titles.is_empty() {
            lines.push("Removed:".into());
            lines.extend(self.removed_titles.iter().map(|title| format!("- {title}")));
            lines.push(String::new());
        }
        if !self.kept.is_empty() {
            lines.push("Kept (not removed):".into());
            lines.extend(self.kept.iter().map(|title| format!("- {title}")));
            lines.push(String::new());
        }
        lines.join("\n")
    }
}

pub const NO_GAME_RECORD_NOTE: &str = "No game record found. It is added from its name.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderAdd {
    pub path: String,
    pub name: Option<String>,
}

impl FolderAdd {
    pub fn message(&self) -> String {
        match &self.name {
            Some(name) => format!("Game record found: {name}. Folder added."),
            None => NO_GAME_RECORD_NOTE.into(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub live: Vec<LiveSession>,
    pub tracked: BTreeMap<String, String>,
    pub detected: Vec<AutoGame>,
    pub steam_appids: HashMap<String, String>,
}

pub struct Shared {
    pub paths: AppPaths,
    pub config: Arc<Mutex<Config>>,
    pub games: Arc<Mutex<GameList>>,
    pub sessions: Arc<SessionStore>,
    pub snapshot: Arc<Mutex<Snapshot>>,
    pub sync: SyncHandle,
    pub upload: UploadHandle,
    pub revision: AtomicU64,
    pub stop: AtomicBool,
    pub steam_dirty: AtomicBool,
    pub update: Arc<Mutex<Option<UpdateInfo>>>,
    pub update_status: Arc<Mutex<String>>,
    pub cover_failed: Arc<Mutex<HashSet<String>>>,
    pub cover_inflight: Arc<Mutex<HashSet<String>>>,
    /// Normalised title -> Steam app id. An empty value means "looked up, no
    /// match", so a missing game is not searched again and again.
    pub cover_titles: Arc<Mutex<HashMap<String, String>>>,
    pub scan: Arc<Mutex<crate::scan::ScanState>>,
}

impl Shared {
    pub fn new(
        paths: AppPaths,
        config: Config,
        games: GameList,
        sessions: SessionStore,
    ) -> Arc<Self> {
        let config = Arc::new(Mutex::new(config));
        let sessions = Arc::new(sessions);
        let sync = SyncHandle::start(sessions.clone(), config.clone());
        let upload = UploadHandle::start(&paths.root, sessions.clone());
        let cover_titles = Arc::new(Mutex::new(crate::covers::load_index(&paths.root)));
        Arc::new(Self {
            paths,
            config,
            games: Arc::new(Mutex::new(games)),
            sessions,
            snapshot: Arc::new(Mutex::new(Snapshot::default())),
            sync,
            upload,
            revision: AtomicU64::new(1),
            stop: AtomicBool::new(false),
            steam_dirty: AtomicBool::new(false),
            update: Arc::new(Mutex::new(None)),
            update_status: Arc::new(Mutex::new("Not checked".into())),
            cover_failed: Arc::new(Mutex::new(HashSet::new())),
            cover_inflight: Arc::new(Mutex::new(HashSet::new())),
            cover_titles,
            scan: Arc::new(Mutex::new(crate::scan::ScanState {
                scanning: false,
                status: "Not scanned yet".into(),
                results: Vec::new(),
                by_source: Vec::new(),
            })),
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
        commit_config(&self.config, &self.paths.config_file(), next);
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

    pub fn tracked_games(&self) -> BTreeMap<String, String> {
        self.snapshot()
            .tracked
            .into_iter()
            .filter(|(_, name)| {
                !crate::nongames::is_non_game_title(name)
                    && !crate::nongames::is_non_game_process(name)
            })
            .collect()
    }

    pub fn reload_local(&self) {
        self.sessions.reload();
        if let Ok(mut games) = self.games.lock() {
            let path = games.path.clone();
            *games = GameList::load(path);
        }
        self.bump();
    }

    pub fn included_sessions(&self) -> Vec<Session> {
        let records = self.sessions.records();
        let config = self.config();
        let disabled = config
            .disabled_stores
            .iter()
            .map(|store| crate::stores::normalize(store))
            .collect::<HashSet<_>>();
        records
            .into_iter()
            .filter(|record| !crate::nongames::is_non_game_title(&record.game))
            .filter(|record| !config.is_hidden_title(&record.game))
            .filter(|record| !disabled.contains(&session_store(record)))
            .collect()
    }

    /// Remove saved sessions for known non-games. Runs once, keeps everything
    /// it is not sure about, and writes a report next to the data.
    pub fn run_non_game_purge(&self) -> Option<PurgeReport> {
        if self.config().non_game_purge_version >= 2 {
            return None;
        }
        let mut report = PurgeReport::default();
        for record in self.sessions.records() {
            if record.deleted {
                continue;
            }
            if crate::nongames::is_non_game_title(&record.game) {
                if self.sessions.delete_session(&record.id) {
                    self.upload.request_session(&record.id);
                    report.removed += 1;
                    if !report
                        .removed_titles
                        .iter()
                        .any(|title| title.eq_ignore_ascii_case(&record.game))
                    {
                        report.removed_titles.push(record.game.clone());
                    }
                }
            } else if crate::nongames::looks_like_non_game(&record.game)
                && !report
                    .kept
                    .iter()
                    .any(|title| title.eq_ignore_ascii_case(&record.game))
            {
                report.kept.push(record.game.clone());
            }
        }
        report.removed_titles.sort();
        report.kept.sort();
        let _ = std::fs::write(self.paths.root.join("non-games-removed.txt"), report.text());
        self.update_config(|config| config.non_game_purge_version = 2);
        if report.removed > 0 {
            self.sync.request_push();
            log::info!(
                "removed {} non-game session(s); kept {} near match(es)",
                report.removed,
                report.kept.len()
            );
        }
        Some(report)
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
            self.upload.request_session(id);
        }
        result
    }

    pub fn delete_session(&self, id: &str) -> bool {
        let result = self.sessions.delete_session(id);
        if result {
            self.bump();
            self.sync.request_push();
            self.upload.request_session(id);
        }
        result
    }

    pub fn toggle_notifications(&self) -> bool {
        let mut enabled = false;
        self.update_config(|config| {
            enabled = !config.enabled(Setting::Notifications);
            config.set_enabled(Setting::Notifications, enabled);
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
            if let Some(game) = detected.iter().find(|game| game.key == key) {
                if game.exe_path.starts_with("<protected>") {
                    let name = std::path::Path::new(&game.exe_path)
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default();
                    self.update_config(|config| {
                        if !config
                            .ignored_processes
                            .iter()
                            .any(|item| item.eq_ignore_ascii_case(&name))
                        {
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

    pub fn conflicts(&self) -> Vec<crate::store::Conflict> {
        self.sessions.conflicts()
    }

    pub fn resolve_conflict(&self, id: &str, use_remote: bool) -> bool {
        let result = self.sessions.resolve_conflict(id, use_remote);
        if result {
            self.bump();
            self.sync.request_push();
            self.upload.request_session(id);
        }
        result
    }

    pub fn resolve_all_conflicts(&self, use_remote: bool) -> usize {
        let ids = self
            .conflicts()
            .into_iter()
            .map(|conflict| conflict.id)
            .collect::<Vec<_>>();
        let resolved = self.sessions.resolve_all_conflicts(use_remote);
        if resolved > 0 {
            self.bump();
            self.sync.request_push();
            for id in ids {
                self.upload.request_session(&id);
            }
        }
        resolved
    }

    pub fn check_updates(&self) {
        if let Ok(mut status) = self.update_status.lock() {
            *status = "Checking for updates…".into();
        }
        let update = self.update.clone();
        let status = self.update_status.clone();
        let _ = thread::Builder::new()
            .name("update-check".into())
            .spawn(move || {
                let message = match updater::check() {
                    Ok(Some(info)) => {
                        let version = info.version.clone();
                        if let Ok(mut slot) = update.lock() {
                            *slot = Some(info);
                        }
                        format!("Update {version} available")
                    }
                    Ok(None) => "Game Hours is up to date".into(),
                    Err(err) => err,
                };
                if let Ok(mut guard) = status.lock() {
                    *guard = message;
                }
            });
    }

    pub fn update_info(&self) -> Option<UpdateInfo> {
        self.update.lock().ok().and_then(|guard| guard.clone())
    }

    pub fn update_status(&self) -> String {
        self.update_status
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| "Update status unavailable".into())
    }

    pub fn install_update(&self) -> Result<(), String> {
        let info = self
            .update_info()
            .ok_or_else(|| "No update available".to_string())?;
        let downloaded = updater::download(&info)?;
        updater::install_and_restart(&downloaded)
    }
    pub fn open_data_folder(&self) {
        let _ = open::that(&self.paths.root);
    }

    pub fn cover_path(&self, appid: &str) -> std::path::PathBuf {
        crate::covers::cache_path(&self.paths.root, appid)
    }

    pub fn start_scan(self: &Arc<Self>) {
        {
            let mut guard = match self.scan.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            if guard.scanning {
                return;
            }
            guard.scanning = true;
            guard.status = "Scanning this PC…".into();
        }
        let shared = self.clone();
        let _ = thread::Builder::new()
            .name("game-scan".into())
            .spawn(move || {
                let config = shared.config();
                let results = crate::scan::scan_system(&config);
                let by_source = crate::scan::by_source(&results);
                // Every game the scan finds is followed once, unless it is
                // switched off later. That is what "scan the whole PC" means.
                let discovered: Vec<String> = results
                    .iter()
                    .filter(|game| game.kind != crate::scan::ScanKind::Running)
                    .map(|game| game.install_dir.clone())
                    .collect();
                let mut added = 0usize;
                shared.update_config(|config| {
                    for dir in &discovered {
                        let norm = crate::scan::normalize_dir(dir);
                        if dir.trim().is_empty()
                            || config
                                .game_folders
                                .iter()
                                .any(|folder| crate::scan::normalize_dir(folder) == norm)
                        {
                            continue;
                        }
                        config.game_folders.push(dir.clone());
                        added += 1;
                    }
                });
                if added > 0 {
                    shared.steam_dirty.store(true, Ordering::SeqCst);
                }
                let config = shared.config();
                let manual = shared
                    .games
                    .lock()
                    .map(|games| games.normalized())
                    .unwrap_or_default();
                let detected = shared.snapshot().detected;
                let tracked = results
                    .iter()
                    .filter(|game| crate::scan::is_tracked(game, &config, &manual, &detected))
                    .count();
                let breakdown = by_source
                    .iter()
                    .map(|(source, count)| format!("{source} {count}"))
                    .collect::<Vec<_>>()
                    .join(" · ");
                let status = if breakdown.is_empty() {
                    format!("Found {} game(s) · {tracked} tracked", results.len())
                } else {
                    format!(
                        "Found {} game(s) · {tracked} tracked · {breakdown}",
                        results.len()
                    )
                };
                if let Ok(mut guard) = shared.scan.lock() {
                    guard.status = status;
                    guard.by_source = by_source;
                    guard.results = results;
                    guard.scanning = false;
                }
                shared.bump();
            });
    }

    pub fn scan_snapshot(&self) -> crate::scan::ScanState {
        self.scan
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn set_game_tracking(&self, game: &crate::scan::ScannedGame, on: bool) {
        use crate::scan::{dir_appid, normalize_dir, ScanKind};

        match game.kind {
            ScanKind::Steam => {
                let Some(appid) = game.appid.clone() else {
                    return;
                };
                if appid.is_empty() {
                    return;
                }
                self.update_config(|config| {
                    if on {
                        config
                            .steam_ignored
                            .retain(|item| !item.eq_ignore_ascii_case(&appid));
                    } else if !config
                        .steam_ignored
                        .iter()
                        .any(|item| item.eq_ignore_ascii_case(&appid))
                    {
                        config.steam_ignored.push(appid.clone());
                    }
                });
                self.steam_dirty.store(true, Ordering::SeqCst);
            }
            ScanKind::Store | ScanKind::Folder | ScanKind::Registry => {
                let dir = game.install_dir.clone();
                if dir.trim().is_empty() {
                    return;
                }
                let dir_id = dir_appid(&dir);
                let dir_norm = normalize_dir(&dir);
                self.update_config(|config| {
                    if on {
                        if !config
                            .game_folders
                            .iter()
                            .any(|folder| normalize_dir(folder) == dir_norm)
                        {
                            config.game_folders.push(dir.clone());
                        }
                        config
                            .steam_ignored
                            .retain(|item| !item.eq_ignore_ascii_case(&dir_id));
                    } else {
                        config
                            .game_folders
                            .retain(|folder| normalize_dir(folder) != dir_norm);
                        if !config
                            .steam_ignored
                            .iter()
                            .any(|item| item.eq_ignore_ascii_case(&dir_id))
                        {
                            config.steam_ignored.push(dir_id.clone());
                        }
                    }
                });
                self.steam_dirty.store(true, Ordering::SeqCst);
            }
            ScanKind::Running => {
                let base = std::path::Path::new(&game.exe_path)
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default();
                if on {
                    let exe_path = game.exe_path.clone();
                    self.update_config(|config| {
                        config
                            .ignored_paths
                            .retain(|item| !item.eq_ignore_ascii_case(&exe_path));
                        config
                            .ignored_processes
                            .retain(|item| !item.eq_ignore_ascii_case(&base));
                    });
                    if !base.is_empty() {
                        if let Ok(mut games) = self.games.lock() {
                            let _ = games.add(&base, &game.name);
                        }
                    }
                } else {
                    if !base.is_empty() {
                        if let Ok(mut games) = self.games.lock() {
                            games.remove(&base);
                        }
                    }
                    let exe_path = game.exe_path.clone();
                    self.update_config(|config| {
                        if exe_path.starts_with("<protected>") {
                            if !base.is_empty()
                                && !config
                                    .ignored_processes
                                    .iter()
                                    .any(|item| item.eq_ignore_ascii_case(&base))
                            {
                                config.ignored_processes.push(base.clone());
                            }
                        } else if !exe_path.is_empty()
                            && !config
                                .ignored_paths
                                .iter()
                                .any(|item| item.eq_ignore_ascii_case(&exe_path))
                        {
                            config.ignored_paths.push(exe_path.clone());
                        }
                    });
                }
            }
        }
        self.bump();
    }

    pub fn ensure_cover(&self, appid: &str) {
        let appid = appid.to_string();
        if self.cover_path(&appid).exists() {
            return;
        }
        {
            let failed = self.cover_failed.lock();
            if failed.map(|set| set.contains(&appid)).unwrap_or(false) {
                return;
            }
        }
        {
            let mut inflight = match self.cover_inflight.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            if !inflight.insert(appid.clone()) {
                return;
            }
        }
        let root = self.paths.root.clone();
        let failed = self.cover_failed.clone();
        let inflight = self.cover_inflight.clone();
        let _ = thread::Builder::new()
            .name("cover-fetch".into())
            .spawn(move || {
                let result = (|| -> Result<(), String> {
                    let target = crate::covers::cache_path(&root, &appid);
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
                    }
                    let agent = ureq::AgentBuilder::new()
                        .timeout(Duration::from_secs(20))
                        .user_agent("GameHours-Covers")
                        .build();
                    let response = agent
                        .get(&crate::covers::url(&appid))
                        .call()
                        .map_err(|err| format!("cover download failed: {err}"))?;
                    let mut bytes = Vec::new();
                    std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes)
                        .map_err(|err| err.to_string())?;
                    if bytes.is_empty() {
                        return Err("empty cover download".into());
                    }
                    let tmp = target.with_extension("jpg.tmp");
                    std::fs::write(&tmp, &bytes).map_err(|err| err.to_string())?;
                    std::fs::rename(&tmp, &target).map_err(|err| err.to_string())?;
                    Ok(())
                })();
                if let Err(err) = result {
                    log::debug!("cover {appid}: {err}");
                    if let Ok(mut set) = failed.lock() {
                        set.insert(appid.clone());
                    }
                }
                if let Ok(mut set) = inflight.lock() {
                    set.remove(&appid);
                }
            });
    }

    /// Cover art for a game that is not in the Steam library: look the title up
    /// once, keep the app id, then download the largest poster and cache it.
    pub fn ensure_cover_for_title(&self, title: &str) {
        let key = crate::covers::normalize_title(title);
        if key.is_empty() {
            return;
        }
        let target = crate::covers::name_cache_path(&self.paths.root, &key);
        if target.exists() {
            return;
        }
        let marker = format!("title:{key}");
        if self
            .cover_failed
            .lock()
            .map(|set| set.contains(&marker))
            .unwrap_or(false)
        {
            return;
        }
        if let Some(appid) = self
            .cover_titles
            .lock()
            .ok()
            .and_then(|map| map.get(&key).cloned())
        {
            if appid.is_empty() {
                return;
            }
            self.queue_cover(&marker, &target, Some(appid));
            return;
        }
        self.queue_cover(&marker, &target, None);
    }

    fn queue_cover(&self, marker: &str, target: &std::path::Path, appid: Option<String>) {
        {
            let mut inflight = match self.cover_inflight.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            if !inflight.insert(marker.to_string()) {
                return;
            }
        }
        let root = self.paths.root.clone();
        let failed = self.cover_failed.clone();
        let inflight = self.cover_inflight.clone();
        let titles = self.cover_titles.clone();
        let marker = marker.to_string();
        let target = target.to_path_buf();
        let _ = thread::Builder::new()
            .name("cover-title".into())
            .spawn(move || {
                let agent = ureq::AgentBuilder::new()
                    .timeout(Duration::from_secs(20))
                    .user_agent("GameHours-Covers")
                    .build();
                let resolved = match appid {
                    Some(appid) => Some(appid),
                    None => {
                        let title = marker.trim_start_matches("title:").to_string();
                        let found = crate::covers::fetch_appid(&agent, &title);
                        if let Ok(mut map) = titles.lock() {
                            map.insert(title, found.clone().unwrap_or_default());
                            let _ = crate::covers::save_index(&root, &map);
                        }
                        found
                    }
                };
                let Some(appid) = resolved else {
                    if let Ok(mut set) = failed.lock() {
                        set.insert(marker.clone());
                    }
                    if let Ok(mut set) = inflight.lock() {
                        set.remove(&marker);
                    }
                    return;
                };
                let saved = crate::covers::fetch_poster(&agent, &appid, &target);
                if saved.is_err() {
                    log::debug!("cover {marker}: {saved:?}");
                    if let Ok(mut set) = failed.lock() {
                        set.insert(marker.clone());
                    }
                }
                if let Ok(mut set) = inflight.lock() {
                    set.remove(&marker);
                }
            });
    }

    /// Add one game folder for both a typed path and a path chosen from the
    /// folder picker. The scan's game rule runs first, but a folder with no
    /// record is still added so the folder-name fallback can track it.
    pub fn add_game_folder(&self, raw: &str) -> Result<FolderAdd, String> {
        let path = clean_folder_path(raw);
        if path.is_empty() {
            return Err("Choose a folder or paste its path.".into());
        }
        let dir = std::path::Path::new(&path);
        if !dir.is_dir() {
            return Err("That folder does not exist. Check the path and try again.".into());
        }
        if crate::scan::find_main_exe(dir).is_none() {
            return Err(
                "That folder has no .exe file. Pick the folder that holds the game's program."
                    .into(),
            );
        }
        let name = crate::scan::folder_record_name(dir);
        let normalized = crate::scan::normalize_dir(&path);
        self.update_config(|config| {
            if !config
                .game_folders
                .iter()
                .any(|folder| crate::scan::normalize_dir(folder) == normalized)
            {
                config.game_folders.push(path.clone());
            }
        });
        self.steam_dirty.store(true, Ordering::SeqCst);
        Ok(FolderAdd { path, name })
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

    /// Stop the tracker and sync worker, giving them a moment to flush.
    pub fn shutdown(&self, wait: Duration) {
        self.stop.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + wait;
        while Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        let _ = self.sync.flush(Duration::from_secs(2));
        let _ = self.upload.flush(Duration::from_secs(2));
    }

    pub fn spawn_tracker(self: &Arc<Self>) -> JoinHandle<()> {
        let shared = self.clone();
        thread::Builder::new()
            .name("tracker".into())
            .spawn(move || supervisor_loop(shared))
            .expect("tracker thread")
    }
}

/// Trim a typed or chosen folder path and drop one pair of surrounding quotes.
/// Windows also gets native separators and no trailing separator. The path is
/// not canonicalized: the saved form stays readable, and the scan normalizes
/// again when it compares folders.
#[cfg(windows)]
fn clean_folder_path(raw: &str) -> String {
    let path = raw.trim().trim_matches('"').trim().replace('/', "\\");
    let without_tail = path.trim_end_matches('\\');
    // Keep a drive root such as `C:\`.
    if without_tail.is_empty() || without_tail.ends_with(':') {
        path
    } else {
        without_tail.to_string()
    }
}

#[cfg(not(windows))]
fn clean_folder_path(raw: &str) -> String {
    let path = raw.trim().trim_matches('"').trim();
    let without_tail = path.trim_end_matches('/');
    if without_tail.is_empty() {
        "/".to_string()
    } else {
        without_tail.to_string()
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

pub fn session_store(record: &Session) -> String {
    record
        .extra
        .get("store")
        .and_then(|value| value.as_str())
        .filter(|store| !store.trim().is_empty())
        .map(crate::stores::normalize)
        .unwrap_or_else(|| "Other".into())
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

pub fn probe(paths: &AppPaths, config: &Config, games: &GameList, store: &SessionStore) -> String {
    let mut lines: Vec<String> = Vec::new();
    macro_rules! say {
        ($($arg:tt)*) => {
            lines.push(format!($($arg)*))
        };
    }
    say!("app dir: {}", paths.root.display());
    say!("data: sessions.db (+ sessions.json snapshot), config.json (all local)");
    say!("log file: {}", paths.log_file().display());
    say!("config: {}", paths.config_file().display());
    say!("games tracked: {}", games.normalized().len());
    say!(
        "universal detection: {}",
        if config.enabled(Setting::DetectAllGames) {
            "on"
        } else {
            "off"
        }
    );
    say!(
        "aggressive fallback: {}",
        if config.enabled(Setting::AggressiveDetection) {
            "on"
        } else {
            "off"
        }
    );
    let snapshot = procs::current_snapshot();
    say!("processes visible: {}", snapshot.entries.len());
    let manual = games.normalized();
    let matches = manual
        .keys()
        .filter(|key| snapshot.by_name.contains_key(key.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    say!(
        "tracked games running now: {}",
        if matches.is_empty() {
            "none".into()
        } else {
            matches.join(", ")
        }
    );
    let steam_games = steam::games(None);
    say!(
        "steam: {} installed game(s) auto-detected",
        steam_games.len()
    );
    if !steam_games.is_empty() {
        say!(
            "steam games: {}",
            steam_games
                .iter()
                .map(|game| game.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let lower_paths = snapshot
        .paths
        .iter()
        .map(|path| path.to_lowercase())
        .collect::<Vec<_>>();
    let steam_running = steam_games
        .iter()
        .filter(|game| {
            lower_paths
                .iter()
                .any(|path| path.starts_with(&game.prefix()))
        })
        .map(|game| game.name.as_str())
        .collect::<Vec<_>>();
    say!(
        "steam games running now: {}",
        if steam_running.is_empty() {
            "none".into()
        } else {
            steam_running.join(", ")
        }
    );
    let mut detector = AutoDetector::new();
    let auto = detector.games(
        &snapshot,
        &config.ignored_processes,
        &config.ignored_paths,
        config.enabled(Setting::AggressiveDetection),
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
    let scanned = crate::scan::scan_system(config);
    say!("scan: {} potential game(s) found on this PC", scanned.len());
    for (source, count) in crate::scan::by_source(&scanned) {
        say!("  scan source: {source} = {count}");
    }
    for game in scanned.iter().take(25) {
        say!(
            "  scan game: {} [{}] via {} at {} tracked={}",
            game.name,
            game.store,
            game.source,
            game.install_dir,
            crate::scan::is_tracked(game, config, &manual, &auto)
        );
    }
    let known = records
        .iter()
        .filter(|session| !session.deleted && crate::nongames::is_non_game_title(&session.game))
        .count();
    let near = records
        .iter()
        .filter(|session| {
            !session.deleted
                && !crate::nongames::is_non_game_title(&session.game)
                && crate::nongames::looks_like_non_game(&session.game)
        })
        .map(|session| session.game.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    say!("non-game sessions in history: {known}");
    say!(
        "titles kept because the match was not exact: {}",
        if near.is_empty() {
            "none".into()
        } else {
            near.into_iter().collect::<Vec<_>>().join(", ")
        }
    );
    say!(
        "covers cached: {}",
        crate::covers::cached_count(&paths.root)
    );
    say!(
        "sessions: {} live / {} total (tombstones included)",
        records.iter().filter(|session| !session.deleted).count(),
        records.len()
    );
    say!("sync mode: {}", config.sync_mode);
    say!(
        "github sync: {}",
        if config.github.configured() {
            "configured"
        } else {
            "not configured"
        }
    );
    say!(
        "cloud sync: {}",
        if config.cloud.configured() {
            "configured"
        } else {
            "not configured"
        }
    );
    say!("gui modules: ok");
    let report = lines.join("\n");
    println!("{report}");
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{ScanKind, ScannedGame};

    fn test_shared(root: std::path::PathBuf) -> Arc<Shared> {
        std::fs::create_dir_all(&root).expect("temp dir");
        Shared::new(
            AppPaths { root: root.clone() },
            Config::default(),
            GameList::load(root.join("games.json")),
            SessionStore::load(root.join("sessions.json")),
        )
    }

    fn scanned(kind: ScanKind, appid: Option<&str>) -> ScannedGame {
        ScannedGame {
            name: "Test Game".into(),
            store: "Steam".into(),
            source: "Steam",
            install_dir: r"C:\Games\Test Game".into(),
            exe_path: r"C:\Games\Test Game\test.exe".into(),
            appid: appid.map(str::to_string),
            kind,
            running: false,
        }
    }

    #[test]
    fn a_chosen_game_folder_goes_into_game_folders() {
        let root = std::env::temp_dir().join(format!("gh-folder-add-{}", uuid::Uuid::new_v4()));
        let folder = root.join("Picked Game");
        std::fs::create_dir_all(&folder).expect("game folder");
        std::fs::write(folder.join("pickedgame.exe"), vec![0u8; 10]).expect("exe");
        std::fs::write(folder.join("steam_appid.txt"), "900001").expect("appid");
        let shared = test_shared(root.clone());

        let added = shared
            .add_game_folder(&folder.to_string_lossy())
            .expect("game folder");
        assert_eq!(added.name.as_deref(), Some("Picked Game"));
        assert!(shared
            .config()
            .game_folders
            .iter()
            .any(|path| path == &folder.to_string_lossy()));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_missing_game_folder_is_refused() {
        let root = std::env::temp_dir().join(format!("gh-folder-miss-{}", uuid::Uuid::new_v4()));
        let shared = test_shared(root.clone());
        let missing = root.join("missing folder");

        let error = shared
            .add_game_folder(&missing.to_string_lossy())
            .expect_err("missing folder must fail");
        assert!(error.contains("does not exist"), "{error}");
        assert!(shared.config().game_folders.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_with_an_exe_but_no_game_record_is_added_with_the_name_note() {
        let root = std::env::temp_dir().join(format!("gh-folder-name-{}", uuid::Uuid::new_v4()));
        let folder = root.join("VLC");
        std::fs::create_dir_all(&folder).expect("empty folder");
        std::fs::write(folder.join("somegame.exe"), vec![0u8; 10]).expect("exe");
        std::fs::write(folder.join("readme.txt"), "no game record here").expect("readme");
        let shared = test_shared(root.clone());

        let added = shared
            .add_game_folder(&folder.to_string_lossy())
            .expect("folder-name fallback");
        assert!(added.name.is_none());
        assert_eq!(added.message(), NO_GAME_RECORD_NOTE);
        assert!(shared
            .config()
            .game_folders
            .iter()
            .any(|path| path == &folder.to_string_lossy()));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_typed_folder_path_is_trimmed_and_normalised() {
        let root = std::env::temp_dir().join(format!("gh-folder-trim-{}", uuid::Uuid::new_v4()));
        let folder = root.join("Trimmed Game");
        std::fs::create_dir_all(&folder).expect("game folder");
        std::fs::write(folder.join("somegame.exe"), vec![0u8; 10]).expect("exe");
        let shared = test_shared(root.clone());

        let typed = format!(
            "  \"{}{}\"  ",
            folder.to_string_lossy(),
            std::path::MAIN_SEPARATOR
        );
        let added = shared.add_game_folder(&typed).expect("game folder");
        assert_eq!(added.path, folder.to_string_lossy().to_string());
        assert!(shared
            .config()
            .game_folders
            .iter()
            .any(|path| path == &added.path));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_without_an_exe_is_refused() {
        let root = std::env::temp_dir().join(format!("gh-folder-noexe-{}", uuid::Uuid::new_v4()));
        let folder = root.join("Empty Game");
        std::fs::create_dir_all(folder.join("data")).expect("game folder");
        std::fs::write(folder.join("data").join("level.pak"), b"data").expect("file");
        let shared = test_shared(root.clone());

        let error = shared
            .add_game_folder(&folder.to_string_lossy())
            .expect_err("a folder without an exe must fail");
        assert!(error.contains(".exe"), "{error}");
        assert!(shared.config().game_folders.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_failed_config_save_is_reported_and_keeps_the_last_good_value() {
        let _ = take_save_error();
        let dir = std::env::temp_dir().join(format!("gh-save-error-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        // A folder in place of the file makes the write fail on every OS.
        let path = dir.join("config.json");
        std::fs::create_dir(&path).expect("blocking folder");
        let slot = Mutex::new(Config {
            theme_mode: "dark".into(),
            ..Config::default()
        });
        let next = Config {
            theme_mode: "light".into(),
            ..Config::default()
        };
        assert!(
            !commit_config(&slot, &path, next),
            "a save that failed must not count as saved"
        );
        assert_eq!(slot.lock().expect("config").theme_mode, "dark");
        let message = take_save_error().expect("a failed save must be shown in the window");
        assert!(message.contains("config.json"), "{message}");
        assert!(message.contains("was not saved"), "{message}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn toggles_steam_and_folder_tracking() {
        let root = std::env::temp_dir().join(format!("gh-shared-{}", uuid::Uuid::new_v4()));
        let shared = test_shared(root.clone());

        let steam = scanned(ScanKind::Steam, Some("730"));
        shared.set_game_tracking(&steam, false);
        assert!(shared.config().steam_ignored.contains(&"730".to_string()));
        shared.set_game_tracking(&steam, true);
        assert!(!shared.config().steam_ignored.contains(&"730".to_string()));

        let folder = scanned(ScanKind::Folder, None);
        shared.set_game_tracking(&folder, true);
        assert!(shared
            .config()
            .game_folders
            .iter()
            .any(|path| path == r"C:\Games\Test Game"));
        shared.set_game_tracking(&folder, false);
        assert!(shared.config().game_folders.is_empty());
        assert!(shared
            .config()
            .steam_ignored
            .iter()
            .any(|item| item == "dir:Test Game"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn first_run_makes_one_key_shows_it_once_and_keeps_it_local() {
        let root = std::env::temp_dir().join(format!("gh-key-{}", uuid::Uuid::new_v4()));
        let shared = test_shared(root.clone());
        assert!(shared.upload.has_new_key());
        let key = shared.upload.take_new_key().expect("key on first run");
        assert!(!shared.upload.has_new_key());
        assert!(shared.upload.take_new_key().is_none());
        assert!(!shared.paths.root.join("config.json").exists());
        let first = std::fs::read_to_string(root.join("identity.json")).expect("identity file");
        assert!(first.contains(&key));

        let again = test_shared(root.clone());
        assert!(!again.upload.has_new_key());
        assert!(again.upload.take_new_key().is_none());
        let second = std::fs::read_to_string(root.join("identity.json")).expect("identity file");
        assert_eq!(first, second, "the key must not change on later runs");
        let _ = std::fs::remove_dir_all(root);
    }
}
