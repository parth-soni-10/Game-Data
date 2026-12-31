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

mod apps;
pub use apps::{AppUndo, LastTrackedApp, RecentApp, SiblingSuggestion, TrackedApp};
pub(crate) mod backups;
pub(crate) use backups::BackupEntry;
mod covers;
mod games;
mod leaderboard;
mod library;
mod sessions;
mod settings;
#[cfg(test)]
mod tests;
mod tracker;
mod tracking;
pub use tracking::ManualSession;
mod updates;
pub use updates::UpdateState;
mod extras;
pub use extras::{LongSessionChoice, LongSessionPrompt, PAUSE_MINUTES};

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

#[cfg(test)]
pub(crate) static SAVE_ERROR_TEST_LOCK: Mutex<()> = Mutex::new(());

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

/// An unknown app session that ended and waits in memory for the user's
/// answer. Nothing is saved to the ledger until Yes is chosen.
#[derive(Clone, Debug)]
pub struct UnknownAppQuestion {
    pub key: String,
    pub name: String,
    pub exe_path: String,
    pub install_dir: String,
    pub session: Session,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub live: Vec<LiveSession>,
    pub tracked: BTreeMap<String, String>,
    /// Auto-detected games from the last tick, including games that closed in
    /// the last 15 minutes (the detector keeps them for its recent list).
    pub detected: Vec<AutoGame>,
    /// Auto-detected games whose process is running on this tick. Empty while
    /// tracking is paused. The Library uses this for RUNNING NOW so a closed
    /// game does not stay marked as running.
    pub detected_running: Vec<AutoGame>,
    pub steam_appids: HashMap<String, String>,
    /// True after the tracker has completed its first scan. Updates never
    /// install before this, so a game already running at launch is not cut off.
    pub tracking_ready: bool,
    /// True when the last scan saw a tracked game process running, even before
    /// a session starts or while it is in its grace window.
    pub game_running: bool,
    /// True while the user paused tracking, so the UI can show it.
    pub paused: bool,
    /// True while an automatic session is held because input has been idle
    /// past the configured limit. Shows plainly on the Track screen.
    pub idle_paused: bool,
}

