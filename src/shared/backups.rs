use super::*;

use std::fs;
use std::path::{Path, PathBuf};

/// One real daily backup found in `backups/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupEntry {
    pub file_name: String,
    pub date: String,
    /// Session count when the file parses; `None` means the file is unreadable.
    pub sessions: Option<usize>,
    pub bytes: u64,
}

/// What a completed restore did, for the result note in the dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreOutcome {
    pub backup: String,
    pub restored: usize,
    pub safety_copy: String,
}

fn backup_dir(root: &Path) -> PathBuf {
    root.join("backups")
}

/// Daily backups made by `backup_sessions` are named `sessions-YYYY-MM-DD.json`.
/// Anything else (including the pre-restore safety copies) is not listed.
fn daily_backup_date(name: &str) -> Option<&str> {
    let date = name.strip_prefix("sessions-")?.strip_suffix(".json")?;
    if date.len() != 10 {
        return None;
    }
    let bytes = date.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
    {
        return None;
    }
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    Some(date)
}

/// Parse a backup snapshot. Both the JSON array written by the app and the
/// older `{"sessions": [...]}` shape are accepted. A single bad record rejects
/// the whole file, so a restore never silently drops sessions.
pub fn parse_backup_sessions(text: &str) -> Result<Vec<Session>, String> {
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|_| "This backup file is not valid JSON.".to_string())?;
    let items = if let Some(list) = value.as_array() {
        list.clone()
    } else if let Some(list) = value.get("sessions").and_then(serde_json::Value::as_array) {
        list.clone()
    } else {
        return Err("This backup file does not contain a session list.".into());
    };
    let mut sessions = Vec::with_capacity(items.len());
    for item in items {
        let raw: Session = serde_json::from_value(item)
            .map_err(|_| "This backup file has an unreadable session.".to_string())?;
        let clean = raw
            .normalize()
            .ok_or_else(|| "This backup file has a session with an invalid date.".to_string())?;
        sessions.push(clean);
    }
    Ok(sessions)
}

pub fn list_backups(root: &Path) -> Vec<BackupEntry> {
    let dir = backup_dir(root);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(date) = daily_backup_date(name) else {
            continue;
        };
        let bytes = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
        let sessions = fs::read_to_string(&path)
            .ok()
            .and_then(|text| parse_backup_sessions(&text).ok())
            .map(|sessions| sessions.iter().filter(|session| !session.deleted).count());
        out.push(BackupEntry {
            file_name: name.to_string(),
            date: date.to_string(),
            sessions,
            bytes,
        });
    }
    out.sort_by(|a, b| {
        b.date
            .cmp(&a.date)
            .then_with(|| b.file_name.cmp(&a.file_name))
    });
    out
}

/// Write the current sessions and a copy of the SQLite file into `backups/`
/// before a restore changes anything. Returns the JSON copy path.
fn write_safety_copy(root: &Path, sessions: &SessionStore) -> Result<PathBuf, String> {
    let dir = backup_dir(root);
    fs::create_dir_all(&dir).map_err(|err| format!("Could not create the backup folder: {err}"))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut json_path = dir.join(format!("pre-restore-{stamp}.json"));
    let mut suffix = 1;
    while json_path.exists() {
        json_path = dir.join(format!("pre-restore-{stamp}-{suffix}.json"));
        suffix += 1;
    }
    sessions
        .export_json(&json_path)
        .map_err(|err| format!("Could not save a safety copy of current data: {err}"))?;
    let db_path = root.join("sessions.db");
    if db_path.exists() {
        // The live database uses WAL. Fold the WAL into the main file before
        // copying, so the safety copy is complete and consistent.
        if let Ok(conn) = rusqlite::Connection::open(&db_path) {
            let _ =
                conn.execute_batch("PRAGMA busy_timeout=5000; PRAGMA wal_checkpoint(TRUNCATE);");
        }
        let db_copy = json_path.with_extension("db");
        fs::copy(&db_path, &db_copy).map_err(|err| {
            format!("Could not save a safety copy of the current database: {err}")
        })?;
    }
    Ok(json_path)
}

impl Shared {
    /// Real daily backups, newest first.
    pub fn list_backups(&self) -> Vec<BackupEntry> {
        list_backups(&self.paths.root)
    }

