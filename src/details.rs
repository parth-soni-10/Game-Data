//! Real game metadata and details from the existing poster lookup path.
//!
//! The server `/api/posters` endpoint already calls IGDB when Twitch keys are
//! configured and otherwise uses Steam's public store search. This module keeps
//! the returned description, rating, genres, release date, platforms and art in
//! `details.json` and applies a matching poster through the existing poster
//! index. Nothing is invented when a source has no description.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::posters::PosterMatch;
use crate::shared::Shared;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameDetails {
    pub name: String,
    pub igdb_id: Option<i64>,
    pub year: Option<i32>,
    pub platforms: Vec<String>,
    pub poster_url: String,
    pub artwork_url: String,
    pub summary: String,
    pub rating: Option<f64>,
    pub genres: Vec<String>,
    #[serde(rename = "firstReleaseDate")]
    pub first_release_date: Option<i64>,
    /// "igdb" or "steam", exactly what the server used.
    pub provider: String,
    pub fetched_at: String,
}

impl GameDetails {
    pub fn source_label(&self) -> &'static str {
        match self.provider.as_str() {
            "igdb" => "IGDB",
            "steam" => "Steam store",
            _ => "Metadata",
        }
    }

    pub fn release_label(&self) -> String {
        if let Some(ts) = self.first_release_date {
            if let Some(date) = chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0) {
                return date.format("%Y-%m-%d").to_string();
            }
        }
        self.year.map(|year| year.to_string()).unwrap_or_default()
    }
}

pub fn cache_path(root: &Path) -> std::path::PathBuf {
    root.join("details.json")
}

pub fn load_cache(root: &Path) -> BTreeMap<String, GameDetails> {
    fs::read_to_string(cache_path(root))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn cache_key(name: &str) -> String {
    name.trim().to_lowercase()
}

pub fn cached(root: &Path, name: &str) -> Option<GameDetails> {
    load_cache(root).get(&cache_key(name)).cloned()
}

fn save_cache(root: &Path, map: &BTreeMap<String, GameDetails>) -> Result<(), String> {
    crate::config::write_json(&cache_path(root), map).map_err(|err| err.to_string())
}

fn normalized_title(name: &str) -> String {
    crate::covers::cover_title(name)
}

/// Pick only a confident title match. An exact normalised title wins; a
/// single search result whose normalised title also matches is accepted.
/// Near misses (sequels or DLC) are rejected rather than shown as this game.
pub fn pick_match<'a>(query: &str, results: &'a [PosterMatch]) -> Option<&'a PosterMatch> {
    let wanted = normalized_title(query);
    if wanted.is_empty() {
        return None;
    }
    results.iter().find(|item| {
        !item.name.trim().is_empty()
            && !item.poster_url.trim().is_empty()
            && normalized_title(&item.name) == wanted
    })
}

pub fn from_match(found: &PosterMatch, now: &str) -> GameDetails {
    let provider = match found.provider.trim().to_lowercase().as_str() {
        "igdb" => "igdb".to_string(),
        "steam" => "steam".to_string(),
        _ if found.summary.trim().is_empty()
            && found.rating.is_none()
            && found.genres.is_empty()
            && found.first_release_date.is_none() =>
        {
            "steam".to_string()
        }
        _ => "igdb".to_string(),
    };
    GameDetails {
        name: found.name.trim().to_string(),
        igdb_id: (found.igdb_id > 0).then_some(found.igdb_id),
        year: found.year,
        platforms: found.platforms.iter().take(8).cloned().collect(),
        poster_url: found.poster_url.trim().to_string(),
        artwork_url: found.artwork_url.trim().to_string(),
        summary: found.summary.trim().chars().take(2000).collect(),
        rating: found
            .rating
            .filter(|value| value.is_finite() && *value >= 0.0 && *value <= 100.0),
        genres: found.genres.iter().take(8).cloned().collect(),
        first_release_date: found.first_release_date.filter(|value| *value > 0),
        provider,
        fetched_at: now.to_string(),
    }
}

