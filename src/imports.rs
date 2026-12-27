//! Read-only store-account imports.
//!
//! The importer never writes to a store and never asks for a password. It only
//! reads public data: for Steam, the public Community games XML of a profile
//! (owned games and recorded play time). Other stores have no public read-only
//! source, so they are reported honestly instead of being faked.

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

/// Every source considered for the import screen. Only Steam has a public
/// read-only path that works without an account sign-in.
pub const IMPORT_SOURCES: [ImportSource; 3] = [
    ImportSource {
        id: "steam",
        label: "Steam",
        available: true,
        note: "Public profile: owned games and recorded play time, no sign-in.",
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
    /// ISO date when the Steam games list was read.
    pub games_fetched: String,
    /// ISO date when the Steam wishlist was read.
    pub wishlist_fetched: String,
    pub games: Vec<StoreGame>,
    pub wishlist: Vec<StoreGame>,
}

impl ImportCache {
    fn save(&self, path: &PathBuf) -> Result<(), String> {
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

/// Public Steam Community URL for a profile's owned games XML. Read-only GET.
pub fn steam_games_url(raw_account: &str) -> Result<String, String> {
    let (is_id, value) = normalize_steam_account(raw_account)?;
    let kind = if is_id { "profiles" } else { "id" };
    Ok(format!(
        "https://steamcommunity.com/{kind}/{value}/games?tab=all&xml=1"
    ))
}

/// Steam public wishlist data URL for a profile. Read-only GET.
pub fn steam_wishlist_url(raw_account: &str) -> Result<String, String> {
    let (is_id, value) = normalize_steam_account(raw_account)?;
    let kind = if is_id { "profiles" } else { "id" };
    Ok(format!(
        "https://store.steampowered.com/wishlist/{kind}/{value}/wishlistdata/?p=0"
    ))
}

fn decode_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let Some(end) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            value if value.starts_with("#x") || value.starts_with("#X") => {
                u32::from_str_radix(&value[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            value if value.starts_with('#') => {
                value[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn strip_cdata(text: &str) -> String {
    let trimmed = text.trim();
    if let Some(inner) = trimmed
        .strip_prefix("<![CDATA[")
        .and_then(|rest| rest.strip_suffix("]]>"))
    {
        return inner.to_string();
    }
    decode_xml(trimmed)
}

fn tag_text(block: &str, tag: &str) -> Option<String> {
    let open_plain = format!("<{tag}>");
    let open_attr = format!("<{tag} ");
    let close = format!("</{tag}>");
    let (start, open_len) = if let Some(index) = block.find(&open_plain) {
        (index, open_plain.len())
    } else if let Some(index) = block.find(&open_attr) {
        let after = block[index..].find('>')? + index + 1;
        (after, 0)
    } else {
        return None;
    };
    let value_start = if open_len == 0 {
        start
    } else {
        start + open_len
    };
    let end = block[value_start..].find(&close)? + value_start;
    let raw = &block[value_start..end];
    // Self-closing empty tags carry no value.
    if raw.trim().is_empty() {
        return None;
    }
    Some(strip_cdata(raw))
}

fn parse_hours(raw: Option<String>) -> Option<f64> {
    let text = raw?;
    let value = text.trim().replace(',', "");
    let hours = value.parse::<f64>().ok()?;
    (hours.is_finite() && hours >= 0.0).then_some(hours)
}

/// Parse the public Steam Community games XML list. Private or unknown
/// profiles return an `<error>` element and are reported, never guessed.
pub fn parse_steam_games_xml(xml: &str) -> Result<Vec<StoreGame>, String> {
    if let Some(error) = tag_text(xml, "error") {
        let message = error.trim();
        if !message.is_empty() {
            return Err(format!("Steam: {message}"));
        }
    }
    let mut games = Vec::new();
    for block in xml.split("<game>").skip(1) {
        let block = block.split("</game>").next().unwrap_or(block);
        let Some(appid) = tag_text(block, "appID") else {
            continue;
        };
        let Some(name) = tag_text(block, "name") else {
            continue;
        };
        let appid = appid.trim().to_string();
        let name = name.trim().to_string();
        if appid.is_empty() || name.is_empty() {
            continue;
        }
        games.push(StoreGame {
            appid,
            name,
            hours: parse_hours(tag_text(block, "hoursOnRecord")),
            hours_last_two_weeks: parse_hours(tag_text(block, "hoursLast2Weeks")),
        });
    }
    if games.is_empty() {
        return Err("Steam returned no public games for this profile. Check the profile name and that the game details are public.".into());
    }
    games.sort_by(|a, b| {
        b.hours
            .unwrap_or(0.0)
            .partial_cmp(&a.hours.unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(games)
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
    items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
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

/// Fetch one public Steam games list and cache it. Read-only: it never sends
/// anything except the GET request.
fn fetch_steam_games(account: &str) -> Result<Vec<StoreGame>, String> {
    let url = steam_games_url(account)?;
    let response = http_agent().get(&url).call().map_err(|err| match err {
        ureq::Error::Status(code, _) => format!("Steam could not be reached (HTTP {code})."),
        _ => "Steam could not be reached. Check the connection and try again.".into(),
    })?;
    if response.get_url().contains("/login/") {
        return Err("Steam asked for a sign-in: the profile or its game details are private. Make the profile public and try again.".into());
    }
    let xml = response
        .into_string()
        .map_err(|_| "Steam returned an unreadable games list.".to_string())?;
    parse_steam_games_xml(&xml)
}

/// Live account steps are not run until an account is supplied. The parser,
/// URL builder and cache are complete and tested; this reports honestly when
/// the network call fails.
pub fn steam_import_unverified_note() -> &'static str {
    "No Steam account was supplied for a live import check. The public path is built and tested with fixtures."
}

impl Shared {
    /// The cached result of the last store imports.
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

    /// Read the public Steam games list for one profile and save it in
    /// `imports.json`. Read-only; no password and no store writes.
    pub fn import_steam_games(&self, account: &str) -> Result<String, String> {
        let (_, normalized) = normalize_steam_account(account)?;
        let games = fetch_steam_games(&normalized)?;
        let mut cache = read_cache(self);
        cache.steam_account = normalized;
        cache.games_fetched = chrono::Local::now().format("%Y-%m-%d").to_string();
        cache.games = games;
        cache.save(&imports_file(&self.paths))?;
        self.bump();
        Ok(format!(
            "Imported {} owned Steam games (public profile, read-only).",
            cache.games.len()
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
    fn steam_games_xml_reads_owned_games_and_hours() {
        let xml = r#"<?xml version="1.0"?>
<gamesList>
  <steamID64>76561198000000000</steamID64>
  <games>
    <game>
      <appID>1145360</appID>
      <name><![CDATA[Hades]]></name>
      <hoursLast2Weeks>2.4</hoursLast2Weeks>
      <hoursOnRecord>85.3</hoursOnRecord>
    </game>
    <game>
      <appID>730</appID>
      <name>Counter-Strike &amp; Friends</name>
      <hoursOnRecord>1,234.5</hoursOnRecord>
    </game>
    <game>
      <appID>400</appID>
      <name>Portal</name>
    </game>
  </games>
</gamesList>"#;
        let games = parse_steam_games_xml(xml).expect("parse");
        assert_eq!(games.len(), 3);
        assert_eq!(games[0].name, "Counter-Strike & Friends");
        assert_eq!(games[0].hours, Some(1234.5));
        assert_eq!(games[1].name, "Hades");
        assert_eq!(games[1].hours, Some(85.3));
        assert_eq!(games[1].hours_last_two_weeks, Some(2.4));
        assert_eq!(games[2].hours, None);
    }

    #[test]
    fn steam_games_xml_reports_private_profiles() {
        let xml = "<gamesList><error><![CDATA[The profile is private]]></error></gamesList>";
        let error = parse_steam_games_xml(xml).unwrap_err();
        assert!(error.contains("The profile is private"));
        let empty = "<gamesList><games></games></gamesList>";
        assert!(parse_steam_games_xml(empty).is_err());
    }

    #[test]
    fn steam_account_urls_accept_names_ids_and_profile_links() {
        assert_eq!(
            steam_games_url("76561198000000000").unwrap(),
            "https://steamcommunity.com/profiles/76561198000000000/games?tab=all&xml=1"
        );
        assert_eq!(
            steam_games_url("parth_soni").unwrap(),
            "https://steamcommunity.com/id/parth_soni/games?tab=all&xml=1"
        );
        assert_eq!(
            steam_games_url("https://steamcommunity.com/id/parth_soni/games/").unwrap(),
            "https://steamcommunity.com/id/parth_soni/games?tab=all&xml=1"
        );
        assert_eq!(
            steam_games_url("https://steamcommunity.com/profiles/76561198000000000").unwrap(),
            "https://steamcommunity.com/profiles/76561198000000000/games?tab=all&xml=1"
        );
        assert!(steam_games_url("bad name!").is_err());
        assert!(steam_games_url("   ").is_err());
    }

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
        assert!(steam_import_unverified_note().contains("No Steam account"));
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
