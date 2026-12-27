use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::timeutil::{format_iso, parse_iso};

fn now_timestamp() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub game: String,
    #[serde(default)]
    pub start: String,
    #[serde(default)]
    pub end: String,
    #[serde(default)]
    pub duration: i64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub deleted: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().simple().to_string(),
            game: "Unknown game".into(),
            start: String::new(),
            end: String::new(),
            duration: 0,
            deleted: false,
            extra: Map::new(),
        }
    }
}

impl Session {
    /// Short editable tags saved on this session, e.g. "first run" or "with Sam".
    pub fn tags(&self) -> Vec<String> {
        self.extra
            .get("tags")
            .and_then(|value| value.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str())
                    .map(str::trim)
                    .filter(|tag| !tag.is_empty())
                    .take(8)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn updated(&self) -> i64 {
        self.extra
            .get("updated")
            .and_then(Value::as_i64)
            .unwrap_or(0)
    }

    fn touch(&mut self) {
        self.extra
            .insert("updated".into(), Value::from(now_timestamp()));
    }

    /// Active play intervals saved by the detector for a session with a pause.
    pub fn segment_spans(
        &self,
    ) -> Option<Vec<(chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>)>> {
        let items = self.extra.get("segments")?.as_array()?;
        let mut spans = Vec::with_capacity(items.len());
        for item in items {
            let start = parse_iso(item.get("start")?.as_str()?)?;
            let end = parse_iso(item.get("end")?.as_str()?)?;
            if end < start {
                return None;
            }
            spans.push((start, end));
        }
        if spans.is_empty() {
            return None;
        }
        spans.sort_by_key(|(start, _)| *start);
        Some(spans)
    }

    pub fn normalize(mut self) -> Option<Self> {
        if self.id.trim().is_empty() {
            self.id = Uuid::new_v4().simple().to_string();
        }
        self.game = if self.game.trim().is_empty() {
            "Unknown game".into()
        } else {
            self.game.trim().to_string()
        };
        let mut start = parse_iso(&self.start)?;
        let mut end = parse_iso(&self.end)?;
        if end < start {
            std::mem::swap(&mut start, &mut end);
        }
        if let Some(spans) = self.segment_spans() {
            start = spans.first().map(|(start, _)| *start).unwrap_or(start);
            end = spans.last().map(|(_, end)| *end).unwrap_or(end);
            self.duration = spans
                .iter()
                .map(|(start, end)| (*end - *start).num_seconds().max(0))
                .sum();
            self.extra.insert(
                "segments".into(),
                Value::Array(
                    spans
                        .iter()
                        .map(|(start, end)| {
                            serde_json::json!({
                                "start": format_iso(*start),
                                "end": format_iso(*end),
                            })
                        })
                        .collect(),
                ),
            );
        } else {
            self.extra.remove("segments");
            self.duration = (end - start).num_seconds().max(0);
        }
        self.start = format_iso(start);
        self.end = format_iso(end);
        // Retired entry fields are dropped whenever a record is normalised,
        // so old records lose them the next time the store writes a change.
        self.extra.remove("moods");
        // Freebuff is a desktop tool, not a game: never keep its sessions.
        if self.game.to_lowercase().contains("freebuff") {
            self.deleted = true;
        }
        Some(self)
    }

    pub fn end_dt(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        parse_iso(&self.end)
    }

    pub fn start_dt(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        parse_iso(&self.start)
    }

    /// Optional review fields. They are kept in `extra`, so the database and
    /// `sessions.json` formats stay the same and older records still load.
    pub fn rating(&self) -> Option<u8> {
        self.extra
            .get("rating")
            .and_then(Value::as_u64)
            .filter(|value| (1..=5).contains(value))
            .map(|value| value as u8)
    }

    pub fn is_finished(&self) -> bool {
        self.extra
            .get("finished")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    /// Real active input time recorded next to the session duration, when the
    /// tracker measured it. Old sessions have no value.
    pub fn active_seconds(&self) -> Option<i64> {
        self.extra
            .get("activeSeconds")
            .and_then(Value::as_i64)
            .filter(|value| *value >= 0)
            .map(|value| value.min(self.duration.max(0)))
    }

    /// Manual per-session counters saved in `extra` (for example deaths and
    /// bosses). Zero is not stored, so empty sessions keep the old shape.
    pub fn deaths(&self) -> i64 {
        self.counter("deaths")
    }

    pub fn bosses(&self) -> i64 {
        self.counter("bosses")
    }

    fn counter(&self, key: &str) -> i64 {
        self.extra
            .get(key)
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(0)
    }

    pub fn set_counters(&mut self, deaths: i64, bosses: i64) {
        for (key, value) in [("deaths", deaths.max(0)), ("bosses", bosses.max(0))] {
            if value == 0 {
                self.extra.remove(key);
            } else {
                self.extra.insert(key.into(), Value::from(value));
            }
        }
        self.touch();
    }

    /// Write only what the person chose. An empty rating and a false
    /// finished flag are removed, never stored as fake defaults.
    pub fn set_review(&mut self, rating: Option<u8>, finished: bool) {
        match rating.filter(|value| (1..=5).contains(value)) {
            Some(value) => {
                self.extra.insert("rating".into(), Value::from(value));
            }
            None => {
                self.extra.remove("rating");
            }
        }
        if finished {
            self.extra.insert("finished".into(), Value::Bool(true));
        } else {
            self.extra.remove("finished");
        }
        self.touch();
    }
}

fn preferred(current: &Session, incoming: &Session) -> Session {
    let current_updated = current.updated();
    let incoming_updated = incoming.updated();
    if (current_updated != 0 || incoming_updated != 0) && incoming_updated != current_updated {
        return if incoming_updated > current_updated {
            incoming.clone()
        } else {
            current.clone()
        };
    }
    if current.deleted != incoming.deleted {
        return if incoming.deleted {
            incoming.clone()
        } else {
            current.clone()
        };
    }
    let current_ts = current.end_dt().map(|d| d.timestamp()).unwrap_or(0);
    let incoming_ts = incoming.end_dt().map(|d| d.timestamp()).unwrap_or(0);
    if incoming_ts >= current_ts {
        incoming.clone()
    } else {
        current.clone()
    }
}

fn canonical(records: &[Session]) -> Option<String> {
    let mut normalized = records
        .iter()
        .cloned()
        .filter_map(Session::normalize)
        .collect::<Vec<_>>();
    normalized.sort_by(|a, b| a.id.cmp(&b.id));
    serde_json::to_string(&normalized).ok()
}

pub fn canonical_records(records: &[Session]) -> Option<String> {
    canonical(records)
}

fn same_session(a: &Session, b: &Session) -> bool {
    serde_json::to_value(a).ok() == serde_json::to_value(b).ok()
}

fn same_content(a: &Session, b: &Session) -> bool {
    let mut left = serde_json::to_value(a).unwrap_or(Value::Null);
    let mut right = serde_json::to_value(b).unwrap_or(Value::Null);
    if let Value::Object(map) = &mut left {
        map.remove("updated");
    }
    if let Value::Object(map) = &mut right {
        map.remove("updated");
    }
    left == right
}

fn is_conflict(current: &Session, incoming: &Session) -> bool {
    !same_content(current, incoming) && current.updated() == incoming.updated()
}

#[derive(Clone, Debug)]
pub struct Conflict {
    pub id: String,
    pub local: Session,
    pub remote: Session,
}

fn db_path(path: &Path) -> PathBuf {
    path.with_extension("db")
}

fn store_of(record: &Session) -> String {
    record
        .extra
        .get("store")
        .and_then(Value::as_str)
        .unwrap_or("Other")
        .to_string()
}

fn appid_of(record: &Session) -> String {
    record
        .extra
        .get("appid")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn ensure_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS sessions (
            id TEXT PRIMARY KEY,
            game TEXT NOT NULL,
            start TEXT NOT NULL,
            end TEXT NOT NULL,
            duration INTEGER NOT NULL DEFAULT 0,
            deleted INTEGER NOT NULL DEFAULT 0,
            store TEXT NOT NULL DEFAULT 'Other',
            appid TEXT NOT NULL DEFAULT '',
            payload TEXT NOT NULL
        );",
    )
}

fn read_db(path: &Path) -> Option<Vec<Session>> {
    let db = db_path(path);
    if !db.exists() {
        return None;
    }
    let conn = Connection::open(&db).ok()?;
    ensure_schema(&conn).ok()?;
    let mut stmt = conn
        .prepare("SELECT payload FROM sessions ORDER BY start, id")
        .ok()?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .ok()?
        .filter_map(|row| row.ok())
        .filter_map(|text| serde_json::from_str::<Session>(&text).ok())
        .filter_map(Session::normalize)
        .collect::<Vec<_>>();
    Some(rows)
}

fn write_db(path: &Path, records: &[Session]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fn inner(path: &Path, records: &[Session]) -> rusqlite::Result<()> {
        let mut conn = Connection::open(db_path(path))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA busy_timeout=5000;
             CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                game TEXT NOT NULL,
                start TEXT NOT NULL,
                end TEXT NOT NULL,
                duration INTEGER NOT NULL DEFAULT 0,
                deleted INTEGER NOT NULL DEFAULT 0,
                store TEXT NOT NULL DEFAULT 'Other',
                appid TEXT NOT NULL DEFAULT '',
                payload TEXT NOT NULL
            );",
        )?;
        let tx = conn.transaction()?;
        {
            // Rows removed from the list must leave the database too; an
            // INSERT OR REPLACE alone would keep a deleted row forever.
            tx.execute("DELETE FROM sessions", [])?;
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO sessions (id, game, start, end, duration, deleted, store, appid, payload)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for record in records {
                let payload = serde_json::to_string(record).unwrap_or_else(|_| "{}".into());
                stmt.execute(params![
                    record.id,
                    record.game,
                    record.start,
                    record.end,
                    record.duration,
                    record.deleted as i64,
                    store_of(record),
                    appid_of(record),
                    payload,
                ])?;
            }
        }
        tx.commit()
    }
    inner(path, records).map_err(|err| std::io::Error::other(err.to_string()))
}

