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
    #[serde(default)]
    executables: Vec<String>,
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

#[derive(Clone, Debug)]
struct ExecutableCandidate {
    /// Normalised relative executable path from the Discord list.
    suffix: String,
    name: String,
}

#[derive(Clone, Debug, Default)]
pub struct KnownGames {
    count: usize,
    by_first_word: HashMap<String, Vec<Candidate>>,
    by_executable_name: HashMap<String, Vec<ExecutableCandidate>>,
}

impl KnownGames {
    fn empty() -> Self {
        Self::default()
    }

    fn from_json(text: &str) -> Result<Self, String> {
        let raw: RawDatabase = serde_json::from_str(text).map_err(|err| err.to_string())?;
        let mut by_first_word: HashMap<String, Vec<Candidate>> = HashMap::new();
        let mut by_executable_name: HashMap<String, Vec<ExecutableCandidate>> = HashMap::new();
        for game in raw.games {
            let name = game.name.trim().to_string();
            if name.is_empty() {
                continue;
            }
            let mut titles = Vec::with_capacity(1 + game.aliases.len());
            titles.push(name.clone());
            titles.extend(
                game.aliases
                    .iter()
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
                    name: name.clone(),
                    tokens,
                });
            }
            for executable in &game.executables {
                let Some(suffix) = normalize_executable(executable) else {
                    continue;
                };
                if is_generic_executable(&suffix) {
                    continue;
                }
                let Some(base) = suffix.rsplit('\\').next() else {
                    continue;
                };
                let slot = by_executable_name.entry(base.to_string()).or_default();
                if slot
                    .iter()
                    .any(|candidate| candidate.suffix == suffix && candidate.name == name)
                {
                    continue;
                }
                slot.push(ExecutableCandidate {
                    suffix,
                    name: name.clone(),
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
            by_executable_name,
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

    /// The canonical list name when a running executable path ends with a
    /// whole executable path from the Discord list. Matching is case-insensitive,
    /// slash-normalised and requires a path-separator boundary, so a similar
    /// file or folder name cannot match. When one executable belongs to several
    /// list games, the window title chooses the right one; with no clear title
    /// the executable match is left unused.
    pub fn match_executable(&self, executable_path: &str, window_title: &str) -> Option<&str> {
        let normalized = normalize_process_path(executable_path)?;
        let base = normalized.rsplit('\\').next()?;
        let candidates = self.by_executable_name.get(base)?;
        let mut names: Vec<&str> = Vec::new();
        for candidate in candidates {
            if path_has_suffix(&normalized, &candidate.suffix)
                && !names.contains(&candidate.name.as_str())
            {
                names.push(candidate.name.as_str());
            }
        }
        match names.as_slice() {
            [only] => Some(*only),
            [] => None,
            _ => {
                let title = self.match_title(window_title)?;
                names.into_iter().find(|name| *name == title)
            }
        }
    }
}

fn normalize_process_path(path: &str) -> Option<String> {
    let normalized = path.trim().replace('/', "\\").to_lowercase();
    let normalized = normalized.trim_end_matches('\\');
    if normalized.is_empty() {
        return None;
    }
    Some(normalized.to_string())
}

fn normalize_executable(entry: &str) -> Option<String> {
    let trimmed = entry.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|ch| matches!(ch, '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return None;
    }
    let normalized = trimmed
        .replace('/', "\\")
        .trim_start_matches(".\\")
        .trim_matches('\\')
        .to_lowercase();
    if normalized.is_empty()
        || normalized
            .split('\\')
            .any(|part| part.is_empty() || part == "..")
    {
        return None;
    }
    let base = normalized.rsplit('\\').next()?;
    if !(base.ends_with(".exe") || base.ends_with(".bin")) {
        return None;
    }
    Some(normalized)
}

/// Launchers, installers, updaters, crash reporters and anti-cheat helpers are
/// listed beside some games in the Discord data. They are not the game itself.
fn is_generic_executable(normalized: &str) -> bool {
    let base = normalized.rsplit('\\').next().unwrap_or(normalized);
    let stem = base
        .strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".bin"))
        .unwrap_or(base);
    if stem.is_empty() {
        return true;
    }
    const GENERIC: &[&str] = &[
        "launcher",
        "setup",
        "update",
        "updater",
        "installer",
        "uninstaller",
        "uninstall",
        "helper",
        "server",
        "autorun",
        "game",
        "start",
        "play",
        "crashhandler",
        "crashreporter",
        "crashsender",
    ];
    if GENERIC.contains(&stem) {
        return true;
    }
    const FRAGMENTS: &[&str] = &[
        "launcher",
        "updater",
        "update",
        "installer",
        "uninstaller",
        "uninstall",
        "setup",
        "helper",
        "crashhandler",
        "crashreporter",
        "crashsender",
        "webhelper",
        "easyanticheat",
        "battleye",
        "anticheat",
        "eac_eos",
        "bootstrapper",
        "installermessage",
        "gameservicelauncer",
        "gameserver",
        "servermanager",
    ];
    FRAGMENTS.iter().any(|fragment| stem.contains(fragment))
        || stem.ends_with("eac")
        || stem
            .split(['_', '-', ' ', '.'])
            .any(|word| word == "server")
}

fn path_has_suffix(path: &str, suffix: &str) -> bool {
    path == suffix
        || path
            .strip_suffix(suffix)
            .is_some_and(|prefix| prefix.ends_with('\\'))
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

/// Canonical list name when a process path ends with a Discord executable path.
pub fn canonical_for_executable(executable_path: &str, window_title: &str) -> Option<&'static str> {
    database().match_executable(executable_path, window_title)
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

    #[test]
    fn shipped_executables_match_real_paths_without_partial_names() {
        let database = database();
        assert_eq!(
            database.match_executable(r"D:\Tools\n++\n++.exe", ""),
            Some("N++")
        );
        assert_eq!(
            database.match_executable("C:/Games/N++/N++.EXE", ""),
            Some("N++")
        );
        assert_eq!(
            database.match_executable(r"D:\Games\N++\n++.exe", "N++"),
            Some("N++")
        );
        assert_eq!(
            database.match_executable(r"D:\Games\NotN++\n++.exe", ""),
            None
        );
        assert_eq!(
            database.match_executable(r"D:\Games\N++\n++helper.exe", ""),
            None
        );
        assert_eq!(
            database.match_executable(r"D:\Games\N++\n++.exe.bak", ""),
            None
        );
        assert_eq!(
            database.match_executable(r"D:\Games\N++ (1)\n++.exe", ""),
            None
        );
        assert_eq!(database.match_executable(r"D:\Games\n++.exe", ""), None);
    }

    #[test]
    fn shipped_launchers_and_helpers_are_not_matched_as_games() {
        let database = database();
        for path in [
            r"D:\Games\The Elder Scrolls Online\bethesda.net_launcher.exe",
            r"D:\Games\Earth 2150\setup.exe",
            r"D:\Games\Paladins\paladinseac.exe",
            r"D:\Games\Spellcraft\unitycrashhandler64.exe",
            r"D:\Games\PUBG Lite\launcher_updater.exe",
            r"D:\Games\DayZ\dayzuninstaller.exe",
        ] {
            assert_eq!(database.match_executable(path, ""), None, "{path}");
        }
    }

    #[test]
    fn ambiguous_executables_need_a_matching_window_title() {
        let database = database();
        let path = r"C:\Program Files\Project64\Project64.exe";
        assert_eq!(database.match_executable(path, ""), None);
        assert_eq!(database.match_executable(path, "Not a game"), None);
        assert_eq!(
            database.match_executable(path, "Project64 3.0"),
            Some("Project64")
        );
    }

    #[test]
    fn executable_matching_uses_a_whole_suffix_and_skips_invalid_entries() {
        let database = KnownGames::from_json(
            r#"{"games":[{"name":"Fixture Game","executables":["fixture/fixture.exe",">bad.exe","../escape.exe","other/helper.exe"]}]}"#,
        )
        .expect("fixture database");
        assert_eq!(
            database.match_executable(r"C:\Games\fixture\fixture.exe", ""),
            Some("Fixture Game")
        );
        assert_eq!(
            database.match_executable(r"C:\Games\notfixture\fixture.exe", ""),
            None
        );
        assert_eq!(
            database.match_executable(r"C:\Games\fixture\fixture.exe.bak", ""),
            None
        );
        assert_eq!(database.match_executable(r"C:\Games\bad.exe", ""), None);
        assert_eq!(database.match_executable(r"C:\Games\escape.exe", ""), None);
        assert_eq!(
            database.match_executable(r"C:\Games\other\helper.exe", ""),
            None
        );
    }
}
