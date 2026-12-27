use super::*;

impl Shared {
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
            .filter(|record| !record.deleted)
            .filter(|record| !crate::nongames::is_non_game_title(&record.game))
            .filter(|record| !config.is_hidden_title(&record.game))
            .filter(|record| !config.is_game_private(&record.game))
            .filter(|record| {
                !config.is_session_ignored(
                    &record.game,
                    &session_exe_path(record),
                    &session_exe_key(record),
                )
            })
            .filter(|record| {
                !config.is_app_removed(
                    &record.game,
                    &session_exe_path(record),
                    &session_install_dir(record),
                )
            })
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

    /// Rename one game on every matching live session. The sync change is
    /// bumped once, and every changed session is queued for upload with its
    /// newer `updated` metadata.
    pub fn rename_game_everywhere(
        &self,
        from: &str,
        to: &str,
        case_insensitive: bool,
    ) -> Result<usize, String> {
        let from = from.trim();
        let to = to.trim();
        if from.is_empty() {
            return Err("Choose a game to rename.".into());
        }
        if to.is_empty() {
            return Err("Enter a new game name.".into());
        }
        if from == to {
            return Err("The new name is the same as the old name.".into());
        }
        let ids = self.sessions.rename_game(from, to, case_insensitive);
        if ids.is_empty() {
            return Ok(0);
        }
        self.bump();
        self.sync.request_push();
        for id in &ids {
            self.upload.request_session(id);
        }
        log::info!("renamed {from:?} to {to:?} on {} session(s)", ids.len());
        Ok(ids.len())
    }

    pub fn delete_session(&self, id: &str) -> bool {
        let result = self.sessions.delete_session(id);
        if result {
            if let Some(record) = self.sessions.records().into_iter().find(|r| r.id == id) {
                if let Ok(mut slot) = self.last_deleted_session.lock() {
                    *slot = Some(record);
                }
            }
            self.bump();
            self.sync.request_push();
            self.upload.request_session(id);
        }
        result
    }

    /// The session deleted most recently, taken once for the Undo toast.
    pub fn take_deleted_session(&self) -> Option<Session> {
        self.last_deleted_session
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    /// Undo a session delete. The same id comes back with its sync metadata
    /// and review fields, a newer change time, and a fresh sync push and upload
    /// request. No duplicate row is made and no tombstone is left locally.
    pub fn undo_delete_session(&self, id: &str) -> bool {
        let result = self.sessions.restore_session(id);
        if result {
            if let Ok(mut slot) = self.last_deleted_session.lock() {
                if slot.as_ref().map(|record| record.id == id).unwrap_or(false) {
                    *slot = None;
                }
            }
            self.bump();
            self.sync.request_push();
            self.upload.request_session(id);
        }
        result
    }

    /// Saved play time for one local day, using the same day chunks as the
    /// recap so a session across midnight counts each day's part.
    pub fn today_playtime_seconds(&self, today: chrono::NaiveDate) -> i64 {
        let records = self.included_sessions();
        let period = crate::aggregate::build_period(
            &records,
            crate::aggregate::PeriodKind::Weekly,
            today,
            None,
        );
        period
            .buckets
            .iter()
            .find(|bucket| bucket.day == today)
            .map(|bucket| bucket.seconds)
            .unwrap_or(0)
    }

    /// Delete one saved session for good (used by Delete from library). The
    /// caller handles the upload queue with `request_app_delete`.
    #[allow(dead_code)]
    pub fn delete_session_rows(&self, name: &str, exe_path: &str) -> Vec<String> {
        self.sessions.purge_app(name, exe_path)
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
}

#[cfg(test)]
mod private_mode_tests {
    use super::*;
    use crate::timeutil::{format_iso, parse_iso};

    fn saved(id: &str, game: &str, start: &str, duration: i64) -> Session {
        Session {
            id: id.into(),
            game: game.into(),
            start: start.into(),
            end: format_iso(parse_iso(start).unwrap() + chrono::Duration::seconds(duration)),
            duration,
            deleted: false,
            extra: serde_json::Map::new(),
        }
    }

    #[test]
    fn private_game_is_excluded_from_totals_and_included_sessions() {
        let root = std::env::temp_dir().join(format!("gh-private-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let store = crate::store::SessionStore::load(root.join("sessions.json"));
        store.add_session(saved("pub", "Hades II", "2026-12-27T10:00:00Z", 3600));
        store.add_session(saved("sec", "Secret Game", "2026-12-27T10:00:00Z", 7200));
        let mut config = crate::config::Config::default();
        config.set_game_private("Secret Game", true);
        let shared = crate::shared::Shared::new(
            crate::config::AppPaths { root: root.clone() },
            config,
            crate::config::GameList::load(root.join("games.json")),
            store,
        );
        let included = shared.included_sessions();
        assert_eq!(included.len(), 1);
        assert_eq!(included[0].game, "Hades II");
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        assert_eq!(
            shared.today_playtime_seconds(today),
            3600,
            "private hours stay out"
        );
        // The ledger still keeps the private session locally.
        assert_eq!(shared.sessions.records().len(), 2);
        // Turn private off: it appears again in totals.
        shared.update_config(|config| config.set_game_private("Secret Game", false));
        assert_eq!(shared.included_sessions().len(), 2);
        assert_eq!(shared.today_playtime_seconds(today), 3600 + 7200);
        let _ = std::fs::remove_dir_all(root);
    }
}
