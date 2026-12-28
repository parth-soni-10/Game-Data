//! Real how-long-to-beat data from HowLongToBeat, cached locally with its
//! source and fetch date. No times are invented: a lookup that finds no match
//! or cannot reach the source returns a plain error and adds nothing.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::shared::Shared;

pub const LENGTH_SOURCE: &str = "HowLongToBeat";
const SEARCH_URL: &str = "https://howlongtobeat.com/api/search/site";
const INIT_URL: &str = "https://howlongtobeat.com/api/search/site/init";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameLength {
    pub game: String,
    #[serde(default)]
    pub hltb_id: Option<u64>,
    /// Main story time in seconds, when HowLongToBeat reports one.
    #[serde(default)]
    pub main_seconds: Option<i64>,
    /// Main story plus extras in seconds.
    #[serde(default)]
    pub extra_seconds: Option<i64>,
    /// Completionist time in seconds.
    #[serde(default)]
    pub completionist_seconds: Option<i64>,
    /// Real HowLongToBeat poll counts for each style, when returned.
    #[serde(default)]
    pub main_count: Option<u64>,
    #[serde(default)]
    pub extra_count: Option<u64>,
    #[serde(default)]
    pub completionist_count: Option<u64>,
    pub source: String,
    pub fetched_at: String,
}

/// The user's chosen HowLongToBeat length style for one game. The choice is
/// stored per game in extras.json; no time is invented when a style has no
/// real value or poll count yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LengthStyle {
    Main,
    MainPlusExtras,
    Completionist,
}

impl LengthStyle {
    pub const ALL: [LengthStyle; 3] = [
        LengthStyle::Main,
        LengthStyle::MainPlusExtras,
        LengthStyle::Completionist,
    ];

    pub fn key(self) -> &'static str {
        match self {
            LengthStyle::Main => "main",
            LengthStyle::MainPlusExtras => "main_plus",
            LengthStyle::Completionist => "completionist",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LengthStyle::Main => "Main story",
            LengthStyle::MainPlusExtras => "Main + extras",
            LengthStyle::Completionist => "Completionist",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "main" | "main_story" => Some(LengthStyle::Main),
            "main_plus" | "main_plus_extras" => Some(LengthStyle::MainPlusExtras),
            "completionist" | "complete" => Some(LengthStyle::Completionist),
            _ => None,
        }
    }

    pub fn seconds(self, length: &GameLength) -> Option<i64> {
        let raw = match self {
            LengthStyle::Main => length.main_seconds,
            LengthStyle::MainPlusExtras => length.extra_seconds,
            LengthStyle::Completionist => length.completionist_seconds,
        };
        raw.filter(|seconds| *seconds > 0)
    }

    pub fn poll_count(self, length: &GameLength) -> Option<u64> {
        let raw = match self {
            LengthStyle::Main => length.main_count,
            LengthStyle::MainPlusExtras => length.extra_count,
            LengthStyle::Completionist => length.completionist_count,
        };
        raw.filter(|count| *count > 0)
    }

    /// Selected style time and its real poll count, or a plain "not checked"
    /// note saying what HowLongToBeat did not return.
    pub fn summary(self, length: &GameLength) -> String {
        let time = match self.seconds(length) {
            Some(seconds) => format_length(Some(seconds)),
            None => "time not checked (HowLongToBeat did not publish it)".to_string(),
        };
        let polls = match self.poll_count(length) {
            Some(count) => format!(
                "{} poll{}",
                grouped_count(count),
                if count == 1 { "" } else { "s" }
            ),
            None => "poll count not checked (HowLongToBeat did not return a count)".to_string(),
        };
        format!("{}: {} - {}", self.label(), time, polls)
    }
}

fn grouped_count(count: u64) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

impl GameLength {
    pub fn summary(&self) -> String {
        format!(
            "Main {} · Main + extras {} · Completionist {}",
            format_length(self.main_seconds),
            format_length(self.extra_seconds),
            format_length(self.completionist_seconds)
        )
    }

    pub fn style_summary(&self, style: LengthStyle) -> String {
        style.summary(self)
    }
}

pub fn format_length(seconds: Option<i64>) -> String {
    let Some(seconds) = seconds.filter(|value| *value > 0) else {
        return "—".into();
    };
    let minutes = ((seconds + 30) / 60).max(1);
    let hours = minutes / 60;
    let rest = minutes % 60;
    match (hours, rest) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} m"),
    }
}

pub(crate) fn normalize_name(text: &str) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