fn load_data(path: &Path) -> Vec<Session> {
    let db = db_path(path);
    if db.exists() {
        let json_newer = match (
            fs::metadata(path).and_then(|meta| meta.modified()),
            fs::metadata(&db).and_then(|meta| meta.modified()),
        ) {
            (Ok(json_time), Ok(db_time)) => json_time > db_time,
            _ => false,
        };
        if json_newer {
            let (sessions, readable) = SessionStore::read_file(path);
            if readable {
                let _ = write_db(path, &sessions);
                return sessions;
            }
            if let Some(rows) = read_db(path) {
                log::warn!("newer JSON snapshot unreadable; keeping SQLite history");
                return rows;
            }
            return sessions;
        }
        if let Some(rows) = read_db(path) {
            return rows;
        }
        log::warn!("sessions database unreadable; falling back to JSON snapshot");
    }
    let (sessions, readable) = SessionStore::read_file(path);
    if path.exists() && readable {
        let _ = write_db(path, &sessions);
    }
    sessions
}

#[derive(Debug)]
pub struct SessionStore {
    path: PathBuf,
    data: Mutex<Vec<Session>>,
    conflicts: Mutex<Vec<Conflict>>,
}

impl SessionStore {
    pub fn load(path: PathBuf) -> Self {
        let data = load_data(&path);
        Self {
            path,
            data: Mutex::new(data),
            conflicts: Mutex::new(Vec::new()),
        }
    }

