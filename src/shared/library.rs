use super::*;

impl Shared {
    pub fn start_scan(self: &Arc<Self>) {
        self.start_scan_with(|job| thread::Builder::new().name("game-scan".into()).spawn(job));
    }

    pub(super) fn start_scan_with<F>(self: &Arc<Self>, spawn: F)
    where
        F: FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<thread::JoinHandle<()>>,
    {
        {
            let mut guard = match self.scan.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            if guard.scanning {
                return;
            }
            guard.scanning = true;
            guard.status = "Scanning this PC…".into();
        }
        let shared = self.clone();
        let job: Box<dyn FnOnce() + Send> = Box::new(move || {
            let config = shared.config();
            let mut results = crate::scan::scan_system(&config);
            // Games with real saved sessions and a real exe are offered in
            // Found games even when no library folder holds them.
            crate::scan::add_tracked_session_games(
                &mut results,
                &config,
                &shared.sessions.records(),
            );
            // A dead saved folder whose game has a "From tracking" row is
            // replaced by the live install folder, and the change is reported
            // so Settings can say so. Other dead paths stay and are reported.
            let tracked: Vec<crate::scan::ScannedGame> = results
                .iter()
                .filter(|game| game.source == "From tracking")
                .cloned()
                .collect();
            let (folders, moved_folders) =
                crate::scan::replace_dead_folders(&config.game_folders, &tracked);
            if !moved_folders.is_empty() {
                shared.update_config(|config| config.game_folders = folders.clone());
            }
            let missing_folders = crate::scan::dead_game_folders(&folders);
            let by_source = crate::scan::by_source(&results);
            // Every game the scan finds is followed once, unless it is
            // switched off later. That is what "scan the whole PC" means.
            // A game offered from tracking stays labelled that way until the
            // user follows it by hand, so it is not added to the folder list.
            let discovered: Vec<String> = results
                .iter()
                .filter(|game| {
                    game.kind != crate::scan::ScanKind::Running && game.source != "From tracking"
                })
                .map(|game| game.install_dir.clone())
                .collect();
            let mut added = 0usize;
            shared.update_config(|config| {
                for dir in &discovered {
                    let norm = crate::scan::normalize_dir(dir);
                    if dir.trim().is_empty()
                        || config
                            .game_folders
                            .iter()
                            .any(|folder| crate::scan::normalize_dir(folder) == norm)
                    {
                        continue;
                    }
                    config.game_folders.push(dir.clone());
                    added += 1;
                }
            });
            if added > 0 {
                shared.steam_dirty.store(true, Ordering::SeqCst);
            }
            let config = shared.config();
            let manual = shared
                .games
                .lock()
                .map(|games| games.normalized())
                .unwrap_or_default();
            let detected = shared.snapshot().detected;
            let tracked = results
                .iter()
                .filter(|game| crate::scan::is_tracked(game, &config, &manual, &detected))
                .count();
            let breakdown = by_source
                .iter()
                .map(|(source, count)| format!("{source} {count}"))
                .collect::<Vec<_>>()
                .join(" · ");
            let status = if breakdown.is_empty() {
                format!("Found {} game(s) · {tracked} tracked", results.len())
            } else {
                format!(
                    "Found {} game(s) · {tracked} tracked · {breakdown}",
                    results.len()
                )
            };
            if let Ok(mut guard) = shared.scan.lock() {
                guard.status = status;
                guard.by_source = by_source;
                guard.results = results;
                guard.missing_folders = missing_folders;
                guard.moved_folders = moved_folders;
                guard.scanning = false;
            }
            shared.bump();
        });
        if let Err(err) = spawn(job) {
            warn!("game scan did not start: {err}");
            if let Ok(mut guard) = self.scan.lock() {
                guard.scanning = false;
                guard.status = format!("Scan failed: could not start the scan ({err})");
            }
            self.bump();
        }
    }