fn positive_seconds(value: Option<&serde_json::Value>) -> Option<i64> {
    match value {
        Some(serde_json::Value::Number(number)) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|v| v.round() as i64))
            .filter(|v| *v > 0),
        Some(serde_json::Value::String(text)) => text.trim().parse::<i64>().ok().filter(|v| *v > 0),
        _ => None,
    }
}

fn positive_count(value: Option<&serde_json::Value>) -> Option<u64> {
    match value {
        Some(serde_json::Value::Number(number)) => number
            .as_u64()
            .or_else(|| number.as_f64().map(|v| v.round() as u64))
            .filter(|v| *v > 0),
        Some(serde_json::Value::String(text)) => text.trim().parse::<u64>().ok().filter(|v| *v > 0),
        _ => None,
    }
}

/// Parse a HowLongToBeat `/api/search/site` response. Prefers an exact title
/// match, otherwise uses the first returned game. Missing times stay `None`.
pub fn parse_hltb_search(body: &str, query: &str, fetched_at: &str) -> Result<GameLength, String> {
    let value: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| "HowLongToBeat returned an unreadable response.".to_string())?;
    let entries = value
        .get("data")
        .and_then(|data| data.as_array())
        .ok_or_else(|| "HowLongToBeat returned no search results.".to_string())?;
    if entries.is_empty() {
        return Err(format!(
            "HowLongToBeat has no match for \"{}\".",
            query.trim()
        ));
    }
    let wanted = normalize_name(query);
    let picked = entries
        .iter()
        .find(|entry| {
            entry
                .get("game_name")
                .and_then(|name| name.as_str())
                .map(|name| normalize_name(name) == wanted)
                .unwrap_or(false)
        })
        .unwrap_or(&entries[0]);
    let Some(name) = picked.get("game_name").and_then(|name| name.as_str()) else {
        return Err("HowLongToBeat returned a game without a name.".to_string());
    };
    let main_seconds = positive_seconds(picked.get("comp_main"));
    let extra_seconds = positive_seconds(picked.get("comp_plus"));
    let completionist_seconds = positive_seconds(picked.get("comp_100"));
    if main_seconds.is_none() && extra_seconds.is_none() && completionist_seconds.is_none() {
        return Err(format!(
            "HowLongToBeat has no times for \"{}\" yet.",
            name.trim()
        ));
    }
    Ok(GameLength {
        game: name.trim().to_string(),
        hltb_id: picked.get("game_id").and_then(|id| id.as_u64()),
        main_seconds,
        extra_seconds,
        completionist_seconds,
        main_count: positive_count(picked.get("comp_main_count")),
        extra_count: positive_count(picked.get("comp_plus_count")),
        completionist_count: positive_count(picked.get("comp_100_count")),
        source: LENGTH_SOURCE.into(),
        fetched_at: fetched_at.to_string(),
    })
}

fn cache_file(root: &Path) -> std::path::PathBuf {
    root.join("lengths.json")
}

pub fn load_cache(root: &Path) -> BTreeMap<String, GameLength> {
    fs::read_to_string(cache_file(root))
        .ok()
        .and_then(|text| serde_json::from_str::<BTreeMap<String, GameLength>>(&text).ok())
        .unwrap_or_default()
}

fn save_cache(root: &Path, cache: &BTreeMap<String, GameLength>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cache)
        .map_err(|err| format!("Could not save game lengths: {err}"))?;
    crate::store::write_atomic(&cache_file(root), &(text + "\n"))
        .map_err(|err| format!("Could not save game lengths: {err}"))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(25))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) GameHours/2")
        .build()
}

fn search_body(query: &str) -> serde_json::Value {
    let terms: Vec<&str> = query
        .split_whitespace()
        .filter(|word| !word.is_empty())
        .collect();
    serde_json::json!({
        "searchType": "games",
        "searchTerms": terms,
        "searchPage": 1,
        "size": 5,
        "searchOptions": {
            "games": {
                "userId": 0,
                "platform": "",
                "sortCategory": "popular",
                "rangeCategory": "main",
                "rangeTime": { "min": 0, "max": 0 },
                "gameplay": { "perspective": "", "flow": "", "genre": "" },
                "year": { "mode": "include", "values": [] },
                "modifier": ""
            },
            "users": { "sortCategory": "postcount" },
            "lists": { "sortCategory": "follows" },
            "filter": "",
            "sort": 0,
            "randomizer": 0
        },
        "useCache": true
    })
}

