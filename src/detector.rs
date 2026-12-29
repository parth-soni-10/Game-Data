use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map};
use uuid::Uuid;

use crate::gamedetect::AutoGame;
use crate::procs::Snapshot;
use crate::steam::SteamGame;
use crate::store::Session;
use crate::timeutil::{format_iso, parse_iso, utcnow};

/// A tick gap longer than this means the PC was asleep or the tracker stalled.
/// Close the segment at the last sighting so the gap is not counted as play.
const MAX_CREDIT_GAP_SECONDS: i64 = 60;
/// A running game left idle this long (30 minutes) is closed as a forgotten
/// session. The stop is flagged so the window can offer Undo.
pub const AUTO_CLOSE_IDLE_SECONDS: i64 = 1800;
/// A game that is not the foreground window (the player is away from it) ends
/// its session after this long (5 minutes). Short absences keep one session;
/// the away gap is excluded by the normal pause segments and active input
/// rules.
pub const AWAY_END_SECONDS: i64 = 300;
/// Input within this many seconds counts as active input time next to the
/// recorded session time.
pub const ACTIVE_INPUT_SECONDS: u64 = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveSegment {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SegmentRecord {
    #[serde(default)]
    start: String,
    #[serde(default)]
    end: String,
}

#[derive(Clone, Debug)]
pub struct ActiveSession {
    pub id: String,
    pub game: String,
    pub exe: String,
    /// Full executable path when it is known. Empty for protected processes.
    pub exe_path: String,
    /// Install folder when it is known (Steam game folder, exe parent).
    pub install_dir: String,
    pub store: String,
    pub start: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    /// Active play intervals. A focus-only or idle pause starts a new segment,
    /// so the gap is not counted when play resumes.
    pub segments: Vec<ActiveSegment>,
    /// True after an inactive tick while the session waits in its grace window.
    pub paused: bool,
    /// True when the session was closed because the PC stayed idle for a long
    /// time while the game kept running.
    pub auto_closed: bool,
    /// Seconds of that play time where real keyboard or mouse input happened
    /// recently (system idle time at most `ACTIVE_INPUT_SECONDS`).
    pub active_seconds: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ActiveRecord {
    #[serde(default)]
    id: String,
    #[serde(default)]
    game: String,
    #[serde(default)]
    exe: String,
    #[serde(default)]
    exe_path: String,
    #[serde(default)]
    install_dir: String,
    #[serde(default = "default_store")]
    store: String,
    #[serde(default)]
    start: String,
    #[serde(default)]
    last_seen: String,
    #[serde(default)]
    paused: bool,
    #[serde(default)]
    segments: Vec<SegmentRecord>,
    #[serde(default)]
    active_seconds: i64,
}

fn default_store() -> String {
    "Other".into()
}

impl ActiveRecord {
    fn into_session(self) -> Option<ActiveSession> {
        let start = parse_iso(&self.start)?;
        let last_seen = parse_iso(&self.last_seen)?;
        let mut segments = self
            .segments
            .into_iter()
            .filter_map(|segment| {
                let start = parse_iso(&segment.start)?;
                let end = parse_iso(&segment.end)?;
                (end >= start).then_some(ActiveSegment { start, end })
            })
            .collect::<Vec<_>>();
        segments.sort_by_key(|segment| segment.start);
        // Saved active state from older versions has no segments. Migrate it
        // as one segment from start to last_seen.
        if segments.is_empty() {
            segments.push(ActiveSegment {
                start,
                end: last_seen.max(start),
            });
        }
        Some(ActiveSession {
            id: if self.id.is_empty() {
                Uuid::new_v4().simple().to_string()
            } else {
                self.id
            },
            game: self.game,
            exe: self.exe,
            exe_path: self.exe_path,
            install_dir: self.install_dir,
            store: if self.store.trim().is_empty() {
                "Other".into()
            } else {
                self.store
            },
            start,
            last_seen,
            segments,
            paused: self.paused,
            auto_closed: false,
            active_seconds: self.active_seconds.max(0),
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct TickResult {
    pub started: Vec<ActiveSession>,
    pub finished: Vec<Session>,
    /// A tracked game process was running on this tick, including while a
    /// session is paused in its grace window.
    pub game_running: bool,
}

#[derive(Clone, Debug)]
pub struct LiveSession {
    pub game: String,
    pub start: String,
    /// The local session id, so a live screenshot can be grouped with it.
    pub session_id: String,
    /// The tracked process name or key. Empty for a manual session.
    pub exe: String,
    /// Full executable path when known. Used to check the foreground window
    /// before a screenshot is taken.
    pub exe_path: String,
}

/// True when the path's file name is a console, helper or developer tool.
fn is_helper_or_console_path(path: &str) -> bool {
    path.rsplit(['/', '\\'])
        .next()
        .map(crate::nongames::helper_process)
        .unwrap_or(false)
}

/// True when the process behind an active session is still in the process
/// snapshot. A real exit closes the session at once; the grace window only
/// covers focus loss or idle pauses while the game still runs.
/// True when the foreground window belongs to this tracked game key.
fn game_is_focused(
    key: &str,
    snapshot: &Snapshot,
    steam_games: &[SteamGame],
    auto_games: &[AutoGame],
) -> bool {
    let Some(foreground) = snapshot.foreground.as_ref() else {
        return false;
    };
    if crate::nongames::helper_process(&foreground.name)
        || is_helper_or_console_path(&foreground.exe)
    {
        return false;
    }
    let fg_name = foreground.name.to_lowercase();
    let fg_exe = crate::steam::normalize_match_path(&foreground.exe);
    if let Some(game) = steam_games.iter().find(|game| game.key() == key) {
        !fg_exe.is_empty() && fg_exe.starts_with(&game.prefix())
    } else if let Some(game) = auto_games.iter().find(|game| game.key == key) {
        if game.exe_path.starts_with("<protected>") {
            game.exe_path
                .rsplit(['\\', '/'])
                .next()
                .map(|name| name.eq_ignore_ascii_case(&foreground.name))
                .unwrap_or(false)
        } else {
            !fg_exe.is_empty() && crate::steam::normalize_match_path(&game.exe_path) == fg_exe
        }
    } else {
        fg_name == key
            || Path::new(&foreground.exe)
                .file_name()
                .map(|name| name.to_string_lossy().eq_ignore_ascii_case(key))
                .unwrap_or(false)
    }
}

fn session_process_alive(
    session: &ActiveSession,
    snapshot: &Snapshot,
    lowered_paths: &[String],
) -> bool {
    if !session.exe_path.is_empty() {
        if is_helper_or_console_path(&session.exe_path) {
            return false;
        }
        if session.exe_path.starts_with("<protected>") {
            let name = session
                .exe_path
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or_default()
                .to_lowercase();
            snapshot.by_name.contains_key(&name)
        } else {
            lowered_paths.contains(&crate::steam::normalize_match_path(&session.exe_path))
        }
    } else if session.exe.starts_with("steam:") {
        let prefix = crate::steam::prefix_for(Path::new(&session.install_dir));
        !prefix.is_empty()
            && lowered_paths
                .iter()
                .any(|path| path.starts_with(&prefix) && !is_helper_or_console_path(path))
    } else if !session.exe.starts_with("auto:") {
        snapshot.by_name.contains_key(&session.exe.to_lowercase())
    } else {
        false
    }
}

/// The real executable path and install folder for a tracked key. New
/// sessions store them so an account rule can key on the exe and path.
fn exe_details(
    key: &str,
    snapshot: &Snapshot,
    steam_games: &[SteamGame],
    auto_games: &[AutoGame],
) -> (String, String) {
    if let Some(game) = auto_games.iter().find(|game| game.key == key) {
        if game.exe_path.starts_with("<protected>") {
            return (String::new(), String::new());
        }
        let dir = Path::new(&game.exe_path)
            .parent()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        return (game.exe_path.clone(), dir);
    }
    if let Some(game) = steam_games.iter().find(|game| game.key() == key) {
        let prefix = game.prefix();
        let exe = snapshot
            .paths
            .iter()
            .find(|path| {
                let lower = crate::steam::normalize_match_path(path);
                !prefix.is_empty()
                    && lower.starts_with(&prefix)
                    && lower.ends_with(".exe")
                    && !is_helper_or_console_path(path)
            })
            .cloned()
            .unwrap_or_default();
        let dir = prefix.trim_end_matches(['\\', '/']).to_string();
        return (exe, dir);
    }
    let exe = snapshot
        .paths
        .iter()
        .find(|path| {
            Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().eq_ignore_ascii_case(key))
                .unwrap_or(false)
        })
        .cloned()
        .unwrap_or_default();
    let dir = if exe.is_empty() {
        String::new()
    } else {
        Path::new(&exe)
            .parent()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default()
    };
    (exe, dir)
}

pub struct DetectionEngine {
    active: HashMap<String, ActiveSession>,
    state_path: PathBuf,
    /// When set, active sessions are written on every change so a crash or
    /// reboot can offer to recover them. Tests/legacy engines leave it None.
    journal_path: Option<PathBuf>,
    grace_seconds: i64,
    focus_only: bool,
    idle_pause: i64,
}

impl DetectionEngine {
    pub fn new(state_path: PathBuf, grace_seconds: i64, focus_only: bool, idle_pause: i64) -> Self {
        let mut engine = Self {
            active: HashMap::new(),
            state_path,
            journal_path: None,
            grace_seconds: 0,
            focus_only: false,
            idle_pause: 0,
        };
        engine.set_rules(grace_seconds, focus_only, idle_pause);
        engine
    }

    /// Turn on the crash-safe journal for this engine.
    pub fn set_journal_path(&mut self, path: PathBuf) {
        self.journal_path = Some(path);
    }

    fn persist_journal(&self) {
        let Some(path) = &self.journal_path else {
            return;
        };
        if self.active.is_empty() {
            let _ = fs::remove_file(path);
            return;
        }
        let records = self
            .active
            .values()
            .map(|session| ActiveRecord {
                id: session.id.clone(),
                game: session.game.clone(),
                exe: session.exe.clone(),
                exe_path: session.exe_path.clone(),
                install_dir: session.install_dir.clone(),
                store: session.store.clone(),
                start: format_iso(session.start),
                last_seen: format_iso(session.last_seen),
                paused: session.paused,
                segments: session
                    .segments
                    .iter()
                    .map(|segment| SegmentRecord {
                        start: format_iso(segment.start),
                        end: format_iso(segment.end),
                    })
                    .collect(),
                active_seconds: session.active_seconds,
            })
            .collect::<Vec<_>>();
        if let Err(err) = crate::config::write_json(path, &records) {
            log::warn!("could not write session journal: {err}");
        }
    }

    /// True when the away auto-pause should hold tracking while input is idle.
    pub fn idle_held(&self, idle_seconds: u64) -> bool {
        self.idle_pause > 0 && idle_seconds >= self.idle_pause as u64
    }

    /// Apply the tracking switches while the tracker runs, so a change in
    /// Settings takes effect on the next tick instead of after a restart.
    pub fn set_rules(&mut self, grace_seconds: i64, focus_only: bool, idle_pause: i64) {
        self.grace_seconds = grace_seconds.max(0);
        self.focus_only = focus_only;
        self.idle_pause = idle_pause.max(0);
    }

    /// Apply a real Windows power event. Suspend/hibernate and lid close trim
    /// every active segment at the last sighting and mark it paused, so the
    /// time across sleep is never counted; play resumes only on a new tick
    /// after wake. Resume/lid open do not add time by themselves.
    pub fn on_power_event(&mut self, event: crate::power::PowerEvent, now: DateTime<Utc>) -> bool {
        if !crate::power::pauses_tracking(event) {
            return false;
        }
        for session in self.active.values_mut() {
            if let Some(segment) = session.segments.last_mut() {
                if segment.end > session.last_seen {
                    segment.end = session.last_seen.max(segment.start);
                }
            }
            session.paused = true;
            session.last_seen = now;
        }
        self.persist_journal();
        true
    }

    /// Pause every active automatic session before a manual session starts.
    /// When the manual session ends, the next tick opens a new segment at that
    /// time, so the manual minutes are not counted twice.
    pub fn pause_all(&mut self) {
        for session in self.active.values_mut() {
            session.paused = true;
        }
        self.persist_journal();
    }

    /// Close active sessions whose game process has exited, without adding
    /// play time. The tracker calls this while tracking is paused, when no
    /// normal tick runs, so a game closed during a pause still ends its
    /// session in the normal detection window.
    pub fn finish_exited(&mut self, snapshot: &Snapshot) -> Vec<Session> {
        let lowered_paths = snapshot
            .paths
            .iter()
            .map(|path| crate::steam::normalize_match_path(path))
            .collect::<Vec<_>>();
        let dead = self
            .active
            .iter()
            .filter(|(_, session)| !session_process_alive(session, snapshot, &lowered_paths))
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>();
        let mut finished = Vec::new();
        for key in dead {
            if let Some(session) = self.active.remove(&key) {
                finished.push(self.finish_record(&session));
            }
        }
        if !finished.is_empty() {
            self.persist_journal();
        }
        finished
    }

    pub fn recover(&mut self) -> Vec<Session> {
        let records = self.read_state();
        let now = utcnow();
        let grace = Duration::seconds(self.grace_seconds);
        let mut finished = Vec::new();
        for record in records {
            let Some(session) = record.into_session() else {
                continue;
            };
            if now - session.last_seen <= grace {
                self.active.insert(session.exe.to_lowercase(), session);
            } else {
                finished.push(self.finish_record(&session));
            }
        }
        // Older versions wrote this file. The active state now lives in RAM
        // while the app runs, so the old copy is read once and removed.
        let _ = fs::remove_file(&self.state_path);
        finished
    }

    pub fn tick(
        &mut self,
        snapshot: &Snapshot,
        manual: &std::collections::BTreeMap<String, String>,
        steam_games: &[SteamGame],
        auto_games: &[AutoGame],
        stores: &HashMap<String, String>,
        now: DateTime<Utc>,
    ) -> TickResult {
        let manual_lower = manual
            .iter()
            .map(|(key, display)| (key.to_lowercase(), display.clone()))
            .collect::<HashMap<_, _>>();
        let mut known = manual_lower.clone();
        for game in steam_games {
            known.entry(game.key()).or_insert_with(|| game.name.clone());
        }
        for game in auto_games {
            known
                .entry(game.key.clone())
                .or_insert_with(|| game.name.clone());
        }
        let mut running: HashSet<String> = manual_lower
            .keys()
            .filter(|key| snapshot.by_name.contains_key(key.as_str()))
            .cloned()
            .collect();
        let manual_running = running.clone();
        let lowered_paths = snapshot
            .paths
            .iter()
            .map(|path| crate::steam::normalize_match_path(path))
            .collect::<Vec<_>>();
        let mut steam_prefixes = Vec::new();
        for game in steam_games {
            let prefix = game.prefix();
            if prefix.is_empty() {
                continue;
            }
            let inside = lowered_paths
                .iter()
                .filter(|path| path.starts_with(&prefix) && !is_helper_or_console_path(path))
                .collect::<Vec<_>>();
            if inside.is_empty() {
                continue;
            }
            let all_manual = inside.iter().all(|path| {
                Path::new(path)
                    .file_name()
                    .map(|name| {
                        manual_running.contains(name.to_string_lossy().to_lowercase().as_str())
                    })
                    .unwrap_or(false)
            });
            if all_manual {
                continue;
            }
            running.insert(game.key());
            steam_prefixes.push(prefix);
        }
        let mut running_names = manual_running
            .iter()
            .filter_map(|key| manual_lower.get(key))
            .map(|name| name.to_lowercase())
            .collect::<HashSet<_>>();
        for key in running.iter() {
            if let Some(name) = known.get(key) {
                running_names.insert(name.to_lowercase());
            }
        }
        let mut auto_names = HashSet::new();
        for game in auto_games {
            if is_helper_or_console_path(&game.exe_path) {
                continue;
            }
            let file_name = game
                .exe_path
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or_default()
                .to_lowercase();
            let path = crate::steam::normalize_match_path(&game.exe_path);
            let running_now = if game.exe_path.starts_with("<protected>") {
                // Elevated/protected processes expose no exe path. The detector
                // records them as "<protected>\name.exe", so match by process
                // name instead of by path.
                snapshot.by_name.contains_key(&file_name)
            } else {
                lowered_paths.contains(&path)
            };
            if !running_now {
                continue;
            }
            if manual_running.contains(&file_name) {
                continue;
            }
            if steam_prefixes.iter().any(|prefix| path.starts_with(prefix)) {
                continue;
            }
            let name_lower = game.name.to_lowercase();
            if running_names.contains(&name_lower) || auto_names.contains(&name_lower) {
                continue;
            }
            auto_names.insert(name_lower);
            running.insert(game.key.clone());
        }

        let mut active = running.clone();
        if self.focus_only {
            active.clear();
            for key in running.iter() {
                if game_is_focused(key, snapshot, steam_games, auto_games) {
                    active.insert(key.clone());
                }
            }
        }
        if self.idle_held(snapshot.idle_seconds) {
            active.clear();
        }
        let mut started = Vec::new();
        let mut finished = Vec::new();
        for (key, display) in known.iter() {
            let is_running = running.contains(key);
            if active.contains(key) {
                match self.active.get_mut(key) {
                    None => {
                        let (exe_path, install_dir) =
                            exe_details(key, snapshot, steam_games, auto_games);
                        let session = ActiveSession {
                            id: Uuid::new_v4().simple().to_string(),
                            game: display.clone(),
                            exe: key.clone(),
                            exe_path,
                            install_dir,
                            store: stores.get(key).cloned().unwrap_or_else(|| "Other".into()),
                            start: now,
                            last_seen: now,
                            segments: vec![ActiveSegment {
                                start: now,
                                end: now,
                            }],
                            paused: false,
                            auto_closed: false,
                            active_seconds: 0,
                        };
                        self.active.insert(key.clone(), session.clone());
                        started.push(session);
                    }
                    Some(session) => {
                        let stalled =
                            now - session.last_seen > Duration::seconds(MAX_CREDIT_GAP_SECONDS);
                        let since_last = (now - session.last_seen).num_seconds();
                        if !session.paused
                            && !stalled
                            && since_last > 0
                            && snapshot.idle_seconds <= ACTIVE_INPUT_SECONDS
                        {
                            session.active_seconds += since_last;
                        }
                        if session.paused || session.segments.is_empty() || stalled {
                            // Play resumed after a pause, or after sleep/resume:
                            // start a new segment so the gap is not counted.
                            if stalled {
                                if let Some(segment) = session.segments.last_mut() {
                                    segment.end = session.last_seen.max(segment.start);
                                }
                            }
                            session.segments.push(ActiveSegment {
                                start: now,
                                end: now,
                            });
                            session.paused = false;
                        } else if let Some(segment) = session.segments.last_mut() {
                            if now > segment.end {
                                segment.end = now;
                            }
                        }
                        session.last_seen = now;
                        session.game = display.clone();
                    }
                }
            } else if let Some(session) = self.active.get_mut(key) {
                // A real process exit must close the session at once. The grace
                // window only covers focus loss or idle pauses while the game is
                // still running. For an auto-detected game, check its exe path
                // directly because detection also depends on a visible window.
                let process_alive = !is_helper_or_console_path(&session.exe_path)
                    && (is_running
                        || if !session.exe_path.is_empty() {
                            if session.exe_path.starts_with("<protected>") {
                                let name = session
                                    .exe_path
                                    .rsplit(['\\', '/'])
                                    .next()
                                    .unwrap_or_default()
                                    .to_lowercase();
                                snapshot.by_name.contains_key(&name)
                            } else {
                                lowered_paths.contains(&crate::steam::normalize_match_path(
                                    &session.exe_path,
                                ))
                            }
                        } else if session.exe.starts_with("steam:") {
                            let prefix = crate::steam::prefix_for(Path::new(&session.install_dir));
                            !prefix.is_empty()
                                && lowered_paths.iter().any(|path| {
                                    path.starts_with(&prefix) && !is_helper_or_console_path(path)
                                })
                        } else if !session.exe.starts_with("auto:") {
                            snapshot.by_name.contains_key(&session.exe.to_lowercase())
                        } else if let Some(game) =
                            auto_games.iter().find(|game| game.key == session.exe)
                        {
                            // A protected/elevated process has no readable path in
                            // the session, so match its live state by process name.
                            if game.exe_path.starts_with("<protected>") {
                                let name = game
                                    .exe_path
                                    .rsplit(['\\', '/'])
                                    .next()
                                    .unwrap_or_default()
                                    .to_lowercase();
                                snapshot.by_name.contains_key(&name)
                            } else {
                                lowered_paths
                                    .contains(&crate::steam::normalize_match_path(&game.exe_path))
                            }
                        } else {
                            false
                        });
                if !process_alive {
                    if let Some(session) = self.active.remove(key) {
                        finished.push(self.finish_record(&session));
                    }
                } else {
                    session.paused = true;
                    let idle_now =
                        self.idle_pause > 0 && snapshot.idle_seconds >= self.idle_pause as u64;
                    let focused = game_is_focused(key, snapshot, steam_games, auto_games);
                    // Away from the game (not focused) ends after 5 minutes.
                    // A game left focused and idle keeps the older 30-minute
                    // forgotten-session close. Both exclude the gap.
                    let limit = if idle_now && focused {
                        Duration::seconds(AUTO_CLOSE_IDLE_SECONDS)
                    } else {
                        Duration::seconds(AWAY_END_SECONDS)
                    };
                    let expired = now - session.last_seen > limit;
                    if expired {
                        if let Some(mut session) = self.active.remove(key) {
                            session.auto_closed = idle_now;
                            finished.push(self.finish_record(&session));
                        }
                    }
                }
            }
        }
        let removed = self
            .active
            .keys()
            .filter(|key| !known.contains_key(*key))
            .cloned()
            .collect::<Vec<_>>();
        for key in removed {
            if let Some(session) = self.active.remove(&key) {
                finished.push(self.finish_record(&session));
            }
        }
        let result = TickResult {
            started,
            finished,
            game_running: !running.is_empty(),
        };
        self.persist_journal();
        result
    }

    pub fn live(&self) -> Vec<LiveSession> {
        let mut sessions = self
            .active
            .values()
            .map(|session| LiveSession {
                game: session.game.clone(),
                start: format_iso(session.start),
                session_id: session.id.clone(),
                exe: session.exe.clone(),
                exe_path: session.exe_path.clone(),
            })
            .collect::<Vec<_>>();
        sessions.sort_by_key(|a| a.game.to_lowercase());
        sessions
    }

    pub fn stop(&mut self, finalize: bool) -> Vec<Session> {
        if !finalize {
            return Vec::new();
        }
        let sessions = self.active.values().cloned().collect::<Vec<_>>();
        self.active.clear();
        self.persist_journal();
        sessions
            .iter()
            .map(|session| self.finish_record(session))
            .collect::<Vec<_>>()
    }

    fn finish_record(&self, session: &ActiveSession) -> Session {
        let mut segments = session
            .segments
            .iter()
            .filter(|segment| segment.end >= segment.start)
            .cloned()
            .collect::<Vec<_>>();
        segments.sort_by_key(|segment| segment.start);
        if segments.is_empty() {
            segments.push(ActiveSegment {
                start: session.start,
                end: session.last_seen.max(session.start),
            });
        }
        let start = segments
            .first()
            .map(|segment| segment.start)
            .unwrap_or(session.start);
        let end = segments
            .last()
            .map(|segment| segment.end)
            .unwrap_or(session.last_seen)
            .max(start);
        let duration = segments
            .iter()
            .map(|segment| (segment.end - segment.start).num_seconds().max(0))
            .sum::<i64>();
        let mut extra = Map::new();
        let active_seconds = session.active_seconds.clamp(0, duration);
        if active_seconds > 0 {
            extra.insert("activeSeconds".into(), json!(active_seconds));
        }
        if segments.len() > 1 {
            extra.insert(
                "segments".into(),
                json!(segments
                    .iter()
                    .map(|segment| json!({
                        "start": format_iso(segment.start),
                        "end": format_iso(segment.end),
                    }))
                    .collect::<Vec<_>>()),
            );
        }
        extra.insert(
            "store".into(),
            serde_json::Value::String(session.store.clone()),
        );
        extra.insert("exe".into(), serde_json::Value::String(session.exe.clone()));
        if !session.exe_path.is_empty() {
            extra.insert(
                "exePath".into(),
                serde_json::Value::String(session.exe_path.clone()),
            );
        }
        if !session.install_dir.is_empty() {
            extra.insert(
                "installDir".into(),
                serde_json::Value::String(session.install_dir.clone()),
            );
        }
        if session.auto_closed {
            extra.insert("autoClosed".into(), serde_json::Value::Bool(true));
        }
        if let Some(appid) = session.exe.strip_prefix("steam:") {
            if !appid.is_empty() && appid.chars().all(|ch| ch.is_ascii_digit()) {
                extra.insert("appid".into(), serde_json::Value::String(appid.to_string()));
            }
        }
        Session {
            id: session.id.clone(),
            game: session.game.clone(),
            start: format_iso(start),
            end: format_iso(end),
            duration,
            deleted: false,
            extra,
        }
    }

    fn read_state(&self) -> Vec<ActiveRecord> {
        let Ok(text) = fs::read_to_string(&self.state_path) else {
            return Vec::new();
        };
        match serde_json::from_str::<Vec<ActiveRecord>>(&text) {
            Ok(records) => records,
            Err(err) => {
                // Keep the unreadable file before recover() can remove it.
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_secs())
                    .unwrap_or(0);
                let name = self
                    .state_path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("active_sessions.json");
                let backup = self
                    .state_path
                    .with_file_name(format!("{name}.corrupt-{stamp}.json"));
                let _ = fs::copy(&self.state_path, &backup);
                log::warn!(
                    "active_sessions.json unreadable ({err}); backup kept at {}",
                    backup.display()
                );
                Vec::new()
            }
        }
    }
}

/// Read a crash-safe journal into finished sessions without saving them.
/// The journal file stays on disk until the user saves or discards the
/// recovered sessions. A corrupt journal is backed up like active state.
pub fn load_journal(path: &Path) -> Vec<Session> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let records = match serde_json::from_str::<Vec<ActiveRecord>>(&text) {
        Ok(records) => records,
        Err(err) => {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or(0);
            let backup = PathBuf::from(format!("{}.corrupt-{stamp}.json", path.display()));
            let _ = fs::copy(path, &backup);
            log::warn!(
                "session journal unreadable ({err}); backup kept at {}",
                backup.display()
            );
            return Vec::new();
        }
    };
    let engine = DetectionEngine::new(path.to_path_buf(), 0, false, 0);
    let mut out = Vec::new();
    for record in records {
        let Some(session) = record.into_session() else {
            continue;
        };
        let finished = engine.finish_record(&session);
        if finished.duration > 0 && !finished.game.trim().is_empty() {
            out.push(finished);
        }
    }
    out.sort_by(|a, b| a.start.cmp(&b.start).then(a.id.cmp(&b.id)));
    out
}

const ACTIVE_TEMP_PREFIX: &str = "active_sessions.json.";
const ACTIVE_CORRUPT_PREFIX: &str = "active_sessions.json.corrupt-";

/// Remove leftover `active_sessions.json.*` temp files from older versions.
/// Only regular files with that exact prefix are removed; the main data file,
/// corrupt-state backups and every other file stay untouched.
pub fn cleanup_active_temp_files(root: &Path) -> usize {
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        if !file_name.starts_with(ACTIVE_TEMP_PREFIX)
            || file_name.starts_with(ACTIVE_CORRUPT_PREFIX)
        {
            continue;
        }
        if fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamedetect::AutoGame;
    use crate::procs::Foreground;

    #[test]
    fn protected_elevated_process_is_tracked_by_name_without_admin() {
        let exe_path = "<protected>\\ElevatedGame.exe";
        let auto = vec![AutoGame {
            key: "auto:elevated".into(),
            name: "Elevated Game".into(),
            window_title: "Elevated Game".into(),
            has_visible_window: true,
            exe_path: exe_path.into(),
            score: 20,
            reasons: vec!["protected process matched by name".into()],
            store: "Other".into(),
        }];
        let stores = HashMap::from([("auto:elevated".to_string(), "Other".to_string())]);
        let manual = std::collections::BTreeMap::new();
        let now = Utc::now();
        let snapshot = Snapshot {
            by_name: HashMap::from([("elevatedgame.exe".to_string(), HashSet::from([7]))]),
            foreground: Some(Foreground {
                name: "ElevatedGame.exe".into(),
                exe: String::new(),
            }),
            idle_seconds: 0,
            ..Snapshot::default()
        };
        let mut engine = DetectionEngine::new(
            std::env::temp_dir().join(format!("gamehours-protected-{}.json", uuid::Uuid::new_v4())),
            60,
            true,
            0,
        );
        let started = engine.tick(&snapshot, &manual, &[], &auto, &stores, now);
        assert_eq!(started.started.len(), 1);
        assert_eq!(started.started[0].game, "Elevated Game");
        assert!(started.started[0].exe_path.is_empty());
        let tick = engine.tick(
            &snapshot,
            &manual,
            &[],
            &auto,
            &stores,
            now + chrono::Duration::seconds(10),
        );
        assert!(tick.started.is_empty());
        assert!(tick.finished.is_empty());
        // Alt-tabbing away must not close a protected process that is still
        // running; the normal 60-second grace applies.
        let alt_tabbed = Snapshot {
            by_name: snapshot.by_name.clone(),
            foreground: Some(Foreground {
                name: "Other.exe".into(),
                exe: String::new(),
            }),
            ..Snapshot::default()
        };
        let away = engine.tick(
            &alt_tabbed,
            &manual,
            &[],
            &auto,
            &stores,
            now + chrono::Duration::seconds(20),
        );
        assert!(away.finished.is_empty());
        let gone = Snapshot {
            foreground: Some(Foreground {
                name: "Other.exe".into(),
                exe: String::new(),
            }),
            ..Snapshot::default()
        };
        let finished = engine.tick(
            &gone,
            &manual,
            &[],
            &auto,
            &stores,
            now + chrono::Duration::seconds(80),
        );
        assert_eq!(finished.finished.len(), 1);
        assert_eq!(finished.finished[0].duration, 10);
    }

    #[test]
    fn sleep_hibernate_and_lid_close_trim_sessions_honestly() {
        let manual =
            std::collections::BTreeMap::from([("game.exe".to_string(), "Game".to_string())]);
        let stores = HashMap::new();
        let active = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            idle_seconds: 0,
            ..Snapshot::default()
        };
        // Sleep/hibernate: long gap excluded, play resumes in a new segment.
        let now = Utc::now();
        let mut engine = DetectionEngine::new(
            std::env::temp_dir().join(format!(
                "gamehours-power-sleep-{}.json",
                uuid::Uuid::new_v4()
            )),
            60,
            false,
            0,
        );
        engine.tick(&active, &manual, &[], &[], &stores, now);
        engine.tick(
            &active,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(10),
        );
        assert!(engine.on_power_event(
            crate::power::PowerEvent::Suspend,
            now + Duration::seconds(10)
        ));
        engine.tick(
            &active,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(7210),
        );
        engine.tick(
            &active,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(7220),
        );
        let finished = engine.stop(true);
        assert_eq!(finished.len(), 1);
        assert_eq!(
            finished[0].duration, 20,
            "10s before sleep plus 10s after wake"
        );
        assert!(finished[0].extra.contains_key("segments"));

        // Lid close with a short 20-second gap, below the 60s tick-gap guard,
        // still stops counting because the real lid event arrived.
        let mut engine = DetectionEngine::new(
            std::env::temp_dir().join(format!("gamehours-power-lid-{}.json", uuid::Uuid::new_v4())),
            60,
            false,
            0,
        );
        engine.tick(&active, &manual, &[], &[], &stores, now);
        engine.tick(
            &active,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(5),
        );
        assert!(engine.on_power_event(
            crate::power::PowerEvent::LidClosed,
            now + Duration::seconds(5)
        ));
        engine.tick(
            &active,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(25),
        );
        engine.tick(
            &active,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(35),
        );
        let finished = engine.stop(true);
        assert_eq!(
            finished[0].duration, 15,
            "5s before lid close plus 10s after lid open"
        );
        // Resume and lid open events do not count time or pause intentionally.
        assert!(!engine.on_power_event(crate::power::PowerEvent::Resume, now));
        assert!(!engine.on_power_event(crate::power::PowerEvent::LidOpened, now));
    }

    #[test]
    fn crash_journal_records_start_and_ticks_and_is_removed_on_clean_stop() {
        let root = std::env::temp_dir().join(format!("gh-journal-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let journal = root.join("session_journal.json");
        let manual =
            std::collections::BTreeMap::from([("game.exe".to_string(), "Hades II".to_string())]);
        let stores = HashMap::new();
        let active = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            idle_seconds: 0,
            ..Snapshot::default()
        };
        let now = Utc::now();
        let mut engine = DetectionEngine::new(root.join("active_sessions.json"), 60, false, 0);
        engine.set_journal_path(journal.clone());
        engine.tick(&active, &manual, &[], &[], &stores, now);
        assert!(journal.exists(), "session start is written to disk");
        let first = std::fs::read_to_string(&journal).unwrap();
        assert!(first.contains("Hades II"));
        engine.tick(
            &active,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(45),
        );
        let second = std::fs::read_to_string(&journal).unwrap();
        assert_ne!(first, second, "journal heartbeat moves forward");
        // Simulate a crash: the journal alone must yield the real play time.
        let recovered = load_journal(&journal);
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].game, "Hades II");
        assert_eq!(recovered[0].duration, 45);
        // A normal stop clears the journal; nothing is offered on next start.
        import_cleanup(&mut engine);
        let _ = fs::remove_dir_all(&root);
    }

    fn import_cleanup(engine: &mut DetectionEngine) {
        let finished = engine.stop(true);
        assert_eq!(finished.len(), 1);
        assert!(!engine
            .state_path
            .with_file_name("session_journal.json")
            .exists());
    }

    #[test]
    fn recovered_crash_session_is_asked_for_and_never_double_counted() {
        let root = std::env::temp_dir().join(format!("gh-recover-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let config = crate::config::Config::default();
        let paths = crate::config::AppPaths { root: root.clone() };
        let shared = crate::shared::Shared::new(
            paths,
            config,
            crate::config::GameList::load(root.join("games.json")),
            crate::store::SessionStore::load(root.join("sessions.json")),
        );
        let journal = root.join("session_journal.json");
        let mut engine = DetectionEngine::new(root.join("active_sessions.json"), 60, false, 0);
        engine.set_journal_path(journal.clone());
        let manual =
            std::collections::BTreeMap::from([("game.exe".to_string(), "Celeste".to_string())]);
        let active = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            idle_seconds: 0,
            ..Snapshot::default()
        };
        let now = Utc::now();
        engine.tick(&active, &manual, &[], &[], &HashMap::new(), now);
        engine.tick(
            &active,
            &manual,
            &[],
            &[],
            &HashMap::new(),
            now + Duration::seconds(30),
        );
        engine.tick(
            &active,
            &manual,
            &[],
            &[],
            &HashMap::new(),
            now + Duration::seconds(45),
        );
        assert!(journal.exists(), "journal exists after ticks");
        assert_eq!(
            load_journal(&journal).len(),
            1,
            "journal parses after ticks"
        );
        // Restart loads the journal as a question, not a silent save.
        let shared2 = crate::shared::Shared::new(
            crate::config::AppPaths { root: root.clone() },
            crate::config::Config::default(),
            crate::config::GameList::load(root.join("games.json")),
            crate::store::SessionStore::load(root.join("sessions.json")),
        );
        let recovered = shared2.recovered_sessions();
        assert_eq!(
            recovered.len(),
            1,
            "restart asks about the recovered session"
        );
        assert_eq!(recovered[0].duration, 45);
        assert!(
            journal.exists(),
            "journal stays until the question is answered"
        );
        let saved = shared2
            .save_recovered_session(&recovered[0].id)
            .expect("saved once");
        assert_eq!(saved.duration, 45);
        assert!(!journal.exists(), "journal removed after the answer");
        assert_eq!(shared2.recovered_sessions().len(), 0);
        // Reloading the same journal must never add the session twice.
        fs::write(
            &journal,
            serde_json::to_string(&serde_json::json!([{
                "id": recovered[0].id,
                "game": "Celeste",
                "exe": "game.exe",
                "start": recovered[0].start,
                "last_seen": recovered[0].end,
                "segments": [{"start": recovered[0].start, "end": recovered[0].end}],
            }]))
            .unwrap(),
        )
        .unwrap();
        let shared3 = crate::shared::Shared::new(
            crate::config::AppPaths { root: root.clone() },
            crate::config::Config::default(),
            crate::config::GameList::load(root.join("games.json")),
            crate::store::SessionStore::load(root.join("sessions.json")),
        );
        assert!(
            shared3.recovered_sessions().is_empty(),
            "already in ledger, no prompt"
        );
        assert!(!journal.exists());
        let _ = shared;
        let _ = fs::remove_dir_all(&root);
        let _ = shared2;
        let _ = shared3;
    }

    #[test]
    fn away_auto_pause_uses_the_configured_limit_and_resumes_on_input() {
        let mut engine = DetectionEngine::new(
            std::env::temp_dir().join(format!("gamehours-away-test-{}.json", uuid::Uuid::new_v4())),
            60,
            false,
            0,
        );
        let limit: u64 = 120;
        engine.set_rules(60, false, limit as i64);
        let manual =
            std::collections::BTreeMap::from([("game.exe".to_string(), "Game".to_string())]);
        let stores = HashMap::new();
        let now = Utc::now();
        let active = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            idle_seconds: 0,
            ..Snapshot::default()
        };
        assert!(!engine.idle_held(119));
        assert!(engine.idle_held(limit));
        assert_eq!(
            engine
                .tick(&active, &manual, &[], &[], &stores, now)
                .started
                .len(),
            1
        );
        // Away for 10 minutes with no input: the gap is not counted.
        let away = Snapshot {
            idle_seconds: 600,
            ..active.clone()
        };
        assert!(engine.idle_held(away.idle_seconds));
        engine.tick(
            &away,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(600),
        );
        // Input returns and the game is still focused: a new segment starts.
        let back = Snapshot {
            idle_seconds: 0,
            ..active.clone()
        };
        assert!(!engine.idle_held(back.idle_seconds));
        engine.tick(
            &back,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(610),
        );
        engine.tick(
            &back,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(620),
        );
        let finished = engine.stop(true);
        assert_eq!(finished.len(), 1);
        assert_eq!(
            finished[0].duration, 10,
            "10s after input returned only; away gap excluded"
        );
        // Once paused, 30 minutes idle closes the forgotten session.
        let mut engine = DetectionEngine::new(
            std::env::temp_dir().join(format!(
                "gamehours-away-close-{}.json",
                uuid::Uuid::new_v4()
            )),
            60,
            false,
            60,
        );
        engine.tick(&active, &manual, &[], &[], &stores, now);
        let long_idle = Snapshot {
            idle_seconds: 4000,
            ..active.clone()
        };
        let finished = engine
            .tick(
                &long_idle,
                &manual,
                &[],
                &[],
                &stores,
                now + Duration::seconds(4000),
            )
            .finished;
        assert_eq!(finished.len(), 1);
        let auto_closed = finished[0]
            .extra
            .get("autoClosed")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        assert!(auto_closed, "forgotten session closes and is flagged");
    }

    #[test]
    fn focus_and_idle_gate_tracking() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-focus-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let mut engine = DetectionEngine::new(path.clone(), 60, true, 300);
        let mut manual = std::collections::BTreeMap::new();
        manual.insert("game.exe".to_string(), "Game".to_string());
        let stores = HashMap::new();
        let now = Utc::now();
        let base = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            entries: Vec::new(),
            foreground: Some(crate::procs::Foreground {
                name: "other.exe".into(),
                exe: r"C:\Windows\other.exe".into(),
            }),
            idle_seconds: 0,
        };
        assert_eq!(
            engine
                .tick(&base, &manual, &[], &[], &stores, now)
                .started
                .len(),
            0
        );
        let focused = Snapshot {
            foreground: Some(crate::procs::Foreground {
                name: "game.exe".into(),
                exe: r"C:\Games\game.exe".into(),
            }),
            ..base.clone()
        };
        assert_eq!(
            engine
                .tick(&focused, &manual, &[], &[], &stores, now)
                .started
                .len(),
            1
        );
        let unfocused = Snapshot {
            foreground: Some(crate::procs::Foreground {
                name: "other.exe".into(),
                exe: r"C:\Windows\other.exe".into(),
            }),
            ..base.clone()
        };
        assert!(engine
            .tick(
                &unfocused,
                &manual,
                &[],
                &[],
                &stores,
                now + Duration::seconds(120)
            )
            .finished
            .is_empty());
        assert_eq!(
            engine
                .tick(
                    &unfocused,
                    &manual,
                    &[],
                    &[],
                    &stores,
                    now + Duration::seconds(400)
                )
                .finished
                .len(),
            1
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn pause_gap_inside_grace_is_not_counted() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-pause-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let mut engine = DetectionEngine::new(path.clone(), 60, true, 300);
        let mut manual = std::collections::BTreeMap::new();
        manual.insert("game.exe".to_string(), "Game".to_string());
        let stores = HashMap::new();
        let now = Utc::now();
        let base = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            foreground: Some(crate::procs::Foreground {
                name: "game.exe".into(),
                exe: r"C:\Games\game.exe".into(),
            }),
            idle_seconds: 0,
            entries: Vec::new(),
        };
        let unfocused = Snapshot {
            foreground: Some(crate::procs::Foreground {
                name: "other.exe".into(),
                exe: r"C:\Windows\other.exe".into(),
            }),
            ..base.clone()
        };
        assert_eq!(
            engine
                .tick(&base, &manual, &[], &[], &stores, now)
                .started
                .len(),
            1
        );
        engine.tick(
            &base,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(10),
        );
        // Focus is lost for 30 seconds inside the grace window, then returns.
        engine.tick(
            &unfocused,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(20),
        );
        engine.tick(
            &unfocused,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(40),
        );
        engine.tick(
            &base,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(50),
        );
        engine.tick(
            &base,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(60),
        );
        let finished = engine.stop(true);
        assert_eq!(finished.len(), 1);
        assert_eq!(
            finished[0].duration, 20,
            "10s before the pause plus 10s after it"
        );
        assert_eq!(finished[0].start, format_iso(now));
        assert_eq!(finished[0].end, format_iso(now + Duration::seconds(60)));
        let segments = finished[0]
            .extra
            .get("segments")
            .and_then(serde_json::Value::as_array)
            .expect("segments saved");
        assert_eq!(segments.len(), 2);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn idle_pause_gap_inside_grace_is_not_counted() {
        let path =
            std::env::temp_dir().join(format!("gamehours-idle-test-{}.json", uuid::Uuid::new_v4()));
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 30);
        let mut manual = std::collections::BTreeMap::new();
        manual.insert("game.exe".to_string(), "Game".to_string());
        let stores = HashMap::new();
        let now = Utc::now();
        let active = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            idle_seconds: 0,
            ..Snapshot::default()
        };
        let idle = Snapshot {
            idle_seconds: 31,
            ..active.clone()
        };
        assert_eq!(
            engine
                .tick(&active, &manual, &[], &[], &stores, now)
                .started
                .len(),
            1
        );
        engine.tick(
            &active,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(5),
        );
        engine.tick(
            &idle,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(10),
        );
        engine.tick(
            &active,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(20),
        );
        engine.tick(
            &active,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(30),
        );
        let finished = engine.stop(true);
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].duration, 15, "5s before idle plus 10s after");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn recovered_session_closes_at_once_when_the_game_has_exited() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-recover-end-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let auto = vec![AutoGame {
            key: "auto:recovered".into(),
            name: "Recovered Game".into(),
            window_title: "Recovered Game".into(),
            has_visible_window: true,
            exe_path: r"C:\Games\Recovered\game.exe".into(),
            score: 12,
            reasons: vec!["game folder".into()],
            store: "Other".into(),
        }];
        let now = Utc::now();
        let start = now - Duration::seconds(120);
        let last_seen = now - Duration::seconds(10);
        let saved = json!([{
            "id": "recover1",
            "game": "Recovered Game",
            "exe": "auto:recovered",
            "exe_path": r"C:\Games\Recovered\game.exe",
            "install_dir": r"C:\Games\Recovered",
            "store": "Other",
            "start": format_iso(start),
            "last_seen": format_iso(last_seen),
            "segments": [{"start": format_iso(start), "end": format_iso(last_seen)}],
        }]);
        std::fs::write(&path, saved.to_string()).expect("seed active state");
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 0);
        assert!(engine.recover().is_empty(), "recent state must stay active");
        let result = engine.tick(
            &Snapshot::default(),
            &Default::default(),
            &[],
            &auto,
            &Default::default(),
            now,
        );
        assert_eq!(
            result.finished.len(),
            1,
            "a recovered session must close on the first tick after the game exited"
        );
        assert_eq!(result.finished[0].start, format_iso(start));
        assert_eq!(result.finished[0].end, format_iso(last_seen));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn old_saved_active_state_is_migrated_to_a_segment() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-migrate-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let now = utcnow();
        let start = now - Duration::seconds(30);
        let last_seen = now - Duration::seconds(5);
        let old = json!([{
            "id": "old1",
            "game": "Old Game",
            "exe": "old.exe",
            "store": "Other",
            "start": format_iso(start),
            "last_seen": format_iso(last_seen),
        }]);
        std::fs::write(&path, old.to_string()).expect("seed old active state");
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 0);
        assert!(engine.recover().is_empty(), "recent state must stay active");
        assert_eq!(engine.live().len(), 1);
        let active = engine.active.values().next().expect("active in memory");
        assert_eq!(active.segments.len(), 1);
        assert_eq!(
            active.segments[0].start,
            parse_iso(&format_iso(start)).unwrap()
        );
        assert_eq!(
            active.segments[0].end,
            parse_iso(&format_iso(last_seen)).unwrap()
        );
        assert!(
            !path.exists(),
            "the legacy file is read once and removed because active state stays in RAM"
        );
    }

    #[test]
    fn session_lifecycle() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-rust-detector-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_file(&path);
        let mut engine = DetectionEngine::new(path, 60, false, 0);
        let auto = vec![AutoGame {
            key: "auto:test".into(),
            name: "Cracked Game".into(),
            window_title: "Cracked Game".into(),
            has_visible_window: true,
            exe_path: r"C:\Games\Cracked Game\game.exe".into(),
            score: 12,
            reasons: vec!["game folder".into()],
            store: "Other".into(),
        }];
        let snapshot = Snapshot {
            by_name: HashMap::new(),
            paths: vec![r"C:\Games\Cracked Game\game.exe".into()],
            entries: Vec::new(),
            ..Snapshot::default()
        };
        let now = Utc::now();
        let first = engine.tick(
            &snapshot,
            &Default::default(),
            &[],
            &auto,
            &Default::default(),
            now,
        );
        assert_eq!(first.started.len(), 1);
        let second = engine.tick(
            &snapshot,
            &Default::default(),
            &[],
            &auto,
            &Default::default(),
            now + Duration::seconds(30),
        );
        assert!(second.finished.is_empty());
        let empty = Snapshot::default();
        let third = engine.tick(
            &empty,
            &Default::default(),
            &[],
            &auto,
            &Default::default(),
            now + Duration::seconds(120),
        );
        assert_eq!(third.finished.len(), 1);
        assert_eq!(third.finished[0].duration, 30);
    }

    #[test]
    fn process_exit_closes_the_session_without_waiting_for_the_grace() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-quick-end-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_file(&path);
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 300);
        let auto = vec![AutoGame {
            key: "auto:quick-end".into(),
            name: "Quick End Game".into(),
            window_title: "Quick End Game".into(),
            has_visible_window: true,
            exe_path: r"C:\Games\Quick End\game.exe".into(),
            score: 12,
            reasons: vec!["game folder".into()],
            store: "Other".into(),
        }];
        let running = Snapshot {
            paths: vec![r"C:\Games\Quick End\game.exe".into()],
            ..Snapshot::default()
        };
        let now = Utc::now();
        assert_eq!(
            engine
                .tick(
                    &running,
                    &Default::default(),
                    &[],
                    &auto,
                    &Default::default(),
                    now
                )
                .started
                .len(),
            1
        );
        let seen = now + Duration::seconds(1);
        engine.tick(
            &running,
            &Default::default(),
            &[],
            &auto,
            &Default::default(),
            seen,
        );
        let result = engine.tick(
            &Snapshot::default(),
            &Default::default(),
            &[],
            &auto,
            &Default::default(),
            seen + Duration::seconds(1),
        );
        assert_eq!(
            result.finished.len(),
            1,
            "a process exit must close the session at once, not after the 60s grace"
        );
        assert_eq!(result.finished[0].end, format_iso(seen));
        assert_eq!(result.finished[0].duration, 1);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn a_paused_then_closed_game_ends_its_session() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-paused-close-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_file(&path);
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 0);
        let auto = vec![AutoGame {
            key: "auto:paused-close".into(),
            name: "Paused Close Game".into(),
            window_title: "Paused Close Game".into(),
            has_visible_window: true,
            exe_path: r"C:\Games\Paused Close\game.exe".into(),
            score: 12,
            reasons: vec!["game folder".into()],
            store: "Other".into(),
        }];
        let running = Snapshot {
            paths: vec![r"C:\Games\Paused Close\game.exe".into()],
            ..Snapshot::default()
        };
        let now = Utc::now();
        let started = engine.tick(
            &running,
            &Default::default(),
            &[],
            &auto,
            &Default::default(),
            now,
        );
        assert_eq!(started.started.len(), 1);
        let seen = now + Duration::seconds(10);
        engine.tick(
            &running,
            &Default::default(),
            &[],
            &auto,
            &Default::default(),
            seen,
        );
        // The user pauses tracking, then closes the game during the pause.
        engine.pause_all();
        assert_eq!(
            engine.live().len(),
            1,
            "a paused running game is still open"
        );
        let finished = engine.finish_exited(&Snapshot::default());
        assert_eq!(
            finished.len(),
            1,
            "a game closed during a tracking pause must end its session"
        );
        assert_eq!(finished[0].end, format_iso(seen));
        assert_eq!(finished[0].duration, 10);
        assert!(engine.live().is_empty());
        assert!(
            !path.exists(),
            "the journal is removed when no session stays open"
        );
    }

    #[test]
    fn steam_game_starts_before_its_window_exists() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-quick-start-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_file(&path);
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 0);
        let steam = vec![SteamGame {
            appid: "730".into(),
            name: "Counter-Strike 2".into(),
            install_dir: PathBuf::from(
                "c:/program files (x86)/steam/steamapps/common/Counter-Strike Global Offensive",
            ),
            store: "Steam".into(),
        }];
        let exe = r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe";
        let running = Snapshot {
            paths: vec![exe.into()],
            ..Snapshot::default()
        };
        let now = Utc::now();
        let stores = HashMap::from([("steam:730".to_string(), "Steam".to_string())]);
        let result = engine.tick(&running, &Default::default(), &steam, &[], &stores, now);
        assert_eq!(
            result.started.len(),
            1,
            "the Steam process must start tracking before a window appears"
        );
        assert_eq!(result.started[0].game, "Counter-Strike 2");
        assert_eq!(result.started[0].exe, "steam:730");
        assert_eq!(result.started[0].start, now);
        assert_eq!(result.started[0].exe_path, exe);
        let finished = engine.stop(true);
        assert_eq!(
            finished[0].extra.get("appid"),
            Some(&json!("730")),
            "the session keeps its Steam app id"
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn steam_console_helper_never_starts_or_keeps_a_counter_strike_session() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-helper-session-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_file(&path);
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 0);
        let steam = vec![SteamGame {
            appid: "730".into(),
            name: "Counter-Strike 2".into(),
            install_dir: PathBuf::from(
                "c:/program files (x86)/steam/steamapps/common/Counter-Strike Global Offensive",
            ),
            store: "Steam".into(),
        }];
        let helper = r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\vconsole2.exe";
        let game = r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe";
        let stores = HashMap::from([("steam:730".to_string(), "Steam".to_string())]);
        let now = Utc::now();
        let helper_only = Snapshot {
            paths: vec![helper.into()],
            ..Snapshot::default()
        };
        let first = engine.tick(&helper_only, &Default::default(), &steam, &[], &stores, now);
        assert!(
            first.started.is_empty(),
            "vconsole2.exe must not start a Counter-Strike 2 session: {:?}",
            first.started
        );
        assert!(engine.live().is_empty(), "no session stays open");
        let both = Snapshot {
            paths: vec![helper.into(), game.into()],
            ..Snapshot::default()
        };
        let started = engine.tick(
            &both,
            &Default::default(),
            &steam,
            &[],
            &stores,
            now + Duration::seconds(1),
        );
        assert_eq!(started.started.len(), 1, "the real cs2.exe still counts");
        assert_eq!(
            started.started[0].exe_path, game,
            "the session keeps cs2.exe, not the helper"
        );
        let closed = engine.tick(
            &helper_only,
            &Default::default(),
            &steam,
            &[],
            &stores,
            now + Duration::seconds(11),
        );
        assert_eq!(closed.finished.len(), 1, "the closed game ends its session");
        assert!(
            engine.live().is_empty(),
            "no play time is added for the helper"
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn changed_tracking_rules_apply_without_a_restart() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-rules-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 0);
        let mut manual = std::collections::BTreeMap::new();
        manual.insert("game.exe".to_string(), "Game".to_string());
        let snapshot = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            foreground: Some(crate::procs::Foreground {
                name: "other.exe".into(),
                exe: r"C:\Windows\other.exe".into(),
            }),
            ..Snapshot::default()
        };
        let now = Utc::now();
        assert_eq!(
            engine
                .tick(&snapshot, &manual, &[], &[], &HashMap::new(), now)
                .started
                .len(),
            1
        );
        engine.set_rules(60, true, 0);
        // A short absence must not end the session.
        assert!(engine
            .tick(
                &snapshot,
                &manual,
                &[],
                &[],
                &HashMap::new(),
                now + Duration::seconds(61),
            )
            .finished
            .is_empty());
        let result = engine.tick(
            &snapshot,
            &manual,
            &[],
            &[],
            &HashMap::new(),
            now + Duration::seconds(AWAY_END_SECONDS + 1),
        );
        assert_eq!(
            result.finished.len(),
            1,
            "focus-only still applies after the 5-minute away limit"
        );
        assert!(engine.live().is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn manual_session_pause_starts_a_new_segment_without_double_counting() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-manual-pause-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 0);
        let manual =
            std::collections::BTreeMap::from([("game.exe".to_string(), "Game".to_string())]);
        let snapshot = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            ..Snapshot::default()
        };
        let now = Utc::now();
        let stores = HashMap::new();
        assert_eq!(
            engine
                .tick(&snapshot, &manual, &[], &[], &stores, now)
                .started
                .len(),
            1
        );
        engine.tick(
            &snapshot,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(10),
        );
        engine.pause_all();
        // The manual session runs for an hour while the automatic tick is skipped.
        engine.tick(
            &snapshot,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(3600),
        );
        engine.tick(
            &snapshot,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(3610),
        );
        let finished = engine.stop(true);
        assert_eq!(finished.len(), 1);
        assert_eq!(
            finished[0].duration, 20,
            "10s before plus 10s after the manual session"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sleep_gap_between_ticks_is_not_counted_as_play_time() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-sleep-gap-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 0);
        let manual =
            std::collections::BTreeMap::from([("game.exe".to_string(), "Game".to_string())]);
        let snapshot = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            ..Snapshot::default()
        };
        let now = Utc::now();
        let stores = HashMap::new();
        engine.tick(&snapshot, &manual, &[], &[], &stores, now);
        engine.tick(
            &snapshot,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(10),
        );
        // The PC sleeps for two hours, then the next tick sees the same game.
        engine.tick(
            &snapshot,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(7210),
        );
        engine.tick(
            &snapshot,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(7220),
        );
        let finished = engine.stop(true);
        assert_eq!(finished.len(), 1);
        assert_eq!(
            finished[0].duration, 20,
            "the two-hour sleep gap is excluded"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn tick_pause_and_stop_write_nothing_to_the_data_folder() {
        let root =
            std::env::temp_dir().join(format!("gamehours-no-disk-write-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let path = root.join("active_sessions.json");
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 0);
        let auto = vec![AutoGame {
            key: "auto:ram-only".into(),
            name: "Ram Only".into(),
            window_title: "Ram Only".into(),
            has_visible_window: true,
            exe_path: r"C:\Games\Ram Only\game.exe".into(),
            score: 12,
            reasons: vec![],
            store: "Other".into(),
        }];
        let manual =
            std::collections::BTreeMap::from([("manual.exe".to_string(), "Manual".to_string())]);
        let snapshot = Snapshot {
            by_name: HashMap::from([("manual.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\Ram Only\game.exe".into()],
            ..Snapshot::default()
        };
        let now = Utc::now();
        engine.tick(&snapshot, &manual, &[], &[], &Default::default(), now);
        engine.tick(
            &snapshot,
            &manual,
            &[],
            &auto,
            &Default::default(),
            now + Duration::seconds(5),
        );
        engine.pause_all();
        engine.tick(
            &snapshot,
            &manual,
            &[],
            &auto,
            &Default::default(),
            now + Duration::seconds(10),
        );
        let finished = engine.stop(true);
        assert!(!finished.is_empty());
        assert!(!path.exists(), "no active_sessions.json is written");
        let leftovers = fs::read_dir(&root)
            .expect("read data folder")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.starts_with("active_sessions.json."))
            .collect::<Vec<_>>();
        assert!(
            leftovers.is_empty(),
            "no temp files left behind: {leftovers:?}"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn leftover_active_temp_files_are_cleaned_up_with_the_exact_prefix() {
        let root =
            std::env::temp_dir().join(format!("gamehours-active-cleanup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let files = [
            "active_sessions.json",
            "active_sessions.json.acc7b363ca3247ec99.tmp",
            "active_sessions.json.real-temp",
            "active_sessions.json.corrupt-123.json",
            "other.json",
        ];
        for file in files {
            fs::write(root.join(file), "x").expect("seed file");
        }
        assert_eq!(cleanup_active_temp_files(&root), 2);
        assert!(root.join("active_sessions.json").exists());
        assert!(!root
            .join("active_sessions.json.acc7b363ca3247ec99.tmp")
            .exists());
        assert!(!root.join("active_sessions.json.real-temp").exists());
        assert!(root.join("active_sessions.json.corrupt-123.json").exists());
        assert!(root.join("other.json").exists());
        assert_eq!(cleanup_active_temp_files(&root), 0);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn corrupt_active_state_is_kept_as_a_backup() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-active-corrupt-{}.json",
            uuid::Uuid::new_v4()
        ));
        fs::write(&path, "{not valid json").expect("write corrupt state");
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 0);
        assert!(engine.recover().is_empty());
        let prefix = format!(
            "{}.corrupt-",
            path.file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
        );
        let dir = path.parent().expect("temp dir");
        let backup = fs::read_dir(dir)
            .expect("read temp dir")
            .flatten()
            .map(|entry| entry.path())
            .find(|candidate| {
                candidate
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(|name| name.starts_with(&prefix))
                    .unwrap_or(false)
            });
        let backup = backup.expect("corrupt active state backup");
        assert_eq!(fs::read_to_string(&backup).unwrap(), "{not valid json");
        let _ = fs::remove_file(path);
        let _ = fs::remove_file(backup);
    }

    #[test]
    fn a_long_idle_closes_a_forgotten_session_with_the_auto_closed_flag() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-autoclose-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let mut engine = DetectionEngine::new(path.clone(), 60, true, 300);
        let mut manual = std::collections::BTreeMap::new();
        manual.insert("game.exe".to_string(), "Game".to_string());
        let stores = HashMap::new();
        let now = Utc::now();
        let focused = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            foreground: Some(crate::procs::Foreground {
                name: "game.exe".into(),
                exe: r"C:\Games\game.exe".into(),
            }),
            idle_seconds: 0,
            entries: Vec::new(),
        };
        engine.tick(&focused, &manual, &[], &[], &stores, now);
        engine.tick(
            &focused,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(10),
        );
        let idle = Snapshot {
            foreground: focused.foreground.clone(),
            idle_seconds: 300,
            ..focused.clone()
        };
        // After 20 minutes focused and idle it is still open (not yet the long limit).
        let early = engine.tick(
            &idle,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(10 + 1200),
        );
        assert!(
            early.finished.is_empty(),
            "20 minutes idle is not closed yet"
        );
        // After 30 minutes idle the forgotten session closes at the last sighting.
        let late = engine.tick(
            &idle,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(10 + 1801),
        );
        assert_eq!(late.finished.len(), 1);
        assert_eq!(late.finished[0].duration, 10);
        assert_eq!(
            late.finished[0]
                .extra
                .get("autoClosed")
                .and_then(serde_json::Value::as_bool),
            Some(true)
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn active_input_seconds_are_counted_next_to_recorded_time() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-active-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let mut engine = DetectionEngine::new(path.clone(), 60, true, 300);
        let mut manual = std::collections::BTreeMap::new();
        manual.insert("game.exe".to_string(), "Game".to_string());
        let stores = HashMap::new();
        let now = Utc::now();
        let base = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            foreground: Some(crate::procs::Foreground {
                name: "game.exe".into(),
                exe: r"C:\Games\game.exe".into(),
            }),
            idle_seconds: 0,
            entries: Vec::new(),
        };
        engine.tick(&base, &manual, &[], &[], &stores, now);
        // 10 active seconds.
        engine.tick(
            &base,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(10),
        );
        // 10 more while input was within the last minute.
        engine.tick(
            &Snapshot {
                idle_seconds: 30,
                ..base.clone()
            },
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(20),
        );
        // 10 seconds with no input for 2 minutes: recorded time grows, active does not.
        engine.tick(
            &Snapshot {
                idle_seconds: 120,
                ..base.clone()
            },
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(30),
        );
        let finished = engine.stop(true);
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].duration, 30);
        assert_eq!(finished[0].active_seconds(), Some(20));
        assert_eq!(
            finished[0]
                .extra
                .get("activeSeconds")
                .and_then(|v| v.as_i64()),
            Some(20)
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn short_absence_keeps_one_session_and_excludes_the_gap() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-short-away-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        // Idle auto-pause is off, so only the 5-minute away rule applies.
        let mut engine = DetectionEngine::new(path.clone(), 60, true, 0);
        let manual =
            std::collections::BTreeMap::from([("game.exe".to_string(), "Game".to_string())]);
        let stores = HashMap::new();
        let now = Utc::now();
        let focused = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            foreground: Some(crate::procs::Foreground {
                name: "game.exe".into(),
                exe: r"C:\Games\game.exe".into(),
            }),
            idle_seconds: 0,
            ..Snapshot::default()
        };
        let away = Snapshot {
            foreground: Some(crate::procs::Foreground {
                name: "browser.exe".into(),
                exe: r"C:\Browser\browser.exe".into(),
            }),
            ..focused.clone()
        };
        let started = engine.tick(&focused, &manual, &[], &[], &stores, now);
        assert_eq!(started.started.len(), 1);
        engine.tick(
            &focused,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(10),
        );
        // Away for 2 minutes: short of the 5-minute limit.
        let during = engine.tick(
            &away,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(130),
        );
        assert!(
            during.finished.is_empty(),
            "a 2-minute absence must not end the session"
        );
        assert_eq!(engine.live().len(), 1);
        // Back on the game: the same session continues in a new segment.
        engine.tick(
            &focused,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(140),
        );
        engine.tick(
            &focused,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(150),
        );
        let finished = engine.stop(true);
        assert_eq!(finished.len(), 1, "short absence keeps one session");
        assert_eq!(finished[0].start, format_iso(now));
        assert_eq!(finished[0].end, format_iso(now + Duration::seconds(150)));
        assert_eq!(
            finished[0].duration, 20,
            "10s before plus 10s after the gap"
        );
        assert_eq!(finished[0].active_seconds(), Some(20));
        let segments = finished[0]
            .extra
            .get("segments")
            .and_then(serde_json::Value::as_array)
            .expect("segments saved");
        assert_eq!(segments.len(), 2);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn absence_over_five_minutes_ends_the_session_at_the_last_sighting() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-long-away-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let mut engine = DetectionEngine::new(path.clone(), 60, true, 300);
        let manual =
            std::collections::BTreeMap::from([("game.exe".to_string(), "Game".to_string())]);
        let stores = HashMap::new();
        let now = Utc::now();
        let focused = Snapshot {
            by_name: HashMap::from([("game.exe".to_string(), HashSet::from([1]))]),
            paths: vec![r"C:\Games\game.exe".into()],
            foreground: Some(crate::procs::Foreground {
                name: "game.exe".into(),
                exe: r"C:\Games\game.exe".into(),
            }),
            idle_seconds: 0,
            ..Snapshot::default()
        };
        let away = Snapshot {
            foreground: Some(crate::procs::Foreground {
                name: "browser.exe".into(),
                exe: r"C:\Browser\browser.exe".into(),
            }),
            idle_seconds: 400,
            ..focused.clone()
        };
        engine.tick(&focused, &manual, &[], &[], &stores, now);
        engine.tick(
            &focused,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(10),
        );
        // Exactly 5 minutes away is still inside the limit.
        let at_limit = engine.tick(
            &away,
            &manual,
            &[],
            &[],
            &stores,
            now + Duration::seconds(10 + AWAY_END_SECONDS),
        );
        assert!(
            at_limit.finished.is_empty(),
            "the session ends only after more than 5 minutes away"
        );
        let finished = engine
            .tick(
                &away,
                &manual,
                &[],
                &[],
                &stores,
                now + Duration::seconds(10 + AWAY_END_SECONDS + 1),
            )
            .finished;
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].end, format_iso(now + Duration::seconds(10)));
        assert_eq!(finished[0].duration, 10, "the away gap is not counted");
        let _ = std::fs::remove_file(path);
    }
}
