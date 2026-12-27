//! Read-only Steam wishlist import.
//!
//! The importer never writes to a store and never asks for a password. It reads
//! only the public Steam wishlist JSON. Owned-games import was removed; other
//! stores have no public read-only source, so they are reported honestly.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::shared::Shared;

/// One owned game read from a store library.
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

/// A read-only import source and its real status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportSource {
    pub id: &'static str,
    pub label: &'static str,
    pub available: bool,
    pub note: &'static str,
}

/// Sources listed for the import screen. Steam wishes use a public profile;
/// other stores have no public read-only library API.
pub const IMPORT_SOURCES: [ImportSource; 3] = [
    ImportSource {
        id: "steam",
        label: "Steam",
        available: true,
        note: "Public Steam wishlist only; owned-games import was removed. No sign-in.",
    },
    ImportSource {
        id: "epic",
        label: "Epic Games",
        available: false,
        note: "Blocked: Epic has no public read-only library API; it needs an account sign-in.",
    },
    ImportSource {
        id: "gog",
        label: "GOG",
        available: false,
        note: "Blocked: GOG has no public read-only library API; it needs an account sign-in.",
    },
];

/// Console playtime sources checked for a real read-only public path. None of
/// the three has one, so every entry is reported honestly as blocked instead
/// of inventing a source or fake playtime.
pub const CONSOLE_SOURCES: [ImportSource; 3] = [
    ImportSource {
        id: "xbox",
        label: "Xbox",
        available: false,
        note: "Blocked: Microsoft has no public read-only playtime API; it needs a signed-in Xbox account.",
    },
    ImportSource {
        id: "playstation",
        label: "PlayStation",
        available: false,
        note: "Blocked: Sony has no public read-only playtime API.",
    },
    ImportSource {
        id: "switch",
        label: "Nintendo Switch",
        available: false,
        note: "Blocked: Nintendo has no public read-only playtime API (the Parental Controls app needs a signed-in account).",
    },
];

/// Cached result of the last read-only imports, saved in `imports.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportCache {
    pub steam_account: String,
    /// Legacy date from the removed owned-games import; kept for old files.
    #[serde(default)]
    pub games_fetched: String,
    /// ISO date when the Steam wishlist was read.
    pub wishlist_fetched: String,
    /// Legacy owned-game rows used only by existing local audits/achievements.
    #[serde(default)]
    pub games: Vec<StoreGame>,
    pub wishlist: Vec<StoreGame>,
}

impl ImportCache {
    fn save(&self, path: &std::path::Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self)
            .map_err(|err| format!("Could not save imports: {err}"))?;
        crate::store::write_atomic(path, &(text + "\n"))
            .map_err(|err| format!("Could not save imports: {err}"))
    }
}

/// Unique token from the public Steam URL-safe characters.
fn valid_account(account: &str) -> bool {
    (2..=64).contains(&account.len())
        && account
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

/// Accept a SteamID64, a vanity name, or a pasted Steam Community profile URL.
/// Returns `(is_steamid64, value)` or a plain reason.
pub fn normalize_steam_account(raw: &str) -> Result<(bool, String), String> {
    let text = raw.trim();
    if text.is_empty() {
        return Err("Enter a Steam profile name or SteamID64.".into());
    }
    let trimmed = text
        .trim_end_matches('/')
        .rsplit('/')
        .find(|part| !part.is_empty() && *part != "games")
        .unwrap_or(text);
    // A pasted URL ends with /id/<vanity> or /profiles/<steamid64>.
    let candidate = if text.contains("steamcommunity.com/") {
        let lower = text.to_lowercase();
        if let Some(index) = lower.find("/profiles/") {
            let rest = &text[index + "/profiles/".len()..];
            rest.split(['/', '?', '#']).next().unwrap_or("")
        } else if let Some(index) = lower.find("/id/") {
            let rest = &text[index + "/id/".len()..];
            rest.split(['/', '?', '#']).next().unwrap_or("")
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    if candidate.is_empty() {
        return Err("Enter a Steam profile name or SteamID64.".into());
    }
    if candidate.len() == 17 && candidate.chars().all(|ch| ch.is_ascii_digit()) {
        return Ok((true, candidate.to_string()));
    }
    if !valid_account(candidate) {
        return Err(
            "Use a Steam profile name (letters, numbers, _ or -) or a 17-digit SteamID64.".into(),
        );
    }
    Ok((false, candidate.to_string()))
}

/// Steam public wishlist data URL for a profile. Read-only GET.
pub fn steam_wishlist_url(raw_account: &str) -> Result<String, String> {
    let (is_id, value) = normalize_steam_account(raw_account)?;
    let kind = if is_id { "profiles" } else { "id" };
    Ok(format!(
        "https://store.steampowered.com/wishlist/{kind}/{value}/wishlistdata/?p=0"
    ))
}

/// Parse the public Steam wishlist JSON. Items are keyed by app id.
pub fn parse_steam_wishlist(json: &str) -> Result<Vec<StoreGame>, String> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|_| "Steam returned an unreadable wishlist.".to_string())?;
    let Some(map) = value.as_object() else {
        return Err("This Steam wishlist is not public or is empty.".into());
    };
    let mut items = Vec::new();
    for (key, item) in map {
        let Some(object) = item.as_object() else {
            continue;
        };
        let Some(name) = object.get("name").and_then(|value| value.as_str()) else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() || !key.chars().all(|ch| ch.is_ascii_digit()) {
            continue;
        }
        items.push(StoreGame {
            appid: key.clone(),
            name: name.to_string(),
            hours: None,
            hours_last_two_weeks: None,
        });
    }
    if items.is_empty() {
        return Err(
            "This Steam wishlist is empty or private. Set the wishlist to public and try again."
                .into(),
        );
    }
    items.sort_by_key(|item| item.name.to_lowercase());
    Ok(items)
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

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(25))
        .user_agent("GameHours/2 (+https://gamehours.pages.dev)")
        .build()
}

