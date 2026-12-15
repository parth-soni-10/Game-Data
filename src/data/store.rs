use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::Connection;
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
        self.start = format_iso(start);
        self.end = format_iso(end);
        self.duration = (end - start).num_seconds().max(0);
        // Freebuff is a desktop tool, not a game: never keep its sessions.
        if self.game.to_lowercase().contains("freebuff") {
            self.deleted = true;
        }
        Some(self)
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
    let current_ts = parse_iso(&current.end).map(|d| d.timestamp()).unwrap_or(0);
    let incoming_ts = parse_iso(&incoming.end).map(|d| d.timestamp()).unwrap_or(0);
    if incoming_ts >= current_ts {
        incoming.clone()
    } else {
        current.clone()
    }
}

pub(crate) fn canonical(records: &[Session]) -> Option<String> {
    let mut normalized = records
        .iter()
        .cloned()
        .filter_map(Session::normalize)
        .collect::<Vec<_>>();
    normalized.sort_by(|a, b| a.id.cmp(&b.id));
    serde_json::to_string(&normalized).ok()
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

/// One field of a stored session, described once. The table, the insert and
/// the CSV export read this list, so a new field is added in one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionField {
    Id,
    Game,
    Start,
    End,
    Duration,
    Deleted,
    Store,
    Appid,
}

impl SessionField {
    pub const ALL: [Self; 8] = [
        Self::Id,
        Self::Game,
        Self::Start,
        Self::End,
        Self::Duration,
        Self::Deleted,
        Self::Store,
        Self::Appid,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Game => "game",
            Self::Start => "start",
            Self::End => "end",
            Self::Duration => "duration",
            Self::Deleted => "deleted",
            Self::Store => "store",
            Self::Appid => "appid",
        }
    }

    fn sql(self) -> &'static str {
        match self {
            Self::Id => "TEXT PRIMARY KEY",
            Self::Game => "TEXT NOT NULL",
            Self::Start => "TEXT NOT NULL",
            Self::End => "TEXT NOT NULL",
            Self::Duration => "INTEGER NOT NULL DEFAULT 0",
            Self::Deleted => "INTEGER NOT NULL DEFAULT 0",
            Self::Store => "TEXT NOT NULL DEFAULT 'Other'",
            Self::Appid => "TEXT NOT NULL DEFAULT ''",
        }
    }

    fn csv(self) -> Option<&'static str> {
        match self {
            Self::Id => Some("id"),
            Self::Game => Some("game"),
            Self::Start => Some("start"),
            Self::End => Some("end"),
            Self::Duration => Some("duration_seconds"),
            Self::Deleted => Some("deleted"),
            Self::Store => Some("store"),
            Self::Appid => None,
        }
    }

    fn quoted(self) -> bool {
        !matches!(self, Self::Duration | Self::Deleted)
    }

    fn value(self, session: &Session) -> String {
        match self {
            Self::Id => session.id.clone(),
            Self::Game => session.game.clone(),
            Self::Start => session.start.clone(),
            Self::End => session.end.clone(),
            Self::Duration => session.duration.to_string(),
            Self::Deleted => session.deleted.to_string(),
            Self::Store => store_of(session),
            Self::Appid => appid_of(session),
        }
    }
}

fn schema() -> String {
    let mut text = String::from("CREATE TABLE IF NOT EXISTS sessions (");
    for field in SessionField::ALL {
        text.push_str(&format!("\n            {} {},", field.name(), field.sql()));
    }
    text.push_str("\n            payload TEXT NOT NULL\n        );");
    text
}

fn ensure_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(&schema())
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
    let mut sessions = Vec::new();
    let mut bad_rows = 0;
    let mut bad_dates = 0;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0)).ok()?;
    for row in rows.flatten() {
        match serde_json::from_str::<Session>(&row) {
            Ok(session) => match session.normalize() {
                Some(session) => sessions.push(session),
                None => bad_dates += 1,
            },
            Err(_) => bad_rows += 1,
        }
    }
    report_dropped("sessions.db", bad_rows, 0, bad_dates);
    Some(sessions)
}

