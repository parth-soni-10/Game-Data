use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha1::{Digest, Sha1};

use crate::store::Session;

/// Steam's store search. No key, no account, and it returns the app id with
/// each result, so a title can be resolved to cover art offline once.
pub const SEARCH_URL: &str = "https://store.steampowered.com/api/storesearch/";

/// The largest cover Steam serves: 1200x1800 (the 2x library poster).
pub const LARGEST: &str = "library_600x900_2x.jpg";

/// Then the plain poster, a wide capsule, and finally the old header.
pub const FALLBACKS: &[&str] = &[
    LARGEST,
    "library_600x900.jpg",
    "capsule_616x353.jpg",
    "header.jpg",
];

/// Words added by stores and repack groups that do not change the game.
const NOISE: &[&str] = &[
    "repack",
    "repacks",
    "fitgirl",
    "dodi",
    "codex",
    "plaza",
    "skidrow",
    "empress",
    "razor1911",
    "reloaded",
    "prophet",
    "cpy",
    "goldberg",
    "steamemu",
    "onlinefix",
    "crack",
    "cracked",
    "elamigos",
    "tenoke",
    "masquerade",
    "hoodlum",
    "rune",
    "goggames",
    "multi",
    "uncut",
];

/// Edition words that may follow a game name. Only these may differ between
/// the folder name and the catalogue entry without failing the match.
const EDITION: &[&str] = &[
    "definitive",
    "deluxe",
    "ultimate",
    "complete",
    "gold",
    "premium",
    "standard",
    "enhanced",
    "remastered",
    "goty",
    "game",
    "of",
    "the",
    "year",
    "collection",
    "bundle",
    "directors",
    "cut",
    "special",
    "edition",
    // Repack folder suffixes. Only removed from the end of a name.
    "latest",
    "proper",
    "rip",
];

pub fn appid_for_record(record: &Session, by_name: &HashMap<String, String>) -> Option<String> {
    if let Some(value) = record.extra.get("appid").and_then(Value::as_str) {
        let value = value.trim();
        if !value.is_empty() && value.chars().all(|ch| ch.is_ascii_digit()) {
            return Some(value.to_string());
        }
    }
    by_name.get(&record.game.to_lowercase()).cloned()
}

/// Cover url for a Steam app id. This is the old wide header; use
/// [`asset_urls`] when the largest art is wanted.
pub fn url(appid: &str) -> String {
    format!("https://cdn.akamai.steamstatic.com/steam/apps/{appid}/header.jpg")
}

/// Public poster url for the web dashboard. It uses the Steam CDN host that
/// the site's Content-Security-Policy allows.
pub fn poster_url(appid: &str) -> String {
    format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/library_600x900.jpg")
}

/// True when a value is a non-empty Steam app id made only of digits.
pub fn is_appid(value: &str) -> bool {
    !value.is_empty() && value.chars().all(|ch| ch.is_ascii_digit())
}

/// Every candidate asset for an app id, largest first.
pub fn asset_urls(appid: &str) -> Vec<String> {
    FALLBACKS
        .iter()
        .map(|file| format!("https://cdn.akamai.steamstatic.com/steam/apps/{appid}/{file}"))
        .collect()
}

pub fn cache_path(root: &Path, appid: &str) -> PathBuf {
    root.join("covers").join(format!("{appid}.jpg"))
}

