use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::store::Session;

pub fn appid_for_record(record: &Session, by_name: &HashMap<String, String>) -> Option<String> {
    if let Some(value) = record.extra.get("appid").and_then(Value::as_str) {
        let value = value.trim();
        if !value.is_empty() && value.chars().all(|ch| ch.is_ascii_digit()) {
            return Some(value.to_string());
        }
    }
    by_name.get(&record.game.to_lowercase()).cloned()
}

pub fn url(appid: &str) -> String {
    format!("https://cdn.akamai.steamstatic.com/steam/apps/{appid}/header.jpg")
}

pub fn cache_path(root: &Path, appid: &str) -> PathBuf {
    root.join("covers").join(format!("{appid}.jpg"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;

    fn session(game: &str, extra: Map<String, Value>) -> Session {
        Session {
            id: "s".into(),
            game: game.into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra,
        }
    }

    #[test]
    fn appid_comes_from_extra_or_library_name() {
        let mut extra = Map::new();
        extra.insert("appid".into(), Value::String("730".into()));
        assert_eq!(
            appid_for_record(&session("Counter-Strike 2", extra), &HashMap::new()),
            Some("730".to_string())
        );
        let by_name = HashMap::from([("counter-strike 2".to_string(), "730".to_string())]);
        assert_eq!(
            appid_for_record(&session("Counter-Strike 2", Map::new()), &by_name),
            Some("730".to_string())
        );
        assert_eq!(
            appid_for_record(&session("Not Steam", Map::new()), &by_name),
            None
        );
    }

    #[test]
    fn cover_urls_and_paths_are_stable() {
        assert_eq!(
            url("570"),
            "https://cdn.akamai.steamstatic.com/steam/apps/570/header.jpg"
        );
        assert_eq!(
            cache_path(Path::new("data"), "570"),
            Path::new("data/covers/570.jpg")
        );
    }
}