pub struct Shared {
    pub paths: AppPaths,
    pub config: Arc<Mutex<Config>>,
    pub games: Arc<Mutex<GameList>>,
    pub sessions: Arc<SessionStore>,
    pub snapshot: Arc<Mutex<Snapshot>>,
    pub sync: SyncHandle,
    pub upload: UploadHandle,
    pub revision: Arc<AtomicU64>,
    pub stop: AtomicBool,
    pub steam_dirty: AtomicBool,
    pub update: Arc<Mutex<Option<UpdateInfo>>>,
    pub update_status: Arc<Mutex<String>>,
    pub update_state: Arc<Mutex<UpdateState>>,
    /// True when the last update check failed, so the watcher retries soon.
    pub update_check_failed: Arc<AtomicBool>,
    pub update_installing: AtomicBool,
    pub update_quit: AtomicBool,
    pub cover_failed: Arc<Mutex<HashSet<String>>>,
    pub cover_inflight: Arc<Mutex<HashSet<String>>>,
    /// Normalised stripped title -> Steam app id. Empty values from older
    /// builds are retried, and a failed lookup is kept out of the file.
    pub cover_titles: Arc<Mutex<HashMap<String, String>>>,
    /// Stripped title -> real Steam search match (name, app id), shown in the
    /// Library as "did you mean" when a lookup has no certain match.
    pub cover_suggestions: Arc<Mutex<HashMap<String, (String, String)>>>,
    pub scan: Arc<Mutex<crate::scan::ScanState>>,
    /// Local progress extras kept apart from tracked sessions.
    pub extras: Arc<Mutex<crate::extras::Extras>>,
    /// Discovered emulator installs and ROM folders from emulators.json.
    pub emulators: Arc<Mutex<crate::roms::EmulatorDiscovery>>,
    /// Chosen posters, keyed by game name, from `posters.json`.
    pub poster_index: Arc<Mutex<crate::posters::PosterIndex>>,
    pub poster_inflight: Arc<Mutex<HashSet<String>>>,
    /// A manual Stop/Start session while it runs, and sessions waiting for
    /// the optional review prompt after they end.
    pub manual: Arc<Mutex<Option<ManualSession>>>,
    /// A manual session left open by a previous run, waiting on Track.
    pub manual_recovered: Arc<Mutex<Option<ManualSession>>>,
    /// Automatic sessions left in the crash-safe journal by a previous run,
    /// waiting for Save or Discard on Track. Never saved twice.
    pub recovered_sessions: Arc<Mutex<Vec<Session>>>,
    pub pending_review: Arc<Mutex<Vec<String>>>,
    /// Reviews put off with "Remind me later": session id -> ISO time when the
    /// prompt may return.
    pub snoozed_reviews: Arc<Mutex<HashMap<String, String>>>,
    /// Closed unknown-app sessions waiting for the in-app Yes/No question.
    pub pending_unknown_apps: Arc<Mutex<Vec<UnknownAppQuestion>>>,
    /// Unknown-app question ids skipped for now, so the dialog does not reopen
    /// at once. They stay unconfirmed and out of every total.
    pub skipped_unknown_apps: Arc<Mutex<HashSet<String>>>,
    /// The last session deleted from the ledger, waiting for the Undo toast.
    pub last_deleted_session: Arc<Mutex<Option<Session>>>,
    /// The last app-level action (not a game, delete all sessions) for Undo.
    pub last_app_undo: Arc<Mutex<Option<AppUndo>>>,
    /// Sibling files suggested after the last "Not a game" action.
    pub sibling_suggestion: Arc<Mutex<Option<SiblingSuggestion>>>,
    /// Leaderboard account request state and the public leaderboard snapshot.
    pub account_busy: AtomicBool,
    pub account_message: Arc<Mutex<Option<String>>>,
    pub leaderboard: Arc<Mutex<Option<crate::leaderboard::LeaderboardData>>>,
    pub leaderboard_status: Arc<Mutex<String>>,
    pub leaderboard_busy: AtomicBool,
    /// The last app Game Hours saved a session for, for the tray menu.
    pub last_tracked_app: Arc<Mutex<Option<LastTrackedApp>>>,
    /// A gentle break note waiting for a long session that just ended.
    pub pending_break_note: Arc<Mutex<Option<String>>>,
    pub pending_long_session: Arc<Mutex<Option<LongSessionPrompt>>>,
    pub metadata_refresh: Arc<Mutex<Option<(usize, usize, String)>>>,
    /// Result of the startup sessions.json/SQLite verification and repair.
    pub startup_health: Arc<Mutex<Option<crate::store::StartupHealth>>>,
    /// Sleep/hibernate/lid events queued by the Windows power window for the
    /// tracker thread to trim active sessions.
    pub power_events: Arc<Mutex<Vec<crate::power::PowerEvent>>>,
}

/// True when a sessions snapshot parses completely, used before writing a
/// daily backup so a damaged file is never copied as a good backup.
pub(crate) fn valid_snapshot_json(text: &str) -> bool {
    backups::parse_backup_sessions(text).is_ok()
}

/// Real executable path saved on a session, if known.
pub fn session_exe_path(record: &Session) -> String {
    record
        .extra
        .get("exePath")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string()
}

/// Install folder saved on a session, if known.
pub fn session_install_dir(record: &Session) -> String {
    record
        .extra
        .get("installDir")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string()
}

/// Session key saved as `exe`: steam app id, auto hash, or process name.
pub fn session_exe_key(record: &Session) -> String {
    record
        .extra
        .get("exe")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string()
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
        "known games list: {} (Discord detectable list, local copy)",
        crate::known_games::database().count()
    );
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
        .map(|path| crate::steam::normalize_match_path(path))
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
        &config.user_game_rules,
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

