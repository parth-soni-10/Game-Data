//! Automatic emulator and ROM folder discovery.
//!
//! Discovery reads real folders and real config formats: RetroArch's
//! `retroarch.cfg` (`rgui_browser_directory`), Ryujinx's `Config.json`
//! (`game_dirs`), PCSX2's `PCSX2.ini` (`[RecentISOList]`) and configured game
//! folders with real ROM file extensions. Emulator executables are found in
//! configured folders and common per-user app folders. Nothing is invented
//! when a folder or config file is missing.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmulatorInfo {
    pub family: String,
    pub name: String,
    pub exe_path: String,
    /// Where it was found: "game folder", "app folder", "config folder".
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RomFolder {
    pub family: String,
    pub path: String,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmulatorDiscovery {
    pub emulators: Vec<EmulatorInfo>,
    pub rom_folders: Vec<RomFolder>,
    pub scanned_at: String,
}

impl EmulatorDiscovery {
    pub fn load(path: &Path) -> Option<Self> {
        let text = fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::config::write_json(path, self)
    }

    #[allow(dead_code)]
    pub fn emulator_count(&self, family: &str) -> usize {
        self.emulators
            .iter()
            .filter(|item| item.family == family)
            .count()
    }

    #[allow(dead_code)]
    pub fn rom_folders_for(&self, family: &str) -> Vec<&RomFolder> {
        self.rom_folders
            .iter()
            .filter(|item| item.family == family)
            .collect()
    }
}

/// Emulator executable names mapped to the same families as gamedetect.
const EMULATOR_EXES: &[(&str, &str, &[&str])] = &[
    (
        "retroarch",
        "RetroArch",
        &["retroarch.exe", "retroarch_debug.exe"],
    ),
    ("dolphin", "Dolphin", &["dolphin.exe", "dolphin-emu.exe"]),
    ("pcsx2", "PCSX2", &["pcsx2-qt.exe", "pcsx2.exe"]),
    (
        "ppsspp",
        "PPSSPP",
        &["ppssppwindows64.exe", "ppssppwindows.exe", "ppsspp.exe"],
    ),
    (
        "duckstation",
        "DuckStation",
        &["duckstation-qt.exe", "duckstation.exe"],
    ),
    ("mgba", "mGBA", &["mgba.exe", "mgba-qt.exe"]),
    ("cemu", "Cemu", &["cemu.exe"]),
    ("ryujinx", "Ryujinx", &["ryujinx.exe", "ryujinx.ava.exe"]),
    ("yuzu", "yuzu", &["yuzu.exe", "yuzu-cmd.exe"]),
    ("rpcs3", "RPCS3", &["rpcs3.exe"]),
    ("shadps4", "shadPS4", &["shadps4.exe", "shadps4-qt.exe"]),
    ("xemu", "xemu", &["xemu.exe"]),
    (
        "xenia",
        "Xenia",
        &["xenia_canary.exe", "xenia.exe", "xenia-canary.exe"],
    ),
    ("citra", "Citra", &["citra-qt.exe", "citra.exe"]),
];

/// Known per-user emulator folders to check under APPDATA / LOCALAPPDATA.
const APP_FOLDERS: &[(&str, &str, &[&str])] = &[
    ("retroarch", "RetroArch", &["RetroArch"]),
    ("dolphin", "Dolphin", &["Dolphin Emulator"]),
    ("pcsx2", "PCSX2", &["PCSX2"]),
    ("ppsspp", "PPSSPP", &["PPSSPP"]),
    ("duckstation", "DuckStation", &["DuckStation"]),
    ("mgba", "mGBA", &["mGBA"]),
    ("cemu", "Cemu", &["Cemu"]),
    ("ryujinx", "Ryujinx", &["Ryujinx"]),
    ("yuzu", "yuzu", &["yuzu"]),
    ("rpcs3", "RPCS3", &["rpcs3"]),
    ("shadps4", "shadPS4", &["shadPS4"]),
    ("xemu", "xemu", &["xemu"]),
    ("xenia", "Xenia", &["Xenia"]),
    ("citra", "Citra", &["Citra"]),
];

fn family_for_exe(file_name: &str) -> Option<(&'static str, &'static str)> {
    let lower = file_name.to_lowercase();
    for (family, name, exes) in EMULATOR_EXES {
        if exes.contains(&lower.as_str()) {
            return Some((family, name));
        }
    }
    // Variants with version/arch suffixes still belong to the family. Only
    // executables count, so RetroArch's config file is never an "emulator".
    if !lower.ends_with(".exe") {
        return None;
    }
    if lower.starts_with("pcsx2") {
        Some(("pcsx2", "PCSX2"))
    } else if lower.starts_with("ppsspp") {
        Some(("ppsspp", "PPSSPP"))
    } else if lower.starts_with("duckstation") {
        Some(("duckstation", "DuckStation"))
    } else if lower.starts_with("mgba") {
        Some(("mgba", "mGBA"))
    } else if lower.starts_with("retroarch") {
        Some(("retroarch", "RetroArch"))
    } else if lower.starts_with("ryujinx") {
        Some(("ryujinx", "Ryujinx"))
    } else if lower.starts_with("yuzu") {
        Some(("yuzu", "yuzu"))
    } else if lower.starts_with("rpcs3") {
        Some(("rpcs3", "RPCS3"))
    } else if lower.starts_with("shadps4") {
        Some(("shadps4", "shadPS4"))
    } else if lower.starts_with("xemu") {
        Some(("xemu", "xemu"))
    } else if lower.starts_with("xenia") {
        Some(("xenia", "Xenia"))
    } else if lower.starts_with("citra")
        || lower.starts_with("lime3ds")
        || lower.starts_with("azahar")
    {
        Some(("citra", "Citra"))
    } else {
        None
    }
}

fn push_emulator(out: &mut EmulatorDiscovery, family: &str, name: &str, exe: &Path, source: &str) {
    let text = exe.to_string_lossy().to_string();
    if out
        .emulators
        .iter()
        .any(|item| item.exe_path.eq_ignore_ascii_case(&text))
    {
        return;
    }
    out.emulators.push(EmulatorInfo {
        family: family.to_string(),
        name: name.to_string(),
        exe_path: text,
        source: source.to_string(),
    });
}

fn push_folder(out: &mut EmulatorDiscovery, family: &str, path: &str, source: &str) {
    let path = path.trim().trim_matches('"').trim();
    if path.is_empty() {
        return;
    }
    let key = path
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    if out.rom_folders.iter().any(|item| {
        item.path
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
            == key
    }) {
        return;
    }
    out.rom_folders.push(RomFolder {
        family: family.to_string(),
        path: path.to_string(),
        source: source.to_string(),
    });
}

/// Find emulator executables in a configured folder (depth 2) and common
/// per-user app folders, then read their real config files for ROM folders.
pub fn discover(
    extra_folders: &[String],
    appdata: &[PathBuf],
    localappdata: &[PathBuf],
) -> EmulatorDiscovery {
    let mut out = EmulatorDiscovery::default();
    // 1. Configured game/emulator folders: direct children and one level down.
    for raw in extra_folders {
        let root = PathBuf::from(raw.trim());
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        let mut dirs = vec![root.clone()];
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if let Some(file) = path.file_name().and_then(|f| f.to_str()) {
                if let Some((family, name)) = family_for_exe(file) {
                    push_emulator(&mut out, family, name, &path, "game folder");
                }
            }
        }
        for dir in dirs.iter().skip(1) {
            let Ok(children) = fs::read_dir(dir) else {
                continue;
            };
            for entry in children.flatten() {
                let path = entry.path();
                if path.is_file() {
                    if let Some(file) = path.file_name().and_then(|f| f.to_str()) {
                        if let Some((family, name)) = family_for_exe(file) {
                            push_emulator(&mut out, family, name, &path, "game folder");
                        }
                    }
                }
            }
        }
        // Any folder under a configured root holding real ROM files is a ROM folder.
        scan_rom_folders(&root, &mut out, 0, "game folder scan");
    }
    // 2. Per-user app folders: executables plus known config folders.
    let mut app_dirs: Vec<(String, String, PathBuf)> = Vec::new();
    for base in appdata.iter().chain(localappdata.iter()) {
        for (family, display, names) in APP_FOLDERS {
            for name in *names {
                let Some(dir) = find_app_dir(base, name) else {
                    continue;
                };
                app_dirs.push((family.to_string(), display.to_string(), dir));
            }
        }
    }
    for (family, display, dir) in &app_dirs {
        // Find an executable in the folder or one level down; a config folder
        // alone still counts as a discovered emulator install.
        let mut exe_found = false;
        let candidates = fs::read_dir(dir).ok().into_iter().flatten().flatten();
        for entry in candidates {
            let path = entry.path();
            if path.is_file() {
                if let Some(file) = path.file_name().and_then(|f| f.to_str()) {
                    if let Some((exe_family, name)) = family_for_exe(file) {
                        push_emulator(&mut out, exe_family, name, &path, "app folder");
                        exe_found = exe_found || exe_family == family.as_str();
                    }
                }
            } else if path.is_dir() {
                if let Ok(children) = fs::read_dir(&path) {
                    for child in children.flatten() {
                        let child_path = child.path();
                        if child_path.is_file() {
                            if let Some(file) = child_path.file_name().and_then(|f| f.to_str()) {
                                if let Some((exe_family, name)) = family_for_exe(file) {
                                    push_emulator(
                                        &mut out,
                                        exe_family,
                                        name,
                                        &child_path,
                                        "app folder",
                                    );
                                    exe_found = exe_found || exe_family == family.as_str();
                                }
                            }
                        }
                    }
                }
            }
        }
        if !exe_found {
            // The real config folder exists, so the emulator is installed.
            // Store the folder path in exe_path only when no exe was found.
            if !out
                .emulators
                .iter()
                .any(|item| item.family == *family && item.source == "config folder")
            {
                out.emulators.push(EmulatorInfo {
                    family: family.clone(),
                    name: display.clone(),
                    exe_path: String::new(),
                    source: "config folder".into(),
                });
            }
        }
        match family.as_str() {
            "retroarch" => read_retroarch_cfg(dir, &mut out),
            "ryujinx" => read_ryujinx_configs(dir, &mut out),
            "pcsx2" => read_pcsx2_recent(dir, &mut out),
            _ => {}
        }
    }
    out.emulators
        .sort_by(|a, b| a.family.cmp(&b.family).then(a.exe_path.cmp(&b.exe_path)));
    out.rom_folders
        .sort_by(|a, b| a.family.cmp(&b.family).then(a.path.cmp(&b.path)));
    out.scanned_at = crate::timeutil::format_iso(crate::timeutil::utcnow());
    out
}