/// Stable key for a title, used as the cover file name.
pub fn title_key(title: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(normalize_title(title).as_bytes());
    hasher
        .finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn name_cache_path(root: &Path, title: &str) -> PathBuf {
    root.join("covers")
        .join(format!("title-{}.jpg", title_key(title)))
}

pub fn index_path(root: &Path) -> PathBuf {
    root.join("covers").join("titles.json")
}

pub fn load_index(root: &Path) -> HashMap<String, String> {
    fs::read_to_string(index_path(root))
        .ok()
        .and_then(|text| serde_json::from_str::<HashMap<String, String>>(&text).ok())
        .unwrap_or_default()
}

pub fn save_index(root: &Path, index: &HashMap<String, String>) -> std::io::Result<()> {
    let path = index_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(index).unwrap_or_else(|_| "{}".into()) + "\n";
    let tmp = path.with_extension("json.tmp");
    {
        let mut handle = fs::File::create(&tmp)?;
        handle.write_all(text.as_bytes())?;
        handle.flush()?;
        handle.sync_all()?;
    }
    fs::rename(tmp, path)
}

/// Lowercase, punctuation removed, repack markers and version strings dropped.
/// "FitGirl Repacks - Cyberpunk.2077.v1.63" becomes "cyberpunk 2077".
pub fn normalize_title(text: &str) -> String {
    static VERSION: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let version = VERSION.get_or_init(|| {
        // "v1.63", "1.0.2", "v3" — build numbers never change the game.
        regex::Regex::new(r"(?i)\bv?\d+(?:[._]\d+)+\b|\bv\d+\b").expect("regex")
    });
    let text = version.replace_all(text, " ");
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        match ch {
            '™' | '®' | '©' => {}
            _ if ch.is_alphanumeric() || ch == '+' || ch == '#' => {
                current.push(ch.to_ascii_lowercase());
            }
            '\'' | '’' => {}
            _ => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    let words: Vec<String> = words
        .into_iter()
        .filter(|word| !NOISE.contains(&word.as_str()))
        .filter(|word| !is_version(word))
        .collect();
    let cleaned = words.join(" ");
    // A leading "the" is dropped so "The Witcher 3" and "Witcher 3" agree.
    cleaned
        .strip_prefix("the ")
        .map(str::to_string)
        .unwrap_or(cleaned)
}

fn is_version(word: &str) -> bool {
    let body = word.strip_prefix('v').unwrap_or(word);
    body.chars().any(|ch| ch.is_ascii_digit())
        && body
            .chars()
            .all(|ch| ch.is_ascii_digit() || ch == '.' || ch == '_' || ch == '-')
        && body.matches('.').count() >= 1
}

/// Remove trailing edition words, so "Elden Ring Deluxe Edition" and
/// "Elden Ring" compare equal.
pub fn strip_edition(normalized: &str) -> String {
    let mut words: Vec<&str> = normalized.split_whitespace().collect();
    while let Some(last) = words.last() {
        if EDITION.contains(last) {
            words.pop();
        } else {
            break;
        }
    }
    words.join(" ")
}

/// Pick the app id of the candidate that is the same game, or nothing.
///
/// This is deliberately strict: an exact normalised name, or the same name
/// after edition words are removed. A near miss shows nothing, never art from
/// a different game.
pub fn pick_match(query: &str, candidates: &[(String, String)]) -> Option<String> {
    let query = normalize_title(query);
    if query.is_empty() {
        return None;
    }
    let short = strip_edition(&query);
    let mut best: Option<(u8, String)> = None;
    for (name, appid) in candidates {
        let candidate = normalize_title(name);
        if candidate.is_empty() {
            continue;
        }
        let score = if candidate == query {
            2
        } else if strip_edition(&candidate) == short && !short.is_empty() {
            1
        } else {
            continue;
        };
        if best
            .as_ref()
            .map(|(value, _)| score > *value)
            .unwrap_or(true)
        {
            best = Some((score, appid.clone()));
        }
    }
    best.map(|(_, appid)| appid)
}

/// Read the app id and name pairs out of a store-search response.
pub fn parse_search(body: &str) -> Vec<(String, String)> {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    value
        .get("items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let name = item.get("name")?.as_str()?.to_string();
                    let id = item.get("id")?.as_u64()?;
                    Some((name, id.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Ask the store for the game and keep only a certain match.
pub fn fetch_appid(agent: &ureq::Agent, title: &str) -> Option<String> {
    let response = agent.get(&search_url(title)).call().ok()?;
    let mut body = String::new();
    std::io::Read::read_to_string(&mut response.into_reader(), &mut body).ok()?;
    pick_match(title, &parse_search(&body))
}

/// Download the largest poster the catalogue has for this app id.
pub fn fetch_poster(agent: &ureq::Agent, appid: &str, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    for url in asset_urls(appid) {
        let Ok(response) = agent.get(&url).call() else {
            continue;
        };
        let mut bytes = Vec::new();
        if std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes).is_err() {
            continue;
        }
        if bytes.len() < 1024 {
            continue;
        }
        let tmp = target.with_extension("jpg.tmp");
        fs::write(&tmp, &bytes).map_err(|err| err.to_string())?;
        fs::rename(&tmp, target).map_err(|err| err.to_string())?;
        return Ok(());
    }
    Err(format!("no poster for app {appid}"))
}

/// How many covers are on disk, for the probe output.
pub fn cached_count(root: &Path) -> usize {
    fs::read_dir(root.join("covers"))
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .to_lowercase()
                        .ends_with(".jpg")
                })
                .count()
        })
        .unwrap_or(0)
}

pub fn search_url(term: &str) -> String {
    let encoded = term
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            b' ' => "+".to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect::<String>();
    format!("{SEARCH_URL}?term={encoded}&cc=us&l=en")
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
        assert_eq!(
            asset_urls("570").first().map(String::as_str),
            Some("https://cdn.akamai.steamstatic.com/steam/apps/570/library_600x900_2x.jpg")
        );
        assert_eq!(
            poster_url("227300"),
            "https://cdn.cloudflare.steamstatic.com/steam/apps/227300/library_600x900.jpg"
        );
        assert!(is_appid("227300"));
        assert!(!is_appid("epic:abc"));
        assert!(!is_appid(""));
    }

    #[test]
    fn repack_folder_names_become_game_names() {
        assert_eq!(
            normalize_title("FitGirl Repacks - Cyberpunk.2077.v1.63"),
            "cyberpunk 2077"
        );
        assert_eq!(normalize_title("ELDEN RING™"), "elden ring");
        assert_eq!(
            normalize_title("The Witcher 3: Wild Hunt"),
            "witcher 3 wild hunt"
        );
    }

    #[test]
    fn matching_refuses_a_different_game() {
        let candidates = vec![
            ("Cyberpunk 2077".to_string(), "1091500".to_string()),
            (
                "Cyberpunk 2077: Phantom Liberty".to_string(),
                "2138330".to_string(),
            ),
        ];
        assert_eq!(
            pick_match("Cyberpunk 2077", &candidates),
            Some("1091500".to_string())
        );
        assert_eq!(
            pick_match("cyberpunk.2077.v1.63", &candidates),
            Some("1091500".to_string())
        );
        // A sequel, a DLC and a lookalike must not borrow the poster.
        assert_eq!(pick_match("Cyberpunk 2078", &candidates), None);
        assert_eq!(pick_match("Phantom Liberty", &candidates), None);
        assert_eq!(pick_match("Elden Ring", &candidates), None);
    }

    #[test]
    fn edition_and_repack_suffixes_still_match() {
        let candidates = vec![("Elden Ring".to_string(), "1245620".to_string())];
        assert_eq!(
            pick_match("Elden Ring Deluxe Edition", &candidates),
            Some("1245620".to_string())
        );
        let truck = vec![("Euro Truck Simulator 2".to_string(), "227300".to_string())];
        assert_eq!(
            pick_match("Euro Truck Simulator 2 Latest", &truck),
            Some("227300".to_string())
        );
        // A real subtitle is not an edition word.
        assert_eq!(pick_match("Elden Ring Nightreign", &candidates), None);
    }

    #[test]
    fn store_search_body_gives_pairs() {
        let body = r#"{"total":1,"items":[{"type":"app","name":"Cyberpunk 2077","id":1091500}]}"#;
        assert_eq!(
            parse_search(body),
            vec![("Cyberpunk 2077".to_string(), "1091500".to_string())]
        );
        assert!(parse_search("not json").is_empty());
    }

    #[test]
    fn search_url_encodes_the_term() {
        assert_eq!(
            search_url("Elden Ring"),
            "https://store.steampowered.com/api/storesearch/?term=Elden+Ring&cc=us&l=en"
        );
    }
}