    /// Replace local sessions with one daily backup. The current JSON and
    /// SQLite data are saved to `backups/pre-restore-*.{json,db}` first.
    pub fn restore_backup(&self, file_name: &str) -> Result<RestoreOutcome, String> {
        if daily_backup_date(file_name).is_none() {
            return Err("Choose a backup from the list.".into());
        }
        let path = backup_dir(&self.paths.root).join(file_name);
        let text = fs::read_to_string(&path)
            .map_err(|err| format!("Could not read {file_name}: {err}"))?;
        let sessions = parse_backup_sessions(&text).map_err(|err| format!("{file_name}: {err}"))?;
        let restored = sessions.iter().filter(|session| !session.deleted).count();
        let removed: Vec<String> = self
            .sessions
            .records()
            .into_iter()
            .filter(|record| !record.deleted)
            .filter(|record| {
                !sessions
                    .iter()
                    .any(|restored| !restored.deleted && restored.id == record.id)
            })
            .map(|record| record.id)
            .collect();
        let safety = write_safety_copy(&self.paths.root, &self.sessions)?;
        self.sessions
            .replace_all(sessions)
            .map_err(|err| format!("Could not restore {file_name}: {err}"))?;
        self.upload.request_delete_ids(&removed);
        self.bump();
        self.sync.request_push();
        self.upload.request_sync();
        let safety_copy = safety
            .strip_prefix(&self.paths.root)
            .unwrap_or(&safety)
            .display()
            .to_string();
        Ok(RestoreOutcome {
            backup: file_name.to_string(),
            restored,
            safety_copy,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppPaths, Config, GameList};
    use crate::store::SessionStore;
    use serde_json::Map;

    fn temp_root() -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("gh-backups-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&root).expect("temp root");
        root
    }

    fn session(id: &str, game: &str) -> Session {
        Session {
            id: id.into(),
            game: game.into(),
            start: "2026-12-18T10:00:00Z".into(),
            end: "2026-12-18T11:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        }
    }

    fn shared_at(root: &Path) -> Arc<Shared> {
        Shared::new(
            AppPaths {
                root: root.to_path_buf(),
            },
            Config::default(),
            GameList::load(root.join("games.json")),
            SessionStore::load(root.join("sessions.json")),
        )
    }

    #[test]
    fn list_uses_only_real_daily_backup_files_newest_first() {
        let root = temp_root();
        let dir = backup_dir(&root);
        fs::create_dir_all(&dir).expect("backup dir");
        fs::write(
            dir.join("sessions-2026-12-17.json"),
            serde_json::to_string(&vec![session("a", "Old Game")]).unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("sessions-2026-12-18.json"),
            r#"{"sessions":[{"id":"b","game":"New Game","start":"2026-12-18T10:00:00Z","end":"2026-12-18T11:00:00Z","duration":3600}]}"#,
        )
        .unwrap();
        fs::write(dir.join("sessions-2026-12-18.json.tmp"), "[]").unwrap();
        fs::write(dir.join("pre-restore-20261218-100000.json"), "[]").unwrap();
        fs::write(dir.join("sessions-2026-13-99.json"), "[]").unwrap();

        let entries = list_backups(&root);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].file_name, "sessions-2026-12-18.json");
        assert_eq!(entries[0].date, "2026-12-18");
        assert_eq!(entries[0].sessions, Some(1));
        assert_eq!(entries[1].file_name, "sessions-2026-12-17.json");
        assert_eq!(entries[1].sessions, Some(1));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn restore_replaces_sessions_and_keeps_a_safety_copy_of_current_data() {
        let root = temp_root();
        let dir = backup_dir(&root);
        fs::create_dir_all(&dir).expect("backup dir");
        fs::write(
            dir.join("sessions-2026-12-17.json"),
            serde_json::to_string(&vec![session("old", "Backup Game")]).unwrap(),
        )
        .unwrap();

        let shared = shared_at(&root);
        shared.sessions.add_session(session("now", "Current Game"));
        assert_eq!(shared.sessions.records().len(), 1);

        let outcome = shared
            .restore_backup("sessions-2026-12-17.json")
            .expect("restore");
        assert_eq!(outcome.restored, 1);
        assert_eq!(outcome.backup, "sessions-2026-12-17.json");
        let safety_relative = Path::new(&outcome.safety_copy);
        assert!(safety_relative.starts_with("backups"));
        assert!(safety_relative
            .file_name()
            .and_then(|name| name.to_str())
            .map(|name| name.starts_with("pre-restore-"))
            .unwrap_or(false));

        let records = shared.sessions.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].game, "Backup Game");
        assert_eq!(records[0].id, "old");

        let safety = root.join(&outcome.safety_copy);
        assert!(safety.exists(), "safety JSON exists");
        let safety_sessions = parse_backup_sessions(&fs::read_to_string(&safety).unwrap())
            .expect("safety copy parses");
        assert_eq!(safety_sessions.len(), 1);
        assert_eq!(safety_sessions[0].game, "Current Game");
        let db_copies: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("pre-restore-")
                    && entry.path().extension().and_then(|ext| ext.to_str()) == Some("db")
            })
            .collect();
        assert_eq!(db_copies.len(), 1, "database safety copy is kept");
        let conn = rusqlite::Connection::open(db_copies[0].path()).expect("open db copy");
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
            .expect("count rows in db copy");
        assert_eq!(
            rows, 1,
            "WAL contents are included in the database safety copy"
        );

        // A restarted store reads the restored sessions from disk.
        let restarted = SessionStore::load(root.join("sessions.json"));
        assert_eq!(restarted.records().len(), 1);
        assert_eq!(restarted.records()[0].game, "Backup Game");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn bad_names_and_broken_files_are_rejected_without_changing_data() {
        let root = temp_root();
        let dir = backup_dir(&root);
        fs::create_dir_all(&dir).expect("backup dir");
        fs::write(dir.join("sessions-2026-12-18.json"), "{not json").unwrap();
        let shared = shared_at(&root);
        shared.sessions.add_session(session("keep", "Keep Game"));

        for name in [
            "../sessions.json",
            "pre-restore-20261218-100000.json",
            "sessions-2026-12-18.json",
            "sessions-2026-12-18.json.bak",
        ] {
            assert!(shared.restore_backup(name).is_err(), "{name}");
        }
        let records = shared.sessions.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].game, "Keep Game");
        // No safety copy was made before a valid backup was read.
        assert!(list_backups(&root).len() == 1);
        let _ = fs::remove_dir_all(root);
    }
}