/// Discover using the real environment (APPDATA/LOCALAPPDATA) and the game
/// folders configured in Settings.
pub fn discover_system(game_folders: &[String]) -> EmulatorDiscovery {
    let appdata = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .into_iter()
        .collect::<Vec<_>>();
    let localappdata = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .into_iter()
        .collect::<Vec<_>>();
    discover(game_folders, &appdata, &localappdata)
}

/// Parse RetroArch's real `retroarch.cfg` line format:
/// `rgui_browser_directory = "D:\Roms"`. Quoted or bare values work.
pub fn parse_retroarch_cfg(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "rgui_browser_directory" {
            continue;
        }
        let value = value.trim().trim_matches('"').trim();
        if !value.is_empty() {
            out.push(value.to_string());
        }
    }
    out
}

fn read_retroarch_cfg(dir: &Path, out: &mut EmulatorDiscovery) {
    let candidates = [
        dir.join("retroarch.cfg"),
        dir.join("config").join("retroarch.cfg"),
    ];
    for path in candidates {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for folder in parse_retroarch_cfg(&text) {
            if Path::new(&folder).is_dir() {
                push_folder(out, "retroarch", &folder, "retroarch.cfg");
            }
        }
    }
}

/// Pull string arrays under `game_dirs` / `GameDirs` from Ryujinx config JSON.
pub fn parse_ryujinx_game_dirs(text: &str) -> Vec<String> {
    fn walk(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, item) in map {
                    if key == "game_dirs" || key.eq_ignore_ascii_case("gamedirs") {
                        if let Some(list) = item.as_array() {
                            for entry in list {
                                if let Some(text) = entry.as_str() {
                                    if !text.trim().is_empty() {
                                        out.push(text.trim().to_string());
                                    }
                                }
                            }
                        }
                    }
                    walk(item, out);
                }
            }
            serde_json::Value::Array(list) => {
                for item in list {
                    walk(item, out);
                }
            }
            _ => {}
        }
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    walk(&value, &mut out);
    out
}

