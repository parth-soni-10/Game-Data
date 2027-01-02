//! Full single-file export and import for moving a Game Hours profile to another PC.
//!
//! The file holds every session, the tracked games list, goals and settings,
//! and extras (before Game Hours hours, backlog, shelves, ratings and views).
//! Sign-in tokens and API keys are never written into the export. Import always
//! parses and previews the file first, then writes a safety copy before it
//! replaces the local data.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::extras::Extras;
use crate::shared::Shared;
use crate::store::Session;

pub const FULL_FORMAT: &str = "gamehours-full-export";
pub const FULL_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FullExport {
    pub format: String,
    pub version: u32,
    pub exported_at: String,
    pub sessions: Vec<Session>,
    pub games: BTreeMap<String, String>,
    pub config: Config,
    pub extras: Extras,
}

impl Default for FullExport {
    fn default() -> Self {
        Self {
            format: FULL_FORMAT.into(),
            version: FULL_VERSION,
            exported_at: String::new(),
            sessions: Vec::new(),
            games: BTreeMap::new(),
            config: Config::default(),
            extras: Extras::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FullImportPreview {
    pub file_name: String,
    pub exported_at: String,
    pub sessions: usize,
    pub games: usize,
    pub baselines: usize,
    pub backlog: usize,
    pub reviews: usize,
    pub manual_games: usize,
    pub settings: usize,
    export: FullExport,
}

impl FullImportPreview {
    pub fn summary(&self) -> String {
        format!(
            "{} session(s), {} game(s), {} before-Game-Hours row(s), {} backlog entr{}, {} review(s), {} manual entr{}, {} setting(s)",
            self.sessions,
            self.games,
            self.baselines,
            self.backlog,
            if self.backlog == 1 { "y" } else { "ies" },
            self.reviews,
            self.manual_games,
            if self.manual_games == 1 { "y" } else { "ies" },
            self.settings
        )
    }
}

fn export_config(shared: &Shared) -> Config {
    let mut config = shared.config();
    // Credentials stay on this PC and never go into a portable export.
    config.github.token.clear();
    config.cloud.token.clear();
    config.steam_api_key.clear();
    config
}

pub fn build_full_export(shared: &Shared) -> FullExport {
    FullExport {
        format: FULL_FORMAT.into(),
        version: FULL_VERSION,
        exported_at: crate::timeutil::format_iso(crate::timeutil::utcnow()),
        sessions: shared.sessions.records(),
        games: shared
            .games
            .lock()
            .map(|games| games.games.clone())
            .unwrap_or_default(),
        config: export_config(shared),
        extras: shared.extras_snapshot(),
    }
}

pub fn write_full_export(shared: &Shared, path: &Path) -> Result<FullExport, String> {
    let export = build_full_export(shared);
    crate::config::write_json(path, &export)
        .map_err(|err| format!("Could not write {}: {err}", path.display()))?;
    Ok(export)
}

/// Read, validate and summarise a full export without changing anything.
pub fn preview_full_import(path: &Path) -> Result<FullImportPreview, String> {
    let text = fs::read_to_string(path)
        .map_err(|err| format!("Could not read {}: {err}", path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| "That file is not a readable Game Hours export.".to_string())?;
    let format = value
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let version = value.get("version").and_then(|v| v.as_u64()).unwrap_or(0);
    if format != FULL_FORMAT || version != u64::from(FULL_VERSION) {
        return Err("That file is not a Game Hours full export in the supported format.".into());
    }
    let mut export: FullExport = serde_json::from_value(value)
        .map_err(|err| format!("The Game Hours export is incomplete: {err}"))?;
    let mut clean = Vec::with_capacity(export.sessions.len());
    for raw in export.sessions.drain(..) {
        let session = raw
            .normalize()
            .ok_or_else(|| "The export has a session with an invalid date or game.".to_string())?;
        clean.push(session);
    }
    export.sessions = clean;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("export.json")
        .to_string();
    Ok(FullImportPreview {
        file_name,
        exported_at: export.exported_at.clone(),
        sessions: export.sessions.len(),
        games: export.games.len(),
        baselines: export.extras.baselines.len(),
        backlog: export.extras.backlog.len(),
        reviews: export.extras.game_reviews.len(),
        manual_games: export.extras.manual_games.len(),
        settings: export.config.settings.len(),
        export,
    })
}

impl Shared {
    /// Replace local sessions, games, extras and settings with a previewed
    /// export. The current machine's credentials stay, and a full safety copy
    /// of the data before the replace is written to backups/ first.
    pub fn apply_full_import(&self, preview: &FullImportPreview) -> Result<String, String> {
        let backup_dir = self.paths.root.join("backups");
        fs::create_dir_all(&backup_dir)
            .map_err(|err| format!("Could not create backups folder: {err}"))?;
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let safety = backup_dir.join(format!("full-before-import-{stamp}.json"));
        write_full_export(self, &safety)?;

        let current = self.config();
        let mut config = preview.export.config.clone();
        config.github.token = current.github.token.clone();
        config.cloud.token = current.cloud.token.clone();
        config.steam_api_key = current.steam_api_key.clone();

        let restored_sessions = self.sessions.replace_all(preview.export.sessions.clone())?;
        if let Ok(mut games) = self.games.lock() {
            games.games = preview.export.games.clone();
            games
                .save()
                .map_err(|err| format!("Could not save games.json: {err}"))?;
        }
        self.save_config(config);
        self.update_extras(|extras| *extras = preview.export.extras.clone());
        self.bump();
        self.sync.request_push();
        self.upload.request_sync();
        Ok(format!(
            "Imported {} session(s) from {}. A safety copy of the old data is in {}.",
            restored_sessions,
            preview.file_name,
            safety.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppPaths, GameList};
    use crate::store::SessionStore;
    use chrono::NaiveDate;

    fn test_shared(root: &Path, local_only: bool) -> std::sync::Arc<Shared> {
        fs::create_dir_all(root).expect("temp root");
        let config = Config {
            local_only,
            ..Config::default()
        };
        Shared::new(
            AppPaths {
                root: root.to_path_buf(),
            },
            config,
            GameList::load(root.join("games.json")),
            SessionStore::load(root.join("sessions.json")),
        )
    }

    fn session(id: &str, game: &str, duration: i64) -> Session {
        Session {
            id: id.into(),
            game: game.into(),
            start: "2026-12-27T10:00:00Z".into(),
            end: "2026-12-27T11:00:00Z".into(),
            duration,
            ..Session::default()
        }
    }

    #[test]
    fn full_export_omits_secrets_and_import_restores_everything_after_preview() {
        let root = std::env::temp_dir().join(format!("gh-full-export-{}", uuid::Uuid::new_v4()));
        let source_root = root.join("source");
        let target_root = root.join("target");
        let source = test_shared(&source_root, true);
        source
            .sessions
            .add_session(session("first", "Hades II", 3600));
        source.update_config(|config| {
            config.daily_goal_minutes = 45;
            config.weekly_goal_minutes = 180;
            config.pause_hotkey = "Ctrl+Alt+F9".into();
            config.github.token = "github-secret-value".into();
            config.cloud.token = "cloud-secret-value".into();
            config.steam_api_key = "steam-secret-value".into();
            config
                .game_notes
                .insert("hades ii".into(), "Loved the ending".into());
        });
        source
            .games
            .lock()
            .unwrap()
            .games
            .insert("fixture.exe".into(), "Fixture Game".into());
        source.update_extras(|extras| {
            extras
                .add_manual_game(
                    "Mother 3",
                    "Console",
                    "",
                    NaiveDate::from_ymd_opt(2026, 12, 27).unwrap(),
                )
                .unwrap();
            extras.backlog.insert(
                "hades ii".into(),
                crate::extras::Backlog {
                    status: "playing".into(),
                    started_on: Some("2026-12-01".into()),
                    target_date: Some("2027-01-28".into()),
                    ..crate::extras::Backlog::default()
                },
            );
            extras.backlog.insert(
                "celeste".into(),
                crate::extras::Backlog {
                    status: "backlog".into(),
                    hours_per_week: 5.0,
                    ..crate::extras::Backlog::default()
                },
            );
            extras.game_reviews.insert(
                "hades ii".into(),
                crate::extras::GameReview {
                    half_stars: 9,
                    verdict: "Great run".into(),
                    notes: "Test note".into(),
                },
            );
        });
        let export_path = root.join("gamehours-export.json");
        write_full_export(&source, &export_path).expect("export");
        let raw = fs::read_to_string(&export_path).unwrap();
        assert!(!raw.contains("github-secret-value"));
        assert!(!raw.contains("cloud-secret-value"));
        assert!(!raw.contains("draft-secret-value"));
        assert!(!raw.contains("steam-secret-value"));

        let target = test_shared(&target_root, true);
        target.update_config(|config| {
            config.daily_goal_minutes = 5;
            config.github.token = "target-token-kept".into();
        });
        target.sessions.add_session(session("old", "Old Game", 120));
        let preview = preview_full_import(&export_path).expect("preview");
        assert_eq!(preview.sessions, 1);
        assert_eq!(preview.games, 1);
        assert_eq!(preview.backlog, 2);
        assert_eq!(preview.reviews, 1);
        assert_eq!(preview.manual_games, 1);
        assert!(preview.summary().contains("1 session(s)"));
        // Preview must not silently overwrite the target.
        assert!(target.sessions.records().iter().any(|row| row.id == "old"));
        assert_eq!(target.config().daily_goal_minutes, 5);

        let message = target.apply_full_import(&preview).expect("import");
        assert!(message.contains("Imported 1 session(s)"));
        let records = target.sessions.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, "first");
        let config = target.config();
        assert_eq!(config.daily_goal_minutes, 45);
        assert_eq!(config.weekly_goal_minutes, 180);
        assert_eq!(config.pause_hotkey, "Ctrl+Alt+F9");
        assert_eq!(
            config.game_notes.get("hades ii").map(String::as_str),
            Some("Loved the ending")
        );
        assert_eq!(config.github.token, "target-token-kept");
        assert_eq!(
            target
                .games
                .lock()
                .unwrap()
                .games
                .get("fixture.exe")
                .map(String::as_str),
            Some("Fixture Game")
        );
        let extras = target.extras_snapshot();
        assert_eq!(extras.manual_games.len(), 1);
        assert_eq!(extras.backlog["hades ii"].status, "playing");
        assert_eq!(
            extras.backlog["hades ii"].target_date.as_deref(),
            Some("2027-01-28")
        );
        assert_eq!(extras.backlog["celeste"].hours_per_week, 5.0);
        assert_eq!(extras.backlog["celeste"].target_date, None);
        assert_eq!(extras.game_reviews["hades ii"].half_stars, 9);
        let backups: Vec<_> = fs::read_dir(target_root.join("backups"))
            .unwrap()
            .flatten()
            .collect();
        assert!(backups.iter().any(|entry| entry
            .file_name()
            .to_string_lossy()
            .starts_with("full-before-import-")));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn full_import_rejects_wrong_files_and_invalid_sessions() {
        let root = std::env::temp_dir().join(format!("gh-full-bad-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let not_export = root.join("sessions.json");
        fs::write(&not_export, r#"[{"id":"a","game":"Game","start":"2026-12-27T10:00:00Z","end":"2026-12-27T11:00:00Z","duration":3600}]"#).unwrap();
        assert!(preview_full_import(&not_export)
            .unwrap_err()
            .contains("full export"));
        let bad_session = root.join("bad.json");
        fs::write(
            &bad_session,
            r#"{"format":"gamehours-full-export","version":1,"exported_at":"2026-12-27T00:00:00Z","sessions":[{"id":"bad","game":"Bad","start":"not-a-date","end":"also-bad","duration":1}]}"#,
        )
        .unwrap();
        assert!(preview_full_import(&bad_session)
            .unwrap_err()
            .contains("invalid date"));
        assert!(preview_full_import(&root.join("missing.json")).is_err());
        let _ = fs::remove_dir_all(root);
    }
}