    /// Returns the sessions and whether the JSON snapshot was readable. A
    /// corrupt newer snapshot must not erase a healthy SQLite database.
    fn read_file(path: &Path) -> (Vec<Session>, bool) {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(_) => return (Vec::new(), false),
        };
        let value: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(_) => {
                let backup = path.with_file_name(format!(
                    "sessions.corrupt-{}.json",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0)
                ));
                let _ = fs::copy(path, &backup);
                return (Vec::new(), false);
            }
        };
        let items = if let Some(list) = value.as_array() {
            list.clone()
        } else if let Some(list) = value.get("sessions").and_then(Value::as_array) {
            list.clone()
        } else {
            return (Vec::new(), false);
        };
        let total = items.len();
        let sessions = items
            .into_iter()
            .filter_map(|item| serde_json::from_value::<Session>(item).ok())
            .filter_map(Session::normalize)
            .collect::<Vec<_>>();
        if sessions.len() < total {
            let backup = path.with_file_name(format!("sessions.invalid-{}.json", now_timestamp()));
            let _ = fs::copy(path, &backup);
            log::warn!(
                "{} unreadable session(s) in {}; backup kept at {}",
                total - sessions.len(),
                path.display(),
                backup.display()
            );
        }
        (sessions, true)
    }

    pub fn reload(&self) {
        let data = load_data(&self.path);
        if let Ok(mut guard) = self.data.lock() {
            *guard = data;
        }
    }

    pub fn records(&self) -> Vec<Session> {
        self.data
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    fn save_locked(&self, guard: &mut Vec<Session>) {
        guard.sort_by(|a, b| a.start.cmp(&b.start).then(a.id.cmp(&b.id)));
        // A serialise or write failure is reported to the window by
        // `write_json`; the old file stays as it was.
        let _ = crate::config::write_json(&self.path, guard.as_slice());
        // SQLite is the primary store; the JSON file above stays as a
        // human-readable snapshot for backups, exports and other tools.
        if let Err(err) = write_db(&self.path, guard) {
            crate::shared::report_save_error(format!(
                "Session history was not saved to the database: {err}"
            ));
        }
    }

    pub fn add_session(&self, session: Session) -> Option<Session> {
        let clean = session.normalize()?;
        let mut guard = self.data.lock().ok()?;
        if let Some(existing) = guard.iter_mut().find(|record| record.id == clean.id) {
            *existing = preferred(existing, &clean);
        } else {
            guard.push(clean.clone());
        }
        self.save_locked(&mut guard);
        Some(clean)
    }

    pub fn update_session(
        &self,
        id: &str,
        game: Option<String>,
        start: Option<String>,
        end: Option<String>,
    ) -> bool {
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        for record in guard.iter_mut() {
            if record.id != id {
                continue;
            }
            let mut next = record.clone();
            if let Some(game) = game {
                next.game = game;
            }
            let mut bounds_changed = false;
            if let Some(start) = start {
                if start != next.start {
                    next.start = start;
                    bounds_changed = true;
                }
            }
            if let Some(end) = end {
                if end != next.end {
                    next.end = end;
                    bounds_changed = true;
                }
            }
            // A manual time edit replaces the recorded play segments with the
            // new full span.
            if bounds_changed {
                next.extra.remove("segments");
            }
            next.deleted = false;
            next.touch();
            if let Some(clean) = next.normalize() {
                *record = clean;
                self.save_locked(&mut guard);
                return true;
            }
            return false;
        }
        false
    }

    /// Save the optional rating and finished mark for one session.
    /// The changed timestamp is updated so GitHub sync takes this version.
    pub fn update_review(&self, id: &str, rating: Option<u8>, finished: bool) -> bool {
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        for record in guard.iter_mut() {
            if record.id != id {
                continue;
            }
            let mut next = record.clone();
            next.set_review(rating, finished);
            *record = next;
            self.save_locked(&mut guard);
            return true;
        }
        false
    }

    /// Save optional per-session counters, keeping the rating and finished
    /// mark as they are.
    pub fn update_counters(&self, id: &str, deaths: i64, bosses: i64) -> bool {
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        for record in guard.iter_mut() {
            if record.id != id {
                continue;
            }
            let mut next = record.clone();
            next.set_counters(deaths, bosses);
            *record = next;
            self.save_locked(&mut guard);
            return true;
        }
        false
    }

    /// Rename the game on every live session with the chosen name. The match
    /// is exact unless `case_insensitive` is set. Each changed record keeps
    /// its id and extra fields, gets a newer `updated` time for sync, and the
    /// store is saved once. Returns the changed session ids.
    pub fn rename_game(&self, from: &str, to: &str, case_insensitive: bool) -> Vec<String> {
        let from = from.trim();
        let to = to.trim();
        if from.is_empty() || to.is_empty() {
            return Vec::new();
        }
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return Vec::new(),
        };
        let mut changed = Vec::new();
        for record in guard.iter_mut() {
            if record.deleted || record.game == to {
                continue;
            }
            let matched = if case_insensitive {
                record.game.eq_ignore_ascii_case(from)
            } else {
                record.game == from
            };
            if !matched {
                continue;
            }
            let next_updated = now_timestamp().max(record.updated().saturating_add(1));
            record.game = to.to_string();
            record
                .extra
                .insert("updated".into(), Value::from(next_updated));
            changed.push(record.id.clone());
        }
        if !changed.is_empty() {
            self.save_locked(&mut guard);
        }
        changed
    }

    pub fn delete_session(&self, id: &str) -> bool {
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        for record in guard.iter_mut() {
            if record.id == id {
                record.deleted = true;
                record.touch();
                self.save_locked(&mut guard);
                return true;
            }
        }
        false
    }

    /// Undo one soft delete. The record keeps its id, sync metadata and
    /// review fields; only `deleted` clears. The change time is strictly newer
    /// than the tombstone, so a sync merge cannot put the tombstone back and
    /// the upload sends the session as live again.
    pub fn restore_session(&self, id: &str) -> bool {
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        for record in guard.iter_mut() {
            if record.id != id {
                continue;
            }
            let next_updated = now_timestamp().max(record.updated().saturating_add(1));
            record.deleted = false;
            record
                .extra
                .insert("updated".into(), Value::from(next_updated));
            self.save_locked(&mut guard);
            return true;
        }
        false
    }

    /// Remove every row for one app for good. Matches the title (ignoring
    /// case and punctuation) and the executable path saved on new sessions.
    /// Returns the ids that were removed.
    pub fn purge_app(&self, name: &str, exe_path: &str) -> Vec<String> {
        let target_name = crate::nongames::norm(name);
        let target_exe = crate::apprules::normalize_path(exe_path);
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return Vec::new(),
        };
        let mut removed = Vec::new();
        guard.retain(|record| {
            let same_name =
                !target_name.is_empty() && crate::nongames::norm(&record.game) == target_name;
            let record_exe = record
                .extra
                .get("exePath")
                .and_then(Value::as_str)
                .map(crate::apprules::normalize_path)
                .unwrap_or_default();
            let same_exe =
                !target_exe.is_empty() && !record_exe.is_empty() && record_exe == target_exe;
            if same_name || same_exe {
                removed.push(record.id.clone());
                false
            } else {
                true
            }
        });
        if !removed.is_empty() {
            self.save_locked(&mut guard);
        }
        removed
    }

    pub fn merge(&self, incoming: Vec<Session>) -> bool {
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        let mut by_id: BTreeMap<String, Session> = guard
            .iter()
            .cloned()
            .map(|record| (record.id.clone(), record))
            .collect();
        let mut changed = false;
        for raw in incoming {
            let Some(clean) = raw.normalize() else {
                continue;
            };
            let id = clean.id.clone();
            if let Some(current) = by_id.get(&id) {
                if is_conflict(current, &clean) {
                    if let Ok(mut pending) = self.conflicts.lock() {
                        if let Some(existing) = pending.iter_mut().find(|item| item.id == id) {
                            existing.local = current.clone();
                            existing.remote = clean.clone();
                        } else {
                            pending.push(Conflict {
                                id: id.clone(),
                                local: current.clone(),
                                remote: clean.clone(),
                            });
                        }
                    }
                    continue;
                }
                let winner = preferred(current, &clean);
                if !same_session(current, &winner) {
                    by_id.insert(id, winner);
                    changed = true;
                }
            } else {
                by_id.insert(id, clean);
                changed = true;
            }
        }
        if changed {
            *guard = by_id.into_values().collect();
            self.save_locked(&mut guard);
        }
        changed
    }

    pub fn conflicts(&self) -> Vec<Conflict> {
        self.conflicts
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn resolve_conflict(&self, id: &str, use_remote: bool) -> bool {
        let chosen = {
            let pending = match self.conflicts.lock() {
                Ok(guard) => guard,
                Err(_) => return false,
            };
            let Some(conflict) = pending.iter().find(|item| item.id == id) else {
                return false;
            };
            if use_remote {
                conflict.remote.clone()
            } else {
                conflict.local.clone()
            }
        };
        let Some(mut clean) = chosen.normalize() else {
            return false;
        };
        clean.touch();
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        if let Some(existing) = guard.iter_mut().find(|record| record.id == id) {
            *existing = clean;
        } else {
            guard.push(clean);
        }
        self.save_locked(&mut guard);
        drop(guard);
        if let Ok(mut pending) = self.conflicts.lock() {
            pending.retain(|item| item.id != id);
        }
        true
    }

    pub fn resolve_all_conflicts(&self, use_remote: bool) -> usize {
        let ids = self
            .conflicts()
            .into_iter()
            .map(|conflict| conflict.id)
            .collect::<Vec<_>>();
        let mut resolved = 0;
        for id in &ids {
            if self.resolve_conflict(id, use_remote) {
                resolved += 1;
            }
        }
        resolved
    }

    /// Replace every local session with a restored snapshot. Used only by
    /// backup restore, after the caller has saved a safety copy. Returns the
    /// number of restored records.
    pub fn replace_all(&self, incoming: Vec<Session>) -> Result<usize, String> {
        let mut clean = Vec::with_capacity(incoming.len());
        for raw in incoming {
            let session = raw
                .normalize()
                .ok_or_else(|| "A session in the backup has an invalid date.".to_string())?;
            clean.push(session);
        }
        let count = clean.len();
        let mut guard = self
            .data
            .lock()
            .map_err(|_| "The session store is busy. Try again.".to_string())?;
        *guard = clean;
        self.save_locked(&mut guard);
        drop(guard);
        if let Ok(mut pending) = self.conflicts.lock() {
            pending.clear();
        }
        Ok(count)
    }

    pub fn export_json(&self, path: &Path) -> std::io::Result<()> {
        let text =
            serde_json::to_string_pretty(&self.records()).unwrap_or_else(|_| "[]".into()) + "\n";
        write_atomic(path, &text)
    }

    pub fn export_csv(&self, path: &Path) -> std::io::Result<()> {
        let mut out = String::from("id,game,start,end,duration_seconds,deleted,store\n");
        for record in self.records() {
            let store = record
                .extra
                .get("store")
                .and_then(Value::as_str)
                .unwrap_or("Other");
            out.push_str(&format!(
                "{},{},{},{},{},{},{}\n",
                csv_escape(&record.id),
                csv_escape(&record.game),
                csv_escape(&record.start),
                csv_escape(&record.end),
                record.duration,
                record.deleted,
                csv_escape(store),
            ));
        }
        write_atomic(path, &out)
    }

    pub fn import_json(&self, path: &Path) -> Result<ImportResult, String> {
        let text = fs::read_to_string(path).map_err(|err| err.to_string())?;
        let value: Value = serde_json::from_str(&text).map_err(|err| err.to_string())?;
        let items = if let Some(items) = value.as_array() {
            items.clone()
        } else if let Some(items) = value.get("sessions").and_then(Value::as_array) {
            items.clone()
        } else {
            return Err("expected a JSON array or {\"sessions\": [...]}".into());
        };
        let mut result = ImportResult {
            total: items.len(),
            ..ImportResult::default()
        };
        let existing_ids = self
            .records()
            .into_iter()
            .map(|record| record.id)
            .collect::<HashSet<_>>();
        let mut seen_ids = HashSet::new();
        let mut sessions = Vec::new();
        for item in items {
            let Ok(raw) = serde_json::from_value::<Session>(item) else {
                result.invalid += 1;
                continue;
            };
            let Some(session) = raw.normalize() else {
                result.invalid += 1;
                continue;
            };
            if existing_ids.contains(&session.id) || !seen_ids.insert(session.id.clone()) {
                result.duplicates += 1;
                continue;
            }
            sessions.push(session);
        }
        result.imported = sessions.len();
        if result.imported > 0 {
            self.merge(sessions);
        }
        if result.skipped() > 0 {
            log::warn!(
                "imported {} of {} session(s); skipped {} ({})",
                result.imported,
                result.total,
                result.skipped(),
                result.reason_text()
            );
        }
        Ok(result)
    }
}