fn read_ryujinx_configs(dir: &Path, out: &mut EmulatorDiscovery) {
    for path in [
        dir.join("Config.json"),
        dir.join("system").join("Config.json"),
    ] {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for folder in parse_ryujinx_game_dirs(&text) {
            if Path::new(&folder).is_dir() {
                push_folder(out, "ryujinx", &folder, "Ryujinx Config.json");
            }
        }
    }
    let games = dir.join("games");
    if games.is_dir() {
        push_folder(
            out,
            "ryujinx",
            &games.to_string_lossy(),
            "Ryujinx games folder",
        );
    }
}

/// Parent folder of a config/path value using either Windows or Unix
/// separators, so a Windows-saved PCSX2.ini parses the same on any OS.
fn path_parent_folder(path: &str) -> Option<&str> {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let index = trimmed.rfind(['\\', '/'])?;
    let parent = &trimmed[..index];
    if parent.is_empty() {
        if index == 0 {
            Some("/")
        } else {
            None
        }
    } else if parent.ends_with(':') {
        Some(&trimmed[..=index])
    } else {
        Some(parent)
    }
}

/// Find an emulator app folder, matching Windows folder names
/// case-insensitively on case-sensitive file systems too.
fn find_app_dir(base: &Path, name: &str) -> Option<PathBuf> {
    let exact = base.join(name);
    if exact.is_dir() {
        return Some(exact);
    }
    let entries = fs::read_dir(base).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir()
            && entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(name)
        {
            return Some(path);
        }
    }
    None
}

