//! Read-only in-game playtime from openly documented save files.
//!
//! Two plain-text formats are supported, and only these two:
//!
//! - Minecraft: Java Edition statistics JSON. The Minecraft Wiki documents the
//!   path `.minecraft/saves/<world>/stats/<uuid>.json`, the
//!   `stats["minecraft:custom"]` object, and `minecraft:play_time` in ticks
//!   (20 ticks = 0.05 seconds each). Files from 1.13 to 1.16 use the older name
//!   `minecraft:play_one_minute` in the same unit.
//!   <https://minecraft.wiki/w/Statistics>
//! - Stardew Valley PC saves. The Stardew Valley Wiki documents XML saves at
//!   `%appdata%\StardewValley\Saves\<farm>_<id>\<farm>_<id>` with a matching
//!   `SaveGameInfo` file, and `~/.config/StardewValley/Saves` on Linux/macOS.
//!   The field `millisecondsPlayed` is documented by the open Stardew Valley
//!   Data save parser and is inside the main save's `<player>` element.
//!   <https://stardewvalleywiki.com/Saves>
//!   <https://stardew-valley-data.chiefpansancolt.dev/docs/save-parser>
//!
//! Files are opened with `fs::read` only and are never written, moved or
//! repaired. Both formats are uncompressed, so nothing is unpacked. Any game or
//! file that does not match the documented layout gives `NotChecked` with the
//! reason, never an estimated or zero playtime.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAX_SAVE_BYTES: u64 = 64 * 1024 * 1024;
const TICKS_PER_SECOND: u64 = 20;
const MILLIS_PER_SECOND: u64 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SaveFormat {
    MinecraftJava,
    StardewValley,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavePlaytime {
    Checked { seconds: i64, source: String },
    NotChecked { reason: String },
}

impl SavePlaytime {
    fn not_checked(reason: impl Into<String>) -> Self {
        Self::NotChecked {
            reason: reason.into(),
        }
    }
}

/// Default save folders for the current account, from the documented paths.
#[derive(Clone, Debug)]
pub struct SaveLocations {
    pub minecraft_saves: Option<PathBuf>,
    pub stardew_saves: Option<PathBuf>,
}

impl SaveLocations {
    /// Resolve the documented save folders without touching the files.
    pub fn system() -> Self {
        let appdata = env_path("APPDATA");
        let home = env_path("HOME").or_else(|| env_path("USERPROFILE"));
        let xdg_config = env_path("XDG_CONFIG_HOME");

        let minecraft_saves = appdata
            .as_ref()
            .map(|path| path.join(".minecraft").join("saves"))
            .or_else(|| {
                home.as_ref()
                    .map(|path| path.join(".minecraft").join("saves"))
            });

        let stardew_saves = if cfg!(windows) {
            appdata
                .as_ref()
                .map(|path| path.join("StardewValley").join("Saves"))
        } else {
            match (xdg_config, home) {
                (Some(path), _) => Some(path.join("StardewValley").join("Saves")),
                (None, Some(path)) => {
                    Some(path.join(".config").join("StardewValley").join("Saves"))
                }
                (None, None) => None,
            }
        };

        Self {
            minecraft_saves,
            stardew_saves,
        }
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Match only titles whose save layout is documented and implemented here.
fn format_for_game(game: &str) -> Option<SaveFormat> {
    match crate::nongames::norm(game).as_str() {
        "minecraft" | "minecraft java" | "minecraft java edition" => {
            Some(SaveFormat::MinecraftJava)
        }
        "stardew valley" => Some(SaveFormat::StardewValley),
        _ => None,
    }
}

/// Read the newest valid-looking save file for a game, read-only.
pub fn read_game_playtime(game: &str, locations: &SaveLocations) -> SavePlaytime {
    let Some(format) = format_for_game(game) else {
        return SavePlaytime::not_checked("no proven save reader for this game");
    };
    let result = match format {
        SaveFormat::MinecraftJava => match locations.minecraft_saves.as_deref() {
            Some(path) => read_minecraft_saves(path),
            None => {
                Err("Minecraft Java saves folder is not known (APPDATA/HOME is not set)".into())
            }
        },
        SaveFormat::StardewValley => match locations.stardew_saves.as_deref() {
            Some(path) => read_stardew_saves(path),
            None => {
                Err("Stardew Valley saves folder is not known (APPDATA/HOME is not set)".into())
            }
        },
    };
    match result {
        Ok(reading) => SavePlaytime::Checked {
            seconds: reading.seconds,
            source: reading.source,
        },
        Err(reason) => SavePlaytime::not_checked(reason),
    }
}

struct Reading {
    seconds: i64,
    source: String,
}

fn read_save_file(path: &Path) -> Result<Vec<u8>, String> {
    let metadata =
        fs::metadata(path).map_err(|error| format!("save file could not be read: {error}"))?;
    if metadata.len() > MAX_SAVE_BYTES {
        return Err(format!(
            "save file is larger than {} MiB and was not read",
            MAX_SAVE_BYTES / (1024 * 1024)
        ));
    }
    let bytes = fs::read(path).map_err(|error| format!("save file could not be read: {error}"))?;
    if bytes.len() as u64 > MAX_SAVE_BYTES {
        return Err(format!(
            "save file is larger than {} MiB and was not read",
            MAX_SAVE_BYTES / (1024 * 1024)
        ));
    }
    Ok(bytes)
}

fn modified_at(path: &Path) -> SystemTime {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

fn newest_file(mut files: Vec<(PathBuf, SystemTime)>) -> Option<PathBuf> {
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    files.into_iter().next().map(|(path, _)| path)
}

fn read_minecraft_saves(saves: &Path) -> Result<Reading, String> {
    if !saves.is_dir() {
        return Err(format!(
            "Minecraft Java saves folder not found at {}",
            saves.display()
        ));
    }
    let worlds = fs::read_dir(saves)
        .map_err(|error| format!("Minecraft Java saves folder could not be read: {error}"))?;
    let mut files = Vec::new();
    for world in worlds.flatten() {
        let world_path = world.path();
        if !world_path.is_dir() {
            continue;
        }
        let Ok(stats_entries) = fs::read_dir(world_path.join("stats")) else {
            continue;
        };
        for entry in stats_entries.flatten() {
            let path = entry.path();
            let is_json = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
            if path.is_file() && is_json {
                files.push((path.clone(), modified_at(&path)));
            }
        }
    }
    let Some(path) = newest_file(files) else {
        return Err(format!(
            "no Minecraft Java stats JSON file found under {}",
            saves.display()
        ));
    };
    let bytes = read_save_file(&path)?;
    parse_minecraft_stats(&bytes).map_err(|reason| format!("{}: {reason}", path.display()))
}

fn read_stardew_saves(saves: &Path) -> Result<Reading, String> {
    if !saves.is_dir() {
        return Err(format!(
            "Stardew Valley saves folder not found at {}",
            saves.display()
        ));
    }
    let folders = fs::read_dir(saves)
        .map_err(|error| format!("Stardew Valley saves folder could not be read: {error}"))?;
    let mut files = Vec::new();
    for folder in folders.flatten() {
        let folder_path = folder.path();
        if !folder_path.is_dir() {
            continue;
        }
        let Some(name) = folder_path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let main = folder_path.join(name);
        let info = folder_path.join("SaveGameInfo");
        if main.is_file() && info.is_file() {
            files.push((main.clone(), modified_at(&main)));
        }
    }
    let Some(path) = newest_file(files) else {
        return Err(format!(
            "no Stardew Valley save file found under {}",
            saves.display()
        ));
    };
    let bytes = read_save_file(&path)?;
    parse_stardew_save(&bytes).map_err(|reason| format!("{}: {reason}", path.display()))
}

fn parse_minecraft_stats(bytes: &[u8]) -> Result<Reading, String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if bytes.is_empty() {
        return Err("save file is empty or truncated".into());
    }
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| "save file is truncated or is not valid JSON".to_string())?;
    let Some(root) = value.as_object() else {
        return Err("file is not a Minecraft Java statistics file".into());
    };
    if root.get("DataVersion").and_then(Value::as_u64).is_none() {
        return Err("file is not a Minecraft Java statistics file (missing DataVersion)".into());
    }
    let Some(custom) = root
        .get("stats")
        .and_then(Value::as_object)
        .and_then(|stats| stats.get("minecraft:custom"))
        .and_then(Value::as_object)
    else {
        return Err(
            "file is not a Minecraft Java statistics file (missing stats.minecraft:custom)".into(),
        );
    };
    let (field, raw) = if let Some(value) = custom.get("minecraft:play_time") {
        ("minecraft:play_time", value)
    } else if let Some(value) = custom.get("minecraft:play_one_minute") {
        ("minecraft:play_one_minute", value)
    } else {
        return Err("documented playtime field minecraft:play_time is missing".into());
    };
    let Some(ticks) = raw.as_u64() else {
        return Err(
            "documented playtime field does not match the documentation (expected whole ticks)"
                .into(),
        );
    };
    if ticks == 0 {
        return Err("documented playtime field is zero".into());
    }
    let seconds = ticks / TICKS_PER_SECOND;
    if seconds == 0 {
        return Err("documented playtime field is less than one second".into());
    }
    let seconds = i64::try_from(seconds)
        .map_err(|_| "documented playtime field is out of range".to_string())?;
    Ok(Reading {
        seconds,
        source: format!("Minecraft Java world stats ({field}; newest stats file)"),
    })
}

fn find_tag_end(text: &str, from: usize) -> Result<usize, String> {
    let bytes = text.as_bytes();
    let mut quote = None;
    let mut index = from;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(active) if byte == active => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Ok(index),
            _ => {}
        }
        index += 1;
    }
    Err("save file is truncated XML (a tag is not closed)".into())
}