fn write_db(path: &Path, records: &[Session]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fn inner(path: &Path, records: &[Session]) -> rusqlite::Result<()> {
        let mut conn = Connection::open(db_path(path))?;
        conn.execute_batch(&format!(
            "PRAGMA journal_mode=WAL;
             PRAGMA busy_timeout=5000;
             {}",
            schema()
        ))?;
        let tx = conn.transaction()?;
        {
            let names = SessionField::ALL
                .iter()
                .map(|field| field.name())
                .collect::<Vec<_>>()
                .join(", ");
            let placeholders = (1..=SessionField::ALL.len() + 1)
                .map(|index| format!("?{index}"))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!(
                "INSERT OR REPLACE INTO sessions ({names}, payload) VALUES ({placeholders})"
            );
            let mut stmt = tx.prepare(&sql)?;
            for record in records {
                let mut values = SessionField::ALL
                    .iter()
                    .map(|field| field.value(record))
                    .collect::<Vec<_>>();
                values.push(serde_json::to_string(record).unwrap_or_else(|_| "{}".into()));
                stmt.execute(rusqlite::params_from_iter(values))?;
            }
        }
        tx.commit()
    }
    inner(path, records).map_err(|err| std::io::Error::other(err.to_string()))
}

/// The sessions read from one JSON value, and the items dropped on the way.
/// `bad_json` is an item that is not a session object; `bad_dates` is a
/// session whose dates cannot be read. `bad_rows` belongs to the database.
pub(crate) struct ParsedSessions {
    pub sessions: Vec<Session>,
    pub bad_json: usize,
    pub bad_dates: usize,
}

/// Read a JSON value that holds a session list. A value with no list gives None.
pub(crate) fn parse_sessions(value: &Value) -> Option<ParsedSessions> {
    let items = if let Some(items) = value.as_array() {
        items
    } else {
        value.get("sessions").and_then(Value::as_array)?
    };
    let mut sessions = Vec::new();
    let mut bad_json = 0;
    let mut bad_dates = 0;
    for item in items {
        match serde_json::from_value::<Session>(item.clone()) {
            Ok(session) => match session.normalize() {
                Some(session) => sessions.push(session),
                None => bad_dates += 1,
            },
            Err(_) => bad_json += 1,
        }
    }
    Some(ParsedSessions {
        sessions,
        bad_json,
        bad_dates,
    })
}

