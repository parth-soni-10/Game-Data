//! Real Playnite library import.
//!
//! Reads Playnite's installed LiteDB library (`%APPDATA%\Playnite\library\games.db`)
//! and Playnite's exported CSV columns (Name, Provider, ReleaseDate, Playtime,
//! Source, IsInstalled). Playnite stores a lifetime playtime total per game and
//! a last-activity date, not per-session timestamps, so those totals become
//! dated "before Game Hours" rows and never fake tracked sessions.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vrc_get_litedb::bson::{self, Value};
use vrc_get_litedb::file_io::LiteDBFile;

use crate::extras::{Backlog, Baseline, PLATFORMS};
use crate::shared::Shared;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayniteGame {
    pub name: String,
    pub platform: String,
    pub source: String,
    pub status: String,
    pub playtime_seconds: i64,
    pub played_on: String,
    pub install_dir: String,
    pub installed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PlaynitePreview {
    pub file_name: String,
    pub games: Vec<PlayniteGame>,
}

impl PlaynitePreview {
    pub fn with_playtime(&self) -> usize {
        self.games
            .iter()
            .filter(|game| game.playtime_seconds > 0)
            .count()
    }

    pub fn total_seconds(&self) -> i64 {
        self.games
            .iter()
            .map(|game| game.playtime_seconds.max(0))
            .sum()
    }

    pub fn summary(&self) -> String {
        format!(
            "{} game(s), {} with a real Playnite Playtime total ({:.1} h total)",
            self.games.len(),
            self.with_playtime(),
            self.total_seconds() as f64 / 3600.0
        )
    }
}

/// Default installed Playnite library database on this PC.
pub fn installed_library_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").map(PathBuf::from)?;
    let path = base.join("Playnite").join("library").join("games.db");
    path.is_file().then_some(path)
}

fn date_from_litedb(value: &Value) -> String {
    let Some(dt) = value.as_date_time() else {
        return String::new();
    };
    let text = format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day());
    if crate::extras::valid_before_date(&text) {
        text
    } else {
        String::new()
    }
}

fn seconds_from_value(value: &Value) -> Option<i64> {
    match value {
        Value::Int32(number) => Some((*number).max(0) as i64),
        Value::Int64(number) => Some((*number).max(0)),
        Value::Double(number) if number.is_finite() => Some((*number).max(0.0).round() as i64),
        _ => None,
    }
}

fn map_platform(source: &str, platforms: &str) -> String {
    let text = format!("{source} {platforms}").to_lowercase();
    for name in PLATFORMS {
        if text.contains(&name.to_lowercase()) {
            return name.to_string();
        }
    }
    if text.contains("xbox")
        || text.contains("playstation")
        || text.contains("nintendo")
        || text.contains("switch")
        || text.contains("wii")
        || text.contains("gamecube")
    {
        return "Console".into();
    }
    "Other".into()
}

fn map_status(status: &str) -> String {
    match status.trim().to_lowercase().as_str() {
        "playing" => "playing",
        "beaten" | "completed" | "finished" => "finished",
        "on hold" => "on_hold",
        "abandoned" | "dropped" => "dropped",
        "plan to play" | "not played" | "backlog" => "backlog",
        _ => "",
    }
    .to_string()
}

fn collection_name(names: &[String], wanted: &str) -> Option<String> {
    names
        .iter()
        .find(|name| name.eq_ignore_ascii_case(wanted))
        .cloned()
}

fn named_map(db: &LiteDBFile, collection: &str) -> HashMap<bson::Guid, String> {
    let mut map = HashMap::new();
    for name in db.get_collection_names() {
        if !name.eq_ignore_ascii_case(collection) {
            continue;
        }
        for doc in db.get_all(&name) {
            let Some(id) = doc.get("_id").as_guid() else {
                continue;
            };
            let Some(label) = doc
                .get("Name")
                .as_str()
                .map(str::trim)
                .filter(|label| !label.is_empty())
            else {
                continue;
            };
            map.insert(id, label.to_string());
        }
    }
    map
}