/// Counts from one JSON import. Invalid records and duplicate ids are not
/// imported and are reported to the user.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportResult {
    pub total: usize,
    pub imported: usize,
    pub invalid: usize,
    pub duplicates: usize,
}

impl ImportResult {
    pub fn skipped(&self) -> usize {
        self.invalid + self.duplicates
    }

    fn reason_text(&self) -> String {
        let mut reasons = Vec::new();
        if self.invalid > 0 {
            reasons.push(format!(
                "{} invalid record{}",
                self.invalid,
                if self.invalid == 1 { "" } else { "s" }
            ));
        }
        if self.duplicates > 0 {
            reasons.push(format!(
                "{} duplicate id{}",
                self.duplicates,
                if self.duplicates == 1 { "" } else { "s" }
            ));
        }
        reasons.join(", ")
    }

    pub fn summary(&self, source: &str) -> String {
        let sessions = if self.imported == 1 {
            "session"
        } else {
            "sessions"
        };
        let skipped = self.skipped();
        if skipped == 0 {
            return format!(
                "Imported {} {sessions} from {source}. No entries were skipped.",
                self.imported
            );
        }
        let entries = if skipped == 1 { "entry" } else { "entries" };
        format!(
            "Imported {} {sessions} from {source}. Skipped {skipped} {entries}: {}.",
            self.imported,
            self.reason_text()
        )
    }
}