/// Parse PCSX2's real `[RecentISOList]` entries and return their parent folders.
pub fn parse_pcsx2_recent(text: &str) -> Vec<String> {
    let mut folders = BTreeSet::new();
    let mut in_section = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_section = line.eq_ignore_ascii_case("[RecentISOList]");
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if !key.trim().to_lowercase().starts_with("recentiso") {
            continue;
        }
        let path = value.trim().trim_matches('"').trim();
        if let Some(parent) = path_parent_folder(path) {
            if !parent.is_empty() {
                folders.insert(parent.to_string());
            }
        }
    }
    folders.into_iter().collect()
}

fn read_pcsx2_recent(dir: &Path, out: &mut EmulatorDiscovery) {
    let candidates = [
        dir.join("inis").join("PCSX2.ini"),
        dir.join("PCSX2.ini"),
        dir.join("portable").join("PCSX2.ini"),
    ];
    for path in candidates {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for folder in parse_pcsx2_recent(&text) {
            if Path::new(&folder).is_dir() {
                push_folder(out, "pcsx2", &folder, "PCSX2.ini");
            }
        }
    }
}

/// Infer the console family from a real ROM file extension.
pub fn family_for_extension(ext: &str) -> Option<&'static str> {
    match ext.trim_start_matches('.').to_lowercase().as_str() {
        "nsp" | "xci" | "nro" | "nso" => Some("yuzu"),
        "pkg" => Some("rpcs3"),
        "xiso" | "xex" => Some("xenia"),
        "nes" | "sfc" | "smc" | "gba" | "gbc" | "gb" | "n64" | "z64" | "md" | "gen" | "sms"
        | "gg" | "pce" | "ws" | "wsc" | "lnx" | "a26" | "col" | "vec" | "fds" => Some("retroarch"),
        "rvz" | "wbfs" | "wia" | "gcm" | "dol" => Some("dolphin"),
        "wud" | "wux" | "rpx" => Some("cemu"),
        "cso" | "pbp" => Some("ppsspp"),
        "chd" | "cue" => Some("duckstation"),
        "3ds" | "3dsx" | "cia" | "cci" | "cxi" => Some("citra"),
        "nds" => Some("desmume"),
        "iso" | "bin" => Some("rom"),
        _ => None,
    }
}

