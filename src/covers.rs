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

/// The title used for Steam search, title cache keys and cover file names:
/// normalised, with trailing edition and repack words removed. Falls back to
/// the full normalised title when every word is an edition word.
pub fn cover_title(title: &str) -> String {
    let normalized = normalize_title(title);
    let stripped = strip_edition(&normalized);
    if stripped.is_empty() {
        normalized
    } else {
        stripped
    }
}

/// An existing cover file for this title, if one is already on disk. The
/// exact title wins, then its stripped edition title, so covers saved before
/// edition words were stripped keep working.
pub fn existing_cover_path(root: &Path, title: &str) -> Option<PathBuf> {
    let raw = normalize_title(title);
    let stripped = cover_title(title);
    let mut keys = vec![raw];
    if !stripped.is_empty() && !keys.contains(&stripped) {
        keys.push(stripped);
    }
    for key in keys {
        if key.is_empty() {
            continue;
        }
        let path = name_cache_path(root, &key);
        if path.exists() {
            return Some(path);
        }
    }
    None
}

/// What the title cache says about a title. An empty or non-numeric value is
/// never trusted: the lookup is retried once on the next run instead of
/// keeping a placeholder forever.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CachedTitle {
    Found(String),
    Retry,
    Missing,
}

pub fn cached_title(index: &HashMap<String, String>, title: &str) -> CachedTitle {
    let raw = normalize_title(title);
    let stripped = cover_title(title);
    let mut keys = vec![stripped];
    if !raw.is_empty() && !keys.contains(&raw) {
        keys.push(raw);
    }
    for key in keys {
        if key.is_empty() {
            continue;
        }
        if let Some(value) = index.get(&key) {
            return if is_appid(value) {
                CachedTitle::Found(value.clone())
            } else {
                CachedTitle::Retry
            };
        }
    }
    CachedTitle::Missing
}

/// Save one title lookup result under the stripped title key. A failed lookup
/// removes the key instead of storing an empty value.
pub fn remember_title(index: &mut HashMap<String, String>, title: &str, appid: Option<&str>) {
    let key = cover_title(title);
    if key.is_empty() {
        return;
    }
    match appid.filter(|value| is_appid(value)) {
        Some(appid) => {
            index.insert(key, appid.to_string());
        }
        None => {
            index.remove(&key);
        }
    }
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

/// A title lookup result: the certain Steam match, or a real store candidate
/// to offer as "did you mean" when the match is not certain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleLookup {
    pub appid: Option<String>,
    pub suggestion: Option<(String, String)>,
}

/// Match one store-search body against a title. The search term and the match
/// both use the title with trailing edition words removed.
pub fn lookup_from_body(title: &str, body: &str) -> TitleLookup {
    let term = cover_title(title);
    let candidates = parse_search(body);
    let appid = if term.is_empty() {
        None
    } else {
        pick_match(&term, &candidates)
    };
    let suggestion = if appid.is_none() {
        candidates.into_iter().next()
    } else {
        None
    };
    TitleLookup { appid, suggestion }
}

/// Ask the store for the game with edition words stripped, and return either a
/// certain match or the first real store candidate as a suggestion.
pub fn lookup_title(agent: &ureq::Agent, title: &str) -> TitleLookup {
    let term = cover_title(title);
    if term.is_empty() {
        return TitleLookup {
            appid: None,
            suggestion: None,
        };
    }
    let Ok(response) = agent.get(&search_url(&term)).call() else {
        return TitleLookup {
            appid: None,
            suggestion: None,
        };
    };
    let mut body = String::new();
    if std::io::Read::read_to_string(&mut response.into_reader(), &mut body).is_err() {
        return TitleLookup {
            appid: None,
            suggestion: None,
        };
    }
    lookup_from_body(&term, &body)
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

    #[test]
    fn edition_words_are_stripped_before_search_and_cover_keys() {
        assert_eq!(
            cover_title("Euro Truck Simulator 2 Latest"),
            "euro truck simulator 2"
        );
        assert_eq!(
            cover_title("Elden Ring Game of the Year Edition"),
            "elden ring"
        );
        assert_eq!(cover_title("Hades Definitive Edition"), "hades");
        assert_eq!(cover_title("Latest"), "latest");
        assert_eq!(
            name_cache_path(
                Path::new("data"),
                &cover_title("Euro Truck Simulator 2 Latest")
            ),
            Path::new("data/covers/title-734a6230cdd67fcb.jpg")
        );
    }

    #[test]
    fn lookup_strips_edition_words_and_offers_the_real_store_match() {
        let truck =
            r#"{"total":1,"items":[{"type":"app","name":"Euro Truck Simulator 2","id":227300}]}"#;
        let lookup = lookup_from_body("Euro Truck Simulator 2 Latest", truck);
        assert_eq!(lookup.appid, Some("227300".to_string()));
        assert_eq!(lookup.suggestion, None);

        let near = lookup_from_body("Euro Truck Simulator 2 Super Turbo", truck);
        assert_eq!(near.appid, None);
        assert_eq!(
            near.suggestion,
            Some(("Euro Truck Simulator 2".to_string(), "227300".to_string()))
        );
    }

    #[test]
    fn cached_empty_appid_is_retried_and_never_trusted() {
        let empty = HashMap::from([("euro truck simulator 2 latest".to_string(), String::new())]);
        assert_eq!(
            cached_title(&empty, "Euro Truck Simulator 2 Latest"),
            CachedTitle::Retry
        );
        let legacy = HashMap::from([(
            "euro truck simulator 2 latest".to_string(),
            "227300".to_string(),
        )]);
        assert_eq!(
            cached_title(&legacy, "Euro Truck Simulator 2 Latest"),
            CachedTitle::Found("227300".to_string())
        );
        let stripped =
            HashMap::from([("euro truck simulator 2".to_string(), "227300".to_string())]);
        assert_eq!(
            cached_title(&stripped, "Euro Truck Simulator 2 Latest"),
            CachedTitle::Found("227300".to_string())
        );
        assert_eq!(
            cached_title(&HashMap::new(), "Euro Truck Simulator 2 Latest"),
            CachedTitle::Missing
        );
        let mut index = HashMap::from([("euro truck simulator 2".to_string(), String::new())]);
        remember_title(&mut index, "Euro Truck Simulator 2 Latest", None);
        assert!(
            index.is_empty(),
            "a failed lookup must not leave an empty cached value"
        );
        remember_title(&mut index, "Euro Truck Simulator 2 Latest", Some("227300"));
        assert_eq!(
            index.get("euro truck simulator 2").map(String::as_str),
            Some("227300")
        );
    }

    #[test]
    fn existing_cover_falls_back_to_the_stripped_title_file() {
        let root = std::env::temp_dir().join(format!("gh-cover-fallback-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("covers")).expect("temp covers");
        let stripped = name_cache_path(&root, "Euro Truck Simulator 2");
        fs::write(&stripped, b"cover").expect("write stripped cover");
        assert_eq!(
            existing_cover_path(&root, "Euro Truck Simulator 2 Latest"),
            Some(stripped)
        );
        let raw = name_cache_path(&root, "Elden Ring Deluxe Edition");
        fs::write(&raw, b"cover").expect("write raw cover");
        assert_eq!(
            existing_cover_path(&root, "Elden Ring Deluxe Edition"),
            Some(raw),
            "a cover saved under the old full title still works"
        );
        assert_eq!(existing_cover_path(&root, "Portal 2"), None);
        let _ = fs::remove_dir_all(root);
    }
}
