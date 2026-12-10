use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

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
        Some(self)
    }

    pub fn end_dt(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        parse_iso(&self.end)
    }

    pub fn start_dt(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        parse_iso(&self.start)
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

#[derive(Debug)]
pub struct SessionStore {
    path: PathBuf,
    data: Mutex<Vec<Session>>,
}

impl SessionStore {
    pub fn load(path: PathBuf) -> Self {
        let data = Self::read_file(&path);
        Self {
            path,
            data: Mutex::new(data),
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
        let items = if let Some(list) = value.as_array() {
            list.clone()
        } else if let Some(list) = value.get("sessions").and_then(Value::as_array) {
            list.clone()
        } else {
            return Vec::new();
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
        sessions
    }

    pub fn reload(&self) {
        let data = Self::read_file(&self.path);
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
        let text = serde_json::to_string_pretty(&*guard).unwrap_or_else(|_| "[]".into()) + "\n";
        let _ = write_atomic(&self.path, &text);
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
                self.save_locked(&mut guard);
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
                self.save_locked(&mut guard);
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

    pub fn import_json(&self, path: &Path) -> Result<usize, String> {
        let text = fs::read_to_string(path).map_err(|err| err.to_string())?;
        let value: Value = serde_json::from_str(&text).map_err(|err| err.to_string())?;
        let items = if let Some(items) = value.as_array() {
            items.clone()
        } else if let Some(items) = value.get("sessions").and_then(Value::as_array) {
            items.clone()
        } else {
            return Err("expected a JSON array or {\"sessions\": [...]}".into());
        };
        let total = items.len();
        let sessions = items
            .into_iter()
            .filter_map(|item| serde_json::from_value::<Session>(item).ok())
            .filter_map(Session::normalize)
            .collect::<Vec<_>>();
        let imported = sessions.len();
        self.merge(sessions);
        if imported < total {
            log::warn!("imported {imported} of {total} session(s)");
        }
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
}