/// Read a platform family from a real folder name such as `PS2 Roms` or
/// `Switch Games`. This names the platform for disc images whose extension
/// alone (`.iso`, `.bin`) does not say which console they belong to.
pub fn family_for_folder_name(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    let cleaned: String = lower
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { ' ' })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    let has = |word: &str| words.contains(&word);
    let has_pair = |first: &str, second: &str| {
        words
            .windows(2)
            .any(|pair| pair[0] == first && pair[1] == second)
    };
    if has("ryujinx") {
        return Some("ryujinx");
    }
    if has("yuzu") || has("switch") {
        return Some("yuzu");
    }
    if has("cemu") || has("wiiu") || (has("wii") && has("u")) {
        return Some("cemu");
    }
    if has("dolphin") || has("gamecube") || has_pair("game", "cube") || has("wii") {
        return Some("dolphin");
    }
    if has("rpcs3") || has("ps3") || has_pair("playstation", "3") {
        return Some("rpcs3");
    }
    if has("shadps4") || has("ps4") || has_pair("playstation", "4") {
        return Some("shadps4");
    }
    if has("pcsx2") || has("ps2") || has_pair("playstation", "2") {
        return Some("pcsx2");
    }
    if has("duckstation") || has("ps1") || has("psx") || has("playstation") {
        return Some("duckstation");
    }
    if has("ppsspp") || has("psp") {
        return Some("ppsspp");
    }
    if has("azahar") || has("citra") || has("3ds") {
        return Some("citra");
    }
    if has("melonds") || has("desmume") || has("nds") || has_pair("nintendo", "ds") {
        return Some("desmume");
    }
    if has("xenia") || has_pair("xbox", "360") {
        return Some("xenia");
    }
    if has("xemu") || has("xbox") {
        return Some("xemu");
    }
    if has("retroarch")
        || has("snes")
        || has("nes")
        || has("nintendo")
        || has("gba")
        || has("gbc")
        || has("gb")
        || has("gameboy")
        || has_pair("game", "boy")
        || has("n64")
        || has("genesis")
        || has_pair("mega", "drive")
    {
        return Some("retroarch");
    }
    None
}

/// Pick the platform for one ROM file: the real extension first, and the
/// folder name for ambiguous disc images (`.iso`, `.bin`) or a plain folder.
pub fn family_for_rom(folder_name: &str, ext: &str) -> Option<&'static str> {
    let family = family_for_extension(ext)?;
    if family == "rom" {
        if let Some(from_folder) = family_for_folder_name(folder_name) {
            return Some(from_folder);
        }
    }
    Some(family)
}