/// Say what was dropped, once in the log and once in the window.
pub(crate) fn report_dropped(source: &str, bad_rows: usize, bad_json: usize, bad_dates: usize) {
    if bad_rows + bad_json + bad_dates == 0 {
        return;
    }
    let message = format!(
        "Skipped {bad_rows} bad row(s), {bad_json} bad JSON item(s) and {bad_dates} unreadable date(s) in {source}."
    );
    log::warn!("{message}");
    crate::shared::report_notice(message);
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
            let sessions = SessionStore::read_file(path);
            let _ = write_db(path, &sessions);
            return sessions;
        }
        if let Some(rows) = read_db(path) {
            return rows;
        }
        log::warn!("sessions database unreadable; falling back to JSON snapshot");
    }
    let sessions = SessionStore::read_file(path);
    if path.exists() {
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

    fn read_file(path: &Path) -> Vec<Session> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(_) => return Vec::new(),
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
                let _ = fs::copy(path, backup);
                return Vec::new();
            }
        };
        let Some(parsed) = parse_sessions(&value) else {
            return Vec::new();
        };
        if parsed.bad_json + parsed.bad_dates > 0 {
            let backup = path.with_file_name(format!("sessions.invalid-{}.json", now_timestamp()));
            let _ = fs::copy(path, &backup);
        }
        report_dropped("sessions.json", 0, parsed.bad_json, parsed.bad_dates);
        parsed.sessions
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

    /// Save the whole list and say whether every copy reached the disk. The
    /// JSON write reports its own failure to the window; the database error is
    /// reported here, because it has no other channel.
    fn save_locked(&self, guard: &mut Vec<Session>) -> Result<(), String> {
        guard.sort_by(|a, b| a.start.cmp(&b.start).then(a.id.cmp(&b.id)));
        let mut error = None;
        if let Err(err) = crate::config::write_json(&self.path, guard.as_slice()) {
            error = Some(format!("Session history was not saved: {err}"));
        }
        // SQLite is the primary store; the JSON file above stays as a
        // human-readable snapshot for backups, exports and other tools.
        if let Err(err) = write_db(&self.path, guard) {
            let message = format!("Session history was not saved to the database: {err}");
            crate::shared::report_save_error(&message);
            error.get_or_insert(message);
        }
        match error {
            Some(message) => Err(message),
            None => Ok(()),
        }
    }

    /// Add one session and return the saved copy. An error means the session
    /// is not on disk, so the app must not say it was tracked.
    pub fn add_session(&self, session: Session) -> Result<Session, String> {
        let clean = session
            .normalize()
            .ok_or_else(|| "the session dates are unreadable".to_string())?;
        let mut guard = self
            .data
            .lock()
            .map_err(|_| "the session store is busy".to_string())?;
        if let Some(existing) = guard.iter_mut().find(|record| record.id == clean.id) {
            *existing = preferred(existing, &clean);
        } else {
            guard.push(clean.clone());
        }
        self.save_locked(&mut guard)?;
        Ok(clean)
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
            if let Some(start) = start {
                next.start = start;
            }
            if let Some(end) = end {
                next.end = end;
            }
            next.deleted = false;
            next.touch();
            if let Some(clean) = next.normalize() {
                *record = clean;
                let _ = self.save_locked(&mut guard);
                return true;
            }
            return false;
        }
        false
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
                let _ = self.save_locked(&mut guard);
                return true;
            }
        }
        false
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
            let _ = self.save_locked(&mut guard);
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
        let _ = self.save_locked(&mut guard);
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

    pub fn export_json(&self, path: &Path) -> std::io::Result<()> {
        let text =
            serde_json::to_string_pretty(&self.records()).unwrap_or_else(|_| "[]".into()) + "\n";
        write_atomic(path, &text)
    }

    pub fn export_csv(&self, path: &Path) -> std::io::Result<()> {
        let fields = SessionField::ALL
            .iter()
            .filter(|field| field.csv().is_some())
            .collect::<Vec<_>>();
        let mut out = fields
            .iter()
            .map(|field| field.csv().unwrap_or_default())
            .collect::<Vec<_>>()
            .join(",");
        out.push('\n');
        for record in self.records() {
            let row = fields
                .iter()
                .map(|field| {
                    let value = field.value(&record);
                    if field.quoted() {
                        csv_escape(&value)
                    } else {
                        value
                    }
                })
                .collect::<Vec<_>>()
                .join(",");
            out.push_str(&row);
            out.push('\n');
        }
        write_atomic(path, &out)
    }

    pub fn import_json(&self, path: &Path) -> Result<usize, String> {
        let text = fs::read_to_string(path).map_err(|err| err.to_string())?;
        let value: Value = serde_json::from_str(&text).map_err(|err| err.to_string())?;
        let parsed = parse_sessions(&value)
            .ok_or_else(|| "expected a JSON array or {\"sessions\": [...]}".to_string())?;
        let imported = parsed.sessions.len();
        self.merge(parsed.sessions);
        report_dropped("the import file", 0, parsed.bad_json, parsed.bad_dates);
        Ok(imported)
    }
}

