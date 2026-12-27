//! Save-file calibration: read real play time from a game's save file where a
//! documented, readable format exists, and compare it with tracked time.
//!
//! Supported real formats:
//! - Minecraft Java world statistics (`saves/<world>/stats/<uuid>.json`,
//!   `stats.minecraft:play_time` or legacy `stats.stat.playOneMinute`, in
//!   ticks at 20 ticks per second).
//! - Stardew Valley `SaveGameInfo` XML (`<millisecondsPlayed>`).
//!
//! Every other game is reported as "not checked" with the reason; no play
//! time is guessed or read from unknown binary formats.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalibrationOutcome {
    Read {
        game: String,
        save_seconds: i64,
        tracked_seconds: i64,
        /// save_seconds - tracked_seconds. Positive means the save has more.
        difference_seconds: i64,
        source: String,
        format: &'static str,
    },
    NoSaveFound {
        game: String,
        tracked_seconds: i64,
        detail: String,
    },
    NotChecked {
        game: String,
        tracked_seconds: i64,
        reason: &'static str,
    },
}

impl CalibrationOutcome {
    pub fn summary(&self) -> String {
        match self {
            Self::Read {
                game,
                save_seconds,
                tracked_seconds,
                difference_seconds,
                format,
                ..
            } => {
                let direction = if *difference_seconds > 0 {
                    "more in the save file"
                } else if *difference_seconds < 0 {
                    "less in the save file"
                } else {
                    "same as tracked"
                };
                format!(
                    "{game}: save file {} ({format}) vs tracked {} — {} {}",
                    crate::format::fmt_duration(*save_seconds, false),
                    crate::format::fmt_duration(*tracked_seconds, false),
                    crate::format::fmt_duration(difference_seconds.abs(), false),
                    direction
                )
            }
            Self::NoSaveFound {
                game,
                tracked_seconds,
                detail,
            } => format!(
                "{game}: no readable save file found ({detail}). Tracked {}.",
                crate::format::fmt_duration(*tracked_seconds, false)
            ),
            Self::NotChecked {
                game,
                tracked_seconds,
                reason,
            } => format!(
                "{game}: not checked — {reason}. Tracked {}.",
                crate::format::fmt_duration(*tracked_seconds, false)
            ),
        }
    }
}

/// Real Minecraft Java statistics JSON. `minecraft:play_time` is the current
/// key (1.17+); older saves use `stat.playOneMinute`, also stored in ticks.
pub fn parse_minecraft_stats(text: &str) -> Option<i64> {
    let value: Value = serde_json::from_str(text).ok()?;
    let stats = value.get("stats")?;
    let ticks = stats
        .get("minecraft:play_time")
        .or_else(|| stats.get("stat.playOneMinute"))
        .and_then(Value::as_i64)?;
    (ticks >= 0).then_some(ticks / 20)
}

/// Real Stardew Valley SaveGameInfo XML: `<millisecondsPlayed>`.
pub fn parse_stardew_save_info(text: &str) -> Option<i64> {
    let lower = text.to_ascii_lowercase();
    let start = lower.find("<millisecondsplayed>")? + "<millisecondsplayed>".len();
    let rest = &text[start..];
    let end = rest.find('<')?;
    let digits = rest[..end].trim();
    let millis = digits.parse::<i64>().ok()?;
    (millis >= 0).then_some(millis / 1000)
}

fn newest_files(root: &Path, depth: usize, predicate: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, predicate: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() && depth > 0 {
                walk(&path, depth - 1, predicate, out);
            } else if kind.is_file() && predicate(&path) {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, depth, predicate, &mut out);
    out
}

fn read_minecraft(saves_roots: &[PathBuf], tracked_seconds: i64, game: &str) -> CalibrationOutcome {
    let mut best: Option<(i64, PathBuf)> = None;
    for root in saves_roots {
        let files = newest_files(root, 3, &|path| {
            path.extension()
                .map(|ext| ext.eq_ignore_ascii_case("json"))
                .unwrap_or(false)
                && path
                    .parent()
                    .and_then(Path::file_name)
                    .map(|name| name.to_string_lossy().eq_ignore_ascii_case("stats"))
                    .unwrap_or(false)
        });
        for file in files {
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            if let Some(seconds) = parse_minecraft_stats(&text) {
                if best
                    .as_ref()
                    .map(|(current, _)| seconds > *current)
                    .unwrap_or(true)
                {
                    best = Some((seconds, file));
                }
            }
        }
    }
    match best {
        Some((seconds, path)) => CalibrationOutcome::Read {
            game: game.to_string(),
            save_seconds: seconds,
            tracked_seconds,
            difference_seconds: seconds - tracked_seconds,
            source: path.to_string_lossy().to_string(),
            format: "Minecraft world stats",
        },
        None => CalibrationOutcome::NoSaveFound {
            game: game.to_string(),
            tracked_seconds,
            detail: "no Minecraft world stats JSON found".into(),
        },
    }
}