/// Files that sit beside ROMs or look like ROMs but are not games: partial
/// downloads, temp files, BIOS files, saves and cover images.
pub fn is_skipped_rom_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return true;
    };
    let lower = name.to_lowercase();
    if lower.starts_with('.') || lower.starts_with('~') || lower.ends_with('~') {
        return true;
    }
    const NOT_GAMES: &[&str] = &[
        "part",
        "partial",
        "crdownload",
        "download",
        "tmp",
        "temp",
        "incomplete",
        "!qb",
        "aria2",
        "srm",
        "sav",
        "sa1",
        "rtc",
        "state",
        "st0",
        "st1",
        "st2",
        "st3",
        "st4",
        "st5",
        "st6",
        "st7",
        "st8",
        "st9",
        "dsv",
        "dst",
        "mcr",
        "mcd",
        "mem",
        "eep",
        "sra",
        "fla",
        "png",
        "jpg",
        "jpeg",
        "webp",
        "bmp",
        "gif",
        "tga",
    ];
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_lowercase())
        .unwrap_or_default();
    if NOT_GAMES.contains(&ext.as_str()) {
        return true;
    }
    if [
        ".part.",
        ".partial.",
        ".tmp.",
        ".temp.",
        ".crdownload.",
        ".download.",
        ".incomplete.",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        return true;
    }
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("")
        .to_lowercase();
    let tokens: Vec<&str> = stem
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.iter().any(|token| {
        *token == "bios"
            || token.ends_with("bios")
            || (token.starts_with("bios")
                && token.len() > 4
                && token[4..].chars().all(|ch| ch.is_ascii_digit()))
            || (token.starts_with("scph")
                && token.len() > 4
                && token[4..].chars().all(|ch| ch.is_ascii_digit()))
    }) {
        return true;
    }
    path.components().any(|part| {
        let text = part.as_os_str().to_string_lossy();
        text.eq_ignore_ascii_case("bios") || text.eq_ignore_ascii_case("bioses")
    })
}

/// Clean one ROM file stem into a display title: drop region, revision and
/// dump tags in brackets, and turn underscores into spaces.
pub fn clean_rom_title(stem: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for ch in stem.chars() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            '_' if depth == 0 => out.push(' '),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    crate::gamedetect::clean_name(&out)
}