impl Shared {
    pub fn new(
        paths: AppPaths,
        config: Config,
        games: GameList,
        sessions: SessionStore,
    ) -> Arc<Self> {
        let emulators_file = paths.root.join("emulators.json");
        crate::detlog::set_path(paths.root.join("detection-log.txt"));
        let emulators =
            crate::roms::EmulatorDiscovery::load(&emulators_file).unwrap_or_else(|| {
                let found = crate::roms::discover_system(&config.game_folders);
                let _ = found.save(&emulators_file);
                found
            });
        // Crash-safe journal from a previous run. Rows already in the ledger
        // (same id or same real span) are not prompted again and never double
        // count.
        let journal_path = paths.session_journal_file();
        let existing = sessions.records();
        let recovered_sessions: Vec<Session> = crate::detector::load_journal(&journal_path)
            .into_iter()
            .filter(|session| {
                !existing.iter().any(|row| {
                    row.id == session.id
                        || (!row.deleted
                            && row.game.eq_ignore_ascii_case(&session.game)
                            && row.start == session.start
                            && row.end == session.end
                            && row.duration == session.duration)
                })
            })
            .collect();
        if recovered_sessions.is_empty() && journal_path.exists() {
            let _ = std::fs::remove_file(&journal_path);
        }
        let config = Arc::new(Mutex::new(config));
        let sessions = Arc::new(sessions);
        let revision = Arc::new(AtomicU64::new(1));
        let sync = SyncHandle::start(sessions.clone(), config.clone());
        let snapshot = Arc::new(Mutex::new(Snapshot::default()));
        let upload = UploadHandle::start(
            &paths.root,
            sessions.clone(),
            config.clone(),
            revision.clone(),
            snapshot.clone(),
        );
        let cover_titles = Arc::new(Mutex::new(crate::covers::load_index(&paths.root)));
        let poster_index = Arc::new(Mutex::new(crate::posters::PosterIndex::load(
            paths.root.join("posters.json"),
        )));
        let update_state = Arc::new(Mutex::new(updates::load_state(&paths.root)));
        let manual_recovered = Arc::new(Mutex::new(tracking::load_recovered_manual(&paths.root)));
        let extras = Arc::new(Mutex::new(crate::extras::Extras::load(
            &paths.extras_file(),
        )));
        Arc::new(Self {
            paths,
            config,
            games: Arc::new(Mutex::new(games)),
            sessions,
            snapshot,
            sync,
            upload,
            revision,
            stop: AtomicBool::new(false),
            steam_dirty: AtomicBool::new(false),
            update: Arc::new(Mutex::new(None)),
            update_status: Arc::new(Mutex::new("Not checked".into())),
            update_state,
            update_check_failed: Arc::new(AtomicBool::new(false)),
            update_installing: AtomicBool::new(false),
            update_quit: AtomicBool::new(false),
            cover_failed: Arc::new(Mutex::new(HashSet::new())),
            cover_inflight: Arc::new(Mutex::new(HashSet::new())),
            cover_titles,
            cover_suggestions: Arc::new(Mutex::new(HashMap::new())),
            poster_index,
            poster_inflight: Arc::new(Mutex::new(HashSet::new())),
            manual: Arc::new(Mutex::new(None)),
            manual_recovered,
            recovered_sessions: Arc::new(Mutex::new(recovered_sessions)),
            pending_review: Arc::new(Mutex::new(Vec::new())),
            snoozed_reviews: Arc::new(Mutex::new(HashMap::new())),
            pending_unknown_apps: Arc::new(Mutex::new(Vec::new())),
            skipped_unknown_apps: Arc::new(Mutex::new(HashSet::new())),
            last_deleted_session: Arc::new(Mutex::new(None)),
            last_app_undo: Arc::new(Mutex::new(None)),
            sibling_suggestion: Arc::new(Mutex::new(None)),
            account_busy: AtomicBool::new(false),
            account_message: Arc::new(Mutex::new(None)),
            leaderboard: Arc::new(Mutex::new(None)),
            leaderboard_status: Arc::new(Mutex::new(String::new())),
            leaderboard_busy: AtomicBool::new(false),
            last_tracked_app: Arc::new(Mutex::new(None)),
            pending_break_note: Arc::new(Mutex::new(None)),
            pending_long_session: Arc::new(Mutex::new(None)),
            metadata_refresh: Arc::new(Mutex::new(None)),
            startup_health: Arc::new(Mutex::new(None)),
            power_events: Arc::new(Mutex::new(Vec::new())),
            scan: Arc::new(Mutex::new(crate::scan::ScanState {
                scanning: false,
                status: "Not scanned yet".into(),
                results: Vec::new(),
                by_source: Vec::new(),
                missing_folders: Vec::new(),
            })),
            extras,
            emulators: Arc::new(Mutex::new(emulators)),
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

    /// Turn local-only mode on or off. Turning it off may sync again, so this
    /// queues an upload and reloads the leaderboard. Turning it on stops all
    /// uploads and marks the leaderboard as off.
    pub fn set_local_only(self: &Arc<Self>, on: bool) {
        self.update_config(|config| config.local_only = on);
        if on {
            if let Ok(mut status) = self.leaderboard_status.lock() {
                *status = crate::leaderboard::LOCAL_ONLY_NOTE.into();
            }
            info!("local-only mode on: uploads and web features stopped");
        } else {
            info!("local-only mode off: sync and leaderboard may run again");
            self.upload.request_sync();
            self.refresh_leaderboard();
        }
    }

    /// Save per-session counters and push sync/upload like a review edit.
    pub fn update_session_counters(&self, id: &str, deaths: i64, bosses: i64) -> bool {
        let result = self.sessions.update_counters(id, deaths, bosses);
        if result {
            self.bump();
            self.sync.request_push();
            self.upload.request_session(id);
        }
        result
    }

    pub fn paired_devices(&self) -> crate::pairing::DeviceRegistry {
        crate::pairing::DeviceRegistry::load(&crate::pairing::registry_path(&self.paths.root))
    }

    /// Remove one paired device and remember its public key as revoked.
    pub fn revoke_paired_device(&self, id: &str) -> Option<crate::pairing::PairedDevice> {
        let path = crate::pairing::registry_path(&self.paths.root);
        let mut registry = crate::pairing::DeviceRegistry::load(&path);
        let device = registry.revoke(id)?;
        let _ = registry.save(&path);
        self.bump();
        Some(device)
    }

    pub fn push_power_event(&self, event: crate::power::PowerEvent) {
        if let Ok(mut queue) = self.power_events.lock() {
            queue.push(event);
        }
    }

    pub fn recovered_sessions(&self) -> Vec<Session> {
        self.recovered_sessions
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    fn finish_recovered_journal_if_empty(&self) {
        let empty = self
            .recovered_sessions
            .lock()
            .map(|guard| guard.is_empty())
            .unwrap_or(false);
        if empty {
            let _ = std::fs::remove_file(self.paths.session_journal_file());
        }
    }

    /// Save one recovered journal session with its original id and real last
    /// sighting. A row already in the ledger is skipped so it is never counted
    /// twice. Returns the saved session, or None when it was already present
    /// or the write failed.
    pub fn save_recovered_session(&self, id: &str) -> Option<Session> {
        let recovered = self.recovered_sessions.lock().ok().and_then(|mut guard| {
            let index = guard.iter().position(|item| item.id == id)?;
            Some(guard.remove(index))
        })?;
        self.finish_recovered_journal_if_empty();
        let duplicate = self.sessions.records().into_iter().any(|row| {
            row.id == recovered.id
                || (!row.deleted
                    && row.game.eq_ignore_ascii_case(&recovered.game)
                    && row.start == recovered.start
                    && row.end == recovered.end
                    && row.duration == recovered.duration)
        });
        if duplicate {
            self.bump();
            return None;
        }
        let saved = self.sessions.add_session(recovered)?;
        self.record_last_tracked(&saved);
        self.bump();
        self.sync.request_push();
        self.upload.request_session(&saved.id);
        Some(saved)
    }

    pub fn discard_recovered_session(&self, id: &str) -> bool {
        let removed = self
            .recovered_sessions
            .lock()
            .map(|mut guard| {
                let before = guard.len();
                guard.retain(|item| item.id != id);
                guard.len() != before
            })
            .unwrap_or(false);
        if removed {
            self.finish_recovered_journal_if_empty();
            self.bump();
        }
        removed
    }

    /// Plain health check of the local data files used at start. The store
    /// already repairs a damaged JSON snapshot from SQLite or the last good
    /// copy; this reports plainly what is on disk right now.
    pub fn data_health_report(&self) -> String {
        let json = self.paths.sessions_file();
        let db = json.with_extension("db");
        let json_state = match std::fs::read_to_string(&json) {
            Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
                Ok(value) => {
                    let count = value
                        .get("sessions")
                        .and_then(|sessions| sessions.as_array())
                        .or_else(|| value.as_array())
                        .map(|rows| rows.len())
                        .unwrap_or(0);
                    format!("JSON snapshot readable ({count} sessions)")
                }
                Err(_) => "JSON snapshot damaged; SQLite or last good copy is used".into(),
            },
            Err(_) => "JSON snapshot not created yet".into(),
        };
        let db_state = if db.exists() {
            match rusqlite::Connection::open(&db).and_then(|conn| {
                conn.query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
            }) {
                Ok(result) if result.eq_ignore_ascii_case("ok") => {
                    "SQLite ledger healthy".to_string()
                }
                Ok(result) => format!("SQLite ledger reported: {result}"),
                Err(err) => format!("SQLite ledger unreadable: {err}"),
            }
        } else {
            "SQLite ledger not created yet".into()
        };
        let backups = self.list_backups().len();
        let base = format!("{json_state}; {db_state}; {backups} local backup(s) available.");
        match self.startup_health() {
            Some(health) => format!("{base} {}", health.message),
            None => base,
        }
    }

    pub fn set_startup_health(&self, health: crate::store::StartupHealth) {
        if let Ok(mut slot) = self.startup_health.lock() {
            *slot = Some(health);
        }
    }

    pub fn startup_health(&self) -> Option<crate::store::StartupHealth> {
        self.startup_health
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
    }

    /// Plain startup notice for the window when startup repaired or could not
    /// read the data files. Healthy launches return None.
    pub fn startup_health_notice(&self) -> Option<String> {
        self.startup_health().and_then(|health| health.notice())
    }

    pub fn take_power_events(&self) -> Vec<crate::power::PowerEvent> {
        self.power_events
            .lock()
            .map(|mut queue| std::mem::take(&mut *queue))
            .unwrap_or_default()
    }

    pub fn emulator_discovery(&self) -> crate::roms::EmulatorDiscovery {
        self.emulators
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// Rediscover installed emulators and ROM folders from configured game
    /// folders and per-user app folders, then save `emulators.json`.
    pub fn refresh_emulator_discovery(&self) -> crate::roms::EmulatorDiscovery {
        let folders = self.config().game_folders;
        let found = crate::roms::discover_system(&folders);
        let _ = found.save(&self.paths.root.join("emulators.json"));
        if let Ok(mut guard) = self.emulators.lock() {
            *guard = found.clone();
        }
        self.bump();
        found
    }

    /// Visible progress for a whole-library metadata refresh.
    pub fn metadata_refresh_status(&self) -> Option<(usize, usize, String)> {
        self.metadata_refresh
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
    }

    /// Refresh real metadata for the given game names in the background, one
    /// at a time, reporting real progress. Local-only mode refuses to send.
    pub fn start_metadata_refresh(self: &Arc<Self>, names: Vec<String>) -> bool {
        if self.config().local_only {
            if let Ok(mut slot) = self.metadata_refresh.lock() {
                *slot = Some((
                    0,
                    names.len(),
                    "Metadata refresh is off in local-only mode because it sends your key hash."
                        .into(),
                ));
            }
            return false;
        }
        if let Ok(slot) = self.metadata_refresh.lock() {
            if slot.as_ref().is_some_and(|(done, total, _)| done < total) {
                return false;
            }
        }
        let shared = self.clone();
        let total = names.len();
        if let Ok(mut slot) = self.metadata_refresh.lock() {
            *slot = Some((0, total, format!("Refreshing metadata 0 of {total}...")));
        }
        let _ = std::thread::Builder::new()
            .name("metadata-refresh".into())
            .spawn(move || {
                let mut done = 0usize;
                let mut failed = 0usize;
                for name in names {
                    if shared.stop.load(std::sync::atomic::Ordering::SeqCst) {
                        break;
                    }
                    if shared.refresh_game_details(&name).is_err() {
                        failed += 1;
                    }
                    done += 1;
                    if let Ok(mut slot) = shared.metadata_refresh.lock() {
                        *slot = Some((
                            done,
                            total,
                            format!("Refreshing metadata {done} of {total}..."),
                        ));
                    }
                    shared.bump();
                }
                if let Ok(mut slot) = shared.metadata_refresh.lock() {
                    *slot = Some((
                        total,
                        total,
                        format!(
                            "Metadata refresh finished: {} refreshed, {failed} not found.",
                            total - failed
                        ),
                    ));
                }
                shared.bump();
            });
        true
    }

    pub fn extras_snapshot(&self) -> crate::extras::Extras {
        self.extras
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// Change local extras and save `extras.json`. The in-memory value changes
    /// only when the write worked, so the window never shows a lost save.
    pub fn update_extras(&self, update: impl FnOnce(&mut crate::extras::Extras)) {
        let mut next = self.extras_snapshot();
        update(&mut next);
        match next.save(&self.paths.extras_file()) {
            Ok(()) => {
                if let Ok(mut guard) = self.extras.lock() {
                    *guard = next;
                }
                self.bump();
                self.upload.request_sync();
            }
            Err(err) => report_save_error(format!("extras.json could not be saved: {err}")),
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn tracked_games(&self) -> BTreeMap<String, String> {
        let config = self.config();
        self.snapshot()
            .tracked
            .into_iter()
            .filter(|(_, name)| {
                !crate::nongames::is_non_game_title(name)
                    && !crate::nongames::is_non_game_process(name)
                    && !config.is_app_ignored(name, "", "")
                    && !config.is_app_removed(name, "", "")
            })
            .collect()
    }

    /// Mark one app as "not a game": save the account rule, stop tracking
    /// it now, hide it from the library and leave its saved sessions out of
    /// the totals. The sessions are kept so an undo restores them.
    pub fn mark_not_a_game(&self, name: &str, exe_path: &str, install_dir: &str) {
        let rule = crate::apprules::rule_for_app(name, exe_path, install_dir);
        let saved = self.update_config_saved(|config| {
            let saved = config.set_app_ignored(rule.clone(), true);
            config.removed_apps.retain(|item| item.key() != rule.key());
            saved
        });
        self.remove_manual_app(&rule);
        if let Ok(mut slot) = self.last_app_undo.lock() {
            *slot = Some(AppUndo::NotAGame {
                rule: saved,
                name: name.trim().to_string(),
            });
        }
        // Suggest sibling helper files in the same folder that are not
        // ignored already. The user accepts them in one click in the follow-up
        // dialog.
        let config = self.config();
        let siblings = crate::apprules::suggested_siblings(install_dir, exe_path)
            .into_iter()
            .filter(|sibling| {
                !config
                    .ignored_apps
                    .iter()
                    .any(|item| !item.deleted && item.key() == sibling.key())
            })
            .collect::<Vec<_>>();
        if let Ok(mut slot) = self.sibling_suggestion.lock() {
            *slot = if siblings.is_empty() {
                None
            } else {
                Some(SiblingSuggestion {
                    app: name.trim().to_string(),
                    siblings,
                })
            };
        }
        self.steam_dirty.store(true, Ordering::SeqCst);
        self.bump();
        self.upload.request_sync();
    }

    /// Update config and return a value made inside the update after it is
    /// saved, so callers can keep the exact saved rule (with its timestamp).
    fn update_config_saved<T>(&self, update: impl FnOnce(&mut Config) -> T) -> T {
        let mut config = self.config();
        let value = update(&mut config);
        self.save_config(config);
        value
    }

    /// Undo one "not a game" rule. The app comes back in the library, search
    /// and totals at once, and the undo syncs to every device.
    pub fn undo_app_rule(&self, rule: &crate::apprules::AppRule) {
        let mut rule = rule.clone();
        rule.deleted = true;
        self.update_config(|config| {
            config.set_app_ignored(rule, false);
        });
        self.steam_dirty.store(true, Ordering::SeqCst);
        self.bump();
        self.upload.request_sync();
    }

    /// Delete an app and its sessions for good. One confirm in the UI calls
    /// this. The app also goes on the local removed list so a rescan does not
    /// add it back.
    pub fn delete_app(&self, name: &str, exe_path: &str, install_dir: &str) -> usize {
        let rule = crate::apprules::AppRule::new(name, exe_path, install_dir);
        let removed_ids = self.sessions.purge_app(name, exe_path);
        self.update_config(|config| {
            for existing in config.ignored_apps.clone() {
                if existing.key() == rule.key() || existing.matches_app(name, exe_path, install_dir)
                {
                    config.set_app_ignored(existing, false);
                }
            }
            let removed_dir = install_dir.trim().to_lowercase();
            if !removed_dir.is_empty() {
                config.game_folders.retain(|folder| {
                    folder
                        .trim()
                        .replace('/', "\\")
                        .trim_end_matches('\\')
                        .to_lowercase()
                        != removed_dir
                });
            }
            config.mark_app_removed(rule.clone());
        });
        self.remove_manual_app(&rule);
        self.steam_dirty.store(true, Ordering::SeqCst);
        if !removed_ids.is_empty() {
            self.sync.request_push();
        }
        self.bump();
        self.upload.request_app_delete(name, &removed_ids);
        removed_ids.len()
    }

    fn remove_manual_app(&self, rule: &crate::apprules::AppRule) {
        if let Ok(mut games) = self.games.lock() {
            let keys = games
                .games
                .iter()
                .filter(|(key, name)| {
                    key.eq_ignore_ascii_case(&rule.exe) || name.eq_ignore_ascii_case(&rule.name)
                })
                .map(|(key, _)| key.clone())
                .collect::<Vec<_>>();
            for key in keys {
                games.remove(&key);
            }
        }
    }

    pub fn reload_local(&self) {
        self.sessions.reload();
        if let Ok(mut games) = self.games.lock() {
            let path = games.path.clone();
            *games = GameList::load(path);
        }
        self.bump();
    }
}