fn fetch_token() -> Result<String, String> {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let url = format!("{INIT_URL}?t={millis}");
    let response = agent()
        .get(&url)
        .set("Referer", "https://howlongtobeat.com/")
        .call()
        .map_err(|err| match err {
            ureq::Error::Status(code, _) => {
                format!("HowLongToBeat could not be reached (HTTP {code}).")
            }
            _ => "HowLongToBeat could not be reached. Check the connection and try again.".into(),
        })?;
    let body = response
        .into_string()
        .map_err(|_| "HowLongToBeat returned an unreadable search init.".to_string())?;
    let value: serde_json::Value = serde_json::from_str(&body)
        .map_err(|_| "HowLongToBeat returned an unreadable search init.".to_string())?;
    value
        .get("token")
        .and_then(|token| token.as_str())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "HowLongToBeat did not return a search token.".to_string())
}

fn search_once(token: &str, body: &serde_json::Value) -> Result<String, (u16, String)> {
    let response = agent()
        .post(SEARCH_URL)
        .set("Content-Type", "application/json")
        .set("Accept", "application/json")
        .set("Origin", "https://howlongtobeat.com")
        .set("Referer", "https://howlongtobeat.com/")
        .set("x-auth-token", token)
        .send_json(body.clone());
    match response {
        Ok(response) => response.into_string().map_err(|_| {
            (
                500,
                "HowLongToBeat returned an unreadable response.".to_string(),
            )
        }),
        Err(ureq::Error::Status(code, response)) => {
            let text = response
                .into_string()
                .unwrap_or_else(|_| format!("HowLongToBeat answered HTTP {code}."));
            Err((code, text))
        }
        Err(_) => Err((
            0,
            "HowLongToBeat could not be reached. Check the connection and try again.".to_string(),
        )),
    }
}

/// Live lookup against HowLongToBeat. Two real requests: a search token and
/// the search itself; retries once with a fresh token when the token expired.
fn fetch_length(query: &str) -> Result<String, String> {
    let body = search_body(query);
    let mut token = fetch_token()?;
    match search_once(&token, &body) {
        Ok(text) => Ok(text),
        Err((403, _)) => {
            token = fetch_token()?;
            search_once(&token, &body).map_err(|(code, text)| {
                if code == 429 {
                    "HowLongToBeat asked to slow down. Try again in a minute.".into()
                } else if code == 0 {
                    text
                } else {
                    format!("HowLongToBeat lookup failed (HTTP {code}).")
                }
            })
        }
        Err((429, _)) => Err("HowLongToBeat asked to slow down. Try again in a minute.".into()),
        Err((0, text)) => Err(text),
        Err((code, _)) => Err(format!("HowLongToBeat lookup failed (HTTP {code}).")),
    }
}

/// Look up a cached length by game title using the same normalised key.
pub fn lookup_length<'a>(
    cache: &'a BTreeMap<String, GameLength>,
    game: &str,
) -> Option<&'a GameLength> {
    let key = normalize_name(game);
    cache.get(&key)
}

impl Shared {
    /// Cached game lengths keyed by normalised title.
    pub fn length_cache(&self) -> BTreeMap<String, GameLength> {
        load_cache(&self.paths.root)
    }

    /// Cached length entry for a game title.
    #[allow(dead_code)]
    pub fn cached_length(&self, game: &str) -> Option<GameLength> {
        self.length_cache().get(&normalize_name(game)).cloned()
    }

    /// Look one game name up on HowLongToBeat and cache the result with its
    /// source and date. A cached entry is reused for the same normalised title.
    pub fn lookup_game_length(&self, query: &str) -> Result<GameLength, String> {
        let query = query.trim();
        if query.is_empty() {
            return Err("Enter a game name to look up.".into());
        }
        let key = normalize_name(query);
        if key.is_empty() {
            return Err("Enter a game name with letters or numbers.".into());
        }
        if let Some(cached) = self.length_cache().get(&key) {
            return Ok(cached.clone());
        }
        let body = fetch_length(query)?;
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let length = parse_hltb_search(&body, query, &today)?;
        let mut cache = load_cache(&self.paths.root);
        cache.insert(key, length.clone());
        save_cache(&self.paths.root, &cache)?;
        self.bump();
        Ok(length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppPaths, Config, GameList};
    use crate::store::SessionStore;
    use std::sync::Arc;

    const SAMPLE: &str = r#"{
        "color": "blue",
        "category": "games",
        "count": 2,
        "pageCurrent": 1,
        "pageSize": 5,
        "data": [
            {"game_id": 87492, "game_name": "Disney's Hades Challenge", "comp_main": 3600, "comp_plus": 0, "comp_100": 0},
            {"game_id": 62941, "game_name": "Hades", "comp_main": 85054, "comp_plus": 175351, "comp_100": 342921, "comp_main_count": 2316, "comp_plus_count": 5663, "comp_100_count": 1939}
        ]
    }"#;

