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
            .filter(|record| !crate::nongames::is_non_game_title(&record.game))
            .filter(|record| !config.is_hidden_title(&record.game))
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

    pub fn delete_session(&self, id: &str) -> bool {
        let result = self.sessions.delete_session(id);
        if result {
            self.bump();
            self.sync.request_push();
            self.upload.request_session(id);
        }
        result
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