    pub fn scan_snapshot(&self) -> crate::scan::ScanState {
        self.scan
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn set_game_tracking(&self, game: &crate::scan::ScannedGame, on: bool) {
        use crate::scan::{dir_appid, file_name_of, normalize_dir, ScanKind};

        match game.kind {
            ScanKind::Steam => {
                let Some(appid) = game.appid.clone() else {
                    return;
                };
                if appid.is_empty() {
                    return;
                }
                self.update_config(|config| {
                    if on {
                        config
                            .steam_ignored
                            .retain(|item| !item.eq_ignore_ascii_case(&appid));
                    } else if !config
                        .steam_ignored
                        .iter()
                        .any(|item| item.eq_ignore_ascii_case(&appid))
                    {
                        config.steam_ignored.push(appid.clone());
                    }
                });
                self.steam_dirty.store(true, Ordering::SeqCst);
            }
            ScanKind::Store | ScanKind::Folder | ScanKind::Registry => {
                let dir = game.install_dir.clone();
                if dir.trim().is_empty() {
                    return;
                }
                let dir_id = dir_appid(&dir);
                let dir_norm = normalize_dir(&dir);
                self.update_config(|config| {
                    if on {
                        if !config
                            .game_folders
                            .iter()
                            .any(|folder| normalize_dir(folder) == dir_norm)
                        {
                            config.game_folders.push(dir.clone());
                        }
                        config
                            .steam_ignored
                            .retain(|item| !item.eq_ignore_ascii_case(&dir_id));
                    } else {
                        config
                            .game_folders
                            .retain(|folder| normalize_dir(folder) != dir_norm);
                        if !config
                            .steam_ignored
                            .iter()
                            .any(|item| item.eq_ignore_ascii_case(&dir_id))
                        {
                            config.steam_ignored.push(dir_id.clone());
                        }
                    }
                });
                self.steam_dirty.store(true, Ordering::SeqCst);
            }
            ScanKind::Running => {
                let base = file_name_of(&game.exe_path).to_string();
                if on {
                    let exe_path = game.exe_path.clone();
                    self.update_config(|config| {
                        config
                            .ignored_paths
                            .retain(|item| !item.eq_ignore_ascii_case(&exe_path));
                        config
                            .ignored_processes
                            .retain(|item| !item.eq_ignore_ascii_case(&base));
                    });
                    if !base.is_empty() {
                        if let Ok(mut games) = self.games.lock() {
                            let _ = games.add(&base, &game.name);
                        }
                    }
                } else {
                    if !base.is_empty() {
                        if let Ok(mut games) = self.games.lock() {
                            games.remove(&base);
                        }
                    }
                    let exe_path = game.exe_path.clone();
                    self.update_config(|config| {
                        if exe_path.starts_with("<protected>") {
                            if !base.is_empty()
                                && !config
                                    .ignored_processes
                                    .iter()
                                    .any(|item| item.eq_ignore_ascii_case(&base))
                            {
                                config.ignored_processes.push(base.clone());
                            }
                        } else if !exe_path.is_empty()
                            && !config
                                .ignored_paths
                                .iter()
                                .any(|item| item.eq_ignore_ascii_case(&exe_path))
                        {
                            config.ignored_paths.push(exe_path.clone());
                        }
                    });
                }
            }
        }
        self.bump();
    }

    /// Edit one Library game name: save it so rescans and tracking use it,
    /// rename its saved sessions, and look the cover up again under the new
    /// name. Returns how many saved sessions were renamed.
    pub fn rename_library_game(
        &self,
        game: &crate::scan::ScannedGame,
        new_name: &str,
    ) -> Result<usize, String> {
        let old = game.name.trim();
        let new = new_name.trim();
        if old.is_empty() {
            return Err("This game has no name to edit.".into());
        }
        if new.is_empty() {
            return Err("Enter a new game name.".into());
        }
        if old == new {
            return Err("The new name is the same as the old name.".into());
        }
        self.update_config(|config| config.set_game_name(old, new));
        if let Ok(mut state) = self.scan.lock() {
            for item in &mut state.results {
                if item.name.eq_ignore_ascii_case(old)
                    && item.install_dir.eq_ignore_ascii_case(&game.install_dir)
                    && item.exe_path.eq_ignore_ascii_case(&game.exe_path)
                {
                    item.name = new.to_string();
                }
            }
        }
        if let Ok(mut games) = self.games.lock() {
            let mut changed = false;
            for value in games.games.values_mut() {
                if value.eq_ignore_ascii_case(old) {
                    *value = new.to_string();
                    changed = true;
                }
            }
            if changed {
                let _ = games.save();
            }
        }
        let renamed = self.rename_game_everywhere(old, new, true).unwrap_or(0);
        self.clear_cover_lookup(old);
        self.refresh_cover_for_title(new);
        self.steam_dirty.store(true, Ordering::SeqCst);
        self.bump();
        Ok(renamed)
    }
}