    fn shared_at(root: &Path) -> Arc<Shared> {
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
    fn hltb_parser_prefers_the_exact_title_and_keeps_real_times() {
        let length = parse_hltb_search(SAMPLE, "hades", "2026-12-27").expect("parse");
        assert_eq!(length.game, "Hades");
        assert_eq!(length.hltb_id, Some(62941));
        assert_eq!(length.main_seconds, Some(85054));
        assert_eq!(length.extra_seconds, Some(175351));
        assert_eq!(length.completionist_seconds, Some(342921));
        assert_eq!(length.main_count, Some(2316));
        assert_eq!(length.extra_count, Some(5663));
        assert_eq!(length.completionist_count, Some(1939));
        assert_eq!(length.source, LENGTH_SOURCE);
        assert_eq!(length.fetched_at, "2026-12-27");
        assert_eq!(
            length.summary(),
            "Main 23 h 38 m · Main + extras 48 h 43 m · Completionist 95 h 15 m"
        );
        assert_eq!(
            length.style_summary(LengthStyle::MainPlusExtras),
            "Main + extras: 48 h 43 m - 5,663 polls"
        );
        assert_eq!(
            length.style_summary(LengthStyle::Completionist),
            "Completionist: 95 h 15 m - 1,939 polls"
        );
    }

    #[test]
    fn hltb_parser_keeps_missing_times_empty_and_reports_no_match() {
        let only_main = r#"{"data":[{"game_id":1,"game_name":"Short Game","comp_main":7200,"comp_plus":0,"comp_100":null}]}"#;
        let length = parse_hltb_search(only_main, "Short Game", "2026-12-27").expect("parse");
        assert_eq!(length.main_seconds, Some(7200));
        assert_eq!(length.extra_seconds, None);
        assert_eq!(length.completionist_seconds, None);
        assert_eq!(length.main_count, None);
        assert_eq!(length.extra_count, None);
        assert_eq!(length.completionist_count, None);
        assert_eq!(format_length(length.extra_seconds), "—");
        assert_eq!(
            length.style_summary(LengthStyle::Main),
            "Main story: 2 h - poll count not checked (HowLongToBeat did not return a count)"
        );
        assert_eq!(
            length.style_summary(LengthStyle::MainPlusExtras),
            "Main + extras: time not checked (HowLongToBeat did not publish it) - poll count not checked (HowLongToBeat did not return a count)"
        );
        let counts = r#"{"data":[{"game_name":"Counted","comp_main":3600,"comp_main_count":"42","comp_plus_count":0}]}"#;
        let counted = parse_hltb_search(counts, "Counted", "2026-12-27").expect("parse");
        assert_eq!(counted.main_count, Some(42));
        assert_eq!(counted.extra_count, None);
        assert_eq!(
            counted.style_summary(LengthStyle::Main),
            "Main story: 1 h - 42 polls"
        );
        assert_eq!(
            LengthStyle::from_key(" MAIN_PLUS "),
            Some(LengthStyle::MainPlusExtras)
        );
        assert_eq!(LengthStyle::from_key("bad"), None);
        assert_eq!(LengthStyle::ALL.len(), 3);
        let empty = r#"{"data":[]}"#;
        assert!(parse_hltb_search(empty, "Unknown", "2026-12-27").is_err());
        let no_times = r#"{"data":[{"game_name":"Upcoming","comp_main":0}]}"#;
        assert!(parse_hltb_search(no_times, "Upcoming", "2026-12-27").is_err());
        assert!(parse_hltb_search("not json", "Hades", "2026-12-27").is_err());
    }

    #[test]
    fn length_formatting_is_readable() {
        assert_eq!(format_length(Some(60 * 42)), "42 min");
        assert_eq!(format_length(Some(3600 * 2)), "2 h");
        assert_eq!(format_length(Some(3600 + 60 * 5)), "1 h 5 m");
        assert_eq!(format_length(None), "—");
        assert_eq!(format_length(Some(0)), "—");
    }

    #[test]
    fn length_cache_round_trips_and_normalises_the_title() {
        let root = std::env::temp_dir().join(format!("gh-lengths-{}", uuid::Uuid::new_v4()));
        let shared = shared_at(&root);
        let length = parse_hltb_search(SAMPLE, "Hades", "2026-12-27").expect("parse");
        let mut cache = BTreeMap::new();
        cache.insert(normalize_name("Hades"), length.clone());
        save_cache(&root, &cache).expect("save");
        assert_eq!(shared.cached_length("  HADES!! "), Some(length.clone()));
        // A cached title returns at once without the network.
        assert_eq!(shared.lookup_game_length("hades").expect("cached"), length);
        assert!(shared.lookup_game_length("   ").is_err());
        let _ = fs::remove_dir_all(root);
    }
}