fn scan_rom_folders(root: &Path, out: &mut EmulatorDiscovery, depth: usize, source: &str) {
    if depth > 2 {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let folder_name = root
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut found: Option<&'static str> = None;
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            dirs.push(path);
        } else if path.is_file() && !is_skipped_rom_file(&path) {
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if found.is_none() {
                    found = family_for_rom(&folder_name, ext);
                }
            }
        }
    }
    if let Some(family) = found {
        push_folder(out, family, &root.to_string_lossy(), source);
        return;
    }
    for dir in dirs {
        scan_rom_folders(&dir, out, depth + 1, source);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gh-{tag}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn retroarch_cfg_finds_the_real_rom_browser_folder() {
        let root = temp_root("retro");
        let appdata = root.join("AppData").join("Roaming");
        let retro = appdata.join("RetroArch");
        let roms = root.join("Roms");
        fs::create_dir_all(&retro).unwrap();
        fs::create_dir_all(&roms).unwrap();
        fs::write(retro.join("retroarch.exe"), b"stub").unwrap();
        fs::write(
            retro.join("retroarch.cfg"),
            format!(
                "# comment\nrgui_browser_directory = \"{}\"\nlibretro_directory = \"cores\"\n",
                roms.display()
            ),
        )
        .unwrap();
        let found = discover(&[], &[appdata], &[]);
        assert_eq!(found.emulator_count("retroarch"), 1);
        let folders = found.rom_folders_for("retroarch");
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].source, "retroarch.cfg");
        assert_eq!(folders[0].path, roms.to_string_lossy());
        assert_eq!(
            parse_retroarch_cfg("rgui_browser_directory = \"D:\\Roms\"\n"),
            vec!["D:\\Roms"]
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn switch_ryujinx_config_json_finds_real_game_dirs() {
        let root = temp_root("ryujinx");
        let appdata = root.join("AppData").join("Roaming");
        let ryujinx = appdata.join("Ryujinx");
        let games = root.join("Switch Games");
        fs::create_dir_all(&ryujinx).unwrap();
        fs::create_dir_all(&games).unwrap();
        fs::write(
            ryujinx.join("Config.json"),
            format!(
                "{{\"game_dirs\": [\"{}\"]}}",
                games.display().to_string().replace('\\', "\\\\")
            ),
        )
        .unwrap();
        let found = discover(&[], &[appdata], &[]);
        assert_eq!(found.emulator_count("ryujinx"), 1, "config folder counts");
        assert_eq!(found.rom_folders_for("ryujinx").len(), 1);
        assert_eq!(
            found.rom_folders_for("ryujinx")[0].path,
            games.to_string_lossy()
        );
        assert_eq!(
            parse_ryujinx_game_dirs(r#"{"GameDirs":["D:\\Switch"]}"#),
            vec!["D:\\Switch".to_string()]
        );
        assert!(parse_ryujinx_game_dirs("not json").is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn ps3_ps4_xbox_emulators_are_discovered_from_real_exes_and_rom_folders() {
        let root = temp_root("wider");
        let appdata = root.join("AppData").join("Roaming");
        for (folder, exe, family) in [
            ("RPCS3", "rpcs3.exe", "rpcs3"),
            ("shadPS4", "shadPS4.exe", "shadps4"),
            ("xemu", "xemu.exe", "xemu"),
            ("Xenia", "xenia_canary.exe", "xenia"),
            ("yuzu", "yuzu.exe", "yuzu"),
        ] {
            let dir = appdata.join(folder);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(exe), b"stub").unwrap();
            let found = discover(&[], std::slice::from_ref(&appdata), &[]);
            assert_eq!(found.emulator_count(family), 1, "{family}");
        }
        // A configured folder with real Switch and Xbox ROM files becomes ROM folders.
        let switch_roms = root.join("Switch");
        let xbox_roms = root.join("Xbox");
        fs::create_dir_all(&switch_roms).unwrap();
        fs::create_dir_all(&xbox_roms).unwrap();
        fs::write(switch_roms.join("Metroid Dread.nsp"), b"rom").unwrap();
        fs::write(xbox_roms.join("Halo.iso"), b"rom").unwrap();
        let found = discover(&[root.to_string_lossy().to_string()], &[], &[]);
        let families: Vec<&str> = found
            .rom_folders
            .iter()
            .map(|f| f.family.as_str())
            .collect();
        assert!(families.contains(&"yuzu"), "{families:?}");
        assert!(families.contains(&"xemu"), "{families:?}");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn pcsx2_recent_iso_list_finds_the_game_folders() {
        let root = temp_root("pcsx2");
        let appdata = root.join("AppData").join("Roaming");
        let pcsx2 = appdata.join("PCSX2");
        let isos = root.join("PS2 Roms");
        fs::create_dir_all(pcsx2.join("inis")).unwrap();
        fs::create_dir_all(&isos).unwrap();
        let iso = isos.join("Shadow of the Colossus.iso");
        fs::write(&iso, b"stub").unwrap();
        fs::write(
            pcsx2.join("inis").join("PCSX2.ini"),
            format!(
                "[UI]\nTheme=dark\n[RecentISOList]\nRecentISO0={}\n",
                iso.display()
            ),
        )
        .unwrap();
        let found = discover(&[], &[appdata], &[]);
        let folders = found.rom_folders_for("pcsx2");
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].path, isos.to_string_lossy());
        assert_eq!(
            parse_pcsx2_recent("[RecentISOList]\nRecentISO0=D:\\Roms\\Game.iso\n"),
            vec!["D:\\Roms".to_string()]
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn discovery_round_trips_to_disk_and_never_invents_missing_folders() {
        let root = temp_root("emu-file");
        let path = root.join("emulators.json");
        let discovery = EmulatorDiscovery {
            emulators: vec![EmulatorInfo {
                family: "rpcs3".into(),
                name: "RPCS3".into(),
                exe_path: root.join("rpcs3.exe").to_string_lossy().to_string(),
                source: "game folder".into(),
            }],
            rom_folders: vec![RomFolder {
                family: "rpcs3".into(),
                path: root.join("PS3").to_string_lossy().to_string(),
                source: "game folder scan".into(),
            }],
            scanned_at: "2026-12-27T10:00:00Z".into(),
        };
        discovery.save(&path).unwrap();
        let loaded = EmulatorDiscovery::load(&path).expect("saved discovery");
        assert_eq!(loaded, discovery);
        // Empty roots discover nothing instead of inventing entries.
        let empty = discover(
            &[root.join("Missing").to_string_lossy().to_string()],
            &[],
            &[],
        );
        assert!(empty.emulators.is_empty());
        assert!(empty.rom_folders.is_empty());
        let _ = fs::remove_dir_all(root);
    }
}