impl Shared {
    /// The cached result of the last read-only imports.
    pub fn import_cache(&self) -> ImportCache {
        read_cache(self)
    }

    /// Read the public Steam wishlist for one profile and save it in
    /// `imports.json`. Read-only; no sign-in and no store writes.
    pub fn import_steam_wishlist(&self, account: &str) -> Result<String, String> {
        let (_, normalized) = normalize_steam_account(account)?;
        let url = steam_wishlist_url(&normalized)?;
        let response = http_agent()
            .get(&url)
            .set("Accept", "application/json")
            .call()
            .map_err(|err| match err {
                ureq::Error::Status(code, _) => {
                    format!("Steam wishlist could not be reached (HTTP {code}).")
                }
                _ => "Steam wishlist could not be reached. Check the connection and try again."
                    .into(),
            })?;
        let body = response
            .into_string()
            .map_err(|_| "Steam returned an unreadable wishlist.".to_string())?;
        let items = parse_steam_wishlist(&body)?;
        let mut cache = read_cache(self);
        if cache.steam_account.trim().is_empty() {
            cache.steam_account = normalized;
        }
        cache.wishlist_fetched = chrono::Local::now().format("%Y-%m-%d").to_string();
        cache.wishlist = items;
        cache.save(&imports_file(&self.paths))?;
        self.bump();
        Ok(format!(
            "Imported {} games from the public Steam wishlist (read-only).",
            cache.wishlist.len()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppPaths, Config, GameList};
    use crate::store::SessionStore;
    use std::sync::Arc;

    #[test]
    fn steam_wishlist_parses_items_and_rejects_private_or_empty_lists() {
        let json = r#"{
            "1145360": {"name": "Hades II", "capsule": "x.jpg"},
            "620": {"name": "Portal 2"},
            "success": 2
        }"#;
        let items = parse_steam_wishlist(json).expect("parse");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "Hades II");
        assert_eq!(items[0].appid, "1145360");
        assert_eq!(items[1].name, "Portal 2");
        assert!(parse_steam_wishlist("null").is_err());
        assert!(parse_steam_wishlist(r#"{"success":2}"#).is_err());
        assert!(parse_steam_wishlist("not json").is_err());
        assert_eq!(
            steam_wishlist_url("parth_soni").unwrap(),
            "https://store.steampowered.com/wishlist/id/parth_soni/wishlistdata/?p=0"
        );
        assert_eq!(
            steam_wishlist_url("76561198000000000").unwrap(),
            "https://store.steampowered.com/wishlist/profiles/76561198000000000/wishlistdata/?p=0"
        );
    }

    #[test]
    fn import_sources_report_only_steam_as_available() {
        assert_eq!(IMPORT_SOURCES.len(), 3);
        let steam = IMPORT_SOURCES.iter().find(|s| s.id == "steam").unwrap();
        assert!(steam.available);
        for source in IMPORT_SOURCES.iter().filter(|s| s.id != "steam") {
            assert!(!source.available, "{}", source.id);
            assert!(source.note.starts_with("Blocked:"), "{}", source.id);
        }
    }

    #[test]
    fn every_console_is_reported_with_no_public_source() {
        let names: Vec<&str> = CONSOLE_SOURCES.iter().map(|s| s.id).collect();
        assert_eq!(names, ["xbox", "playstation", "switch"]);
        for source in CONSOLE_SOURCES {
            assert!(
                !source.available,
                "{} must not pretend to have a source",
                source.id
            );
            assert!(
                source.note.starts_with("Blocked:"),
                "{}: {}",
                source.id,
                source.note
            );
            assert!(
                source.note.contains("no public read-only"),
                "{}: {}",
                source.id,
                source.note
            );
        }
    }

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
            steam_account: "parth_soni".into(),
            games_fetched: "2026-12-27".into(),
            wishlist_fetched: "2026-12-27".into(),
            games: vec![StoreGame {
                appid: "1145360".into(),
                name: "Hades".into(),
                hours: Some(85.3),
                hours_last_two_weeks: Some(2.4),
            }],
            wishlist: vec![StoreGame {
                appid: "1145361".into(),
                name: "Hades II".into(),
                hours: None,
                hours_last_two_weeks: None,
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
