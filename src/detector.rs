use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Map;
use uuid::Uuid;

use crate::gamedetect::AutoGame;
use crate::procs::Snapshot;
use crate::steam::SteamGame;
use crate::store::Session;
use crate::timeutil::{format_iso, parse_iso, utcnow};

#[derive(Clone, Debug)]
pub struct ActiveSession {
    pub id: String,
    pub game: String,
    pub exe: String,
    pub store: String,
    pub start: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
}

impl ActiveSession {
    pub fn elapsed(&self, now: DateTime<Utc>) -> i64 {
        (now - self.start).num_seconds().max(0)
    }

    fn record(&self) -> ActiveRecord {
        ActiveRecord {
            id: self.id.clone(),
            game: self.game.clone(),
            exe: self.exe.clone(),
            store: self.store.clone(),
            start: format_iso(self.start),
            last_seen: format_iso(self.last_seen),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ActiveRecord {
    #[serde(default)]
    id: String,
    #[serde(default)]
    game: String,
    #[serde(default)]
    exe: String,
    #[serde(default = "default_store")]
    store: String,
    #[serde(default)]
    start: String,
    #[serde(default)]
    last_seen: String,
}

fn default_store() -> String {
    "Other".into()
}

impl ActiveRecord {
    fn into_session(self) -> Option<ActiveSession> {
        Some(ActiveSession {
            id: if self.id.is_empty() {
                Uuid::new_v4().simple().to_string()
            } else {
                self.id
            },
            game: self.game,
            exe: self.exe,
            store: if self.store.trim().is_empty() {
                "Other".into()
            } else {
                self.store
            },
            start: parse_iso(&self.start)?,
            last_seen: parse_iso(&self.last_seen)?,
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct TickResult {
    pub started: Vec<ActiveSession>,
    pub finished: Vec<Session>,
    pub live: Vec<LiveSession>,
}

#[derive(Clone, Debug)]
pub struct LiveSession {
    pub id: String,
    pub game: String,
    pub exe: String,
    pub store: String,
    pub start: String,
    pub last_seen: String,
    pub elapsed: i64,
}

pub struct DetectionEngine {
    active: HashMap<String, ActiveSession>,
    state_path: PathBuf,
    grace_seconds: i64,
}

impl DetectionEngine {
    pub fn new(state_path: PathBuf, grace_seconds: i64) -> Self {
        Self {
            active: HashMap::new(),
            state_path,
            grace_seconds: grace_seconds.max(0),
        }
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
        self.save_state();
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
            .map(|path| path.to_lowercase())
            .collect::<Vec<_>>();
        let mut steam_prefixes = Vec::new();
        for game in steam_games {
            let inside = lowered_paths
                .iter()
                .filter(|path| path.starts_with(&game.prefix()))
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
            steam_prefixes.push(game.prefix());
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
            let path = game.exe_path.to_lowercase();
            if !lowered_paths.contains(&path) {
                continue;
            }
            let file_name = Path::new(&game.exe_path)
                .file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default();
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

        let grace = Duration::seconds(self.grace_seconds);
        let mut started = Vec::new();
        let mut finished = Vec::new();
        for (key, display) in known.iter() {
            if running.contains(key) {
                match self.active.get_mut(key) {
                    None => {
                        let session = ActiveSession {
                            id: Uuid::new_v4().simple().to_string(),
                            game: display.clone(),
                            exe: key.clone(),
                            store: stores.get(key).cloned().unwrap_or_else(|| "Other".into()),
                            start: now,
                            last_seen: now,
                        };
                        self.active.insert(key.clone(), session.clone());
                        started.push(session);
                    }
                    Some(session) => {
                        session.last_seen = now;
                        session.game = display.clone();
                    }
                }
            } else if let Some(session) = self.active.get(key) {
                if now - session.last_seen > grace {
                    if let Some(session) = self.active.remove(key) {
                        finished.push(self.finish_record(&session));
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
        self.save_state();
        TickResult {
            started,
            finished,
            live: self.live(now),
        }
    }

    pub fn live(&self, now: DateTime<Utc>) -> Vec<LiveSession> {
        let mut sessions = self
            .active
            .values()
            .map(|session| LiveSession {
                id: session.id.clone(),
                game: session.game.clone(),
                exe: session.exe.clone(),
                store: session.store.clone(),
                start: format_iso(session.start),
                last_seen: format_iso(session.last_seen),
                elapsed: session.elapsed(now),
            })
            .collect::<Vec<_>>();
        sessions.sort_by(|a, b| a.game.to_lowercase().cmp(&b.game.to_lowercase()));
        sessions
    }

    pub fn stop(&mut self, finalize: bool) -> Vec<Session> {
        if !finalize {
            return Vec::new();
        }
        let sessions = self.active.values().cloned().collect::<Vec<_>>();
        self.active.clear();
        let finished = sessions
            .iter()
            .map(|session| self.finish_record(session))
            .collect::<Vec<_>>();
        self.save_state();
        finished
    }

    fn finish_record(&self, session: &ActiveSession) -> Session {
        let end = session.last_seen.max(session.start);
        let mut extra = Map::new();
        extra.insert(
            "store".into(),
            serde_json::Value::String(session.store.clone()),
        );
        Session {
            id: session.id.clone(),
            game: session.game.clone(),
            start: format_iso(session.start),
            end: format_iso(end),
            duration: (end - session.start).num_seconds().max(0),
            deleted: false,
            extra,
        }
    }

    fn read_state(&self) -> Vec<ActiveRecord> {
        let Ok(text) = fs::read_to_string(&self.state_path) else {
            return Vec::new();
        };
        serde_json::from_str::<Vec<ActiveRecord>>(&text).unwrap_or_default()
    }

    fn save_state(&self) {
        let records = self
            .active
            .values()
            .map(ActiveSession::record)
            .collect::<Vec<_>>();
        if records.is_empty() {
            let _ = fs::remove_file(&self.state_path);
            return;
        }
        if let Ok(text) = serde_json::to_string_pretty(&records) {
            let _ = crate::store::write_atomic(&self.state_path, &(text + "\n"));
        }
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn active_games(&self) -> Vec<(String, String)> {
        self.active
            .values()
            .map(|session| (session.exe.clone(), session.game.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamedetect::AutoGame;

    fn log() {}

    #[test]
    fn session_lifecycle() {
        let path = std::env::temp_dir().join("gamehours-rust-detector-test.json");
        let _ = fs::remove_file(&path);
        let mut engine = DetectionEngine::new(path, 60);
        let auto = vec![AutoGame {
            key: "auto:test".into(),
            name: "Cracked Game".into(),
            exe_path: r"C:\Games\Cracked Game\game.exe".into(),
            score: 12,
            reasons: vec!["game folder".into()],
            store: "Other".into(),
        }];
        let snapshot = Snapshot {
            by_name: HashMap::new(),
            paths: vec![r"C:\Games\Cracked Game\game.exe".into()],
            entries: Vec::new(),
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
}