fn parse_stardew_save(bytes: &[u8]) -> Result<Reading, String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if bytes.is_empty() {
        return Err("save file is empty or truncated".into());
    }
    let xml = std::str::from_utf8(bytes)
        .map_err(|_| "file is not a Stardew Valley XML save (not UTF-8)".to_string())?;

    let mut pos = 0;
    let mut root_started = false;
    let mut root_closed = false;
    let mut depth = 0usize;
    let mut player_depth = None;
    let mut play_ms = None;

    while let Some(relative) = xml[pos..].find('<') {
        let start = pos + relative;
        let rest = &xml[start..];
        if rest.starts_with("<!--") {
            let end = rest
                .find("-->")
                .ok_or_else(|| "save file is truncated XML (comment is not closed)".to_string())?;
            pos = start + end + 3;
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            let end = rest.find("]]>").ok_or_else(|| {
                "save file is truncated XML (CDATA section is not closed)".to_string()
            })?;
            pos = start + end + 3;
            continue;
        }
        if rest.starts_with("<?") {
            let end = rest.find("?>").ok_or_else(|| {
                "save file is truncated XML (declaration is not closed)".to_string()
            })?;
            pos = start + end + 2;
            continue;
        }
        if rest.starts_with("<!") {
            let end = find_tag_end(xml, start + 2)?;
            pos = end + 1;
            continue;
        }
        let bytes = xml.as_bytes();
        if start + 1 >= bytes.len() {
            return Err("save file is truncated XML".into());
        }
        let closing = bytes[start + 1] == b'/';
        let name_start = start + if closing { 2 } else { 1 };
        let mut name_end = name_start;
        while name_end < bytes.len() {
            let byte = bytes[name_end];
            if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':') {
                name_end += 1;
            } else {
                break;
            }
        }
        if name_end == name_start {
            return Err("save file is malformed XML (a tag has no name)".into());
        }
        let name = &xml[name_start..name_end];
        let end = find_tag_end(xml, name_end)?;
        let self_closing = !closing && xml[name_end..end].trim_end().ends_with('/');

        if !root_started {
            if closing {
                return Err(
                    "file is not a Stardew Valley XML save (closing tag before root)".into(),
                );
            }
            if name != "SaveGame" {
                return Err(format!(
                    "file is not a Stardew Valley main save (root is <{name}>, not <SaveGame>)"
                ));
            }
            if self_closing {
                return Err("save file is not a Stardew Valley main save (empty root)".into());
            }
            root_started = true;
            depth = 1;
            pos = end + 1;
            continue;
        }

        if root_closed {
            return Err(
                "file is not a Stardew Valley main save (content after </SaveGame>)".into(),
            );
        }

        if closing {
            if depth == 0 {
                return Err("save file is malformed XML (extra closing tag)".into());
            }
            if name == "player" && depth == 2 {
                player_depth = None;
            }
            depth -= 1;
            if depth == 0 {
                if name != "SaveGame" {
                    return Err(
                        "file is not a Stardew Valley main save (root closes with the wrong tag)"
                            .into(),
                    );
                }
                root_closed = true;
                if !xml[end + 1..].trim().is_empty() {
                    return Err(
                        "file is not a Stardew Valley main save (content after </SaveGame>)".into(),
                    );
                }
                break;
            }
            pos = end + 1;
            continue;
        }

        if name == "player" && depth == 1 && !self_closing {
            if player_depth.is_some() {
                return Err("save file has more than one <player> block".into());
            }
            player_depth = Some(2);
            depth += 1;
            pos = end + 1;
            continue;
        }

        if name == "millisecondsPlayed" && player_depth == Some(depth) {
            if self_closing {
                return Err("documented millisecondsPlayed field is empty".into());
            }
            let value_start = end + 1;
            let close_tag = "</millisecondsPlayed>";
            let close_start = xml[value_start..]
                .find(close_tag)
                .map(|relative| value_start + relative)
                .ok_or_else(|| {
                    "save file is truncated XML (millisecondsPlayed is not closed)".to_string()
                })?;
            let raw = xml[value_start..close_start].trim();
            if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(
                    "documented millisecondsPlayed field does not match the documentation (expected whole milliseconds)"
                        .into(),
                );
            }
            if play_ms.is_some() {
                return Err("documented millisecondsPlayed field appears more than once".into());
            }
            let milliseconds: u64 = raw
                .parse()
                .map_err(|_| "documented millisecondsPlayed field is out of range".to_string())?;
            play_ms = Some(milliseconds);
            pos = close_start + close_tag.len();
            continue;
        }

        if !self_closing {
            depth += 1;
        }
        pos = end + 1;
    }

    if !root_started {
        return Err("file is not a Stardew Valley XML save (missing <SaveGame> root)".into());
    }
    if !root_closed {
        return Err("save file is truncated XML (missing </SaveGame>)".into());
    }
    let Some(milliseconds) = play_ms else {
        return Err("documented millisecondsPlayed field is missing from <player>".into());
    };
    if milliseconds == 0 {
        return Err("documented millisecondsPlayed field is zero".into());
    }
    let seconds = milliseconds / MILLIS_PER_SECOND;
    if seconds == 0 {
        return Err("documented millisecondsPlayed field is less than one second".into());
    }
    let seconds = i64::try_from(seconds)
        .map_err(|_| "documented millisecondsPlayed field is out of range".to_string())?;
    Ok(Reading {
        seconds,
        source: "Stardew Valley main save (millisecondsPlayed; newest save)".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINECRAFT_STATS: &[u8] = br#"{
  "DataVersion": 5136,
  "stats": {
    "minecraft:mined": {
      "minecraft:oak_log": 1
    },
    "minecraft:custom": {
      "minecraft:play_time": 72460,
      "minecraft:walk_one_cm": 100
    }
  }
}"#;

    const MINECRAFT_LEGACY: &[u8] = br#"{
  "DataVersion": 2586,
  "stats": {
    "minecraft:custom": {
      "minecraft:play_one_minute": 144000
    }
  }
}"#;

    const STARDEW_MAIN: &[u8] = br#"<?xml version="1.0" encoding="utf-8"?>
