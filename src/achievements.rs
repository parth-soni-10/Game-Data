//! Real achievement progress per game, from Steam's public Web API when the
//! user has configured a Steam Web API key and SteamID64.
//!
//! Nothing is invented: when no key or ID is configured, or Steam refuses the
//! profile, the app shows an honest empty state. Progress is cached in
//! `achievements.json` with its source and fetch date.

use std::collections::BTreeMap;
use std::fs;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::shared::Shared;

pub const ACHIEVEMENT_SOURCE: &str = "Steam Web API";
pub const NO_ACHIEVEMENT_KEY_NOTE: &str =
    "No achievement data yet. Real per-game progress needs a Steam Web API key and SteamID64 in config.json; none is set, so nothing is shown.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Achievement {
    pub api_name: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub achieved: bool,
    /// Unix seconds when it was unlocked, when Steam reports one.
    #[serde(default)]
    pub unlock_time: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AchievementProgress {
    pub appid: String,
    pub game: String,
    pub source: String,
    pub fetched_at: String,
    pub unlocked: usize,
    pub total: usize,
    pub achievements: Vec<Achievement>,
}

impl AchievementProgress {
    pub fn label(&self) -> String {
        format!("{} / {} unlocked", self.unlocked, self.total)
    }
}

/// Steam Web API URL for one player's achievements in one app.
pub fn player_achievements_url(appid: &str, steam_id: &str, key: &str) -> Result<String, String> {
    let appid = appid.trim();
    if appid.is_empty() || !appid.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(
            "This game has no Steam app id, so Steam achievements cannot be looked up.".into(),
        );
    }
    let steam_id = steam_id.trim();
    if steam_id.is_empty() || !steam_id.chars().all(|ch| ch.is_ascii_digit()) {
        return Err("Add a numeric SteamID64 in config.json to load achievements.".into());
    }
    let key = key.trim();
    if key.is_empty() {
        return Err("Add a Steam Web API key in config.json to load achievements.".into());
    }
    Ok(format!(
        "https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/v0001/?appid={appid}&steamid={steam_id}&key={}&l=english",
        encode_query(key)
    ))
}

fn encode_query(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn parse_bool(value: Option<&serde_json::Value>) -> bool {
    match value {
        Some(serde_json::Value::Bool(flag)) => *flag,
        Some(serde_json::Value::Number(number)) => number.as_i64().unwrap_or(0) != 0,
        _ => false,
    }
}

/// Parse a Steam `GetPlayerAchievements` response. A private profile or a game
/// without stats returns Steam's own error text as an error.
pub fn parse_player_achievements(
    body: &str,
    appid: &str,
    game: &str,
    fetched_at: &str,
) -> Result<AchievementProgress, String> {
    let value: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| "Steam returned an unreadable achievements response.".to_string())?;
    let stats = value
        .get("playerstats")
        .ok_or_else(|| "Steam returned no achievement data for this game.".to_string())?;
    if stats.get("success").and_then(|v| v.as_i64()) == Some(0)
        || stats.get("error").is_some()
        || stats.get("achievements").is_none()
    {
        let reason = stats
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Steam has no achievement data for this profile and game.");
        return Err(format!("Steam: {reason}"));
    }
    let list = stats
        .get("achievements")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Steam returned no achievement list.".to_string())?;
    let mut achievements = Vec::with_capacity(list.len());
    for item in list {
        let Some(api_name) = item.get("apiname").and_then(|v| v.as_str()) else {
            continue;
        };
        if api_name.trim().is_empty() {
            continue;
        }
        let achieved = parse_bool(item.get("achieved"));
        let unlock_time = item
            .get("unlocktime")
            .and_then(|v| v.as_i64())
            .filter(|time| *time > 0);
        achievements.push(Achievement {
            api_name: api_name.to_string(),
            name: item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            achieved,
            unlock_time: if achieved { unlock_time } else { None },
        });
    }
    if achievements.is_empty() {
        return Err("This game has no achievements on Steam.".into());
    }
    let unlocked = achievements.iter().filter(|item| item.achieved).count();
    let total = achievements.len();
    Ok(AchievementProgress {
        appid: appid.trim().to_string(),
        game: game.trim().to_string(),
        source: ACHIEVEMENT_SOURCE.into(),
        fetched_at: fetched_at.to_string(),
        unlocked,
        total,
        achievements,
    })
}

pub type AchievementCache = BTreeMap<String, AchievementProgress>;

fn cache_file(root: &std::path::Path) -> std::path::PathBuf {
    root.join("achievements.json")
}

pub fn load_cache(root: &std::path::Path) -> AchievementCache {
    fs::read_to_string(cache_file(root))
        .ok()
        .and_then(|text| serde_json::from_str::<AchievementCache>(&text).ok())
        .unwrap_or_default()
}

fn save_cache(root: &std::path::Path, cache: &AchievementCache) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cache)
        .map_err(|err| format!("Could not save achievements: {err}"))?;
    crate::store::write_atomic(&cache_file(root), &(text + "\n"))
        .map_err(|err| format!("Could not save achievements: {err}"))
}

/// True when both a Steam Web API key and SteamID64 are configured.
pub fn steam_achievements_configured(shared: &Shared) -> bool {
    let config = shared.config();
    !config.steam_api_key.trim().is_empty() && !config.steam_id.trim().is_empty()
}

fn fetch_one(shared: &Shared, appid: &str, game: &str) -> Result<AchievementProgress, String> {
    let config = shared.config();
    let url = player_achievements_url(appid, &config.steam_id, &config.steam_api_key)?;
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(25))
        .user_agent("GameHours/2 (+https://gamehours.pages.dev)")
        .build();
    let response = agent.get(&url).call().map_err(|err| match err {
        ureq::Error::Status(code, _) => format!("Steam could not be reached (HTTP {code})."),
        _ => "Steam could not be reached. Check the connection and try again.".into(),
    })?;
    let body = response
        .into_string()
        .map_err(|_| "Steam returned an unreadable achievements response.".to_string())?;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    parse_player_achievements(&body, appid, game, &today)
}