fn csv_escape(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_file_name(format!(
        "{}.tmp",
        path.file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".into())
    ));
    {
        let mut handle = fs::File::create(&tmp)?;
        handle.write_all(text.as_bytes())?;
        handle.flush()?;
        handle.sync_all()?;
    }
    fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    fn temp_path() -> PathBuf {
        std::env::temp_dir().join(format!("gh-store-{}.json", Uuid::new_v4()))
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
        store.add_session(base.clone()).expect("save");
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
        store
            .add_session(Session {
                id: "s1".into(),
                game: "Game, \"One\"".into(),
                start: "2026-01-01T00:00:00Z".into(),
                end: "2026-01-01T01:00:00Z".into(),
                duration: 3600,
                deleted: false,
                extra: Map::new(),
            })
            .expect("save");
        let json = dir.join("export.json");
        store.export_json(&json).expect("json export");
        let csv = dir.join("export.csv");
        store.export_csv(&csv).expect("csv export");
        let csv_text = fs::read_to_string(&csv).expect("csv text");
        assert!(csv_text.starts_with("id,game,start,end,duration_seconds,deleted,store\n"));
        assert!(csv_text.contains("\"Game, \"\"One\"\"\""));
        let other = SessionStore::load(dir.join("other.json"));
        assert_eq!(other.import_json(&json).expect("import"), 1);
        assert_eq!(other.records().len(), 1);
        assert_eq!(other.records()[0].game, "Game, \"One\"");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_session_write_is_returned_and_shown() {
        let _guard = crate::shared::save_error_test_lock();
        let _ = crate::shared::take_save_error();
        let dir = std::env::temp_dir().join(format!("gh-save-fail-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        // A folder in place of sessions.json makes the JSON write fail.
        let path = dir.join("sessions.json");
        fs::create_dir_all(&path).expect("blocking folder");
        let store = SessionStore::load(path.clone());
        let result = store.add_session(Session {
            id: "fail1".into(),
            game: "Game".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            ..Session::default()
        });
        assert!(result.is_err(), "a failed write must not look saved");
        let message = crate::shared::take_save_error().expect("the failure must be shown");
        assert!(message.contains("sessions.json"), "{message}");
        assert!(message.contains("was not saved"), "{message}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn dropped_items_are_counted_by_kind() {
        let value = serde_json::json!([
            {
                "id": "ok",
                "game": "Game",
                "start": "2026-01-01T00:00:00Z",
                "end": "2026-01-01T01:00:00Z"
            },
            42,
            {
                "id": "bad-date",
                "game": "Game",
                "start": "not a date",
                "end": "2026-01-01T01:00:00Z"
            }
        ]);
        let parsed = parse_sessions(&value).expect("list");
        assert_eq!(parsed.sessions.len(), 1);
        assert_eq!(parsed.bad_json, 1);
        assert_eq!(parsed.bad_dates, 1);
    }

    #[test]
    fn a_bad_database_row_is_counted_and_shown() {
        let _ = crate::shared::take_notice();
        let dir = std::env::temp_dir().join(format!("gh-bad-row-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("sessions.json");
        let store = SessionStore::load(path.clone());
        store
            .add_session(Session {
                id: "good".into(),
                game: "Good".into(),
                start: "2026-01-01T00:00:00Z".into(),
                end: "2026-01-01T01:00:00Z".into(),
                ..Session::default()
            })
            .expect("save");
        let conn = Connection::open(db_path(&path)).expect("db");
        conn.execute(
            "INSERT OR REPLACE INTO sessions (id, game, start, end, duration, deleted, store, appid, payload) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                "bad",
                "Bad",
                "2026-01-01T00:00:00Z",
                "2026-01-01T01:00:00Z",
                3600,
                0,
                "Other",
                "",
                "not json"
            ],
        )
        .expect("insert bad row");
        drop(conn);
        let reloaded = SessionStore::load(path.clone());
        assert_eq!(reloaded.records().len(), 1);
        let message = crate::shared::take_notice().expect("dropped row must be shown");
        assert!(message.contains("1 bad row"), "{message}");
        assert!(message.contains("0 bad JSON item(s)"), "{message}");
        assert!(message.contains("sessions.db"), "{message}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_stored_shape_reads_back_the_same() {
        let dir = std::env::temp_dir().join(format!("gh-shape-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("sessions.json");
        let store = SessionStore::load(path.clone());
        let mut session = Session {
            id: "shape1".into(),
            game: "Shape Game".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:30:00Z".into(),
            ..Session::default()
        };
        session
            .extra
            .insert("store".into(), serde_json::json!("Steam"));
        session
            .extra
            .insert("appid".into(), serde_json::json!("730"));
        store.add_session(session).expect("save");
        let saved = store.records()[0].clone();
        let reloaded = SessionStore::load(path.clone());
        let records = reloaded.records();
        assert_eq!(records.len(), 1);
        assert_eq!(
            serde_json::to_value(&records[0]).expect("json"),
            serde_json::to_value(&saved).expect("json"),
            "the stored session must read back the same"
        );
        let _ = fs::remove_dir_all(dir);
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
        store
            .add_session(Session {
                id: "new1".into(),
                game: "New Game".into(),
                start: "2026-01-02T00:00:00Z".into(),
                end: "2026-01-02T01:00:00Z".into(),
                duration: 3600,
                deleted: false,
                extra: Map::new(),
            })
            .expect("save");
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
        store.add_session(local).expect("save");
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
    fn reload_reads_external_writes() {
        let path = temp_path();
        let store = SessionStore::load(path.clone());
        let writer = SessionStore::load(path.clone());
        writer
            .add_session(Session {
                game: "External game".into(),
                start: "2026-01-01T00:00:00Z".into(),
                end: "2026-01-01T01:00:00Z".into(),
                ..Session::default()
            })
            .expect("save");
        assert!(store.records().is_empty());
        store.reload();
        assert_eq!(store.records().len(), 1);
        assert_eq!(store.records()[0].game, "External game");
        let _ = fs::remove_file(path);
    }
}