/// Parse a real Playnite `games.db` LiteDB library.
pub fn parse_playnite_db(data: &[u8]) -> Result<Vec<PlayniteGame>, String> {
    if data.is_empty() {
        return Err("The Playnite library file is empty.".into());
    }
    let db = LiteDBFile::parse(data).map_err(|_| {
        "That file is not a readable Playnite LiteDB library (games.db).".to_string()
    })?;
    let names = db.get_collection_names();
    let Some(games_name) = collection_name(&names, "Game") else {
        return Err("The Playnite database has no Game collection.".into());
    };
    let sources = named_map(&db, "GameSource");
    let statuses = named_map(&db, "CompletionStatus");
    let platforms = named_map(&db, "Platform");
    let empty_guid = || bson::Guid::from_bytes([0; 16]);
    let mut games = Vec::new();
    for doc in db.get_all(&games_name) {
        let name = doc
            .get("Name")
            .as_str()
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        if name.is_empty() {
            continue;
        }
        let playtime_seconds = doc
            .get("Playtime")
            .as_i64()
            .or_else(|| doc.get("Playtime").as_i32().map(i64::from))
            .unwrap_or_else(|| seconds_from_value(doc.get("Playtime")).unwrap_or(0));
        let source = sources
            .get(&doc.get("SourceId").as_guid().unwrap_or_else(empty_guid))
            .cloned()
            .unwrap_or_default();
        let status = statuses
            .get(
                &doc.get("CompletionStatusId")
                    .as_guid()
                    .unwrap_or_else(empty_guid),
            )
            .map(|label| map_status(label))
            .unwrap_or_default();
        let platform_names = doc
            .get("PlatformIds")
            .as_array()
            .map(|array| {
                array
                    .iter()
                    .filter_map(|value| value.as_guid())
                    .filter_map(|id| platforms.get(&id).cloned())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let platform = map_platform(&source, &platform_names);
        let played_on = date_from_litedb(doc.get("LastActivity"));
        let install_dir = doc
            .get("InstallDirectory")
            .as_str()
            .unwrap_or_default()
            .to_string();
        let installed = doc.get("IsInstalled").as_bool().unwrap_or(false);
        games.push(PlayniteGame {
            name,
            platform,
            source,
            status,
            playtime_seconds: playtime_seconds.max(0),
            played_on,
            install_dir,
            installed,
        });
    }
    if games.is_empty() {
        return Err("The Playnite library has no games with a real name.".into());
    }
    games.sort_by_key(|game| game.name.to_lowercase());
    Ok(games)
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    let mut quoted = false;
    while let Some(ch) = chars.next() {
        if quoted {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            quoted = true;
        } else if ch == ',' {
            fields.push(std::mem::take(&mut current));
        } else if ch != '\r' {
            current.push(ch);
        }
    }
    fields.push(current);
    fields
}

/// Parse Playnite's real CSV library export (Name, Provider, ReleaseDate,
/// Playtime, Source, IsInstalled). Playtime is seconds.
pub fn parse_playnite_csv(text: &str) -> Result<Vec<PlayniteGame>, String> {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let header_line = lines
        .next()
        .ok_or_else(|| "The Playnite CSV file is empty.".to_string())?;
    let headers: Vec<String> = parse_csv_line(header_line)
        .into_iter()
        .map(|field| field.trim().trim_matches('"').to_lowercase())
        .collect();
    let index = |names: &[&str]| {
        headers
            .iter()
            .position(|header| names.contains(&header.as_str()))
    };
    let name_col =
        index(&["name"]).ok_or_else(|| "The Playnite CSV has no Name column.".to_string())?;
    let playtime_col = index(&["playtime"])
        .ok_or_else(|| "The Playnite CSV has no Playtime column.".to_string())?;
    let provider_col = index(&["provider"]);
    let source_col = index(&["source"]);
    let installed_col = index(&["isinstalled", "is installed"]);
    let status_col = index(&["completion status", "completionstatus", "status"]);
    let played_col = index(&["lastactivity", "last activity", "last played"]);
    let mut games = Vec::new();
    let mut skipped = 0usize;
    for line in lines {
        let fields = parse_csv_line(line);
        let name = fields
            .get(name_col)
            .map(|value| value.trim())
            .unwrap_or_default();
        if name.is_empty() {
            skipped += 1;
            continue;
        }
        let playtime_text = fields
            .get(playtime_col)
            .map(|value| value.trim())
            .unwrap_or_default();
        let Ok(playtime) = playtime_text.parse::<f64>() else {
            skipped += 1;
            continue;
        };
        if !playtime.is_finite() || playtime < 0.0 {
            skipped += 1;
            continue;
        }
        let provider = provider_col
            .and_then(|col| fields.get(col))
            .map(|value| value.trim().to_string())
            .unwrap_or_default();
        let raw_source = source_col
            .and_then(|col| fields.get(col))
            .map(|value| value.trim().to_string())
            .unwrap_or_default();
        let source = if !provider.is_empty() {
            provider
        } else if !raw_source.starts_with("http") {
            raw_source
        } else {
            String::new()
        };
        let installed = installed_col
            .and_then(|col| fields.get(col))
            .map(|value| matches!(value.trim().to_lowercase().as_str(), "true" | "yes" | "1"))
            .unwrap_or(false);
        let status = status_col
            .and_then(|col| fields.get(col))
            .map(|value| map_status(value))
            .unwrap_or_default();
        let played_on = played_col
            .and_then(|col| fields.get(col))
            .map(|value| {
                let trimmed = value.trim();
                if trimmed.len() >= 10 && crate::extras::valid_before_date(&trimmed[..10]) {
                    trimmed[..10].to_string()
                } else {
                    String::new()
                }
            })
            .unwrap_or_default();
        games.push(PlayniteGame {
            name: name.to_string(),
            platform: map_platform(&source, ""),
            source,
            status,
            playtime_seconds: playtime.round() as i64,
            played_on,
            install_dir: String::new(),
            installed,
        });
    }
    if games.is_empty() {
        return Err(format!(
            "No readable Playnite games were found in the CSV ({skipped} row(s) skipped)."
        ));
    }
    games.sort_by_key(|game| game.name.to_lowercase());
    Ok(games)
}

/// Read a Playnite file by extension: `.db` LiteDB or `.csv` export.
pub fn preview_from_path(path: &Path) -> Result<PlaynitePreview, String> {
    let bytes =
        std::fs::read(path).map_err(|err| format!("Could not read {}: {err}", path.display()))?;
    let games = if path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
    {
        let text = String::from_utf8_lossy(&bytes);
        parse_playnite_csv(&text)?
    } else {
        parse_playnite_db(&bytes)?
    };
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Playnite")
        .to_string();
    Ok(PlaynitePreview { file_name, games })
}

impl Shared {
    /// Add Playnite library metadata and real lifetime playtime totals as
    /// before-Game-Hours rows. Existing Game Hours sessions are never changed.
    pub fn apply_playnite_import(
        &self,
        games: &[PlayniteGame],
        file_name: &str,
    ) -> Result<String, String> {
        if games.is_empty() {
            return Err("No Playnite games to import.".into());
        }
        let today = chrono::Local::now().date_naive();
        let now = crate::timeutil::format_iso(crate::timeutil::utcnow());
        let mut with_time = 0usize;
        let mut metadata = 0usize;
        self.update_extras(|extras| {
            for game in games {
                let name = game.name.trim();
                if name.is_empty() {
                    continue;
                }
                let platform = if PLATFORMS.contains(&game.platform.as_str()) {
                    game.platform.clone()
                } else {
                    "Other".into()
                };
                if game.playtime_seconds > 0 {
                    extras.upsert_baseline(
                        Baseline {
                            game: name.to_string(),
                            platform: platform.clone(),
                            seconds: game.playtime_seconds,
                            source: "playnite".into(),
                            added: now.clone(),
                            played_on: game.played_on.clone(),
                            ..Baseline::default()
                        },
                        &now,
                    );
                    with_time += 1;
                }
                if !extras
                    .manual_games
                    .iter()
                    .any(|item| item.name.eq_ignore_ascii_case(name))
                {
                    let _ = extras.add_manual_game(name, &platform, "", today);
                }
                let key = name.to_lowercase();
                if !game.source.trim().is_empty() {
                    let tags = extras.tags.entry(key.clone()).or_default();
                    if !tags
                        .iter()
                        .any(|tag| tag.eq_ignore_ascii_case(game.source.trim()))
                    {
                        tags.push(game.source.trim().to_string());
                    }
                }
                if !game.status.is_empty() && !extras.backlog.contains_key(&key) {
                    extras.backlog.insert(
                        key,
                        Backlog {
                            status: game.status.clone(),
                            finished_on: (game.status == "finished" && !game.played_on.is_empty())
                                .then(|| game.played_on.clone()),
                            ..Backlog::default()
                        },
                    );
                }
                metadata += 1;
            }
        });
        let detail = if with_time > 0 {
            format!("{with_time} real playtime total(s) added as before-Game-Hours rows")
        } else {
            "no game had a Playtime total in seconds".into()
        };
        Ok(format!(
            "Imported {metadata} game(s) from {file_name}: {detail}. Existing Game Hours sessions were kept."
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppPaths, Config, GameList};
    use crate::store::SessionStore;

    fn playnite_fixture() -> Vec<u8> {
        include_bytes!("../tests/fixtures/playnite-games.db").to_vec()
    }

    fn test_shared(root: &Path) -> std::sync::Arc<Shared> {
        std::fs::create_dir_all(root).unwrap();
        Shared::new(
            AppPaths {
                root: root.to_path_buf(),
            },
            Config {
                local_only: true,
                ..Config::default()
            },
            GameList::load(root.join("games.json")),
            SessionStore::load(root.join("sessions.json")),
        )
    }

    #[test]
    fn playnite_litedb_library_reads_real_playtime_metadata_and_status() {
        let bytes = playnite_fixture();
        let games = parse_playnite_db(&bytes).expect("Playnite library");
        assert_eq!(games.len(), 2);
        let game = games
            .iter()
            .find(|row| row.name == "Hades II")
            .expect("Hades II");
        assert_eq!(game.playtime_seconds, 7200);
        assert_eq!(game.played_on, "2026-12-20");
        assert_eq!(game.platform, "Steam");
        assert_eq!(game.source, "Steam");
        assert_eq!(game.status, "finished");
        assert!(game.installed);
        assert_eq!(game.install_dir, r"D:\Games\Hades II");
        let demo = games
            .iter()
            .find(|row| row.name == "Retro Demo")
            .expect("Retro Demo");
        assert_eq!(demo.playtime_seconds, 0);
        assert_eq!(demo.played_on, "");
        assert!(!demo.installed);
        assert_eq!(demo.status, "");
        assert!(parse_playnite_db(b"not litedb")
            .unwrap_err()
            .contains("Playnite"));
        assert!(parse_playnite_db(&[]).is_err());
    }

    #[test]
    fn playnite_csv_export_parses_quoted_names_seconds_and_skips_bad_rows() {
        let csv = "\"Name\",\"Provider\",\"ReleaseDate\",\"Playtime\",\"Source\",\"IsInstalled\"\r\n\"Hades, II\",\"Steam\",\"2024-05-06\",\"3600\",\"https://store.steampowered.com/app/1\",\"True\"\r\n\"Bad Row\",\"GOG\",\"\",\"not-seconds\",\"\",\"False\"\r\n\"Celeste\",\"GOG\",\"2018-01-25\",\"1800.4\",\"\",\"False\"\r\n";
        let games = parse_playnite_csv(csv).expect("CSV");
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].name, "Celeste");
        assert_eq!(games[0].playtime_seconds, 1800);
        assert_eq!(games[0].platform, "GOG");
        assert_eq!(games[1].name, "Hades, II");
        assert_eq!(games[1].playtime_seconds, 3600);
        assert_eq!(games[1].platform, "Steam");
        assert_eq!(games[1].source, "Steam");
        assert!(games[1].installed);
        assert!(parse_playnite_csv("").is_err());
        assert!(parse_playnite_csv("Name,Provider\nGame,Steam\n")
            .unwrap_err()
            .contains("Playtime"));
        assert!(parse_playnite_csv("Name,Playtime\n,60\n")
            .unwrap_err()
            .contains("No readable"));
    }

    #[test]
    fn playnite_import_adds_baselines_metadata_and_status_without_touching_sessions() {
        let root =
            std::env::temp_dir().join(format!("gh-playnite-import-{}", uuid::Uuid::new_v4()));
        let shared = test_shared(&root);
        shared.sessions.add_session(crate::store::Session {
            id: "existing".into(),
            game: "Hades II".into(),
            start: "2026-12-27T10:00:00Z".into(),
            end: "2026-12-27T11:00:00Z".into(),
            duration: 3600,
            ..crate::store::Session::default()
        });
        let games = vec![
            PlayniteGame {
                name: "Hades II".into(),
                platform: "Steam".into(),
                source: "Steam".into(),
                status: "finished".into(),
                playtime_seconds: 7200,
                played_on: "2026-12-20".into(),
                install_dir: r"D:\Games\Hades II".into(),
                installed: true,
            },
            PlayniteGame {
                name: "Retro Demo".into(),
                platform: "Other".into(),
                source: "GOG".into(),
                status: "backlog".into(),
                playtime_seconds: 0,
                played_on: String::new(),
                install_dir: String::new(),
                installed: false,
            },
        ];
        let message = shared
            .apply_playnite_import(&games, "games.db")
            .expect("import");
        assert!(message.contains("2 game(s)"));
        assert!(message.contains("1 real playtime total(s)"));
        let extras = shared.extras_snapshot();
        assert_eq!(shared.sessions.records().len(), 1);
        assert_eq!(extras.baselines.len(), 1);
        let baseline = &extras.baselines[0];
        assert_eq!(baseline.game, "Hades II");
        assert_eq!(baseline.seconds, 7200);
        assert_eq!(baseline.source, "playnite");
        assert_eq!(baseline.source_label(), "Playnite library");
        assert_eq!(baseline.played_on, "2026-12-20");
        assert_eq!(baseline.platform, "Steam");
        assert_eq!(extras.backlog["hades ii"].status, "finished");
        assert_eq!(
            extras.backlog["hades ii"].finished_on.as_deref(),
            Some("2026-12-20")
        );
        assert_eq!(extras.manual_games.len(), 2);
        assert_eq!(extras.tags["hades ii"], vec!["Steam".to_string()]);
        // A second import replaces the same baseline instead of doubling it.
        shared
            .apply_playnite_import(&games[..1], "games.db")
            .unwrap();
        let extras = shared.extras_snapshot();
        assert_eq!(extras.baselines.len(), 1);
        assert_eq!(extras.baselines[0].seconds, 7200);
        assert!(shared.apply_playnite_import(&[], "empty").is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
