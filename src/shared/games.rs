use super::*;

/// Trim a typed or chosen folder path and drop one pair of surrounding quotes.
/// Windows also gets native separators and no trailing separator. The path is
/// not canonicalized: the saved form stays readable, and the scan normalizes
/// again when it compares folders.
#[cfg(windows)]
fn clean_folder_path(raw: &str) -> String {
    let path = raw.trim().trim_matches('"').trim().replace('/', "\\");
    let without_tail = path.trim_end_matches('\\');
    // Keep a drive root such as `C:\`.
    if without_tail.is_empty() || without_tail.ends_with(':') {
        path
    } else {
        without_tail.to_string()
    }
}

#[cfg(not(windows))]
fn clean_folder_path(raw: &str) -> String {
    let path = raw.trim().trim_matches('"').trim();
    let without_tail = path.trim_end_matches('/');
    if without_tail.is_empty() {
        "/".to_string()
    } else {
        without_tail.to_string()
    }
}

impl Shared {
    pub fn remove_tracking(&self, key: &str) {
        if key.starts_with("steam:") {
            let appid = key.trim_start_matches("steam:").to_string();
            self.update_config(|config| {
                if !config.steam_ignored.contains(&appid) {
                    config.steam_ignored.push(appid.clone());
                }
            });
            self.steam_dirty.store(true, Ordering::SeqCst);
            return;
        }
        if key.starts_with("auto:") {
            let detected = self.snapshot().detected;
            if let Some(game) = detected.iter().find(|game| game.key == key) {
                if game.exe_path.starts_with("<protected>") {
                    let name = std::path::Path::new(&game.exe_path)
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default();
                    self.update_config(|config| {
                        if !config
                            .ignored_processes
                            .iter()
                            .any(|item| item.eq_ignore_ascii_case(&name))
                        {
                            config.ignored_processes.push(name.clone());
                        }
                    });
                } else {
                    let path = game.exe_path.clone();
                    self.update_config(|config| {
                        if !config.ignored_paths.contains(&path) {
                            config.ignored_paths.push(path.clone());
                        }
                    });
                }
            }
            return;
        }
        if let Ok(mut games) = self.games.lock() {
            games.remove(key);
        }
        self.bump();
    }

    /// Add one game folder for both a typed path and a path chosen from the
    /// folder picker. The scan's game rule runs first, but a folder with no
    /// record is still added so the folder-name fallback can track it.
    pub fn add_game_folder(&self, raw: &str) -> Result<FolderAdd, String> {
        let path = clean_folder_path(raw);
        if path.is_empty() {
            return Err("Choose a folder or paste its path.".into());
        }
        let dir = std::path::Path::new(&path);
        if !dir.is_dir() {
            return Err("That folder does not exist. Check the path and try again.".into());
        }
        if crate::scan::find_main_exe(dir).is_none() {
            return Err(
                "That folder has no .exe file. Pick the folder that holds the game's program."
                    .into(),
            );
        }
        let name = crate::scan::folder_record_name(dir);
        let normalized = crate::scan::normalize_dir(&path);
        self.update_config(|config| {
            if !config
                .game_folders
                .iter()
                .any(|folder| crate::scan::normalize_dir(folder) == normalized)
            {
                config.game_folders.push(path.clone());
            }
        });
        self.steam_dirty.store(true, Ordering::SeqCst);
        Ok(FolderAdd { path, name })
    }

    pub fn add_tracked_game(&self, process: &str, display: &str) -> Result<(), String> {
        if let Ok(mut games) = self.games.lock() {
            games.add(process, display)?;
            self.bump();
            Ok(())
        } else {
            Err("games.json is busy".into())
        }
    }
}
