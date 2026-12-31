//! One-click delete everything in the app. Local only: it never calls the
//! server, keeps local-only mode on if it was on, and removes local data files
//! and folders created by Game Hours.

use std::fs;

use crate::config::{Config, GameList};
use crate::extras::Extras;
use crate::posters::PosterIndex;
use crate::shared::Shared;

const DATA_FILES: &[&str] = &[
    "imports.json",
    "play_order.json",
    "reconcile.json",
    "alerts.json",
    "paired_devices.json",
    "emulators.json",
    "lengths.json",
    "achievements.json",
    "details.json",
    "detection-log.txt",
    "active_sessions.json",
    "active_manual.json",
    "session_journal.json",
    "whats_new.json",
    "wrapped_notice.json",
    "window.json",
    "identity.json",
    "identity.json.bak",
    "posters.json",
    "non-games-removed.txt",
    "sessions.json",
    "sessions.db-wal",
    "sessions.db-shm",
];

const DATA_DIRS: &[&str] = &["backups", "covers", "screenshots", "game-icons", "logs"];

impl Shared {
    /// Erase all local Game Hours data from this PC. Sessions, settings,
    /// games, extras, caches, imports, screenshots, covers, backups and logs
    /// are reset or removed. Local-only mode stays as it was and tracking is
    /// paused so a running game cannot immediately write a new session.
    pub fn delete_all_data(&self) -> Result<String, String> {
        let local_only = self.config().local_only;
        self.sessions
            .replace_all(Vec::new())
            .map_err(|err| format!("Could not clear sessions: {err}"))?;

        let fresh = Config {
            local_only,
            paused: true,
            ..Config::default()
        };
        fresh
            .save(&self.paths.config_file())
            .map_err(|err| format!("Could not reset settings: {err}"))?;
        if let Ok(mut guard) = self.config.lock() {
            *guard = fresh;
        }

        let games = GameList {
            path: self.paths.games_file(),
            ..GameList::default()
        };
        games
            .save()
            .map_err(|err| format!("Could not reset games: {err}"))?;
        if let Ok(mut guard) = self.games.lock() {
            *guard = games;
        }

        let extras = Extras::default();
        extras
            .save(&self.paths.extras_file())
            .map_err(|err| format!("Could not reset extras: {err}"))?;
        if let Ok(mut guard) = self.extras.lock() {
            *guard = extras;
        }

        let mut posters = PosterIndex::load(self.paths.root.join("posters.json"));
        posters.entries.clear();
        if let Ok(mut guard) = self.poster_index.lock() {
            guard.entries.clear();
        }

        if let Ok(mut manual) = self.manual.lock() {
            *manual = None;
        }
        if let Ok(mut manual) = self.manual_recovered.lock() {
            *manual = None;
        }
        if let Ok(mut recovered) = self.recovered_sessions.lock() {
            recovered.clear();
        }
        if let Ok(mut reviews) = self.pending_review.lock() {
            reviews.clear();
        }
        if let Ok(mut snoozed) = self.snoozed_reviews.lock() {
            snoozed.clear();
        }
        if let Ok(mut apps) = self.pending_unknown_apps.lock() {
            apps.clear();
        }
        if let Ok(mut skipped) = self.skipped_unknown_apps.lock() {
            skipped.clear();
        }
        if let Ok(mut last) = self.last_deleted_session.lock() {
            *last = None;
        }
        if let Ok(mut undo) = self.last_app_undo.lock() {
            *undo = None;
        }

        for name in DATA_FILES {
            let path = self.paths.root.join(name);
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => {}
            }
        }
        for name in DATA_DIRS {
            let path = self.paths.root.join(name);
            match fs::remove_dir_all(&path) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => {}
            }
        }
        self.bump();
        Ok(format!(
            "Deleted everything local in {}: sessions, settings, games, extras, imports, caches, screenshots, covers, backups and logs. Local-only mode was kept {} and tracking is paused.",
            self.paths.root.display(),
            if local_only { "on" } else { "off" }
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppPaths, GameList};
    use crate::shared::Shared;
    use crate::store::{Session, SessionStore};
    use std::sync::Arc;

    #[test]
    fn delete_everything_keeps_other_shared_profiles() {
        let root = std::env::temp_dir().join(format!("gh-wipe-profiles-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let shared: Arc<Shared> = Shared::new(
            AppPaths { root: root.clone() },
            Config::default(),
            GameList::default(),
            SessionStore::load(root.join("sessions.json")),
        );
        crate::profiles::create_profile(&root, "Sam").unwrap();
        crate::profiles::set_active(&root, &crate::profiles::load_store(&root).profiles[1].id)
            .unwrap();
        let other_id = crate::profiles::load_store(&root).profiles[1].id.clone();
        let other_root = crate::profiles::profile_root(&root, &other_id);
        fs::write(other_root.join("sessions.json"), r#"[{"id":"sam-1"}]"#).unwrap();
        // Wipe runs in the default profile root while another profile is active
        // in the registry; the other profile folder must survive untouched.
        crate::profiles::set_active(&root, crate::profiles::DEFAULT_ID).unwrap();
        fs::write(root.join("sessions.json"), "[]").unwrap();
        shared.delete_all_data().expect("wipe default profile");
        assert!(root.join("profiles.json").is_file());
        assert!(other_root.is_dir(), "other profile folder must stay");
        assert_eq!(
            fs::read_to_string(other_root.join("sessions.json")).unwrap(),
            r#"[{"id":"sam-1"}]"#
        );
        assert_eq!(crate::profiles::load_store(&root).profiles.len(), 2);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn delete_everything_resets_data_and_keeps_local_only_mode() {
        let root = std::env::temp_dir().join(format!("gh-wipe-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let shared: Arc<Shared> = Shared::new(
            AppPaths { root: root.clone() },
            Config::default(),
            GameList::default(),
            SessionStore::load(root.join("sessions.db")),
        );
        shared.sessions.add_session(Session {
            id: "wipe-1".into(),
            game: "Hades II".into(),
            start: "2026-12-27T10:00:00Z".into(),
            end: "2026-12-27T11:00:00Z".into(),
            duration: 3600,
            ..Session::default()
        });
        shared.update_config(|config| {
            config.local_only = true;
            config.daily_goal_minutes = 45;
        });
        shared.update_extras(|extras| {
            extras.add_backlog(
                "Hades II",
                20.0,
                chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap(),
            );
        });
        for file in [
            "imports.json",
            "play_order.json",
            "alerts.json",
            "identity.json",
        ] {
            fs::write(root.join(file), "{}").unwrap();
        }
        for dir in ["covers", "screenshots", "backups", "logs"] {
            fs::create_dir_all(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("old.bin"), b"x").unwrap();
        }
        let message = shared.delete_all_data().expect("wipe");
        assert!(message.contains("Deleted everything local"));
        assert!(shared.sessions.records().is_empty());
        let config = shared.config();
        assert!(config.local_only, "local-only mode stays on");
        assert!(config.paused, "tracking pauses after a wipe");
        assert_eq!(config.daily_goal_minutes, 0);
        assert!(shared.extras_snapshot().backlog.is_empty());
        assert!(shared.games.lock().unwrap().games.is_empty());
        for file in [
            "imports.json",
            "play_order.json",
            "alerts.json",
            "identity.json",
        ] {
            assert!(!root.join(file).exists(), "{file} left behind");
        }
        for dir in ["covers", "screenshots", "backups", "logs"] {
            assert!(!root.join(dir).exists(), "{dir} left behind");
        }
        assert!(!root.join("session_journal.json").exists());
        let saved = Config::load(&root.join("config.json"));
        assert!(saved.local_only);
        assert_eq!(saved.daily_goal_minutes, 0);
        let _ = fs::remove_dir_all(root);
    }
}
