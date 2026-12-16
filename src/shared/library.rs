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
            let results = crate::scan::scan_system(&config);
            let by_source = crate::scan::by_source(&results);
            // Every game the scan finds is followed once, unless it is
            // switched off later. That is what "scan the whole PC" means.
            let discovered: Vec<String> = results
                .iter()
                .filter(|game| game.kind != crate::scan::ScanKind::Running)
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
        use crate::scan::{dir_appid, normalize_dir, ScanKind};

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
                let base = std::path::Path::new(&game.exe_path)
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default();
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
}