/// Convert a returned match, cache it and apply the poster through the
/// existing poster index (downloads only https images).
pub fn store_match(
    shared: &Shared,
    query: &str,
    found: &PosterMatch,
) -> Result<GameDetails, String> {
    let now = crate::timeutil::format_iso(crate::timeutil::utcnow());
    let details = from_match(found, &now);
    let mut cache = load_cache(&shared.paths.root);
    cache.insert(cache_key(query), details.clone());
    save_cache(&shared.paths.root, &cache)?;
    if !details.poster_url.is_empty() && details.poster_url.starts_with("https://") {
        let agent = crate::posters::agent();
        if let Ok(choice) =
            crate::posters::save_igdb_choice(&agent, &shared.paths.root, query, found)
        {
            let _ = shared.set_poster_choice(query, choice);
        }
    }
    Ok(details)
}

impl Shared {
    pub fn game_details(&self, name: &str) -> Option<GameDetails> {
        cached(&self.paths.root, name)
    }

    /// Search the existing server metadata path. Local-only mode sends nothing,
    /// and a missing server key/network is reported as a real error.
    pub fn refresh_game_details(&self, name: &str) -> Result<GameDetails, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Choose a game first.".into());
        }
        if self.config().local_only {
            return Err(
                "Metadata lookup is off in local-only mode because it sends your key hash. Turn local-only mode off to look up IGDB or Steam details."
                    .into(),
            );
        }
        let endpoint = crate::posters::search_endpoint();
        let key_hash = self.upload.key_hash();
        let agent = crate::posters::agent();
        let (query, results) = crate::posters::search(&agent, &endpoint, &key_hash, name)?;
        let found = pick_match(name, &results)
            .or_else(|| pick_match(&query, &results))
            .ok_or_else(|| format!("No confident metadata match for {name}."))?;
        store_match(self, name, found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(name: &str, provider: &str) -> PosterMatch {
        PosterMatch {
            igdb_id: 1029,
            name: name.into(),
            year: Some(2017),
            platforms: vec!["PC".into()],
            poster_url: "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/abc.jpg".into(),
            artwork_url: "https://images.igdb.com/igdb/image/upload/t_1080p/art.jpg".into(),
            summary: "A real description.".into(),
            rating: Some(88.4),
            genres: vec!["Adventure".into(), "Indie".into()],
            first_release_date: Some(1_486_684_800),
            provider: provider.into(),
        }
    }

    #[test]
    fn confident_title_match_rejects_sequels_and_dlcs() {
        let results = vec![
            found("Hollow Knight: Silksong", "igdb"),
            found("Hollow Knight", "igdb"),
        ];
        let picked = pick_match("Hollow Knight", &results).expect("exact match");
        assert_eq!(picked.name, "Hollow Knight");
        assert!(pick_match("Hollow Knight", &results[..1]).is_none());
        assert!(pick_match("", &results).is_none());
        let no_art = PosterMatch {
            poster_url: String::new(),
            ..found("Hollow Knight", "igdb")
        };
        assert!(pick_match("Hollow Knight", &[no_art]).is_none());
    }

    #[test]
    fn details_keep_real_metadata_and_source_label() {
        let details = from_match(&found("Hollow Knight", "igdb"), "2026-12-27T10:00:00Z");
        assert_eq!(details.source_label(), "IGDB");
        assert_eq!(details.summary, "A real description.");
        assert_eq!(details.rating, Some(88.4));
        assert_eq!(
            details.genres,
            vec!["Adventure".to_string(), "Indie".to_string()]
        );
        assert_eq!(details.release_label(), "2017-02-10");
        assert_eq!(details.fetched_at, "2026-12-27T10:00:00Z");
        let steam = from_match(
            &PosterMatch {
                provider: "steam".into(),
                summary: String::new(),
                rating: None,
                genres: vec![],
                first_release_date: None,
                ..found("Portal 2", "steam")
            },
            "2026-12-27T10:00:00Z",
        );
        assert_eq!(steam.source_label(), "Steam store");
        assert!(steam.summary.is_empty(), "no invented Steam description");
    }

    #[test]
    fn cache_round_trips_and_missing_details_are_none() {
        let root = std::env::temp_dir().join(format!("gh-details-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let details = from_match(&found("Hollow Knight", "igdb"), "2026-12-27T10:00:00Z");
        let mut cache = BTreeMap::new();
        cache.insert(cache_key("Hollow Knight"), details.clone());
        save_cache(&root, &cache).unwrap();
        assert_eq!(cached(&root, " hollow knight "), Some(details));
        assert_eq!(cached(&root, "Unknown Game"), None);
        let _ = fs::remove_dir_all(root);
    }
}