fn read_stardew(saves_roots: &[PathBuf], tracked_seconds: i64, game: &str) -> CalibrationOutcome {
    let mut best: Option<(i64, PathBuf)> = None;
    for root in saves_roots {
        let files = newest_files(root, 2, &|path| {
            path.file_name()
                .map(|name| {
                    let lower = name.to_string_lossy().to_lowercase();
                    lower == "savegameinfo" || lower == "savegameinfo.xml"
                })
                .unwrap_or(false)
        });
        for file in files {
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            if let Some(seconds) = parse_stardew_save_info(&text) {
                if best
                    .as_ref()
                    .map(|(current, _)| seconds > *current)
                    .unwrap_or(true)
                {
                    best = Some((seconds, file));
                }
            }
        }
    }
    match best {
        Some((seconds, path)) => CalibrationOutcome::Read {
            game: game.to_string(),
            save_seconds: seconds,
            tracked_seconds,
            difference_seconds: seconds - tracked_seconds,
            source: path.to_string_lossy().to_string(),
            format: "Stardew Valley SaveGameInfo",
        },
        None => CalibrationOutcome::NoSaveFound {
            game: game.to_string(),
            tracked_seconds,
            detail: "no Stardew Valley SaveGameInfo XML found".into(),
        },
    }
}

/// The readable save format for a game, if one exists.
pub fn save_format_for(game: &str) -> Option<&'static str> {
    let key = crate::nongames::norm(game);
    if key.contains("minecraft") {
        Some("minecraft")
    } else if key.contains("stardew valley") || key == "stardew" {
        Some("stardew")
    } else {
        None
    }
}

/// Compare one game's safe-readable save format with tracked time using
/// explicit save roots. Used by tests and by the real environment wrapper.
pub fn calibrate_in(
    game: &str,
    tracked_seconds: i64,
    minecraft_roots: &[PathBuf],
    stardew_roots: &[PathBuf],
) -> CalibrationOutcome {
    let game = game.trim();
    let tracked_seconds = tracked_seconds.max(0);
    match save_format_for(game) {
        Some("minecraft") => read_minecraft(minecraft_roots, tracked_seconds, game),
        Some("stardew") => read_stardew(stardew_roots, tracked_seconds, game),
        _ => CalibrationOutcome::NotChecked {
            game: game.to_string(),
            tracked_seconds,
            reason: "no readable save-time format is known for this game",
        },
    }
}