impl Shared {
    /// Cached real achievement progress per app id.
    pub fn achievement_cache(&self) -> AchievementCache {
        load_cache(&self.paths.root)
    }

    /// Cached progress for a game title or Steam app id.
    #[allow(dead_code)]
    pub fn achievements_for(&self, game: &str, appid: Option<&str>) -> Option<AchievementProgress> {
        let cache = self.achievement_cache();
        if let Some(appid) = appid {
            if let Some(progress) = cache.get(appid) {
                return Some(progress.clone());
            }
        }
        let key = game.trim().to_lowercase();
        cache
            .values()
            .find(|progress| progress.game.trim().to_lowercase() == key)
            .cloned()
    }

    /// Read real achievements for one game from the Steam Web API and cache
    /// them. Fails with a plain reason when no key/ID is configured or Steam
    /// has no public stats for the game.
    pub fn refresh_achievements(
        &self,
        appid: &str,
        game: &str,
    ) -> Result<AchievementProgress, String> {
        let config = self.config();
        if config.steam_api_key.trim().is_empty() || config.steam_id.trim().is_empty() {
            return Err(NO_ACHIEVEMENT_KEY_NOTE.into());
        }
        let progress = fetch_one(self, appid, game)?;
        let mut cache = load_cache(&self.paths.root);
        cache.insert(appid.trim().to_string(), progress.clone());
        save_cache(&self.paths.root, &cache)?;
        self.bump();
        Ok(progress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppPaths, Config, GameList};
    use crate::store::SessionStore;
    use std::sync::Arc;

    const SAMPLE: &str = r#"{
        "playerstats": {
            "steamID": "76561198000000000",
            "gameName": "Hades",
            "achievements": [
                {"apiname": "ACH_FIRST", "achieved": 1, "unlocktime": 1700000000},
                {"apiname": "ACH_SECOND", "achieved": 0, "unlocktime": 0},
                {"apiname": "ACH_THIRD", "achieved": 1, "unlocktime": 1700000100}
            ],
            "success": true
        }
    }"#;

    fn shared_at(root: &std::path::Path) -> Arc<Shared> {
        fs::create_dir_all(root).expect("temp dir");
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
    fn steam_response_counts_only_achieved_entries() {
        let progress =
            parse_player_achievements(SAMPLE, "1145360", "Hades", "2026-12-27").expect("parse");
        assert_eq!(progress.unlocked, 2);
        assert_eq!(progress.total, 3);
        assert_eq!(progress.label(), "2 / 3 unlocked");
        assert_eq!(progress.source, ACHIEVEMENT_SOURCE);
        assert_eq!(progress.achievements[0].unlock_time, Some(1700000000));
        assert_eq!(progress.achievements[1].unlock_time, None);
    }

    #[test]
    fn private_or_unavailable_stats_return_a_plain_error() {
        let private = r#"{"playerstats":{"error":"Profile is not public","success":0}}"#;
        let error =
            parse_player_achievements(private, "1145360", "Hades", "2026-12-27").unwrap_err();
        assert!(error.contains("Profile is not public"));
        let bad = parse_player_achievements("not json", "1145360", "Hades", "2026-12-27");
        assert!(bad.is_err());
        let no_stats = r#"{"playerstats":{"success":1,"achievements":[]}}"#;
        assert!(parse_player_achievements(no_stats, "1", "Game", "2026-12-27").is_err());
    }

    #[test]
    fn url_requires_real_ids_and_encodes_the_key() {
        let url = player_achievements_url("1145360", "76561198000000000", "abc+/=").unwrap();
        assert!(url.contains("appid=1145360"));
        assert!(url.contains("steamid=76561198000000000"));
        assert!(url.contains("key=abc%2B%2F%3D"));
        assert!(player_achievements_url("steam:1", "1", "k").is_err());
        assert!(player_achievements_url("1", "abc", "k").is_err());
        assert!(player_achievements_url("1", "76561198000000000", " ").is_err());
    }

    #[test]
    fn no_key_or_steam_id_shows_honest_empty_state_without_network() {
        let root = std::env::temp_dir().join(format!("gh-ach-empty-{}", uuid::Uuid::new_v4()));
        let shared = shared_at(&root);
        assert!(!steam_achievements_configured(&shared));
        let err = shared.refresh_achievements("1145360", "Hades").unwrap_err();
        assert_eq!(err, NO_ACHIEVEMENT_KEY_NOTE);
        assert!(shared.achievement_cache().is_empty());
        assert!(shared.achievements_for("Hades", Some("1145360")).is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn cached_progress_round_trips_and_matches_by_appid_or_title() {
        let root = std::env::temp_dir().join(format!("gh-ach-cache-{}", uuid::Uuid::new_v4()));
        let shared = shared_at(&root);
        let progress =
            parse_player_achievements(SAMPLE, "1145360", "Hades", "2026-12-27").expect("parse");
        let mut cache = AchievementCache::new();
        cache.insert("1145360".into(), progress.clone());
        save_cache(&root, &cache).expect("save");
        let loaded = load_cache(&root);
        assert_eq!(loaded.get("1145360"), Some(&progress));
        assert_eq!(
            shared.achievements_for("hades", None),
            Some(progress.clone())
        );
        assert_eq!(
            shared.achievements_for("Anything", Some("1145360")),
            Some(progress)
        );
        let _ = fs::remove_dir_all(root);
    }
}
