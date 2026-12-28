//! Cached local library rows kept for existing local audits and achievements.
//!
//! Owned-games and wishlist imports were removed, so new files only carry the
//! legacy rows already on disk and never fetch or write to a store.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::shared::Shared;

/// One owned game row kept from an earlier local library cache.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoreGame {
    pub appid: String,
    pub name: String,
    /// Store-recorded play time in hours, when the public list reports it.
    #[serde(default)]
    pub hours: Option<f64>,
    /// Play time in the last two weeks, when the public list reports it.
    #[serde(default)]
    pub hours_last_two_weeks: Option<f64>,
}

/// Cached local rows saved in `imports.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportCache {
    /// Legacy date from the removed owned-games import; kept for old files.
    #[serde(default)]
    pub games_fetched: String,
    /// Legacy owned-game rows used only by existing local audits/achievements.
    #[serde(default)]
    pub games: Vec<StoreGame>,
}

impl ImportCache {
    #[cfg(test)]
    fn save(&self, path: &std::path::Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self)
            .map_err(|err| format!("Could not save imports: {err}"))?;
        crate::store::write_atomic(path, &(text + "\n"))
            .map_err(|err| format!("Could not save imports: {err}"))
    }
}

fn imports_file(paths: &crate::config::AppPaths) -> PathBuf {
    paths.root.join("imports.json")
}

fn read_cache(shared: &Shared) -> ImportCache {
    let path = imports_file(&shared.paths);
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<ImportCache>(&text).ok())
        .unwrap_or_default()
}

impl Shared {
    /// The cached local library rows from `imports.json`.
    pub fn import_cache(&self) -> ImportCache {
        read_cache(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppPaths, Config, GameList};
    use crate::store::SessionStore;
    use std::sync::Arc;

    #[test]
    fn import_cache_round_trips_through_the_data_file() {
        let root = std::env::temp_dir().join(format!("gh-imports-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).expect("temp dir");
        let shared = Shared::new(
            AppPaths { root: root.clone() },
            Config::default(),
            GameList::load(root.join("games.json")),
            SessionStore::load(root.join("sessions.json")),
        );
        let cache = ImportCache {
            games_fetched: "2026-12-27".into(),
            games: vec![StoreGame {
                appid: "1145360".into(),
                name: "Hades".into(),
                hours: Some(85.3),
                hours_last_two_weeks: Some(2.4),
            }],
        };
        cache.save(&imports_file(&shared.paths)).expect("save");
        let loaded = shared.import_cache();
        assert_eq!(loaded, cache);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn save_cache_is_atomic_and_leaves_no_temp_files() {
        let root = std::env::temp_dir().join(format!("gh-imports-tmp-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).expect("temp dir");
        let path = root.join("imports.json");
        let cache = ImportCache::default();
        cache.save(&path).expect("save");
        let files: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(files, vec!["imports.json".to_string()]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn shared_import_cache_starts_empty() {
        let root = std::env::temp_dir().join(format!("gh-imports-empty-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).expect("temp dir");
        let shared: Arc<Shared> = Shared::new(
            AppPaths { root: root.clone() },
            Config::default(),
            GameList::load(root.join("games.json")),
            SessionStore::load(root.join("sessions.json")),
        );
        assert_eq!(shared.import_cache(), ImportCache::default());
        let _ = fs::remove_dir_all(root);
    }
}