fn csv_escape(value: &str) -> String {
    let trimmed = value.trim_start();
    let guarded = if trimmed.starts_with(['=', '+', '-', '@']) {
        let prefix = &value[..value.len() - trimmed.len()];
        format!("{prefix}'{trimmed}")
    } else {
        value.to_string()
    };
    format!("\"{}\"", guarded.replace('"', "\"\""))
}

fn atomic_temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    path.with_file_name(format!("{name}.{}.tmp", Uuid::new_v4().simple()))
}

pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // A unique temp name keeps two devices from writing the same temp file
    // in a shared sync folder.
    let tmp = atomic_temp_path(path);
    let result = (|| {
        {
            let mut handle = fs::File::create(&tmp)?;
            handle.write_all(text.as_bytes())?;
            handle.flush()?;
            handle.sync_all()?;
        }
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path() -> PathBuf {
        std::env::temp_dir().join(format!("gh-store-{}.json", Uuid::new_v4()))
    }

    #[test]
    fn atomic_temp_names_are_unique() {
        let path = temp_path();
        let first = atomic_temp_path(&path);
        let second = atomic_temp_path(&path);
        assert_ne!(first, second);
        assert!(first.to_string_lossy().ends_with(".tmp"));
        assert!(first
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("gh-store-"));
    }

    #[test]
    fn merge_preserves_remote_edits_and_tombstones() {
        let path = temp_path();
        let store = SessionStore::load(path.clone());
        let base = Session {
            id: "test-session".into(),
            game: "Old Name".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        };
        store.add_session(base.clone());
        let mut renamed = base.clone();
        renamed.game = "New Name".into();
        renamed
            .extra
            .insert("updated".into(), serde_json::json!(now_timestamp() + 10));
        assert!(store.merge(vec![renamed]));
        assert_eq!(store.records()[0].game, "New Name");
        let mut tombstone = base.clone();
        tombstone.deleted = true;
        tombstone
            .extra
            .insert("updated".into(), serde_json::json!(now_timestamp() + 20));
        assert!(store.merge(vec![tombstone]));
        assert!(store.records()[0].deleted);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn newer_edit_can_trim_and_restore() {
        let path = temp_path();
        let store = SessionStore::load(path.clone());
        let mut base = Session {
            id: "edit-session".into(),
            game: "Game".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        };
        base.extra.insert("updated".into(), serde_json::json!(100));
        assert!(store.merge(vec![base.clone()]));

        let mut trimmed = base.clone();
        trimmed.end = "2026-01-01T00:30:00Z".into();
        trimmed
            .extra
            .insert("updated".into(), serde_json::json!(200));
        assert!(store.merge(vec![trimmed]));
        let record = store.records()[0].clone();
        assert_eq!(record.end, "2026-01-01T00:30:00Z");
        assert_eq!(record.duration, 1800);

        let mut tombstone = base.clone();
        tombstone.deleted = true;
        tombstone
            .extra
            .insert("updated".into(), serde_json::json!(300));
        assert!(store.merge(vec![tombstone]));
        assert!(store.records()[0].deleted);

        let mut restored = base.clone();
        restored.game = "Restored".into();
        restored
            .extra
            .insert("updated".into(), serde_json::json!(400));
        assert!(store.merge(vec![restored]));
        let record = store.records()[0].clone();
        assert!(!record.deleted);
        assert_eq!(record.game, "Restored");

        let _ = fs::remove_file(path);
    }

    #[test]
    fn export_and_import_round_trip() {
        let dir = std::env::temp_dir().join(format!("gh-export-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let store = SessionStore::load(dir.join("sessions.json"));
        store.add_session(Session {
            id: "s1".into(),
            game: "Game, \"One\"".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        });
        let json = dir.join("export.json");
        store.export_json(&json).expect("json export");
        let csv = dir.join("export.csv");
        store.export_csv(&csv).expect("csv export");
        let csv_text = fs::read_to_string(&csv).expect("csv text");
        assert!(csv_text.contains("\"Game, \"\"One\"\"\""));
        let other = SessionStore::load(dir.join("other.json"));
        let result = other.import_json(&json).expect("import");
        assert_eq!(
            result,
            ImportResult {
                total: 1,
                imported: 1,
                invalid: 0,
                duplicates: 0
            }
        );
        assert_eq!(
            result.summary("export.json"),
            "Imported 1 session from export.json. No entries were skipped."
        );
        assert_eq!(other.records().len(), 1);
        assert_eq!(other.records()[0].game, "Game, \"One\"");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn import_counts_invalid_and_duplicate_entries() {
        let dir = std::env::temp_dir().join(format!("gh-import-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let store = SessionStore::load(dir.join("sessions.json"));
        let path = dir.join("import.json");
        let entries = serde_json::json!([
            {
                "id": "good-1",
                "game": "Good One",
                "start": "2026-01-01T00:00:00Z",
                "end": "2026-01-01T01:00:00Z"
            },
            {
                "id": "good-1",
                "game": "Repeated One",
                "start": "2026-01-01T02:00:00Z",
                "end": "2026-01-01T03:00:00Z"
            },
            {
                "id": "bad-date",
                "game": "Bad Date",
                "start": "not-a-date",
                "end": "2026-01-01T01:00:00Z"
            },
            {
                "id": "bad-shape",
                "game": 42,
                "start": "2026-01-01T00:00:00Z",
                "end": "2026-01-01T01:00:00Z"
            },
            {
                "id": "good-2",
                "game": "Good Two",
                "start": "2026-01-02T00:00:00Z",
                "end": "2026-01-02T01:00:00Z"
            }
        ]);
        fs::write(&path, serde_json::to_string(&entries).unwrap()).expect("write import");
        let result = store.import_json(&path).expect("import");
        assert_eq!(result.total, 5);
        assert_eq!(result.imported, 2);
        assert_eq!(result.invalid, 2);
        assert_eq!(result.duplicates, 1);
        assert_eq!(result.skipped(), 3);
        assert_eq!(result.summary("backup.json"), "Imported 2 sessions from backup.json. Skipped 3 entries: 2 invalid records, 1 duplicate id.");
        assert_eq!(store.records().len(), 2);
        assert_eq!(store.records()[0].game, "Good One");

        // The same file again has no new sessions: all valid ids are duplicates.
        let again = store.import_json(&path).expect("second import");
        assert_eq!(again.imported, 0);
        assert_eq!(again.invalid, 2);
        assert_eq!(again.duplicates, 3);
        assert_eq!(again.skipped(), 5);
        assert_eq!(store.records().len(), 2);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn csv_escape_guards_formula_prefixes_and_keeps_normal_values() {
        assert_eq!(csv_escape("Hades"), "\"Hades\"");
        assert_eq!(csv_escape("Game, \"One\""), "\"Game, \"\"One\"\"\"");
        assert_eq!(csv_escape("  Plain"), "\"  Plain\"");
        assert_eq!(csv_escape("=1+1"), "\"'=1+1\"");
        assert_eq!(csv_escape("+SUM(A1)"), "\"'+SUM(A1)\"");
        assert_eq!(csv_escape("-2"), "\"'-2\"");
        assert_eq!(csv_escape("@cmd"), "\"'@cmd\"");
        assert_eq!(
            csv_escape("  =HYPERLINK(\"x\")"),
            "\"  '=HYPERLINK(\"\"x\"\")\""
        );
    }

    #[test]
    fn csv_export_guards_game_and_store_formula_cells() {
        let dir = std::env::temp_dir().join(format!("gh-csv-guard-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let store = SessionStore::load(dir.join("sessions.json"));
        let mut extra = Map::new();
        extra.insert("store".into(), serde_json::json!("@SUM(1,2)"));
        store.add_session(Session {
            id: "guarded".into(),
            game: "=cmd|' /C calc'!A0".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra,
        });
        let csv = dir.join("export.csv");
        store.export_csv(&csv).expect("csv export");
        let text = fs::read_to_string(&csv).expect("csv text");
        assert!(text.contains("\"'=cmd|' /C calc'!A0\""));
        assert!(text.contains("\"'@SUM(1,2)\""));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn segmented_session_keeps_duration_and_segments() {
        let mut extra = Map::new();
        extra.insert(
            "segments".into(),
            serde_json::json!([
                {"start": "2026-01-01T00:00:00Z", "end": "2026-01-01T00:00:10Z"},
                {"start": "2026-01-01T00:00:30Z", "end": "2026-01-01T00:00:40Z"}
            ]),
        );
        let session = Session {
            id: "seg1".into(),
            game: "Game".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T00:00:40Z".into(),
            duration: 40,
            deleted: false,
            extra,
        }
        .normalize()
        .expect("session");
        assert_eq!(session.duration, 20, "the pause gap is not counted");
        assert_eq!(session.start, "2026-01-01T00:00:00Z");
        assert_eq!(session.end, "2026-01-01T00:00:40Z");
        assert_eq!(session.segment_spans().map(|spans| spans.len()), Some(2));
    }

    #[test]
    fn freebuff_sessions_are_tombstoned() {
        let session = Session {
            id: "fb1".into(),
            game: "Freebuff".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        }
        .normalize()
        .expect("session");
        assert!(session.deleted);
    }

    #[test]
    fn corrupt_newer_json_keeps_healthy_sqlite_history() {
        let dir = std::env::temp_dir().join(format!("gh-corrupt-newer-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("sessions.json");
        let store = SessionStore::load(path.clone());
        store.add_session(Session {
            id: "kept".into(),
            game: "Kept Game".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        });
        std::thread::sleep(std::time::Duration::from_millis(25));
        fs::write(&path, "{not valid json").expect("write corrupt newer json");
        let reloaded = SessionStore::load(path.clone());
        let records = reloaded.records();
        assert_eq!(
            records.len(),
            1,
            "SQLite history must survive a corrupt newer JSON file"
        );
        assert_eq!(records[0].game, "Kept Game");
        let corrupt_backup = fs::read_dir(&dir)
            .expect("read temp dir")
            .flatten()
            .any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("sessions.corrupt-")
            });
        assert!(corrupt_backup, "the corrupt JSON file is kept as a backup");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn sqlite_persists_and_migrates_legacy_json() {
        let dir = std::env::temp_dir().join(format!("gh-sqlite-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("sessions.json");
        fs::write(
            &path,
            r#"[{"id":"legacy1","game":"Legacy Game","start":"2026-01-01T00:00:00Z","end":"2026-01-01T01:00:00Z","duration":3600,"store":"Steam","appid":"730"}]"#,
        )
        .expect("legacy json");
        let store = SessionStore::load(path.clone());
        assert_eq!(store.records().len(), 1);
        assert_eq!(store.records()[0].game, "Legacy Game");
        assert!(db_path(&path).exists(), "database should be created");
        store.add_session(Session {
            id: "new1".into(),
            game: "New Game".into(),
            start: "2026-01-02T00:00:00Z".into(),
            end: "2026-01-02T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        });
        let reloaded = SessionStore::load(path.clone());
        let records = reloaded.records();
        let games = records
            .iter()
            .map(|record| record.game.as_str())
            .collect::<Vec<_>>();
        assert!(games.contains(&"Legacy Game"));
        assert!(games.contains(&"New Game"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn tied_timestamps_become_conflicts_until_resolved() {
        let path = temp_path();
        let store = SessionStore::load(path.clone());
        let mut local = Session {
            id: "c1".into(),
            game: "Mine".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        };
        local.extra.insert("updated".into(), serde_json::json!(100));
        store.add_session(local);
        let mut remote = store.records()[0].clone();
        remote.game = "Theirs".into();
        assert!(!store.merge(vec![remote]));
        assert_eq!(store.conflicts().len(), 1);
        assert_eq!(store.records()[0].game, "Mine");
        assert!(store.resolve_conflict("c1", true));
        assert!(store.conflicts().is_empty());
        assert_eq!(store.records()[0].game, "Theirs");
        let _ = fs::remove_file(db_path(&path));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn purge_app_removes_rows_from_memory_json_and_database() {
        let dir = std::env::temp_dir().join(format!("gh-purge-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("sessions.json");
        let store = SessionStore::load(path.clone());
        let mut game = Session {
            id: "keep".into(),
            game: "Elden Ring".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        };
        game.extra.insert(
            "exePath".into(),
            serde_json::json!(r"D:\Games\EldenRing.exe"),
        );
        store.add_session(game);
        store.add_session(Session {
            id: "drop1".into(),
            game: "VLC media player".into(),
            start: "2026-01-01T02:00:00Z".into(),
            end: "2026-01-01T03:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        });
        store.add_session(Session {
            id: "drop2".into(),
            game: "Some Title".into(),
            start: "2026-01-01T04:00:00Z".into(),
            end: "2026-01-01T05:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        });
        let removed = store.purge_app("VLC media player", r"C:\Program Files\VideoLAN\VLC\vlc.exe");
        assert!(removed.contains(&"drop1".to_string()));
        assert!(!removed.contains(&"keep".to_string()));
        let reloaded = SessionStore::load(path.clone());
        let ids = reloaded
            .records()
            .into_iter()
            .map(|r| r.id)
            .collect::<Vec<_>>();
        assert!(ids.contains(&"keep".to_string()));
        assert!(!ids.contains(&"drop1".to_string()));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn undo_restores_fields_and_beats_the_tombstone_in_sync() {
        let path = temp_path();
        let store = SessionStore::load(path.clone());
        let mut extra = Map::new();
        extra.insert("store".into(), serde_json::json!("Steam"));
        extra.insert("appid".into(), serde_json::json!("730"));
        extra.insert("updated".into(), serde_json::json!(100));
        extra.insert("rating".into(), serde_json::json!(4));
        extra.insert("finished".into(), serde_json::json!(true));
        extra.insert("remoteId".into(), serde_json::json!("abc-123"));
        let base = Session {
            id: "undo1".into(),
            game: "Hades II".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra,
        };
        store.add_session(base.clone());
        assert!(store.delete_session("undo1"));
        let tombstone = store.records()[0].clone();
        assert!(tombstone.deleted);

        assert!(store.restore_session("undo1"));
        let restored = store.records()[0].clone();
        assert!(!restored.deleted);
        assert_eq!(restored.id, "undo1");
        assert_eq!(restored.game, "Hades II");
        assert_eq!(restored.extra.get("rating"), Some(&serde_json::json!(4)));
        assert_eq!(
            restored.extra.get("finished"),
            Some(&serde_json::json!(true))
        );
        assert_eq!(
            restored.extra.get("remoteId"),
            Some(&serde_json::json!("abc-123"))
        );
        assert_eq!(
            restored.extra.get("store"),
            Some(&serde_json::json!("Steam"))
        );
        let tombstone_updated = tombstone
            .extra
            .get("updated")
            .and_then(Value::as_i64)
            .expect("tombstone updated");
        let restored_updated = restored
            .extra
            .get("updated")
            .and_then(Value::as_i64)
            .expect("restored updated");
        assert!(restored_updated > tombstone_updated);

        // The old tombstone from another device does not delete it again.
        assert!(!store.merge(vec![tombstone.clone()]));
        assert!(!store.records()[0].deleted);
        // A truly newer delete from another device still wins.
        let mut newer_tombstone = tombstone;
        newer_tombstone
            .extra
            .insert("updated".into(), Value::from(restored_updated + 10));
        assert!(store.merge(vec![newer_tombstone]));
        assert!(store.records()[0].deleted);

        assert!(!store.restore_session("missing"));
        let _ = fs::remove_file(db_path(&path));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn rename_game_changes_exact_matches_and_keeps_sync_metadata() {
        let dir = std::env::temp_dir().join(format!("gh-rename-exact-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let store = SessionStore::load(dir.join("sessions.json"));
        let make = |id: &str, game: &str| {
            let mut extra = Map::new();
            extra.insert("store".into(), serde_json::json!("Steam"));
            extra.insert("rating".into(), serde_json::json!(4));
            extra.insert("remoteId".into(), serde_json::json!("remote-1"));
            extra.insert("updated".into(), serde_json::json!(100));
            Session {
                id: id.into(),
                game: game.into(),
                start: "2026-01-01T00:00:00Z".into(),
                end: "2026-01-01T01:00:00Z".into(),
                duration: 3600,
                deleted: false,
                extra,
            }
        };
        store.add_session(make("a", "Hades II"));
        store.add_session(make("b", "hades ii"));
        store.add_session(make("c", "Celeste"));
        store.add_session(make("d", "Hades II"));
        assert!(store.delete_session("d"));

        let changed = store.rename_game("Hades II", "Hades", false);
        assert_eq!(changed, vec!["a".to_string()]);
        let records = store.records();
        let a = records.iter().find(|r| r.id == "a").expect("a");
        assert_eq!(a.game, "Hades");
        assert_eq!(a.extra.get("store"), Some(&serde_json::json!("Steam")));
        assert_eq!(a.extra.get("rating"), Some(&serde_json::json!(4)));
        assert_eq!(
            a.extra.get("remoteId"),
            Some(&serde_json::json!("remote-1"))
        );
        assert!(a.updated() > 100, "updated time rises for sync");
        assert_eq!(
            records.iter().find(|r| r.id == "b").expect("b").game,
            "hades ii",
            "exact rename leaves a different case alone"
        );
        assert_eq!(
            records.iter().find(|r| r.id == "c").expect("c").game,
            "Celeste"
        );
        let d = records.iter().find(|r| r.id == "d").expect("d");
        assert!(d.deleted);
        assert_eq!(d.game, "Hades II", "a deleted row is left alone");

        let again = store.rename_game("Hades", "Hades", false);
        assert!(again.is_empty(), "same name is a no-op");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rename_game_can_ignore_case_and_save_once() {
        let dir = std::env::temp_dir().join(format!("gh-rename-ci-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("sessions.json");
        let store = SessionStore::load(path.clone());
        let make = |id: &str, game: &str| Session {
            id: id.into(),
            game: game.into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        };
        store.add_session(make("a", "HADES II"));
        store.add_session(make("b", "hades ii"));
        store.add_session(make("c", "Hades II"));
        store.add_session(make("d", "Celeste"));

        let changed = store.rename_game("hades ii", "Hades II", true);
        assert_eq!(changed, vec!["a".to_string(), "b".to_string()]);
        let reloaded = SessionStore::load(path);
        let records = reloaded.records();
        assert_eq!(records.len(), 4);
        for id in ["a", "b", "c"] {
            assert_eq!(
                records.iter().find(|r| r.id == id).expect(id).game,
                "Hades II"
            );
        }
        assert_eq!(
            records.iter().find(|r| r.id == "d").expect("d").game,
            "Celeste"
        );
        assert!(store.rename_game("", "Hades", true).is_empty());
        assert!(store.rename_game("Hades", "  ", true).is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn reload_reads_external_writes() {
        let path = temp_path();
        let store = SessionStore::load(path.clone());
        let writer = SessionStore::load(path.clone());
        writer.add_session(Session {
            game: "External game".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            ..Session::default()
        });
        assert!(store.records().is_empty());
        store.reload();
        assert_eq!(store.records().len(), 1);
        assert_eq!(store.records()[0].game, "External game");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn retired_entry_key_is_stripped_on_save_without_losing_sessions() {
        let dir = std::env::temp_dir().join(format!("gh-retired-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("sessions.json");
        let legacy_key = ["mo", "ods"].join("");
        let mut legacy_extra = Map::new();
        legacy_extra.insert("rating".into(), serde_json::json!(4));
        legacy_extra.insert("finished".into(), serde_json::json!(true));
        legacy_extra.insert(legacy_key.clone(), serde_json::json!(["cozy"]));
        let legacy = serde_json::json!({
            "sessions": [Session {
                id: "old1".into(),
                game: "Old Game".into(),
                start: "2026-01-01T00:00:00Z".into(),
                end: "2026-01-01T01:00:00Z".into(),
                duration: 3600,
                deleted: false,
                extra: legacy_extra,
            }]
        });
        fs::write(&path, legacy.to_string()).expect("legacy file");
        let store = SessionStore::load(path.clone());
        assert_eq!(store.records().len(), 1, "old sessions are kept");
        assert_eq!(store.records()[0].rating(), Some(4));
        assert!(store.records()[0].is_finished());
        assert!(
            !store.records()[0].extra.contains_key(&legacy_key),
            "loaded record drops the retired key"
        );

        store.add_session(Session {
            id: "new1".into(),
            game: "New Game".into(),
            start: "2026-01-02T00:00:00Z".into(),
            end: "2026-01-02T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        });
        let saved: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("saved json")).expect("json");
        let items = saved.as_array().expect("sessions array");
        assert_eq!(items.len(), 2, "writing keeps every session");
        for item in items {
            assert!(item.get(&legacy_key).is_none(), "saved rows drop the key");
        }
        let reloaded = SessionStore::load(path.clone());
        assert_eq!(reloaded.records().len(), 2);
        let _ = fs::remove_dir_all(dir);
    }
}