fn env_roots() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut mc = Vec::new();
    let mut sdv = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let base = PathBuf::from(appdata);
        mc.push(base.join(".minecraft").join("saves"));
        sdv.push(base.join("StardewValley").join("Saves"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let base = PathBuf::from(home);
        mc.push(base.join(".minecraft").join("saves"));
        sdv.push(base.join(".config").join("StardewValley").join("Saves"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let base = PathBuf::from(profile);
        mc.push(
            base.join("AppData")
                .join("Roaming")
                .join(".minecraft")
                .join("saves"),
        );
        sdv.push(
            base.join("AppData")
                .join("Roaming")
                .join("StardewValley")
                .join("Saves"),
        );
    }
    (mc, sdv)
}

/// Real environment calibration for one game.
pub fn calibrate(game: &str, tracked_seconds: i64) -> CalibrationOutcome {
    if save_format_for(game).is_none() {
        return CalibrationOutcome::NotChecked {
            game: game.trim().to_string(),
            tracked_seconds: tracked_seconds.max(0),
            reason: "no readable save-time format is known for this game",
        };
    }
    let (mc, sdv) = env_roots();
    calibrate_in(game, tracked_seconds, &mc, &sdv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minecraft_stats_read_current_and_legacy_ticks_at_twenty_per_second() {
        let current =
            r#"{"DataVersion":3839,"stats":{"minecraft:play_time":72000,"minecraft:jump":5}}"#;
        assert_eq!(parse_minecraft_stats(current), Some(3600));
        let legacy = r#"{"stats":{"stat.playOneMinute":144000}}"#;
        assert_eq!(parse_minecraft_stats(legacy), Some(7200));
        assert_eq!(
            parse_minecraft_stats(r#"{"stats":{"minecraft:play_time":-20}}"#),
            None
        );
        assert_eq!(parse_minecraft_stats(r#"{"stats":{}}"#), None);
        assert_eq!(parse_minecraft_stats("not json"), None);
    }

    #[test]
    fn stardew_save_info_reads_real_milliseconds_played() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?><SaveGame><player><name>Parth</name><millisecondsPlayed>12345678</millisecondsPlayed></player></SaveGame>"#;
        assert_eq!(parse_stardew_save_info(xml), Some(12345));
        assert_eq!(
            parse_stardew_save_info(
                "<SaveGame><millisecondsPlayed> 60000 </millisecondsPlayed></SaveGame>"
            ),
            Some(60)
        );
        assert_eq!(parse_stardew_save_info("<SaveGame></SaveGame>"), None);
        assert_eq!(
            parse_stardew_save_info("<millisecondsPlayed>abc</millisecondsPlayed>"),
            None
        );
    }

    #[test]
    fn readable_saves_are_discovered_and_compared_with_tracked_time() {
        let root = std::env::temp_dir().join(format!("gh-savecal-{}", uuid::Uuid::new_v4()));
        let mc_root = root.join("minecraft").join("saves");
        let world = mc_root.join("Survival");
        fs::create_dir_all(world.join("stats")).unwrap();
        fs::write(
            world.join("stats").join("abc.json"),
            r#"{"stats":{"minecraft:play_time":360000}}"#,
        )
        .unwrap();
        let sdv_root = root.join("stardew").join("Saves");
        let farm = sdv_root.join("Farm_123");
        fs::create_dir_all(&farm).unwrap();
        fs::write(
            farm.join("SaveGameInfo"),
            "<SaveGame><millisecondsPlayed>5400000</millisecondsPlayed></SaveGame>",
        )
        .unwrap();
        let mc = calibrate_in("Minecraft", 4 * 3600, std::slice::from_ref(&mc_root), &[]);
        match mc {
            CalibrationOutcome::Read {
                save_seconds,
                tracked_seconds,
                difference_seconds,
                format,
                ..
            } => {
                assert_eq!(save_seconds, 18_000);
                assert_eq!(tracked_seconds, 14_400);
                assert_eq!(difference_seconds, 3600, "1h more in the save file");
                assert_eq!(format, "Minecraft world stats");
                assert!(mc.summary().contains("1h 00m more in the save file"));
            }
            other => panic!("unexpected {other:?}"),
        }
        let sdv = calibrate_in(
            "Stardew Valley",
            2 * 3600,
            &[],
            std::slice::from_ref(&sdv_root),
        );
        match sdv {
            CalibrationOutcome::Read {
                save_seconds,
                difference_seconds,
                format,
                ..
            } => {
                assert_eq!(save_seconds, 5400);
                assert_eq!(difference_seconds, 5400 - 7200);
                assert_eq!(format, "Stardew Valley SaveGameInfo");
                assert!(sdv.summary().contains("less in the save file"));
            }
            other => panic!("unexpected {other:?}"),
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn unsupported_games_and_missing_saves_are_reported_honestly() {
        let unknown = calibrate_in("Hades II", 3600, &[], &[]);
        assert!(matches!(unknown, CalibrationOutcome::NotChecked { .. }));
        assert!(unknown.summary().contains("not checked"));
        assert!(unknown.summary().contains("no readable save-time format"));
        let empty = std::env::temp_dir().join(format!("gh-nosave-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&empty).unwrap();
        let missing = calibrate_in("Minecraft", 3600, std::slice::from_ref(&empty), &[]);
        assert!(matches!(missing, CalibrationOutcome::NoSaveFound { .. }));
        assert!(missing.summary().contains("no readable save file found"));
        let empty_sdv = calibrate_in("Stardew Valley", 0, &[], std::slice::from_ref(&empty));
        assert!(matches!(empty_sdv, CalibrationOutcome::NoSaveFound { .. }));
        let _ = fs::remove_dir_all(empty);
    }
}
