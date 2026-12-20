//! Known games from Discord's public detectable list.
//!
//! `assets/known_games.json` is generated once from
//! `https://discord.com/api/v9/applications/detectable` by
//! `scripts/update-known-games.py` and compiled into the executable. Checks
//! never use the network. If the embedded copy is missing or unreadable the
//! database is empty, so detection keeps working and asks about unknown apps.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

const KNOWN_GAMES_JSON: &str = include_str!("../assets/known_games.json");

#[derive(Deserialize)]
struct RawGame {
    name: String,
    #[serde(default)]
    aliases: Vec<String>,
}

#[derive(Deserialize)]
struct RawDatabase {
    #[serde(default)]
    count: usize,
    #[serde(default)]
    games: Vec<RawGame>,
}

#[derive(Clone, Debug)]
struct Candidate {
    name: String,
    tokens: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct KnownGames {
    count: usize,
    by_first_word: HashMap<String, Vec<Candidate>>,
}

impl KnownGames {
    fn empty() -> Self {
        Self::default()
    }

    fn from_json(text: &str) -> Result<Self, String> {
        let raw: RawDatabase = serde_json::from_str(text).map_err(|err| err.to_string())?;
        let mut by_first_word: HashMap<String, Vec<Candidate>> = HashMap::new();
        for game in raw.games {
            let name = game.name.trim();
            if name.is_empty() {
                continue;
            }
            let mut titles = Vec::with_capacity(1 + game.aliases.len());
            titles.push(name.to_string());
            titles.extend(
                game.aliases
                    .into_iter()
                    .map(|alias| alias.trim().to_string())
                    .filter(|alias| !alias.is_empty()),
            );
            for title in titles {
                let tokens = word_tokens(&title);
                let Some(first) = tokens.first().cloned() else {
                    continue;
                };
                let slot = by_first_word.entry(first).or_default();
                if slot
                    .iter()
                    .any(|candidate| candidate.tokens == tokens && candidate.name == name)
                {
                    continue;
                }
                slot.push(Candidate {
                    name: name.to_string(),
                    tokens,
                });
            }
        }
        Ok(Self {
            count: if raw.count == 0 {
                by_first_word.values().map(Vec::len).sum::<usize>()
            } else {
                raw.count
            },
            by_first_word,
        })
    }

    pub fn count(&self) -> usize {
        self.count
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.by_first_word.is_empty()
    }

    /// The canonical list name when `title` contains a whole known game name
    /// (or alias) as consecutive words. Case and punctuation are ignored;
    /// words before or after the full name are allowed.
    pub fn match_title(&self, title: &str) -> Option<&str> {
        let tokens = word_tokens(title);
        if tokens.is_empty() || self.by_first_word.is_empty() {
            return None;
        }
        let mut best: Option<&Candidate> = None;
        for start in 0..tokens.len() {
            let Some(candidates) = self.by_first_word.get(&tokens[start]) else {
                continue;
            };
            let rest = &tokens[start..];
            for candidate in candidates {
                if rest.len() < candidate.tokens.len() {
                    continue;
                }
                if rest[..candidate.tokens.len()] != candidate.tokens[..] {
                    continue;
                }
                if best.is_none_or(|current| candidate.tokens.len() > current.tokens.len()) {
                    best = Some(candidate);
                }
            }
        }
        best.map(|candidate| candidate.name.as_str())
    }
}

fn word_tokens(text: &str) -> Vec<String> {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| word.to_lowercase())
        .collect()
}

static DATABASE: OnceLock<KnownGames> = OnceLock::new();

pub fn database() -> &'static KnownGames {
    DATABASE.get_or_init(|| match KnownGames::from_json(KNOWN_GAMES_JSON) {
        Ok(database) => database,
        Err(err) => {
            log::warn!("known-games list could not be loaded ({err}); detection will ask about unknown apps");
            KnownGames::empty()
        }
    })
}

/// Canonical list name when a window title contains a whole known game name.
pub fn canonical_for_title(title: &str) -> Option<&'static str> {
    database().match_title(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_list_is_the_discord_detectable_list() {
        let database = database();
        assert_eq!(database.count(), 25_804);
        assert!(!database.is_empty());
    }

    #[test]
    fn full_name_matches_with_extra_words_case_and_punctuation() {
        assert_eq!(
            canonical_for_title("Euro Truck Simulator 2"),
            Some("Euro Truck Simulator 2")
        );
        assert_eq!(
            canonical_for_title("Euro Truck Simulator 2 Latest Version"),
            Some("Euro Truck Simulator 2")
        );
        assert_eq!(
            canonical_for_title("Repack Euro Truck Simulator 2 v1.50"),
            Some("Euro Truck Simulator 2")
        );
        assert_eq!(
            canonical_for_title("euro-truck: simulator 2!"),
            Some("Euro Truck Simulator 2")
        );
        assert_eq!(
            canonical_for_title("Counter-Strike Global Offensive"),
            Some("Counter-Strike: Global Offensive")
        );
    }

    #[test]
    fn partial_names_do_not_match() {
        assert_eq!(canonical_for_title("Euro Truck"), None);
        assert_eq!(canonical_for_title("Truck Simulator 2"), None);
        assert_eq!(canonical_for_title("Euro Truck Simul"), None);
        assert_eq!(canonical_for_title("Global Offensive"), None);
        assert_eq!(canonical_for_title("Simulator 2"), None);
        assert_eq!(canonical_for_title(""), None);
    }

    #[test]
    fn missing_or_broken_list_leaves_detection_working() {
        assert!(KnownGames::from_json("").is_err());
        assert!(KnownGames::from_json("{not json").is_err());
        let empty = KnownGames::empty();
        assert!(empty.is_empty());
        assert_eq!(empty.match_title("Euro Truck Simulator 2"), None);
    }
}