<SaveGame xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:xsd="http://www.w3.org/2001/XMLSchema">
  <player>
    <name>TestFarmer</name>
    <farmName>TestFarm</farmName>
    <millisecondsPlayed>3723456</millisecondsPlayed>
    <items>
      <Item>
        <money>5</money>
      </Item>
    </items>
  </player>
  <dayOfMonth>1</dayOfMonth>
</SaveGame>
"#;

    const STARDEW_INFO: &[u8] = br#"<?xml version="1.0" encoding="utf-8"?>
<Farmer>
  <name>TestFarmer</name>
  <millisecondsPlayed>999999999</millisecondsPlayed>
</Farmer>
"#;

    struct TempSaves {
        root: PathBuf,
    }

    impl TempSaves {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!(
                "gamehours_save_playtime_{}_{}",
                std::process::id(),
                name
            ));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).expect("temp root");
            Self { root }
        }

        fn locations(&self) -> SaveLocations {
            SaveLocations {
                minecraft_saves: Some(self.root.join("minecraft_saves")),
                stardew_saves: Some(self.root.join("stardew_saves")),
            }
        }

        fn write(&self, relative: &str, bytes: &[u8]) -> PathBuf {
            let path = self.root.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("temp parent");
            }
            fs::write(&path, bytes).expect("temp save");
            path
        }
    }

    impl Drop for TempSaves {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn minecraft_stats_fixture_reads_documented_ticks() {
        let temp = TempSaves::new("minecraft_ok");
        temp.write(
            "minecraft_saves/TestWorld/stats/12345678-1234-1234-1234-123456789abc.json",
            MINECRAFT_STATS,
        );
        let result = read_game_playtime("Minecraft: Java Edition", &temp.locations());
        match result {
            SavePlaytime::Checked { seconds, source } => {
                assert_eq!(seconds, 3623);
                assert!(source.contains("minecraft:play_time"), "{source}");
                assert_eq!(crate::format::fmt_duration(seconds, false), "1h 00m");
            }
            other => panic!("expected checked playtime, got {other:?}"),
        }
    }

    #[test]
    fn minecraft_legacy_play_one_minute_fixture_is_supported() {
        let temp = TempSaves::new("minecraft_legacy");
        temp.write(
            "minecraft_saves/TestWorld/stats/12345678-1234-1234-1234-123456789abc.json",
            MINECRAFT_LEGACY,
        );
        let result = read_game_playtime("Minecraft", &temp.locations());
        match result {
            SavePlaytime::Checked { seconds, source } => {
                assert_eq!(seconds, 7200);
                assert!(source.contains("minecraft:play_one_minute"), "{source}");
            }
            other => panic!("expected checked playtime, got {other:?}"),
        }
    }

    #[test]
    fn stardew_main_save_fixture_reads_documented_milliseconds() {
        let temp = TempSaves::new("stardew_ok");
        temp.write(
            "stardew_saves/TestFarm_123456789/TestFarm_123456789",
            STARDEW_MAIN,
        );
        temp.write(
            "stardew_saves/TestFarm_123456789/SaveGameInfo",
            STARDEW_INFO,
        );
        let result = read_game_playtime("Stardew Valley", &temp.locations());
        match result {
            SavePlaytime::Checked { seconds, source } => {
                assert_eq!(seconds, 3723);
                assert!(source.contains("main save"), "{source}");
                assert_eq!(crate::format::fmt_duration(seconds, false), "1h 02m");
            }
            other => panic!("expected checked playtime, got {other:?}"),
        }
    }

    #[test]
    fn truncated_minecraft_json_is_not_checked() {
        let temp = TempSaves::new("minecraft_truncated");
        let full = MINECRAFT_STATS;
        temp.write(
            "minecraft_saves/TestWorld/stats/12345678-1234-1234-1234-123456789abc.json",
            &full[..full.len() / 2],
        );
        let result = read_game_playtime("Minecraft", &temp.locations());
        match result {
            SavePlaytime::NotChecked { reason } => {
                assert!(reason.contains("truncated"), "{reason}");
            }
            other => panic!("expected not checked, got {other:?}"),
        }
    }

    #[test]
    fn truncated_stardew_xml_is_not_checked() {
        let temp = TempSaves::new("stardew_truncated");
        let cut = b"<?xml version=\"1.0\"?><SaveGame><player><name>Test</name><millisecondsPlayed>3723456</millisecondsPlayed></player>";
        temp.write("stardew_saves/TestFarm_123456789/TestFarm_123456789", cut);
        temp.write(
            "stardew_saves/TestFarm_123456789/SaveGameInfo",
            STARDEW_INFO,
        );
        let result = read_game_playtime("Stardew Valley", &temp.locations());
        match result {
            SavePlaytime::NotChecked { reason } => {
                assert!(reason.contains("truncated"), "{reason}");
            }
            other => panic!("expected not checked, got {other:?}"),
        }
    }

    #[test]
    fn wrong_magic_header_is_not_checked() {
        let temp = TempSaves::new("stardew_wrong_magic");
        temp.write(
            "stardew_saves/TestFarm_123456789/TestFarm_123456789",
            b"PK\x03\x04\x14\x00\x00\x00not a stardew valley save",
        );
        temp.write(
            "stardew_saves/TestFarm_123456789/SaveGameInfo",
            STARDEW_INFO,
        );
        let result = read_game_playtime("Stardew Valley", &temp.locations());
        match result {
            SavePlaytime::NotChecked { reason } => {
                assert!(reason.contains("not a Stardew Valley XML save"), "{reason}");
            }
            other => panic!("expected not checked, got {other:?}"),
        }
    }

    #[test]
    fn non_format_files_are_not_checked() {
        let temp = TempSaves::new("non_format");
        temp.write(
            "minecraft_saves/TestWorld/stats/12345678-1234-1234-1234-123456789abc.json",
            br#"{"hello":"world"}"#,
        );
        match read_game_playtime("Minecraft", &temp.locations()) {
            SavePlaytime::NotChecked { reason } => {
                assert!(
                    reason.contains("not a Minecraft Java statistics file"),
                    "{reason}"
                );
            }
            other => panic!("expected not checked, got {other:?}"),
        }

        temp.write(
            "stardew_saves/TestFarm_123456789/TestFarm_123456789",
            b"<Farmer><name>Test</name></Farmer>",
        );
        temp.write(
            "stardew_saves/TestFarm_123456789/SaveGameInfo",
            STARDEW_INFO,
        );
        match read_game_playtime("Stardew Valley", &temp.locations()) {
            SavePlaytime::NotChecked { reason } => {
                assert!(
                    reason.contains("root is <Farmer>, not <SaveGame>"),
                    "{reason}"
                );
            }
            other => panic!("expected not checked, got {other:?}"),
        }
    }

    #[test]
    fn missing_save_files_and_folders_are_not_checked() {
        let temp = TempSaves::new("missing");
        match read_game_playtime("Minecraft", &temp.locations()) {
            SavePlaytime::NotChecked { reason } => {
                assert!(reason.contains("saves folder not found"), "{reason}");
            }
            other => panic!("expected not checked, got {other:?}"),
        }
        match read_game_playtime("Stardew Valley", &temp.locations()) {
            SavePlaytime::NotChecked { reason } => {
                assert!(reason.contains("saves folder not found"), "{reason}");
            }
            other => panic!("expected not checked, got {other:?}"),
        }

        fs::create_dir_all(temp.root.join("minecraft_saves")).expect("minecraft folder");
        fs::create_dir_all(temp.root.join("stardew_saves")).expect("stardew folder");
        match read_game_playtime("Minecraft", &temp.locations()) {
            SavePlaytime::NotChecked { reason } => {
                assert!(
                    reason.contains("no Minecraft Java stats JSON file found"),
                    "{reason}"
                );
            }
            other => panic!("expected not checked, got {other:?}"),
        }
        match read_game_playtime("Stardew Valley", &temp.locations()) {
            SavePlaytime::NotChecked { reason } => {
                assert!(
                    reason.contains("no Stardew Valley save file found"),
                    "{reason}"
                );
            }
            other => panic!("expected not checked, got {other:?}"),
        }
    }

    #[test]
    fn wrong_field_values_are_not_checked_never_zero() {
        let temp = TempSaves::new("field_mismatch");
        temp.write(
            "minecraft_saves/TestWorld/stats/12345678-1234-1234-1234-123456789abc.json",
            br#"{"DataVersion":5136,"stats":{"minecraft:custom":{"minecraft:play_time":0}}}"#,
        );
        match read_game_playtime("Minecraft", &temp.locations()) {
            SavePlaytime::NotChecked { reason } => {
                assert!(reason.contains("field is zero"), "{reason}");
            }
            other => panic!("expected not checked, got {other:?}"),
        }

        temp.write(
            "minecraft_saves/TestWorld/stats/12345678-1234-1234-1234-123456789abc.json",
            br#"{"DataVersion":5136,"stats":{"minecraft:custom":{"minecraft:play_time":"72460"}}}"#,
        );
        match read_game_playtime("Minecraft", &temp.locations()) {
            SavePlaytime::NotChecked { reason } => {
                assert!(
                    reason.contains("does not match the documentation"),
                    "{reason}"
                );
            }
            other => panic!("expected not checked, got {other:?}"),
        }

        temp.write(
            "stardew_saves/TestFarm_123456789/TestFarm_123456789",
            b"<SaveGame><player><millisecondsPlayed>0</millisecondsPlayed></player></SaveGame>",
        );
        temp.write(
            "stardew_saves/TestFarm_123456789/SaveGameInfo",
            STARDEW_INFO,
        );
        match read_game_playtime("Stardew Valley", &temp.locations()) {
            SavePlaytime::NotChecked { reason } => {
                assert!(reason.contains("field is zero"), "{reason}");
            }
            other => panic!("expected not checked, got {other:?}"),
        }
    }

    #[test]
    fn unsupported_game_is_never_guessed() {
        let temp = TempSaves::new("unsupported");
        temp.write(
            "stardew_saves/TestFarm_123456789/TestFarm_123456789",
            STARDEW_MAIN,
        );
        temp.write(
            "stardew_saves/TestFarm_123456789/SaveGameInfo",
            STARDEW_INFO,
        );
        let result = read_game_playtime("Terraria", &temp.locations());
        assert_eq!(
            result,
            SavePlaytime::NotChecked {
                reason: "no proven save reader for this game".into()
            }
        );
    }
}
