use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::config::{Config, Setting};
use crate::gamedetect::AutoGame;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum ScanKind {
    /// Installed through Steam. Tracked unless ignored by app id.
    Steam,
    /// Installed through Epic, GOG, Xbox, Ubisoft, EA or Riot.
    Store,
    /// A plain folder on a disk. Tracked once you switch it on.
    Folder,
    /// A game Windows lists as installed. Tracked once you switch it on.
    Registry,
    /// Detected running right now.
    Running,
}

#[derive(Clone, Debug, Serialize)]
pub struct ScannedGame {
    pub name: String,
    pub store: String,
    pub source: &'static str,
    pub install_dir: String,
    pub exe_path: String,
    pub appid: Option<String>,
    pub kind: ScanKind,
    pub running: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ScanState {
    pub scanning: bool,
    pub status: String,
    pub results: Vec<ScannedGame>,
    /// How many results each source contributed, for the status line.
    pub by_source: Vec<(String, usize)>,
    /// Saved game folder paths that no longer exist on disk. They stay in
    /// `game_folders` and are only reported, never used as a scan root.
    pub missing_folders: Vec<String>,
}

/// Normalise a folder path for matching. Windows paths use backslashes and
/// lose their verbatim prefix; Unix paths keep their real `/` separators so
/// they still match process paths and can be opened as folders.
pub fn normalize_dir(path: &str) -> String {
    let trimmed = path.trim();
    #[cfg(windows)]
    {
        let stripped = trimmed
            .strip_prefix(r"\\?\UNC\")
            .map(|rest| format!(r"\\{rest}"))
            .or_else(|| trimmed.strip_prefix(r"\\?\").map(str::to_string))
            .unwrap_or_else(|| trimmed.to_string());
        stripped
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    }
    #[cfg(not(windows))]
    {
        let stripped = trimmed
            .strip_prefix("//?/")
            .map(|rest| format!("/{rest}"))
            .unwrap_or_else(|| trimmed.to_string());
        stripped.trim_end_matches('/').to_lowercase()
    }
}

/// Suffix used to tell whether one folder is inside another. Windows uses a
/// backslash; Unix uses `/`.
fn child_prefix(dir_norm: &str) -> String {
    if dir_norm.ends_with(std::path::MAIN_SEPARATOR) {
        dir_norm.to_string()
    } else {
        format!("{dir_norm}{}", std::path::MAIN_SEPARATOR)
    }
}

/// The last part of a Windows or Unix path. `Path::file_name` treats a
/// backslash as a normal character on Unix, so split on both separators.
pub fn file_name_of(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
}

pub fn dir_appid(install_dir: &str) -> String {
    format!("dir:{}", file_name_of(install_dir))
}

/// True when the tracker currently sees this game running: a live session
/// with the same name or exe path, or an auto-detected game whose process is
/// running on this tick. A scan result keeps the state from scan time, so the
/// Library asks the live snapshot instead of showing a game as running after
/// it closed. `detected` must be `Snapshot::detected_running`: the detector's
/// recent list (`Snapshot::detected`) keeps closed games for 15 minutes.
pub fn is_running_now(
    game: &ScannedGame,
    live: &[crate::detector::LiveSession],
    detected: &[crate::gamedetect::AutoGame],
) -> bool {
    let name = game.name.trim().to_lowercase();
    let exe = game.exe_path.trim().to_lowercase();
    if name.is_empty() && exe.is_empty() {
        return false;
    }
    live.iter().any(|session| {
        (!name.is_empty() && session.game.trim().to_lowercase() == name)
            || (!exe.is_empty()
                && !session.exe_path.is_empty()
                && session.exe_path.trim().to_lowercase() == exe)
    }) || detected.iter().any(|auto| {
        (!name.is_empty() && auto.name.trim().to_lowercase() == name)
            || (!exe.is_empty() && auto.exe_path.trim().to_lowercase() == exe)
    })
}

pub fn is_tracked(
    game: &ScannedGame,
    config: &Config,
    manual: &BTreeMap<String, String>,
    detected: &[AutoGame],
) -> bool {
    if config.is_app_ignored(&game.name, &game.exe_path, &game.install_dir)
        || config.is_app_removed(&game.name, &game.exe_path, &game.install_dir)
    {
        return false;
    }
    let ignored = config
        .steam_ignored
        .iter()
        .any(|item| item.eq_ignore_ascii_case(&dir_appid(&game.install_dir)));
    match game.kind {
        ScanKind::Steam => match &game.appid {
            Some(appid) => !config
                .steam_ignored
                .iter()
                .any(|item| item.eq_ignore_ascii_case(appid)),
            None => false,
        },
        // Found games are on by default: the scan is meant to cover the whole
        // PC. A game is off only when it was switched off by hand, which
        // records it in `steam_ignored`.
        ScanKind::Store | ScanKind::Folder | ScanKind::Registry => !ignored,
        ScanKind::Running => {
            if !game.exe_path.is_empty() {
                let base = file_name_of(&game.exe_path).to_lowercase();
                if manual.contains_key(&base) {
                    return true;
                }
                if detected
                    .iter()
                    .any(|item| item.exe_path.eq_ignore_ascii_case(&game.exe_path))
                {
                    return true;
                }
            }
            false
        }
    }
}

const SKIP_EXE_PARTS: &[&str] = &[
    "uninstall",
    "setup",
    "install",
    "crash",
    "redist",
    "dxsetup",
    "vcredist",
    "updater",
    "patcher",
    "unins",
];

fn is_helper_exe_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    SKIP_EXE_PARTS.iter().any(|part| lower.contains(part))
        || crate::nongames::is_helper_or_console_exe(name)
}

fn alnum(text: &str) -> String {
    text.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

#[cfg(unix)]
fn is_executable(entry: &fs::DirEntry) -> bool {
    use std::os::unix::fs::PermissionsExt;
    entry
        .metadata()
        .map(|meta| meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(_entry: &fs::DirEntry) -> bool {
    false
}

/// Higher is a stronger name match: the exact game or folder stem, then a
/// longer stem contained in the game name or folder. Zero is no name match.
fn exe_name_rank(stem: &str, folder: &str, game_name: &str) -> u8 {
    if stem.is_empty() {
        return 0;
    }
    let names = [folder, game_name];
    if names.iter().any(|name| !name.is_empty() && stem == *name) {
        return 3;
    }
    if stem.len() >= 4
        && names
            .iter()
            .any(|name| !name.is_empty() && name.contains(stem))
    {
        return 2;
    }
    0
}

/// Find the game's main executable. A game or folder name match wins; known
/// console, helper and developer-tool names are skipped; size breaks ties.
pub fn find_main_exe_named(dir: &Path, game_name: &str) -> Option<PathBuf> {
    let folder = dir
        .file_name()
        .map(|name| alnum(&name.to_string_lossy()))
        .unwrap_or_default();
    let title = alnum(game_name);
    let mut candidates: Vec<(u8, u64, PathBuf)> = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    let mut visited = 0usize;
    while let Some((current, depth)) = stack.pop() {
        if depth > 3 || visited > 400 {
            continue;
        }
        visited += 1;
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_dir = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
            if is_dir {
                if depth < 3 {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let is_regular = entry
                .file_type()
                .map(|kind| kind.is_file())
                .unwrap_or(false);
            if !is_regular || (!name.ends_with(".exe") && !is_executable(&entry)) {
                continue;
            }
            if is_helper_exe_name(&name) {
                continue;
            }
            let stem = alnum(
                &Path::new(&name)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy())
                    .unwrap_or_default(),
            );
            let rank = exe_name_rank(&stem, &folder, &title);
            let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            candidates.push((rank, size, path));
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    candidates.into_iter().next().map(|(_, _, path)| path)
}

/// Find the game's main executable from its folder name alone.
pub fn find_main_exe(dir: &Path) -> Option<PathBuf> {
    find_main_exe_named(dir, "")
}

/// A Chromium or Electron shell: a desktop app, never a game.
fn is_electron(dir: &Path) -> bool {
    let resources = dir.join("resources");
    dir.join("icudtl.dat").is_file()
        || dir.join("chrome_100_percent.pak").is_file()
        || resources.join("app.asar").is_file()
        || resources.join("default_app.asar").is_file()
}

/// Real game content: engine runtimes, packed levels, or a stolen store DLL.
/// A folder called "data" is not enough — databases and editors have one too.
fn has_game_marker(dir: &Path) -> bool {
    const MARKERS: &[&str] = &[
        "unityplayer.dll",
        "gameassembly.dll",
        "steam_api.dll",
        "steam_api64.dll",
        "goggalaxy.dll",
        "galaxy64.dll",
        "fmod.dll",
        "fmodstudio.dll",
        "bink2w64.dll",
        "binkw64.dll",
        "dvxk.dll",
        "xinput1_3.dll",
    ];
    const EXTENSIONS: &[&str] = &[
        ".pak", ".uasset", ".umap", ".bundle", ".pck", ".assets", ".vpk", ".wad", ".big", ".rpa",
        ".scs",
    ];
    if is_electron(dir) {
        return false;
    }
    // The game's own folder, plus the usual engine subfolders. Nothing wider:
    // a parent folder must not inherit the files of a game below it.
    let candidates = [
        dir.to_path_buf(),
        dir.join("Binaries").join("Win64"),
        dir.join("Binaries").join("Win32"),
        dir.join("bin"),
        dir.join("bin").join("x64"),
        dir.join("bin").join("win_x64"),
        dir.join("bin").join("win32"),
        dir.join("Content").join("Paks"),
        dir.join("game"),
    ];
    for current in candidates {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if MARKERS.contains(&name.as_str())
                || name.starts_with("ue4-")
                || name.starts_with("ue5-")
                || EXTENSIONS.iter().any(|ext| name.ends_with(ext))
            {
                return true;
            }
        }
    }
    false
}

/// Only the folder itself and well-known executable subfolders. A plain disk
/// folder must not borrow an exe from a game three levels down.
fn find_main_exe_shallow(dir: &Path) -> Option<PathBuf> {
    let mut found = vec![dir.to_path_buf()];
    for name in ["bin", "binaries", "win64", "win32", "x64", "x86"] {
        found.push(dir.join(name));
        found.push(dir.join("Binaries").join(name));
    }
    found.push(dir.join("bin").join("win_x64"));
    found.push(dir.join("bin").join("win32"));
    let mut best: Option<(u64, PathBuf)> = None;
    for folder in found {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if !name.ends_with(".exe") || is_helper_exe_name(&name) {
                continue;
            }
            let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            if best.as_ref().map(|(best, _)| size > *best).unwrap_or(true) {
                best = Some((size, entry.path()));
            }
        }
    }
    best.map(|(_, path)| path)
}

pub(crate) fn display_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    #[cfg(windows)]
    {
        let text = raw.replace('/', "\\");
        if let Some(rest) = text.strip_prefix("\\\\?\\UNC\\") {
            format!("\\\\{rest}")
        } else if let Some(rest) = text.strip_prefix("\\\\?\\") {
            rest.to_string()
        } else {
            text
        }
    }
    #[cfg(not(windows))]
    {
        raw.to_string()
    }
}

fn is_running(snapshot: &crate::procs::Snapshot, install_dir: &str, exe_path: &str) -> bool {
    let dir_norm = normalize_dir(install_dir);
    let prefix = if dir_norm.is_empty() {
        String::new()
    } else {
        child_prefix(&dir_norm)
    };
    snapshot.entries.iter().any(|entry| {
        let exe = entry.exe.to_lowercase();
        (!exe_path.is_empty() && exe.eq_ignore_ascii_case(exe_path))
            || (!prefix.is_empty() && exe.starts_with(&prefix))
    })
}

/// The name a person would use, read from the game's files first and from its
/// folder second. Never from the store entry alone.
fn title_for(dir: &Path, exe: Option<&Path>) -> String {
    let name = crate::gamedetect::title_for_install(dir, exe);
    if !name.is_empty() && !crate::nongames::is_non_game_title(&name) {
        // A nested exe names the launcher subfolder (`win_x64`, `bin`) when
        // it has no version name. The game folder's own name is the title.
        if let Some(exe) = exe {
            if exe.parent().is_some_and(|parent| parent != dir) {
                let parent_name = exe
                    .parent()
                    .and_then(|parent| parent.file_name())
                    .map(|name| crate::gamedetect::clean_name(&name.to_string_lossy()))
                    .unwrap_or_default();
                let folder_name = dir
                    .file_name()
                    .map(|name| crate::gamedetect::clean_name(&name.to_string_lossy()))
                    .unwrap_or_default();
                if !folder_name.is_empty()
                    && name.eq_ignore_ascii_case(&parent_name)
                    && !folder_name.eq_ignore_ascii_case(&parent_name)
                {
                    return folder_name;
                }
            }
        }
        return name;
    }
    dir.file_name()
        .map(|name| crate::gamedetect::clean_name(&name.to_string_lossy()))
        .unwrap_or_default()
}

fn folder_game(
    dir: &Path,
    source: &'static str,
    rank: u8,
    kind: ScanKind,
    store: String,
) -> Option<Found> {
    let exe = find_main_exe(dir);
    let name = title_for(dir, exe.as_deref());
    if name.is_empty() {
        return None;
    }
    let publisher = exe
        .as_deref()
        .map(crate::gamedetect::file_publisher)
        .unwrap_or_default();
    if let Some(reason) = crate::nongames::reason_for_install(&name, &publisher, &display_path(dir))
    {
        crate::nongames::note_skipped(&name, reason);
        return None;
    }
    // Store evidence wins. A plain folder still needs a game name and
    // publisher; being on the user's folder list is not store evidence.
    let appid = crate::stores::appid_from_dir(dir);
    let trusted = appid.as_deref().is_some_and(crate::stores::is_store_appid)
        || crate::stores::has_store_manifest(dir);
    if !crate::nongames::looks_like_game_with_id(
        &name,
        &publisher,
        &display_path(dir),
        trusted,
        appid.as_deref(),
    ) {
        crate::nongames::note_skipped(&name, "not a game");
        return None;
    }
    Some(Found {
        rank,
        game: ScannedGame {
            name,
            store,
            source,
            install_dir: display_path(dir),
            exe_path: exe.map(|path| display_path(&path)).unwrap_or_default(),
            appid,
            kind,
            running: false,
        },
    })
}

#[derive(Debug)]
struct Found {
    rank: u8,
    game: ScannedGame,
}

// ------------------------------------------------------------------ sources

fn steam_games() -> Vec<Found> {
    crate::steam::games(None)
        .into_iter()
        .map(|game| {
            let exe =
                find_main_exe_named(&game.install_dir, &game.name).map(|path| display_path(&path));
            Found {
                rank: 0,
                game: ScannedGame {
                    name: game.name.clone(),
                    store: game.store.clone(),
                    source: "Steam",
                    install_dir: display_path(&game.install_dir),
                    exe_path: exe.unwrap_or_default(),
                    appid: Some(game.appid.clone()),
                    kind: ScanKind::Steam,
                    running: false,
                },
            }
        })
        .collect()
}

/// Strip the quotes Steam writes around a shortcut path and resolve the real
/// file path.
fn shortcut_exe(shortcut: &crate::steam::SteamShortcut) -> Option<PathBuf> {
    let raw = crate::steam::shortcut_path(&shortcut.exe);
    if raw.is_empty() {
        return None;
    }
    let resolved = fs::canonicalize(Path::new(&raw)).ok()?;
    resolved.is_file().then_some(resolved)
}

/// A non-Steam shortcut becomes a game only when its exe sits in a folder
/// that passes the same marker and size rule as the disk scan. The shortcut
/// name is the title; launchers, browsers and tools still fail the game rule.
fn shortcut_game(shortcut: &crate::steam::SteamShortcut) -> Option<Found> {
    let name = shortcut.name.trim().to_string();
    if name.is_empty() || crate::nongames::is_non_game_title(&name) {
        return None;
    }
    let exe = shortcut_exe(shortcut)?;
    let dir = exe.parent()?.to_path_buf();
    if !dir.is_dir() || !has_game_marker(&dir) {
        return None;
    }
    let exe_size = fs::metadata(&exe).map(|meta| meta.len()).unwrap_or(0);
    if exe_size < 4 * 1024 * 1024 {
        return None;
    }
    let publisher = crate::gamedetect::file_publisher(&exe);
    if let Some(reason) =
        crate::nongames::reason_for_install(&name, &publisher, &display_path(&dir))
    {
        crate::nongames::note_skipped(&name, reason);
        return None;
    }
    let folder_appid = crate::stores::appid_from_dir(&dir);
    if !crate::nongames::looks_like_game_with_id(
        &name,
        &publisher,
        &display_path(&dir),
        false,
        folder_appid.as_deref(),
    ) {
        crate::nongames::note_skipped(&name, "not a game");
        return None;
    }
    let store = crate::stores::from_path(&dir.to_string_lossy());
    let appid = if shortcut.appid.trim().is_empty() {
        folder_appid
    } else {
        Some(format!("shortcut:{}", shortcut.appid.trim()))
    };
    Some(Found {
        rank: 1,
        game: ScannedGame {
            name,
            store,
            source: "Steam shortcut",
            install_dir: display_path(&dir),
            exe_path: display_path(&exe),
            appid,
            kind: ScanKind::Folder,
            running: false,
        },
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
fn shortcut_games_in(root: &Path) -> Vec<Found> {
    crate::steam::shortcuts_in(root)
        .iter()
        .filter_map(shortcut_game)
        .collect()
}

fn shortcut_games() -> Vec<Found> {
    match crate::steam::steam_root() {
        Some(root) => shortcut_games_in(&root),
        None => Vec::new(),
    }
}

/// Run the same game rule the scan uses for one folder. A folder with no
/// record still stays on the game-folder list; the caller only uses this to
/// explain what the scan found.
pub fn folder_record_name(dir: &Path) -> Option<String> {
    folder_game(
        dir,
        "Folder",
        8,
        ScanKind::Folder,
        crate::stores::from_path(&dir.to_string_lossy()),
    )
    .map(|found| found.game.name)
}

/// Saved game folder paths that no longer exist on disk.
pub fn dead_game_folders(folders: &[String]) -> Vec<String> {
    folders
        .iter()
        .map(|folder| folder.trim())
        .filter(|folder| !folder.is_empty() && !Path::new(folder).is_dir())
        .map(str::to_string)
        .collect()
}

fn configured_folders(config: &Config) -> Vec<Found> {
    crate::steam::folder_games(&config.game_folders)
        .into_iter()
        .filter_map(|game| {
            let mut found = folder_game(
                &game.install_dir,
                "Folder",
                8,
                ScanKind::Folder,
                game.store.clone(),
            )?;
            if crate::stores::is_store_appid(&game.appid) {
                found.game.appid = Some(game.appid.clone());
            }
            Some(found)
        })
        .collect()
}

/// Epic Games Launcher manifests: one `*.item` JSON file per game in
/// `%PROGRAMDATA%\Epic\EpicGamesLauncher\Data\Manifests`. A missing folder
/// stays quiet; a broken manifest logs one line naming the file and is
/// skipped.
#[cfg_attr(not(windows), allow(dead_code))]
fn epic_manifest_games_in(root: &Path) -> Vec<Found> {
    let mut found = Vec::new();
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return found,
        Err(error) => {
            log::warn!(
                "Epic manifests folder cannot be read: {} ({error})",
                root.display()
            );
            return found;
        }
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !name.ends_with(".item") {
            continue;
        }
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                log::warn!("Epic manifest cannot be read: {} ({error})", path.display());
                continue;
            }
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            log::warn!("Epic manifest is malformed JSON: {}", path.display());
            continue;
        };
        let install = value
            .get("InstallLocation")
            .and_then(|item| item.as_str())
            .unwrap_or_default()
            .trim()
            .trim_matches('"')
            .to_string();
        if install.is_empty() {
            continue;
        }
        let dir = PathBuf::from(&install);
        if !dir.is_dir() {
            continue;
        }
        let display = value
            .get("DisplayName")
            .and_then(|item| item.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        let exe = find_main_exe_named(&dir, &display);
        let name = if display.is_empty() {
            title_for(&dir, exe.as_deref())
        } else {
            crate::gamedetect::clean_name(&display)
        };
        if name.is_empty() || crate::nongames::is_non_game_title(&name) {
            continue;
        }
        found.push(Found {
            rank: 1,
            game: ScannedGame {
                name,
                store: "Epic".into(),
                source: "Epic",
                install_dir: display_path(&dir),
                exe_path: exe.map(|path| display_path(&path)).unwrap_or_default(),
                appid: crate::stores::epic_appid_from_json(&text),
                kind: ScanKind::Store,
                running: false,
            },
        });
    }
    found
}

#[cfg(windows)]
fn epic_games() -> Vec<Found> {
    let Some(program_data) = std::env::var_os("PROGRAMDATA") else {
        return Vec::new();
    };
    let root = PathBuf::from(program_data)
        .join("Epic")
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Manifests");
    let mut found = epic_manifest_games_in(&root);
    // Heroic's Legendary installs, added on top of the Epic launcher ones.
    found.extend(local_store_games(epic_installed_files(), "Epic", "Epic", 1));
    found
}

/// One install listed in a Heroic or Legendary JSON catalogue. The parsers
/// below accept the shapes those tools really write, and skip entries without
/// a real folder on this disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LocalInstall {
    pub appid: Option<String>,
    pub name: String,
    pub install_dir: String,
    pub exe: String,
}

/// Parse one install entry. `key` is the object key for maps keyed by app
/// name (`legendaryConfig/legendary/installed.json`), and empty for the
/// `{"installed": [...]}` list Heroic writes for GOG, Zoom and Amazon.
fn parse_local_install_entry(
    key: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
) -> Option<LocalInstall> {
    if obj
        .get("is_dlc")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
    {
        return None;
    }
    let text_field = |names: &[&str]| -> String {
        names
            .iter()
            .find_map(|name| obj.get(*name).and_then(serde_json::Value::as_str))
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or_default()
            .to_string()
    };
    let install = text_field(&["install_path", "installPath", "path", "location"]);
    if install.is_empty() {
        return None;
    }
    // app_name/appName is an opaque product id, not a title; when no title is
    // written the folder name is used later.
    let name = text_field(&["title", "name"]);
    let appid = text_field(&["app_name", "appName", "game_id", "id"]);
    let appid = if appid.is_empty() {
        key.to_string()
    } else {
        appid
    };
    let executable = text_field(&["executable", "exe", "launch_parameters"]);
    Some(LocalInstall {
        appid: Some(appid).filter(|id| !id.trim().is_empty()),
        name: if name.is_empty() {
            key.to_string()
        } else {
            name
        },
        install_dir: install,
        exe: executable,
    })
}

/// Parse a Heroic or Legendary catalogue body and count the entries that
/// could not be read, so the caller can log one line for the file.
fn parse_local_installs_report(text: &str) -> (Vec<LocalInstall>, usize) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return (Vec::new(), 1);
    };
    let Some(map) = value.as_object() else {
        return (Vec::new(), 1);
    };
    let mut installs = Vec::new();
    let mut skipped = 0usize;
    if let Some(items) = map.get("installed").and_then(serde_json::Value::as_array) {
        for item in items {
            match item
                .as_object()
                .and_then(|obj| parse_local_install_entry("", obj))
            {
                Some(install) => installs.push(install),
                None => skipped += 1,
            }
        }
        return (installs, skipped);
    }
    // Heroic sideload_apps/library.json: {"games": [...]}. Only installed
    // entries count; a browser shortcut or a DLC has no game folder to scan.
    if let Some(items) = map.get("games").and_then(serde_json::Value::as_array) {
        for item in items {
            let Some(obj) = item.as_object() else {
                skipped += 1;
                continue;
            };
            if obj.get("is_installed").and_then(serde_json::Value::as_bool) == Some(false) {
                continue;
            }
            let install = obj.get("install").and_then(serde_json::Value::as_object);
            if install
                .and_then(|install| install.get("is_dlc"))
                .and_then(serde_json::Value::as_bool)
                == Some(true)
            {
                continue;
            }
            let platform = install
                .and_then(|install| install.get("platform"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            if platform.eq_ignore_ascii_case("browser") {
                continue;
            }
            let field = |name: &str| -> String {
                obj.get(name)
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .unwrap_or_default()
                    .to_string()
            };
            let executable = install
                .and_then(|install| install.get("executable"))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .unwrap_or_default()
                .to_string();
            let folder = field("folder_name");
            let install_dir = if folder.is_empty() {
                Path::new(&executable)
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map(|parent| parent.to_string_lossy().to_string())
                    .unwrap_or_default()
            } else {
                folder
            };
            if install_dir.is_empty() {
                skipped += 1;
                continue;
            }
            let appid = if field("app_name").is_empty() {
                field("appName")
            } else {
                field("app_name")
            };
            installs.push(LocalInstall {
                appid: Some(appid).filter(|id| !id.is_empty()),
                name: field("title"),
                install_dir,
                exe: executable,
            });
        }
        return (installs, skipped);
    }
    for (key, item) in map {
        let Some(obj) = item.as_object() else {
            skipped += 1;
            continue;
        };
        // Bookkeeping keys such as Heroic's or Legendary's version fields are
        // not entries; legendaries files only hold app entries besides them.
        match parse_local_install_entry(key, obj) {
            Some(install) => installs.push(install),
            None => skipped += 1,
        }
    }
    (installs, skipped)
}

/// Test helper: the parsed entries only.
#[cfg(test)]
fn parse_local_installs(text: &str) -> Vec<LocalInstall> {
    parse_local_installs_report(text).0
}

/// Heroic's own config folder: `%APPDATA%\heroic` on Windows (Electron's
/// userData folder), and the XDG, Flatpak and macOS folders elsewhere.
fn heroic_config_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            roots.push(PathBuf::from(appdata).join("heroic"));
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") {
            let config = PathBuf::from(config);
            roots.push(config.join("heroic"));
            roots.push(config.join("legendary"));
        }
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            roots.push(home.join(".config/heroic"));
            roots.push(home.join(".config/legendary"));
        }
    }
    roots.sort();
    roots.dedup();
    roots
}

/// Epic games installed through Heroic's Legendary backend.
/// Windows: `<heroic>\legendaryConfig\legendary\installed.json`.
fn heroic_epic_files_in(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for root in roots {
        files.push(
            root.join("legendaryConfig")
                .join("legendary")
                .join("installed.json"),
        );
        #[cfg(not(windows))]
        files.push(root.join("installed.json"));
    }
    files
}

/// GOG games installed through Heroic's gogdl backend:
/// `<heroic>\gog_store\installed.json`.
fn heroic_gog_files_in(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for root in roots {
        files.push(root.join("gog_store").join("installed.json"));
        #[cfg(not(windows))]
        files.push(root.join("store_cache").join("installed.json"));
    }
    files
}

/// Zoom and Amazon (Nile) games installed through Heroic, plus hand-added
/// sideload games:
/// `<heroic>\zoom_store\installed.json`,
/// `<heroic>\nile_config\nile\installed.json` and
/// `<heroic>\nsideload_apps\library.json`.
fn heroic_extra_files_in(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for root in roots {
        files.push(root.join("zoom_store").join("installed.json"));
        files.push(root.join("nile_config").join("nile").join("installed.json"));
        files.push(root.join("sideload_apps").join("library.json"));
    }
    files
}

/// GOG titles from Heroic's library cache: `store_cache/gog_library.json` or
/// the older `gog_store/library.json`. The installed list has only the product
/// id and install path, so the title comes from this cache.
fn gog_store_titles(roots: &[PathBuf]) -> HashMap<String, String> {
    let mut titles = HashMap::new();
    for root in roots {
        for relative in ["store_cache/gog_library.json", "gog_store/library.json"] {
            let file = root.join(relative);
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
                log::warn!(
                    "Heroic GOG library cache is malformed JSON: {}",
                    file.display()
                );
                continue;
            };
            let items = value
                .get("games")
                .and_then(serde_json::Value::as_array)
                .or_else(|| value.as_array());
            for item in items.into_iter().flatten() {
                let id = item
                    .get("app_name")
                    .or_else(|| item.get("appName"))
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|id| !id.is_empty());
                let title = item
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|title| !title.is_empty());
                if let (Some(id), Some(title)) = (id, title) {
                    titles
                        .entry(id.to_string())
                        .or_insert_with(|| title.to_string());
                }
            }
        }
    }
    titles
}

fn epic_installed_files() -> Vec<PathBuf> {
    heroic_epic_files_in(&heroic_config_roots())
}

fn gog_installed_files() -> Vec<PathBuf> {
    heroic_gog_files_in(&heroic_config_roots())
}

fn heroic_extra_files() -> Vec<PathBuf> {
    heroic_extra_files_in(&heroic_config_roots())
}

fn local_store_games(
    files: Vec<PathBuf>,
    source: &'static str,
    store: &str,
    rank: u8,
) -> Vec<Found> {
    local_store_games_with_titles(files, source, store, rank, &HashMap::new())
}

fn local_store_games_with_titles(
    files: Vec<PathBuf>,
    source: &'static str,
    store: &str,
    rank: u8,
    titles: &HashMap<String, String>,
) -> Vec<Found> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for file in files {
        // A missing folder or file is normal: stay quiet.
        if !file.is_file() {
            continue;
        }
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(error) => {
                log::warn!(
                    "Heroic library file cannot be read: {} ({error})",
                    file.display()
                );
                continue;
            }
        };
        if serde_json::from_str::<serde_json::Value>(&text).is_err() {
            log::warn!("Heroic library file is malformed JSON: {}", file.display());
            continue;
        }
        let (installs, skipped) = parse_local_installs_report(&text);
        if skipped > 0 {
            log::warn!(
                "Heroic library file has {skipped} malformed entry(s) skipped: {}",
                file.display()
            );
        }
        for mut item in installs {
            if item.name.trim().is_empty() {
                if let Some(title) = item.appid.as_deref().and_then(|id| titles.get(id)) {
                    item.name = title.clone();
                }
            }
            let dir = PathBuf::from(&item.install_dir);
            if !dir.is_dir() {
                continue;
            }
            // Same marker rule as the disk scan: a folder with no game files
            // is not a game.
            if !has_game_marker(&dir) {
                continue;
            }
            let dir_text = display_path(&dir);
            let key = normalize_dir(&dir_text);
            if !seen.insert(key) {
                continue;
            }
            let exe = {
                let candidate = item.exe.trim();
                if candidate.is_empty() {
                    None
                } else {
                    let path = Path::new(candidate);
                    let resolved = if path.is_absolute() {
                        path.to_path_buf()
                    } else {
                        dir.join(path)
                    };
                    resolved.is_file().then_some(resolved)
                }
            }
            .or_else(|| find_main_exe_named(&dir, &item.name));
            let exe_size = exe
                .as_deref()
                .map(|path| fs::metadata(path).map(|meta| meta.len()).unwrap_or(0))
                .unwrap_or(0);
            if exe_size < 4 * 1024 * 1024 {
                continue;
            }
            let name = if item.name.trim().is_empty() {
                title_for(&dir, exe.as_deref())
            } else {
                item.name.trim().to_string()
            };
            if name.is_empty() || crate::nongames::is_non_game_title(&name) {
                continue;
            }
            let publisher = exe
                .as_deref()
                .map(crate::gamedetect::file_publisher)
                .unwrap_or_default();
            if let Some(reason) = crate::nongames::reason_for_install(&name, &publisher, &dir_text)
            {
                crate::nongames::note_skipped(&name, reason);
                continue;
            }
            found.push(Found {
                rank,
                game: ScannedGame {
                    name,
                    store: store.to_string(),
                    source,
                    install_dir: dir_text,
                    exe_path: exe.map(|path| display_path(&path)).unwrap_or_default(),
                    appid: item.appid.filter(|id| crate::stores::is_store_appid(id)),
                    kind: ScanKind::Store,
                    running: false,
                },
            });
        }
    }
    found
}

#[cfg(not(windows))]
fn epic_games() -> Vec<Found> {
    local_store_games(epic_installed_files(), "Epic", "Epic", 1)
}

/// One GOG registry entry: key `SOFTWARE\GOG.com\Games\<id>` with values
/// `path` (install folder) and `gameName` (title). A missing folder is
/// skipped.
#[cfg_attr(not(windows), allow(dead_code))]
fn gog_registry_game(sub_name: &str, install: &str, game_name: &str) -> Option<Found> {
    let install = install.trim().trim_matches('"');
    if install.is_empty() {
        return None;
    }
    let dir = PathBuf::from(install);
    if !dir.is_dir() {
        return None;
    }
    let exe = find_main_exe_named(&dir, game_name);
    let name = if game_name.trim().is_empty() {
        title_for(&dir, exe.as_deref())
    } else {
        crate::gamedetect::clean_name(game_name)
    };
    if name.is_empty() || crate::nongames::is_non_game_title(&name) {
        return None;
    }
    Some(Found {
        rank: 2,
        game: ScannedGame {
            name,
            store: "GOG".into(),
            source: "GOG",
            install_dir: display_path(&dir),
            exe_path: exe.map(|path| display_path(&path)).unwrap_or_default(),
            appid: Some(sub_name.to_string()).filter(|id| crate::stores::is_store_appid(id)),
            kind: ScanKind::Store,
            running: false,
        },
    })
}

#[cfg(windows)]
fn gog_games() -> Vec<Found> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
    use winreg::RegKey;

    let mut found = Vec::new();
    for (path, flags) in [
        (r"SOFTWARE\GOG.com\Games", KEY_READ | KEY_WOW64_32KEY),
        (
            r"SOFTWARE\WOW6432Node\GOG.com\Games",
            KEY_READ | KEY_WOW64_32KEY,
        ),
        (r"SOFTWARE\GOG.com\Games", KEY_READ | KEY_WOW64_64KEY),
    ] {
        let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(path, flags) else {
            continue;
        };
        for sub_name in key.enum_keys().flatten() {
            let Ok(sub) = key.open_subkey(&sub_name) else {
                continue;
            };
            let install = sub.get_value::<String, _>("path").unwrap_or_default();
            let label = sub.get_value::<String, _>("gameName").unwrap_or_default();
            if let Some(game) = gog_registry_game(&sub_name, &install, &label) {
                found.push(game);
            }
        }
    }
    // Heroic's GOG installs, added on top of the registry entries.
    let roots = heroic_config_roots();
    found.extend(local_store_games_with_titles(
        gog_installed_files(),
        "GOG",
        "GOG",
        2,
        &gog_store_titles(&roots),
    ));
    found
}

#[cfg(not(windows))]
fn gog_games() -> Vec<Found> {
    let roots = heroic_config_roots();
    local_store_games_with_titles(
        gog_installed_files(),
        "GOG",
        "GOG",
        2,
        &gog_store_titles(&roots),
    )
}

/// Zoom and Amazon games Heroic installed. Their library files share the
/// `{"installed": [...]}` shape GOG uses.
fn heroic_extra_games() -> Vec<Found> {
    local_store_games(heroic_extra_files(), "Heroic", "Heroic", 2)
}

// ------------------------------------------------------------------ itch

/// Read one itch receipt: `.itch/receipt.json.gz` (gzipped JSON with
/// `game.title`), or the older plain `.itch/receipt.json`.
fn read_itch_receipt(folder: &Path) -> Result<Option<serde_json::Value>, String> {
    use std::io::Read;
    const LIMIT: u64 = 1024 * 1024;
    let gz = folder.join(".itch").join("receipt.json.gz");
    let plain = folder.join(".itch").join("receipt.json");
    let path = if gz.is_file() {
        gz
    } else if plain.is_file() {
        plain
    } else {
        return Ok(None);
    };
    let file = fs::File::open(&path).map_err(|error| format!("{} ({error})", path.display()))?;
    let mut text = String::new();
    let read = if path.extension().is_some_and(|ext| ext == "gz") {
        flate2::read::GzDecoder::new(file)
            .take(LIMIT)
            .read_to_string(&mut text)
    } else {
        file.take(LIMIT).read_to_string(&mut text)
    };
    if let Err(error) = read {
        return Err(format!("{} ({error})", path.display()));
    }
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|error| format!("{} ({error})", path.display()))
}

/// Turn one itch app folder into a game when it passes the same marker and
/// game rules as the disk scan. The given title is the receipt or cave title.
fn itch_game_from(folder: &Path, receipt_title: &str, game_id: Option<String>) -> Option<Found> {
    if !folder.is_dir() || !has_game_marker(folder) {
        return None;
    }
    let exe = find_main_exe_named(folder, receipt_title)?;
    let name = if receipt_title.is_empty() {
        title_for(folder, Some(&exe))
    } else {
        receipt_title.to_string()
    };
    if name.is_empty() || crate::nongames::is_non_game_title(&name) {
        return None;
    }
    let dir_text = display_path(folder);
    let publisher = crate::gamedetect::file_publisher(&exe);
    if let Some(reason) = crate::nongames::reason_for_install(&name, &publisher, &dir_text) {
        crate::nongames::note_skipped(&name, reason);
        return None;
    }
    let folder_appid = crate::stores::appid_from_dir(folder);
    if !crate::nongames::looks_like_game_with_id(
        &name,
        &publisher,
        &dir_text,
        false,
        folder_appid.as_deref(),
    ) {
        crate::nongames::note_skipped(&name, "not a game");
        return None;
    }
    Some(Found {
        rank: 1,
        game: ScannedGame {
            name,
            store: "itch".into(),
            source: "itch",
            install_dir: dir_text,
            exe_path: display_path(&exe),
            appid: game_id
                .filter(|id| !id.trim().is_empty())
                .map(|id| format!("itch:{id}"))
                .or(folder_appid),
            kind: ScanKind::Folder,
            running: false,
        },
    })
}

/// Turn one receipt into a game. The receipt's `game.title` and `game.id` are
/// used, like the itch app's own receipt file.
fn itch_game(folder: &Path, receipt: &serde_json::Value) -> Option<Found> {
    let receipt_title = receipt
        .get("game")
        .and_then(|game| game.get("title"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_string();
    let game_id = receipt
        .get("game")
        .and_then(|game| game.get("id"))
        .and_then(|id| {
            id.as_i64()
                .map(|number| number.to_string())
                .or_else(|| id.as_str().map(str::to_string))
        });
    itch_game_from(folder, &receipt_title, game_id)
}

/// itch installs under `<apps>`: one folder per game, each with a receipt.
/// A missing folder stays quiet; a bad receipt logs one line and is skipped.
#[cfg_attr(not(windows), allow(dead_code))]
fn itch_games_in(apps: &Path) -> Vec<Found> {
    let entries = match fs::read_dir(apps) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            log::warn!(
                "itch apps folder cannot be read: {} ({error})",
                apps.display()
            );
            return Vec::new();
        }
    };
    let mut folders: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for folder in folders {
        match read_itch_receipt(&folder) {
            Ok(Some(receipt)) => {
                if let Some(game) = itch_game(&folder, &receipt) {
                    if seen.insert(normalize_dir(&game.game.install_dir)) {
                        found.push(game);
                    }
                }
            }
            Ok(None) => {}
            Err(problem) => log::warn!("itch receipt cannot be read: {problem}"),
        }
    }
    found
}

/// Read installed games from itch's butler SQLite database:
/// `%APPDATA%\itch\db\butler.db`. A cave is one installed copy; its folder
/// is the custom install folder when set, otherwise the install location path
/// joined with the cave folder name. Dead folders, dead executables and
/// non-game rows are skipped. A missing or malformed database stays quiet.
#[cfg_attr(not(windows), allow(dead_code))]
fn itch_butler_games_in(db: &Path) -> Vec<Found> {
    if !db.is_file() {
        return Vec::new();
    }
    let connection =
        match rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        {
            Ok(connection) => connection,
            Err(error) => {
                log::warn!(
                    "itch butler database cannot be read: {} ({error})",
                    db.display()
                );
                return Vec::new();
            }
        };
    let mut statement = match connection.prepare(
        "SELECT g.id, g.title, g.classification, c.install_folder_name, \
         c.custom_install_folder, l.path \
         FROM caves c JOIN games g ON c.game_id = g.id \
         LEFT JOIN install_locations l ON c.install_location_id = l.id \
         ORDER BY c.id",
    ) {
        Ok(statement) => statement,
        Err(error) => {
            log::warn!(
                "itch butler database is malformed: {} ({error})",
                db.display()
            );
            return Vec::new();
        }
    };
    let rows = match statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            row.get::<_, Option<String>>(3)?.unwrap_or_default(),
            row.get::<_, Option<String>>(4)?.unwrap_or_default(),
            row.get::<_, Option<String>>(5)?.unwrap_or_default(),
        ))
    }) {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!(
                "itch butler database cannot be queried: {} ({error})",
                db.display()
            );
            return Vec::new();
        }
    };
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for row in rows.flatten() {
        let (game_id, title, classification, folder_name, custom_folder, location) = row;
        let classification = classification.trim();
        if !classification.is_empty()
            && !classification.eq_ignore_ascii_case("game")
            && !classification.eq_ignore_ascii_case("tool")
        {
            continue;
        }
        let custom_folder = custom_folder.trim();
        let location = location.trim();
        let folder_name = folder_name.trim();
        let folder = if !custom_folder.is_empty() {
            PathBuf::from(custom_folder)
        } else if !location.is_empty() && !folder_name.is_empty() {
            Path::new(location).join(folder_name)
        } else {
            continue;
        };
        if !folder.is_dir() {
            continue;
        }
        let Some(game) = itch_game_from(&folder, title.trim(), Some(game_id.to_string())) else {
            continue;
        };
        if seen.insert(normalize_dir(&game.game.install_dir)) {
            found.push(game);
        }
    }
    found
}

/// Read both itch records: the butler database and per-install receipts.
/// The same install folder is listed once, even when both records name it.
#[cfg_attr(not(windows), allow(dead_code))]
fn itch_games_from(root: &Path) -> Vec<Found> {
    let mut found = itch_butler_games_in(&root.join("db").join("butler.db"));
    let mut seen: HashSet<String> = found
        .iter()
        .map(|game| normalize_dir(&game.game.install_dir))
        .collect();
    for game in itch_games_in(&root.join("apps")) {
        if seen.insert(normalize_dir(&game.game.install_dir)) {
            found.push(game);
        }
    }
    found
}

/// itch's real Windows data folder: `%APPDATA%\itch`, with the butler
/// database at `db\butler.db` and receipts under `apps`.
#[cfg(windows)]
fn itch_games() -> Vec<Found> {
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return Vec::new();
    };
    itch_games_from(&PathBuf::from(appdata).join("itch"))
}

#[cfg(not(windows))]
fn itch_games() -> Vec<Found> {
    Vec::new()
}

/// Honest limits for store detection shown in Settings. Nothing here guesses
/// a missing game or invents a source.
pub const STORE_DETECTION_NOTES: [&str; 2] = [
    "Xbox app / PC Game Pass: games in XboxGames folders and GDK packages with MicrosoftGame.config are scanned. Older Microsoft Store UWP packages without that config, and WindowsApps entries Windows denies reading, cannot be detected automatically; play the game once or add its folder manually.",
    "Amazon Games: folders under the Amazon Games library roots are scanned and running games from an Amazon Games path are tracked. If Amazon installed a game elsewhere, add that folder in Settings.",
];

#[cfg(windows)]
fn windowsapps_roots() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramW6432"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|base| PathBuf::from(base).join("WindowsApps"))
        .filter(|path| path.is_dir())
        .collect()
}

fn xbox_library_games_in(roots: &[PathBuf]) -> Vec<Found> {
    let mut found = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            let content = dir.join("Content");
            let target = if content.is_dir() {
                content
            } else {
                dir.clone()
            };
            let has_config = ["MicrosoftGame.config", "MicrosoftGame.Config"]
                .iter()
                .any(|file| dir.join(file).is_file() || target.join(file).is_file());
            if !has_config {
                continue;
            }
            let exe = find_main_exe(&target);
            let name = title_for(&dir, exe.as_deref());
            if name.is_empty() || crate::nongames::is_non_game_title(&name) {
                continue;
            }
            let appid = crate::stores::appid_from_dir(&dir).or_else(|| {
                ["MicrosoftGame.config", "MicrosoftGame.Config"]
                    .iter()
                    .find_map(|file| {
                        let path = dir.join(file);
                        fs::read_to_string(path)
                            .ok()
                            .and_then(|text| crate::stores::xbox_appid_from_config(&text))
                    })
            });
            found.push(Found {
                rank: 3,
                game: ScannedGame {
                    name,
                    store: "Xbox".into(),
                    source: "Xbox",
                    install_dir: display_path(&dir),
                    exe_path: exe.map(|path| display_path(&path)).unwrap_or_default(),
                    appid,
                    kind: ScanKind::Store,
                    running: false,
                },
            });
        }
    }
    found
}

/// Game Pass / Microsoft Store GDK packages under WindowsApps. A package is
/// only included when its real MicrosoftGame.config exists and an executable
/// can be found; access-denied packages are skipped. Older UWP packages with
/// only an AppxManifest have no reliable game marker and are not guessed.
fn windowsapps_games_in(roots: &[PathBuf]) -> Vec<Found> {
    let mut found = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for (index, entry) in entries.flatten().enumerate() {
            if index >= 400 {
                break;
            }
            let dir = entry.path();
            if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            let config = ["MicrosoftGame.config", "MicrosoftGame.Config"]
                .iter()
                .map(|file| dir.join(file))
                .find(|path| path.is_file());
            let Some(config) = config else {
                continue;
            };
            let text = fs::read_to_string(&config).unwrap_or_default();
            let appid = crate::stores::xbox_appid_from_config(&text);
            let exe = find_main_exe(&dir);
            let mut name = title_for(&dir, exe.as_deref());
            if name.is_empty() {
                if let Some(id) = &appid {
                    name = crate::gamedetect::clean_name(id);
                }
            }
            if name.is_empty() || crate::nongames::is_non_game_title(&name) {
                continue;
            }
            found.push(Found {
                rank: 3,
                game: ScannedGame {
                    name,
                    store: "Xbox".into(),
                    source: "Microsoft Store / Game Pass",
                    install_dir: display_path(&dir),
                    exe_path: exe.map(|path| display_path(&path)).unwrap_or_default(),
                    appid,
                    kind: ScanKind::Store,
                    running: false,
                },
            });
        }
    }
    found
}

fn amazon_games_in(roots: &[PathBuf]) -> Vec<Found> {
    let mut found = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            let Some(exe) = find_main_exe(&dir) else {
                continue;
            };
            let marker = has_game_marker(&dir)
                || crate::nongames::launcher_manifest(&dir.to_string_lossy()).is_some();
            if !marker {
                continue;
            }
            let name = title_for(&dir, Some(&exe));
            if name.is_empty() || crate::nongames::is_non_game_title(&name) {
                continue;
            }
            found.push(Found {
                rank: 3,
                game: ScannedGame {
                    name,
                    store: "Amazon Games".into(),
                    source: "Amazon Games",
                    install_dir: display_path(&dir),
                    exe_path: display_path(&exe),
                    appid: crate::stores::appid_from_dir(&dir),
                    kind: ScanKind::Store,
                    running: false,
                },
            });
        }
    }
    found
}

#[cfg(windows)]
fn xbox_games() -> Vec<Found> {
    let mut library_roots = disk_roots()
        .into_iter()
        .map(|drive| drive.join("XboxGames"))
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    library_roots.dedup();
    let mut found = xbox_library_games_in(&library_roots);
    found.extend(windowsapps_games_in(&windowsapps_roots()));
    found
}

#[cfg(not(windows))]
fn xbox_games() -> Vec<Found> {
    Vec::new()
}

#[cfg(windows)]
fn amazon_games() -> Vec<Found> {
    let mut roots = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        roots.push(PathBuf::from(&local).join("Amazon Games").join("Library"));
    }
    if let Some(public) = std::env::var_os("PUBLIC") {
        roots.push(
            PathBuf::from(&public)
                .join("Documents")
                .join("Amazon Games")
                .join("Library"),
        );
    }
    for drive in disk_roots() {
        roots.push(drive.join("Amazon Games").join("Library"));
    }
    roots.retain(|path| path.is_dir());
    amazon_games_in(&roots)
}

#[cfg(not(windows))]
fn amazon_games() -> Vec<Found> {
    Vec::new()
}

// ------------------------------------------------------- registry sources

/// Store registry roots and the value that holds each install folder. Kept
/// beside the reader so a test can check the real roots and value names
/// without opening this PC's registry.
#[cfg_attr(not(windows), allow(dead_code))]
const STORE_REGISTRY_ROOTS: &[(&str, &str, &str)] = &[
    (
        r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs",
        "Ubisoft",
        "InstallDir",
    ),
    (
        r"SOFTWARE\WOW6432Node\Electronic Arts\EA Games",
        "EA",
        "Install Dir",
    ),
    (r"SOFTWARE\WOW6432Node\Origin Games", "EA", "Install Dir"),
];

/// First non-empty registry string from `names`, trimmed and without quotes.
/// A missing or blank value falls through to the next name.
#[cfg_attr(not(windows), allow(dead_code))]
fn first_registry_string<F>(names: &[&str], mut read: F) -> String
where
    F: FnMut(&str) -> Option<String>,
{
    for name in names {
        if let Some(raw) = read(name) {
            let value = raw.trim().trim_matches('"').to_string();
            if !value.is_empty() {
                return value;
            }
        }
    }
    String::new()
}

#[cfg(windows)]
fn reg_string(key: &winreg::RegKey, names: &[&str]) -> String {
    first_registry_string(names, |name| key.get_value::<String, _>(name).ok())
}

#[cfg(windows)]
fn store_games_from_registry() -> Vec<Found> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY};
    use winreg::RegKey;

    let mut found = Vec::new();
    for (path, store, value_name) in STORE_REGISTRY_ROOTS.iter().copied() {
        let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(path, KEY_READ | KEY_WOW64_32KEY)
        else {
            continue;
        };
        for sub_name in key.enum_keys().flatten() {
            let Ok(sub) = key.open_subkey(&sub_name) else {
                continue;
            };
            let install = reg_string(&sub, &[value_name, "InstallLocation", "Install Dir"]);
            if let Some(game) = registry_store_game(store, &sub_name, &install) {
                found.push(game);
            }
        }
    }
    found
}

/// One Ubisoft or EA install entry: the registry value names the install
/// folder (`InstallDir` for Ubisoft, `Install Dir` for EA/Origin), and the
/// title comes from the exe or the folder, as for any store folder. A
/// missing folder is skipped.
#[cfg_attr(not(windows), allow(dead_code))]
fn registry_store_game(store: &'static str, sub_name: &str, install: &str) -> Option<Found> {
    let install = install.trim().trim_matches('"');
    if install.is_empty() {
        return None;
    }
    let dir = PathBuf::from(install);
    if !dir.is_dir() {
        return None;
    }
    let exe = find_main_exe(&dir);
    let name = title_for(&dir, exe.as_deref());
    if name.is_empty() || crate::nongames::is_non_game_title(&name) {
        return None;
    }
    Some(Found {
        rank: if store == "Ubisoft" { 5 } else { 6 },
        game: ScannedGame {
            name,
            store: store.into(),
            source: store,
            install_dir: display_path(&dir),
            exe_path: exe.map(|path| display_path(&path)).unwrap_or_default(),
            appid: Some(sub_name.to_string()).filter(|id| crate::stores::is_store_appid(id)),
            kind: ScanKind::Store,
            running: false,
        },
    })
}

#[cfg(not(windows))]
fn store_games_from_registry() -> Vec<Found> {
    Vec::new()
}

/// The store install lists only. The picker uses this so its rows carry the
/// same store app ids as the Library scan.
pub fn store_installs() -> Vec<ScannedGame> {
    let mut all: Vec<Found> = Vec::new();
    all.extend(steam_games());
    all.extend(epic_games());
    all.extend(gog_games());
    all.extend(heroic_extra_games());
    all.extend(xbox_games());
    all.extend(amazon_games());
    all.extend(store_games_from_registry());
    all.sort_by(|a, b| {
        a.rank
            .cmp(&b.rank)
            .then_with(|| a.game.name.to_lowercase().cmp(&b.game.name.to_lowercase()))
    });
    let mut seen = HashSet::new();
    all.into_iter()
        .map(|item| item.game)
        .filter(|game| {
            let key = format!("{}:{}", game.store, normalize_dir(&game.install_dir));
            !key.ends_with(':') && seen.insert(key)
        })
        .collect()
}

// ------------------------------------------------- programs Windows lists

/// One uninstall registry entry (Ubisoft, EA/Origin and other installers list
/// their games there too): `DisplayName` is the title, `Publisher` the
/// publisher, `InstallLocation` or the `DisplayIcon` folder the game folder.
/// A missing folder, a non-game title or a folder without game files is
/// skipped.
#[cfg_attr(not(windows), allow(dead_code))]
fn installed_program(
    name: &str,
    publisher: &str,
    install_location: &str,
    display_icon: &str,
    steam_appid: &str,
) -> Option<Found> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if crate::nongames::is_non_game_title(name) {
        crate::nongames::note_skipped(name, "known non-game title");
        return None;
    }
    let mut install = install_location.trim().trim_matches('"').to_string();
    if install.is_empty() || !Path::new(&install).is_dir() {
        let raw = display_icon
            .split(',')
            .next()
            .unwrap_or_default()
            .trim()
            .trim_matches('"');
        if let Some(parent) = Path::new(raw).parent() {
            if parent.is_dir() {
                install = parent.to_string_lossy().to_string();
            }
        }
    }
    if install.is_empty() || !Path::new(&install).is_dir() {
        return None;
    }
    let dir = PathBuf::from(&install);
    if let Some(reason) = crate::nongames::reason_for_install(name, publisher, &install) {
        crate::nongames::note_skipped(name, reason);
        return None;
    }
    let lower = normalize_dir(&install);
    let path_hint = [
        "\\steamapps\\common\\",
        "\\epic games\\",
        "\\gog games\\",
        "\\xboxgames\\",
        "\\riot games\\",
        "\\ea games\\",
        "\\origin games\\",
        "\\battle.net\\",
        "\\rockstar games\\",
        "\\ubisoft game launcher\\games\\",
        "\\games\\",
    ]
    .iter()
    .any(|hint| lower.contains(hint));
    if !path_hint && !has_game_marker(&dir) {
        return None;
    }
    let exe = find_main_exe_named(&dir, name)?;
    let label = if crate::gamedetect::meaningful_name(name) {
        crate::gamedetect::clean_name(name)
    } else {
        title_for(&dir, Some(&exe))
    };
    if label.is_empty() {
        return None;
    }
    let appid = Some(steam_appid.trim().to_string())
        .filter(|id| crate::stores::is_store_appid(id))
        .or_else(|| crate::stores::appid_from_dir(&dir));
    Some(Found {
        rank: 7,
        game: ScannedGame {
            name: label,
            store: crate::stores::from_path(&install),
            source: "Installed app",
            install_dir: display_path(&dir),
            exe_path: display_path(&exe),
            appid,
            kind: ScanKind::Registry,
            running: false,
        },
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
const UNINSTALL_PATHS: &[(&str, bool)] = &[
    (
        "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        true,
    ),
    (
        "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        true,
    ),
    (
        "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        false,
    ),
];

#[cfg(windows)]
fn installed_programs() -> Vec<Found> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let mut found = Vec::new();
    for (path, machine) in UNINSTALL_PATHS {
        let root = if *machine {
            RegKey::predef(HKEY_LOCAL_MACHINE)
        } else {
            RegKey::predef(HKEY_CURRENT_USER)
        };
        let Ok(key) = root.open_subkey(path) else {
            continue;
        };
        for sub_name in key.enum_keys().flatten() {
            let Ok(sub) = key.open_subkey(&sub_name) else {
                continue;
            };
            let Ok(name) = sub.get_value::<String, _>("DisplayName") else {
                continue;
            };
            let publisher = sub.get_value::<String, _>("Publisher").unwrap_or_default();
            let install = sub
                .get_value::<String, _>("InstallLocation")
                .unwrap_or_default();
            let icon = sub
                .get_value::<String, _>("DisplayIcon")
                .unwrap_or_default();
            let steam_appid = sub
                .get_value::<String, _>("Steam AppId")
                .unwrap_or_default();
            if let Some(game) = installed_program(&name, &publisher, &install, &icon, &steam_appid)
            {
                found.push(game);
            }
        }
    }
    found
}

#[cfg(not(windows))]
fn installed_programs() -> Vec<Found> {
    Vec::new()
}

// ------------------------------------------------------- plain disk folders

fn skip_folder(name: &str) -> bool {
    if cfg!(not(windows))
        && matches!(
            name,
            "bin"
                | "boot"
                | "dev"
                | "etc"
                | "lib"
                | "lib32"
                | "lib64"
                | "libx32"
                | "lost+found"
                | "media"
                | "mnt"
                | "opt"
                | "proc"
                | "run"
                | "sbin"
                | "snap"
                | "srv"
                | "sys"
                | "tmp"
                | "usr"
                | "var"
        )
    {
        return true;
    }
    matches!(
        name,
        "windows"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "users"
            | "$recycle.bin"
            | "system volume information"
            | "recovery"
            | "perflogs"
            | "documents and settings"
            | "steamlibrary"
            | "epic games"
            | "gog games"
            | "xboxgames"
            | "ubisoft"
            | "origin games"
            | "ea games"
            | "riot games"
            | "battle.net"
            | "node_modules"
            | "appdata"
            | "downloads"
            | "cache"
            | "caches"
            | "temp"
            | "tmp"
            | "saves"
            | "savegames"
            | "saved games"
            | "save data"
            | "windows.old"
            | "$windows.~bt"
            | "$windows.~ws"
            | "boot"
            | "efi"
            | "msocache"
            | "config.msi"
            | "windowsapps"
    )
}

fn disk_roots() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        // Every letter the OS has mounted, not a fixed range from one PC.
        (b'A'..=b'Z')
            .map(|drive| PathBuf::from(format!("{}:\\", drive as char)))
            .filter(|root| root.is_dir())
            .collect()
    }
    #[cfg(not(windows))]
    {
        let mut roots = vec![PathBuf::from("/")];
        if let Some(home) = std::env::var_os("HOME") {
            roots.push(PathBuf::from(home));
        }
        roots
    }
}

/// One disk scan's budget: folders visited and time spent, shared by all
/// roots. The same limits apply before and after the container walk.
const DISK_SCAN_MAX_FOLDERS: usize = 3000;
const DISK_SCAN_MAX_SECONDS: u64 = 20;
/// Folder names worth stepping into when a copied game or library is nested:
/// `<disk>\Games\SteamLibrary\steamapps\common\<game>` and
/// `<disk>\Library\Games\Steam\steamapps\common\<game>`.
const DISK_CONTAINERS: &[&str] = &[
    "games",
    "library",
    "steamlibrary",
    "steam",
    "steamapps",
    "common",
];
/// Deepest folder below a disk root that can hold a game:
/// `<disk>\Library\Games\Steam\steamapps\common\<game>` is six folders deep.
const DISK_MAX_DEPTH: usize = 6;
/// Ordinary folders descend this many levels below a disk root, so a game
/// copied several folders down (outside known containers) is still found.
const DISK_PLAIN_DEPTH: usize = 4;
/// A plain folder with more subfolders than this is a storage or build tree,
/// not a game container. Its children are checked, but not walked deeper.
const DISK_MAX_BRANCHES: usize = 200;

/// Result of one disk scan, with the folder count it spent, for tests and
/// measurement.
struct DiskScan {
    found: Vec<Found>,
    #[cfg_attr(not(test), allow(dead_code))]
    visited: usize,
}

struct DiskWalk {
    started: Instant,
    max_folders: usize,
    max_time: Duration,
    visited: usize,
    /// Folders already looked at, so the same folder is never scanned twice.
    walked: HashSet<String>,
    /// Folders already checked by `plausible_folder`.
    seen: HashSet<String>,
    found: Vec<Found>,
}

impl DiskWalk {
    fn out_of_budget(&self) -> bool {
        self.visited > self.max_folders || self.started.elapsed() > self.max_time
    }

    /// Visit the direct children of `dir`. A child is `depth` folders below
    /// the disk root. A game folder is accepted and not searched any deeper.
    /// Ordinary folders are stepped into up to `DISK_PLAIN_DEPTH`; known
    /// container folders continue up to `DISK_MAX_DEPTH`.
    fn walk(&mut self, dir: &Path, depth: usize) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let entries: Vec<_> = entries.flatten().collect();
        let subfolders = entries
            .iter()
            .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
            .count();
        let wide_parent = subfolders > DISK_MAX_BRANCHES;
        for entry in entries {
            if self.out_of_budget() {
                return;
            }
            if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.starts_with('.') {
                continue;
            }
            // System folders stay skipped, except a SteamLibrary that sits
            // inside a Games or Library container (copied library).
            let steam_library_in_container = name == "steamlibrary"
                && dir.file_name().is_some_and(|parent| {
                    let parent = parent.to_string_lossy().to_lowercase();
                    parent == "games" || parent == "library"
                });
            if skip_folder(&name) && !steam_library_in_container {
                continue;
            }
            let path = entry.path();
            if !self.walked.insert(normalize_dir(&path.to_string_lossy())) {
                continue;
            }
            self.visited += 1;
            if let Some(game) = plausible_folder(&path, &mut self.seen) {
                self.found.push(game);
                continue;
            }
            let container = DISK_CONTAINERS.contains(&name.as_str()) || steam_library_in_container;
            let descend =
                (depth < DISK_PLAIN_DEPTH && !wide_parent) || (container && depth < DISK_MAX_DEPTH);
            if descend {
                self.walk(&path, depth + 1);
                if self.out_of_budget() {
                    return;
                }
            }
        }
    }
}

/// Look up to four folders deep on every fixed disk for a folder that holds a
/// game, and follow the known container names (`Games`, `Library`,
/// `SteamLibrary`, `steamapps`, `common`, `Steam`) deeper, so layouts like
/// `<disk>\Games\SteamLibrary\steamapps\common\<name>` and
/// `<disk>\Library\Games\Steam\steamapps\common\<name>` are found inside the
/// same time and folder budget.
fn disk_games() -> Vec<Found> {
    disk_games_from(&disk_roots())
}

fn disk_games_from(roots: &[PathBuf]) -> Vec<Found> {
    disk_scan_limited(
        roots,
        DISK_SCAN_MAX_FOLDERS,
        Duration::from_secs(DISK_SCAN_MAX_SECONDS),
    )
    .found
}

#[cfg_attr(not(test), allow(dead_code))]
fn disk_scan_from(roots: &[PathBuf]) -> DiskScan {
    disk_scan_limited(
        roots,
        DISK_SCAN_MAX_FOLDERS,
        Duration::from_secs(DISK_SCAN_MAX_SECONDS),
    )
}

fn disk_scan_limited(roots: &[PathBuf], max_folders: usize, max_time: Duration) -> DiskScan {
    let mut walk = DiskWalk {
        started: Instant::now(),
        max_folders,
        max_time,
        visited: 0,
        walked: HashSet::new(),
        seen: HashSet::new(),
        found: Vec::new(),
    };
    for root in roots {
        if walk.out_of_budget() {
            break;
        }
        walk.walk(root, 1);
    }
    DiskScan {
        found: finish_disk(walk.found),
        visited: walk.visited,
    }
}

fn finish_disk(found: Vec<Found>) -> Vec<Found> {
    found
}

fn plausible_folder(dir: &Path, seen: &mut HashSet<String>) -> Option<Found> {
    let key = normalize_dir(&dir.to_string_lossy());
    if !seen.insert(key) {
        return None;
    }
    // A copied game carries engine files or packed levels of its own. Without
    // them this is an app, a tool or a parent folder, and it is skipped.
    if !has_game_marker(dir) {
        return None;
    }
    let exe = find_main_exe_shallow(dir)?;
    let exe_size = fs::metadata(&exe).map(|meta| meta.len()).unwrap_or(0);
    if exe_size < 4 * 1024 * 1024 {
        return None;
    }
    let name = title_for(dir, Some(&exe));
    if name.is_empty() || crate::nongames::is_non_game_title(&name) {
        return None;
    }
    let publisher = crate::gamedetect::file_publisher(&exe);
    if let Some(reason) = crate::nongames::reason_for_install(&name, &publisher, &display_path(dir))
    {
        crate::nongames::note_skipped(&name, reason);
        return None;
    }
    let mut found = folder_game(
        dir,
        "Disk folder",
        9,
        ScanKind::Folder,
        crate::stores::from_path(&dir.to_string_lossy()),
    )?;
    found.game.exe_path = display_path(&exe);
    Some(found)
}

// ------------------------------------------------------------------ ROM games

/// One Found entry per real ROM file in a ROM folder that the emulator
/// discovery found. The title is the file name cleaned like other titles,
/// and the emulator family comes from the file extension. A ROM file is never
/// listed twice, a non-ROM file is ignored, and a folder that no longer exists
/// is skipped quietly.
fn rom_games_from(discovery: &crate::roms::EmulatorDiscovery) -> Vec<Found> {
    let mut found = Vec::new();
    let mut seen_files: HashSet<String> = HashSet::new();
    let mut folders: Vec<&crate::roms::RomFolder> = discovery.rom_folders.iter().collect();
    folders.sort_by(|a, b| a.path.cmp(&b.path).then(a.family.cmp(&b.family)));
    for folder in folders {
        let dir = Path::new(&folder.path);
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file() && !crate::roms::is_skipped_rom_file(path))
            .collect();
        files.sort();
        let folder_name = dir
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        for file in files {
            let Some(ext) = file.extension().and_then(|ext| ext.to_str()) else {
                continue;
            };
            let Some(family) = crate::roms::family_for_rom(&folder_name, ext) else {
                continue;
            };
            let file_text = display_path(&file);
            // The same ROM file name in two folders is still one game.
            let file_key = file
                .file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if file_key.is_empty() || !seen_files.insert(file_key) {
                continue;
            }
            let stem = file
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_default();
            let name = crate::roms::clean_rom_title(&stem);
            if name.is_empty() || crate::nongames::is_non_game_title(&name) {
                continue;
            }
            let dir_text = display_path(dir);
            let appid = format!("dir:rom:{family}:{}", normalize_dir(&file_text));
            found.push(Found {
                rank: 8,
                game: ScannedGame {
                    name,
                    store: family.to_string(),
                    source: "Emulator ROM",
                    install_dir: dir_text,
                    exe_path: file_text,
                    appid: Some(appid),
                    kind: ScanKind::Folder,
                    running: false,
                },
            });
        }
    }
    found
}

fn is_skipped_rom_folder_name(name: &str) -> bool {
    matches!(
        name.trim().to_lowercase().as_str(),
        "bios"
            | "bioses"
            | "save"
            | "saves"
            | "savegames"
            | "saved games"
            | "save data"
            | "cache"
            | "caches"
            | "temp"
            | "tmp"
    )
}

/// First real ROM file inside a discovered folder, looking into a few
/// subfolders for emulator roots like RetroArch's browser directory. BIOS,
/// save, cache, temp and empty folders return None.
fn first_rom_file_in(dir: &Path, depth: usize) -> Option<PathBuf> {
    if depth > 2 {
        return None;
    }
    let folder_name = dir
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    if is_skipped_rom_folder_name(&folder_name) {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    let mut files = Vec::new();
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            subdirs.push(path);
        } else if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    subdirs.sort();
    for file in files {
        if crate::roms::is_skipped_rom_file(&file) {
            continue;
        }
        let Some(ext) = file.extension().and_then(|ext| ext.to_str()) else {
            continue;
        };
        if crate::roms::family_for_rom(&folder_name, ext).is_some() {
            return Some(file);
        }
    }
    for subdir in subdirs {
        if let Some(found) = first_rom_file_in(&subdir, depth + 1) {
            return Some(found);
        }
    }
    None
}

/// One Found entry for each discovered ROM folder that holds at least one real
/// ROM file. The folder name is cleaned like a ROM title, the platform comes
/// from the first ROM file and folder name (falling back to the discovered
/// emulator family), and the row points at the first ROM file. A folder is
/// listed once even when it holds several ROMs. BIOS, save, cache, temp and
/// empty folders are skipped.
fn rom_folder_games_from(discovery: &crate::roms::EmulatorDiscovery) -> Vec<Found> {
    let mut found = Vec::new();
    let mut seen_dirs: HashSet<String> = HashSet::new();
    let mut folders: Vec<&crate::roms::RomFolder> = discovery.rom_folders.iter().collect();
    folders.sort_by(|a, b| a.path.cmp(&b.path).then(a.family.cmp(&b.family)));
    for folder in folders {
        let dir = Path::new(&folder.path);
        if !dir.is_dir() {
            continue;
        }
        let dir_text = display_path(dir);
        let key = normalize_dir(&dir_text);
        if key.is_empty() || !seen_dirs.insert(key) {
            continue;
        }
        let folder_name = dir
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if is_skipped_rom_folder_name(&folder_name) {
            continue;
        }
        let Some(rom_file) = first_rom_file_in(dir, 0) else {
            continue;
        };
        let ext = rom_file
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default();
        let family = crate::roms::family_for_rom(&folder_name, ext)
            .map(str::to_string)
            .filter(|family| !family.is_empty())
            .unwrap_or_else(|| folder.family.trim().to_string());
        if family.is_empty() {
            continue;
        }
        let name = crate::roms::clean_rom_title(&folder_name);
        if name.is_empty() || crate::nongames::is_non_game_title(&name) {
            continue;
        }
        let appid = format!("dir:rom:{family}:{}", normalize_dir(&dir_text));
        found.push(Found {
            rank: 7,
            game: ScannedGame {
                name,
                store: family,
                source: "Emulator ROM",
                install_dir: dir_text,
                exe_path: display_path(&rom_file),
                appid: Some(appid),
                kind: ScanKind::Folder,
                running: false,
            },
        });
    }
    found
}

/// ROM folder rows plus the gap 7 file rows for any folder that did not get a
/// folder row. This keeps one visible row per discovered ROM folder in the
/// found games list.
fn rom_games_from_discovery(discovery: &crate::roms::EmulatorDiscovery) -> Vec<Found> {
    let mut found = rom_folder_games_from(discovery);
    let covered: HashSet<String> = found
        .iter()
        .map(|item| normalize_dir(&item.game.install_dir))
        .collect();
    for item in rom_games_from(discovery) {
        let dir = normalize_dir(&item.game.install_dir);
        if !dir.is_empty() && covered.contains(&dir) {
            continue;
        }
        found.push(item);
    }
    found
}

/// ROM games for the configured game folders, through the same emulator
/// discovery Settings shows.
fn rom_games(config: &Config) -> Vec<Found> {
    let discovery = crate::roms::discover_system(&config.game_folders);
    rom_games_from_discovery(&discovery)
}

// ------------------------------------------------------------------ driver

/// True when another source already put this game, its folder or a parent
/// folder on the list. Priority order decides which source keeps it.
fn already_listed(
    game: &ScannedGame,
    dirs: &[String],
    names: &HashSet<String>,
    exes: &HashSet<String>,
) -> bool {
    let dir = normalize_dir(&game.install_dir);
    let name = crate::nongames::norm(&game.name);
    let exe = game.exe_path.to_lowercase();
    let nested = !dir.is_empty()
        && dirs
            .iter()
            .any(|kept| dir == *kept || dir.starts_with(&child_prefix(kept)));
    nested
        || (!name.is_empty() && names.contains(&name))
        || (!exe.is_empty() && exes.contains(&exe))
}

pub fn scan_system(config: &Config) -> Vec<ScannedGame> {
    let snapshot = crate::procs::current_snapshot();
    let mut all: Vec<Found> = Vec::new();
    all.extend(steam_games());
    all.extend(shortcut_games());
    all.extend(epic_games());
    all.extend(gog_games());
    all.extend(heroic_extra_games());
    all.extend(itch_games());
    all.extend(xbox_games());
    all.extend(amazon_games());
    all.extend(store_games_from_registry());
    all.extend(installed_programs());
    all.extend(configured_folders(config));
    all.extend(rom_games(config));
    if config.enabled(Setting::ScanAllDisks) {
        all.extend(disk_games());
    }

    // Detected games that are running right now come last: they add nothing
    // that the library scan does not already know.
    let mut detector = crate::gamedetect::AutoDetector::new();
    let detected = detector.games(
        &snapshot,
        &config.ignored_processes,
        &config.ignored_paths,
        config.enabled(Setting::AggressiveDetection),
        &config.user_game_rules,
    );
    for game in detected {
        if crate::nongames::is_non_game_title(&game.name) {
            continue;
        }
        let install = Path::new(&game.exe_path)
            .parent()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        all.push(Found {
            rank: 10,
            game: ScannedGame {
                name: game.name.clone(),
                store: game.store.clone(),
                source: "Running now",
                install_dir: install,
                exe_path: game.exe_path.clone(),
                appid: None,
                kind: ScanKind::Running,
                running: true,
            },
        });
    }

    all.sort_by(|a, b| {
        a.rank
            .cmp(&b.rank)
            .then_with(|| a.game.name.to_lowercase().cmp(&b.game.name.to_lowercase()))
    });

    let mut found: Vec<ScannedGame> = Vec::new();
    let mut dirs: Vec<String> = Vec::new();
    let mut names: HashSet<String> = HashSet::new();
    let mut exes: HashSet<String> = HashSet::new();
    for item in all {
        let game = item.game;
        let dir = normalize_dir(&game.install_dir);
        let name = crate::nongames::norm(&game.name);
        let exe = game.exe_path.to_lowercase();
        if dir.is_empty() && name.is_empty() {
            continue;
        }
        // A marked app and an app deleted from the library never come back
        // from a rescan.
        if config.is_app_ignored(&game.name, &game.exe_path, &game.install_dir)
            || config.is_app_removed(&game.name, &game.exe_path, &game.install_dir)
        {
            continue;
        }
        // The same game must not be listed twice, whichever source found it.
        if already_listed(&game, &dirs, &names, &exes) {
            continue;
        }
        if !dir.is_empty() {
            dirs.push(dir);
        }
        if !name.is_empty() {
            names.insert(name);
        }
        if !exe.is_empty() {
            exes.insert(exe);
        }
        // Last gate: every source passes the same strict rule before a list
        // can show the entry. Store ownership or a store app id/manifest is
        // the strong signal; a plain folder needs a game name and publisher.
        let trusted = matches!(game.kind, ScanKind::Steam | ScanKind::Store)
            || game
                .appid
                .as_deref()
                .is_some_and(crate::stores::is_store_appid)
            || crate::stores::has_store_manifest(Path::new(&game.install_dir));
        let publisher = if game.exe_path.trim().is_empty() {
            String::new()
        } else {
            crate::gamedetect::file_publisher(Path::new(&game.exe_path))
        };
        if let Some(reason) =
            crate::nongames::reason_for_install(&game.name, &publisher, &game.install_dir)
        {
            crate::nongames::note_skipped(&game.name, reason);
            continue;
        }
        if !crate::nongames::looks_like_game_with_id(
            &game.name,
            &publisher,
            &game.install_dir,
            trusted,
            game.appid.as_deref(),
        ) {
            crate::nongames::note_skipped(&game.name, "not a game");
            continue;
        }
        found.push(game);
    }

    // Names saved in the Library override the detected title, so a corrected
    // name sticks across rescans and drives the cover lookup.
    for game in found.iter_mut() {
        if let Some(name) = config.renamed_title(&game.name) {
            game.name = name;
        }
    }
    for game in found.iter_mut() {
        game.running = is_running(&snapshot, &game.install_dir, &game.exe_path);
    }
    found.sort_by(|a, b| {
        b.running
            .cmp(&a.running)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    found
}

/// Offer games the app has real saved sessions for but the scan did not find.
///
/// A copied game outside a Steam library, the folder list and the disk scan
/// depth is still listed in Found games when the tracker saved real sessions
/// for it and its exe is still on disk. The entry is labelled "From tracking"
/// so it never reads as a scan hit. It is never added twice, never invented
/// without a real exe and a real session, and hidden, private, ignored and
/// removed games stay out as they do everywhere else.
pub fn add_tracked_session_games(
    found: &mut Vec<ScannedGame>,
    config: &Config,
    sessions: &[crate::store::Session],
) {
    let mut exes: HashSet<String> = found
        .iter()
        .map(|game| game.exe_path.to_lowercase())
        .filter(|exe| !exe.is_empty())
        .collect();
    let mut names: HashSet<String> = found
        .iter()
        .map(|game| crate::nongames::norm(&game.name))
        .filter(|name| !name.is_empty())
        .collect();
    let mut dirs: Vec<String> = found
        .iter()
        .map(|game| normalize_dir(&game.install_dir))
        .filter(|dir| !dir.is_empty())
        .collect();
    for session in sessions {
        if session.deleted {
            continue;
        }
        let name = session.game.trim();
        let exe = crate::shared::session_exe_path(session);
        let exe = exe.trim();
        if name.is_empty() || exe.is_empty() || crate::nongames::is_non_game_title(name) {
            continue;
        }
        if config.is_hidden_title(name) || config.is_game_private(name) {
            continue;
        }
        let install = crate::shared::session_install_dir(session);
        if config.is_app_ignored(name, exe, &install) || config.is_app_removed(name, exe, &install)
        {
            continue;
        }
        // Only a real exe on disk counts: a session left from a deleted copy
        // must not put a phantom row in Found games.
        let exe_path = Path::new(exe);
        if !exe_path.is_file() {
            continue;
        }
        let exe_key = exe.to_lowercase();
        let name_key = crate::nongames::norm(name);
        if exes.contains(&exe_key) || names.contains(&name_key) {
            continue;
        }
        let install = if install.trim().is_empty() {
            exe_path
                .parent()
                .map(|parent| parent.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            install
        };
        let dir = normalize_dir(&install);
        if !dir.is_empty()
            && dirs
                .iter()
                .any(|kept| dir == *kept || dir.starts_with(&child_prefix(kept)))
        {
            continue;
        }
        exes.insert(exe_key);
        names.insert(name_key);
        if !dir.is_empty() {
            dirs.push(dir);
        }
        found.push(ScannedGame {
            name: name.to_string(),
            store: "Tracked".into(),
            source: "From tracking",
            install_dir: display_path(Path::new(&install)),
            exe_path: display_path(exe_path),
            appid: None,
            kind: ScanKind::Folder,
            running: false,
        });
    }
}

/// Counts per source, for the Library status line and `--probe`.
pub fn by_source(games: &[ScannedGame]) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for game in games {
        *counts.entry(game.source).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .map(|(source, count)| (source.to_string(), count))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn game(kind: ScanKind, appid: Option<&str>) -> ScannedGame {
        ScannedGame {
            name: "Test Game".into(),
            store: "Steam".into(),
            source: "Steam",
            install_dir: r"C:\Games\Test Game".into(),
            exe_path: r"C:\Games\Test Game\test.exe".into(),
            appid: appid.map(str::to_string),
            kind,
            running: false,
        }
    }

    fn tracked_session(
        exe: Option<&Path>,
        dir: Option<&Path>,
        game: &str,
    ) -> crate::store::Session {
        let mut session = crate::store::Session {
            id: format!("s-{}", uuid::Uuid::new_v4().simple()),
            game: game.into(),
            duration: 2700,
            ..Default::default()
        };
        if let Some(exe) = exe {
            session
                .extra
                .insert("exePath".into(), serde_json::json!(exe.to_string_lossy()));
        }
        if let Some(dir) = dir {
            session.extra.insert(
                "installDir".into(),
                serde_json::json!(dir.to_string_lossy()),
            );
        }
        session
    }

    #[test]
    fn a_tracked_game_with_sessions_and_a_real_exe_appears_once_from_tracking() {
        let root = std::env::temp_dir().join(format!("gh-scan-tracked-{}", uuid::Uuid::new_v4()));
        let exe_dir = root
            .join("Euro.Truck.Simulator.2.v1.62.4.2-P2P")
            .join("bin")
            .join("win_x64");
        std::fs::create_dir_all(&exe_dir).expect("temp exe dir");
        let exe = exe_dir.join("eurotrucks2.exe");
        std::fs::write(&exe, b"stub").expect("temp exe");
        let sessions = vec![
            tracked_session(Some(&exe), Some(&exe_dir), "Euro Truck Simulator 2"),
            tracked_session(Some(&exe), Some(&exe_dir), "Euro Truck Simulator 2"),
            tracked_session(Some(&exe), Some(&exe_dir), "Euro Truck Simulator 2"),
        ];
        let config = Config::default();
        // Three real sessions for one exe outside every library give one row.
        let mut found = Vec::new();
        add_tracked_session_games(&mut found, &config, &sessions);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Euro Truck Simulator 2");
        assert_eq!(found[0].source, "From tracking");
        assert_eq!(found[0].store, "Tracked");
        assert_eq!(found[0].kind, ScanKind::Folder);
        assert!(found[0]
            .exe_path
            .to_lowercase()
            .ends_with("eurotrucks2.exe"));
        // A game the scan already found is not listed a second time.
        let mut scanned = vec![ScannedGame {
            name: "Euro Truck Simulator 2".into(),
            store: "Steam".into(),
            source: "Steam",
            install_dir: exe_dir.to_string_lossy().to_string(),
            exe_path: exe.to_string_lossy().to_string(),
            appid: Some("227300".into()),
            kind: ScanKind::Steam,
            running: false,
        }];
        add_tracked_session_games(&mut scanned, &config, &sessions);
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].source, "Steam");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_game_without_an_exe_or_sessions_is_never_offered_from_tracking() {
        let root = std::env::temp_dir().join(format!("gh-scan-noexe-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let config = Config::default();
        // No sessions at all: nothing appears.
        let mut found = Vec::new();
        add_tracked_session_games(&mut found, &config, &[]);
        assert!(found.is_empty());
        // A session with no exe path is not offered.
        let no_exe = vec![tracked_session(None, Some(&root), "Elden Ring")];
        add_tracked_session_games(&mut found, &config, &no_exe);
        assert!(found.is_empty());
        // A session whose exe no longer exists on disk is not offered.
        let gone = root.join("gone").join("eurotrucks2.exe");
        let gone_session = vec![tracked_session(
            Some(&gone),
            Some(&root),
            "Euro Truck Simulator 2",
        )];
        add_tracked_session_games(&mut found, &config, &gone_session);
        assert!(found.is_empty());
        // Deleted sessions and hidden or private games stay out.
        let exe_dir = root.join("bin").join("win_x64");
        std::fs::create_dir_all(&exe_dir).expect("temp exe dir");
        let exe = exe_dir.join("eurotrucks2.exe");
        std::fs::write(&exe, b"stub").expect("temp exe");
        let mut deleted = tracked_session(Some(&exe), Some(&exe_dir), "Euro Truck Simulator 2");
        deleted.deleted = true;
        add_tracked_session_games(&mut found, &config, &[deleted]);
        assert!(found.is_empty());
        let live = vec![tracked_session(
            Some(&exe),
            Some(&exe_dir),
            "Euro Truck Simulator 2",
        )];
        let mut hidden = config.clone();
        hidden.hidden_titles.push("Euro Truck Simulator 2".into());
        add_tracked_session_games(&mut found, &hidden, &live);
        assert!(found.is_empty());
        let mut private = config.clone();
        private.private_games.push("Euro Truck Simulator 2".into());
        add_tracked_session_games(&mut found, &private, &live);
        assert!(found.is_empty());
        // And with default rules the same real session gives exactly one row.
        add_tracked_session_games(&mut found, &config, &live);
        assert_eq!(found.len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_ignored_or_removed_app_is_not_tracked() {
        let mut config = Config::default();
        let manual = BTreeMap::new();
        let game = game(ScanKind::Folder, None);
        assert!(is_tracked(&game, &config, &manual, &[]));
        config.set_app_ignored(
            crate::apprules::AppRule::new("Test Game", &game.exe_path, &game.install_dir),
            true,
        );
        assert!(!is_tracked(&game, &config, &manual, &[]));
        let mut config = Config::default();
        config.mark_app_removed(crate::apprules::AppRule::new(
            "Test Game",
            &game.exe_path,
            &game.install_dir,
        ));
        assert!(!is_tracked(&game, &config, &manual, &[]));
    }

    #[test]
    fn steam_tracking_follows_steam_ignored() {
        let config = Config::default();
        let manual = BTreeMap::new();
        assert!(is_tracked(
            &game(ScanKind::Steam, Some("730")),
            &config,
            &manual,
            &[]
        ));
        let mut config = Config::default();
        config.steam_ignored.push("730".into());
        assert!(!is_tracked(
            &game(ScanKind::Steam, Some("730")),
            &config,
            &manual,
            &[]
        ));
    }

    #[test]
    fn xbox_game_pass_amazon_and_microsoft_store_manifests_are_discovered() {
        let root = std::env::temp_dir().join(format!("gh-store-scan-{}", uuid::Uuid::new_v4()));
        let xbox_root = root.join("XboxGames");
        let game = xbox_root.join("Forza Horizon 5").join("Content");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("ForzaHorizon5.exe"), b"MZ").unwrap();
        fs::write(
            xbox_root
                .join("Forza Horizon 5")
                .join("MicrosoftGame.config"),
            r#"<Game><Identity Name="FixtureForza" Publisher="Fixture" /></Game>"#,
        )
        .unwrap();
        let xbox = xbox_library_games_in(&[xbox_root]);
        assert_eq!(xbox.len(), 1, "{xbox:?}");
        assert_eq!(xbox[0].game.store, "Xbox");
        assert_eq!(xbox[0].game.appid.as_deref(), Some("FixtureForza"));

        let apps_root = root.join("WindowsApps");
        let pass = apps_root.join("Fixture.PassGame_1.0_x64__abc");
        fs::create_dir_all(pass.join("Content")).unwrap();
        fs::write(pass.join("Content").join("PassGame.exe"), b"MZ").unwrap();
        fs::write(
            pass.join("MicrosoftGame.config"),
            r#"<Game><Identity Name="FixturePassGame" Publisher="Fixture" /></Game>"#,
        )
        .unwrap();
        // A non-game Store package without MicrosoftGame.config is not guessed.
        fs::create_dir_all(apps_root.join("Fixture.App_1.0_x64__abc")).unwrap();
        let apps = windowsapps_games_in(&[apps_root]);
        assert_eq!(apps.len(), 1, "{apps:?}");
        assert_eq!(apps[0].game.store, "Xbox");
        assert_eq!(apps[0].game.appid.as_deref(), Some("FixturePassGame"));

        let amazon_root = root.join("Amazon Games").join("Library");
        let amz = amazon_root.join("Hades II");
        fs::create_dir_all(&amz).unwrap();
        fs::write(amz.join("Hades2.exe"), b"MZ").unwrap();
        fs::write(amz.join("unityplayer.dll"), b"dll").unwrap();
        let amazon = amazon_games_in(&[amazon_root]);
        assert_eq!(amazon.len(), 1, "{amazon:?}");
        assert_eq!(amazon[0].game.store, "Amazon Games");
        assert!(STORE_DETECTION_NOTES
            .iter()
            .any(|note| note.contains("UWP")));
        assert!(STORE_DETECTION_NOTES
            .iter()
            .any(|note| note.contains("Amazon Games")));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn store_games_are_tracked_by_default() {
        assert!(is_tracked(
            &game(ScanKind::Store, None),
            &Config::default(),
            &BTreeMap::new(),
            &[]
        ));
    }

    #[test]
    fn found_folders_and_apps_are_on_until_switched_off() {
        let manual = BTreeMap::new();
        let mut config = Config::default();
        assert!(is_tracked(
            &game(ScanKind::Folder, None),
            &config,
            &manual,
            &[]
        ));
        assert!(is_tracked(
            &game(ScanKind::Registry, None),
            &config,
            &manual,
            &[]
        ));
        config
            .steam_ignored
            .push(crate::scan::dir_appid(r"C:\Games\Test Game"));
        assert!(!is_tracked(
            &game(ScanKind::Folder, None),
            &config,
            &manual,
            &[]
        ));
        assert!(!is_tracked(
            &game(ScanKind::Registry, None),
            &config,
            &manual,
            &[]
        ));
    }

    #[test]
    fn manual_tracking_follows_games_json() {
        let mut manual = BTreeMap::new();
        manual.insert("test.exe".to_string(), "Test Game".to_string());
        assert!(is_tracked(
            &game(ScanKind::Running, None),
            &Config::default(),
            &manual,
            &[]
        ));
    }

    #[test]
    fn running_label_follows_the_live_snapshot_not_the_old_scan() {
        let mut cs2 = game(ScanKind::Steam, Some("730"));
        cs2.name = "Counter-Strike 2".into();
        cs2.exe_path = r"C:\Games\CS2\cs2.exe".into();
        let mut truck = game(ScanKind::Folder, None);
        truck.name = "Euro Truck Simulator 2".into();
        truck.exe_path = r"C:\Games\ETS2\eurotrucks2.exe".into();
        let live = vec![crate::detector::LiveSession {
            game: "Counter-Strike 2".into(),
            start: "2026-12-19T21:56:39Z".into(),
            session_id: "test-session".into(),
            exe: "steam:730".into(),
            exe_path: String::new(),
        }];
        let detected = vec![crate::gamedetect::AutoGame {
            key: "auto:x".into(),
            name: "Other Game".into(),
            window_title: "Other Game".into(),
            has_visible_window: true,
            exe_path: r"C:\Games\ETS2\eurotrucks2.exe".into(),
            score: 10,
            reasons: Vec::new(),
            store: "Other".into(),
        }];
        assert!(is_running_now(&cs2, &live, &detected));
        // The scan result still says it was running, but the game has closed.
        let mut stale = cs2.clone();
        stale.running = true;
        assert!(!is_running_now(&stale, &[], &[]));
        // A detected process matches by exe path even when the name differs.
        assert!(is_running_now(&truck, &[], &detected));
        assert!(!is_running_now(&truck, &live, &[]));
    }

    #[test]
    fn a_running_game_still_shows_as_running() {
        let mut truck = game(ScanKind::Folder, None);
        truck.name = "Euro.Truck.Simulator.2.v1.62.4.2-P2P".into();
        truck.exe_path =
            r"C:\My_data\Games\Euro.Truck.Simulator.2.v1.62.4.2-P2P\bin\win_x64\eurotrucks2.exe"
                .into();
        let live = vec![crate::detector::LiveSession {
            game: "Euro.Truck.Simulator.2.v1.62.4.2-P2P".into(),
            start: "2026-12-27T20:45:26Z".into(),
            session_id: "test-truck".into(),
            exe: "steam:dir:Euro.Truck.Simulator.2.v1.62.4.2-P2P".into(),
            exe_path:
                r"C:\My_data\Games\Euro.Truck.Simulator.2.v1.62.4.2-P2P\bin\win_x64\eurotrucks2.exe"
                    .into(),
        }];
        assert!(
            is_running_now(&truck, &live, &[]),
            "a live session is running now"
        );
        // An auto-detected game whose process runs now is running too.
        let running_auto = vec![crate::gamedetect::AutoGame {
            key: "auto:truck".into(),
            name: "Euro Truck Simulator 2".into(),
            window_title: "Euro Truck Simulator 2".into(),
            has_visible_window: true,
            exe_path:
                r"C:\My_data\Games\Euro.Truck.Simulator.2.v1.62.4.2-P2P\bin\win_x64\eurotrucks2.exe"
                    .into(),
            score: 25,
            reasons: Vec::new(),
            store: "Other".into(),
        }];
        assert!(is_running_now(&truck, &[], &running_auto));
        // The live snapshot matches by exe path even when the name differs.
        let mut renamed = truck.clone();
        renamed.name = "Euro Truck Simulator 2".into();
        assert!(is_running_now(&renamed, &live, &[]));
    }

    #[test]
    fn the_library_state_after_a_close_is_not_running() {
        let mut truck = game(ScanKind::Folder, None);
        truck.name = "Euro.Truck.Simulator.2.v1.62.4.2-P2P".into();
        truck.exe_path =
            r"C:\My_data\Games\Euro.Truck.Simulator.2.v1.62.4.2-P2P\bin\win_x64\eurotrucks2.exe"
                .into();
        let closed_auto = crate::gamedetect::AutoGame {
            key: "auto:truck".into(),
            name: "Euro Truck Simulator 2".into(),
            window_title: "Euro Truck Simulator 2".into(),
            has_visible_window: true,
            exe_path:
                r"C:\My_data\Games\Euro.Truck.Simulator.2.v1.62.4.2-P2P\bin\win_x64\eurotrucks2.exe"
                    .into(),
            score: 25,
            reasons: Vec::new(),
            store: "Other".into(),
        };
        // The session ended when the game closed; the detector keeps the
        // closed game in its recent list for 15 minutes.
        let snapshot = crate::shared::Snapshot {
            detected: vec![closed_auto],
            ..Default::default()
        };
        assert!(
            !is_running_now(&truck, &snapshot.live, &snapshot.detected_running),
            "the Library must not use the recent detected list for RUNNING NOW"
        );
        assert!(
            is_running_now(&truck, &snapshot.live, &snapshot.detected),
            "the recent detected list still names the closed game; that is the old bug"
        );
        // A paused tracker clears live and running games, so the row is not running.
        let paused = crate::shared::Snapshot {
            detected: snapshot.detected.clone(),
            paused: true,
            ..Default::default()
        };
        assert!(!is_running_now(
            &truck,
            &paused.live,
            &paused.detected_running
        ));
    }

    fn truck_row_and_auto() -> (
        ScannedGame,
        crate::gamedetect::AutoGame,
        crate::procs::Snapshot,
    ) {
        let mut truck = game(ScanKind::Folder, None);
        truck.name = "Euro.Truck.Simulator.2.v1.62.4.2-P2P".into();
        let exe =
            r"C:\My_data\Games\Euro.Truck.Simulator.2.v1.62.4.2-P2P\bin\win_x64\eurotrucks2.exe";
        truck.exe_path = exe.into();
        let auto = crate::gamedetect::AutoGame {
            key: "auto:truck".into(),
            name: "Euro Truck Simulator 2".into(),
            window_title: "Euro Truck Simulator 2".into(),
            has_visible_window: true,
            exe_path: exe.into(),
            score: 25,
            reasons: Vec::new(),
            store: "Other".into(),
        };
        let running = crate::procs::Snapshot {
            paths: vec![exe.into()],
            ..Default::default()
        };
        (truck, auto, running)
    }

    fn injected_processes(entries: Vec<crate::procs::ProcEntry>) -> crate::procs::Snapshot {
        let mut by_name: std::collections::HashMap<String, std::collections::HashSet<u32>> =
            std::collections::HashMap::new();
        let mut paths = Vec::new();
        for entry in &entries {
            by_name
                .entry(entry.name.to_lowercase())
                .or_default()
                .insert(entry.pid);
            if !entry.exe.trim().is_empty() {
                paths.push(entry.exe.clone());
            }
        }
        crate::procs::Snapshot {
            by_name,
            paths,
            entries,
            ..Default::default()
        }
    }

    fn injected_process(
        pid: u32,
        name: &str,
        exe: &str,
        parent: Option<u32>,
    ) -> crate::procs::ProcEntry {
        crate::procs::ProcEntry {
            pid,
            name: name.into(),
            exe: exe.into(),
            memory: 0,
            cpu: 0.0,
            start_time: 1,
            parent_pid: parent,
            command_line: String::new(),
        }
    }

    #[test]
    fn running_state_follows_the_process_exe_not_the_exe_file_name() {
        let (truck, auto, _) = truck_row_and_auto();
        let exe =
            r"C:\My_data\Games\Euro.Truck.Simulator.2.v1.62.4.2-P2P\bin\win_x64\eurotrucks2.exe";
        let running = injected_processes(vec![injected_process(
            100,
            "ET2-Win64-Shipping.exe",
            exe,
            None,
        )]);
        assert!(crate::detector::exe_running_now(&running, exe));
        let path = std::env::temp_dir().join(format!(
            "gamehours-running-state-running-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::remove_file(&path);
        let mut engine = crate::detector::DetectionEngine::new(path.clone(), 60, false, 0);
        let autos = vec![auto];
        let stores =
            std::collections::HashMap::from([("auto:truck".to_string(), "Other".to_string())]);
        let result = engine.tick(
            &running,
            &Default::default(),
            &[],
            &autos,
            &stores,
            chrono::Utc::now(),
        );
        assert_eq!(result.started.len(), 1, "the game session starts");
        let live = engine.live();
        assert_eq!(live.len(), 1);
        assert!(
            is_running_now(&truck, &live, &autos),
            "the Library row is RUNNING NOW while the process exists"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn running_state_clears_when_the_game_process_is_gone() {
        use chrono::Duration as ChronoDuration;
        let (truck, auto, running) = truck_row_and_auto();
        let path = std::env::temp_dir().join(format!(
            "gamehours-running-state-gone-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::remove_file(&path);
        let mut engine = crate::detector::DetectionEngine::new(path.clone(), 60, false, 0);
        let autos = vec![auto];
        let stores =
            std::collections::HashMap::from([("auto:truck".to_string(), "Other".to_string())]);
        let now = chrono::Utc::now();
        engine.tick(&running, &Default::default(), &[], &autos, &stores, now);
        assert!(is_running_now(&truck, &engine.live(), &autos));
        let gone = crate::procs::Snapshot::default();
        assert!(!crate::detector::exe_running_now(&gone, &truck.exe_path));
        let next = engine.tick(
            &gone,
            &Default::default(),
            &[],
            &autos,
            &stores,
            now + ChronoDuration::seconds(1),
        );
        assert_eq!(next.finished.len(), 1, "the open session stops on exit");
        let live = engine.live();
        assert!(live.is_empty(), "no session stays open after the exit");
        assert!(
            !is_running_now(&truck, &live, &[]),
            "the Library row clears within one check"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn running_state_follows_a_launcher_child_and_not_the_launcher() {
        use chrono::Duration as ChronoDuration;
        let (truck, mut auto, _) = truck_row_and_auto();
        let launcher_exe = r"C:\Program Files\VODKA\vodka-launcher.exe";
        let game_exe =
            r"C:\My_data\Games\Euro.Truck.Simulator.2.v1.62.4.2-P2P\bin\win_x64\eurotrucks2.exe";
        auto.exe_path = game_exe.into();
        let launcher = injected_process(200, "vodka-launcher.exe", launcher_exe, None);
        let child = injected_process(201, "eurotrucks2.exe", game_exe, Some(200));
        let running = injected_processes(vec![launcher.clone(), child]);
        assert!(crate::detector::exe_running_now(&running, game_exe));
        let path = std::env::temp_dir().join(format!(
            "gamehours-running-state-launcher-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::remove_file(&path);
        let mut engine = crate::detector::DetectionEngine::new(path.clone(), 60, false, 0);
        let autos = vec![auto];
        let stores =
            std::collections::HashMap::from([("auto:truck".to_string(), "Other".to_string())]);
        let now = chrono::Utc::now();
        assert_eq!(
            engine
                .tick(&running, &Default::default(), &[], &autos, &stores, now)
                .started
                .len(),
            1
        );
        assert!(is_running_now(&truck, &engine.live(), &autos));
        // The real game child exits while the launcher stays open.
        let launcher_only = injected_processes(vec![launcher]);
        assert!(!crate::detector::exe_running_now(&launcher_only, game_exe));
        let next = engine.tick(
            &launcher_only,
            &Default::default(),
            &[],
            &autos,
            &stores,
            now + ChronoDuration::seconds(1),
        );
        assert_eq!(next.finished.len(), 1, "the game session stops on exit");
        let live = engine.live();
        assert!(
            live.is_empty(),
            "the launcher staying open must not keep the session"
        );
        assert!(
            !is_running_now(&truck, &live, &[]),
            "the Library row clears even while the launcher runs"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn running_state_clears_a_stale_flag_on_the_next_check() {
        use chrono::Duration as ChronoDuration;
        let (mut truck, auto, running) = truck_row_and_auto();
        truck.running = true;
        let path = std::env::temp_dir().join(format!(
            "gamehours-running-state-stale-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::remove_file(&path);
        let mut engine = crate::detector::DetectionEngine::new(path.clone(), 60, false, 0);
        let autos = vec![auto];
        let stores =
            std::collections::HashMap::from([("auto:truck".to_string(), "Other".to_string())]);
        let now = chrono::Utc::now();
        engine.tick(&running, &Default::default(), &[], &autos, &stores, now);
        assert!(is_running_now(&truck, &engine.live(), &autos));
        engine.tick(
            &crate::procs::Snapshot::default(),
            &Default::default(),
            &[],
            &autos,
            &stores,
            now + ChronoDuration::seconds(1),
        );
        assert!(
            !is_running_now(&truck, &engine.live(), &[]),
            "the cached scan flag is not used for RUNNING NOW"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_short_pause_and_resume_then_exit_leaves_no_running_row() {
        use chrono::Duration as ChronoDuration;
        let path = std::env::temp_dir().join(format!(
            "gamehours-library-pause-row-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::remove_file(&path);
        let mut engine = crate::detector::DetectionEngine::new(path.clone(), 60, false, 0);
        let (truck, auto, running) = truck_row_and_auto();
        let autos = vec![auto];
        let stores =
            std::collections::HashMap::from([("auto:truck".to_string(), "Other".to_string())]);
        let now = chrono::Utc::now();
        let started = engine.tick(&running, &Default::default(), &[], &autos, &stores, now);
        assert_eq!(started.started.len(), 1);
        engine.tick(
            &running,
            &Default::default(),
            &[],
            &autos,
            &stores,
            now + ChronoDuration::seconds(10),
        );
        // Hotkey pause: the tracker pauses all sessions and ends only a
        // session whose process has exited.
        engine.pause_all();
        assert!(engine.finish_exited(&running).is_empty());
        // Resume at +20s, then the game closes at +26s.
        engine.tick(
            &running,
            &Default::default(),
            &[],
            &autos,
            &stores,
            now + ChronoDuration::seconds(20),
        );
        engine.tick(
            &running,
            &Default::default(),
            &[],
            &autos,
            &stores,
            now + ChronoDuration::seconds(25),
        );
        let result = engine.tick(
            &crate::procs::Snapshot::default(),
            &Default::default(),
            &[],
            &autos,
            &stores,
            now + ChronoDuration::seconds(26),
        );
        assert_eq!(
            result.finished.len(),
            1,
            "a closed game ends its session at once"
        );
        assert_eq!(
            result.finished[0].duration, 15,
            "10s before the pause plus 5s after resume"
        );
        let live = engine.live();
        assert!(live.is_empty(), "no session stays open after the exit");
        assert!(
            !is_running_now(&truck, &live, &[]),
            "the Library row must not stay RUNNING NOW after the game closed"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_running_game_keeps_its_row_after_pause_and_resume() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-library-running-row-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::remove_file(&path);
        let mut engine = crate::detector::DetectionEngine::new(path.clone(), 60, false, 0);
        let (truck, auto, running) = truck_row_and_auto();
        let autos = vec![auto];
        let stores =
            std::collections::HashMap::from([("auto:truck".to_string(), "Other".to_string())]);
        let now = chrono::Utc::now();
        assert_eq!(
            engine
                .tick(&running, &Default::default(), &[], &autos, &stores, now)
                .started
                .len(),
            1
        );
        engine.pause_all();
        assert!(engine.finish_exited(&running).is_empty());
        engine.tick(
            &running,
            &Default::default(),
            &[],
            &autos,
            &stores,
            now + chrono::Duration::seconds(10),
        );
        let live = engine.live();
        assert_eq!(live.len(), 1, "the open game keeps its session");
        assert!(
            is_running_now(&truck, &live, &[]),
            "a live session still marks the Library row as RUNNING NOW"
        );
        assert!(
            is_running_now(&truck, &[], &autos),
            "a game whose process runs now still marks the row as RUNNING NOW"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_pause_alone_does_not_end_the_session() {
        use chrono::Duration as ChronoDuration;
        let path = std::env::temp_dir().join(format!(
            "gamehours-library-pause-only-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::remove_file(&path);
        let mut engine = crate::detector::DetectionEngine::new(path.clone(), 60, false, 0);
        let (_, auto, running) = truck_row_and_auto();
        let autos = vec![auto];
        let stores =
            std::collections::HashMap::from([("auto:truck".to_string(), "Other".to_string())]);
        let now = chrono::Utc::now();
        engine.tick(&running, &Default::default(), &[], &autos, &stores, now);
        engine.tick(
            &running,
            &Default::default(),
            &[],
            &autos,
            &stores,
            now + ChronoDuration::seconds(4),
        );
        engine.pause_all();
        let finished = engine.finish_exited(&running);
        assert!(
            finished.is_empty(),
            "a pause alone must not end a session while the game is open"
        );
        assert_eq!(engine.live().len(), 1);
        // No play time grows while paused; resuming opens a new segment.
        engine.tick(
            &running,
            &Default::default(),
            &[],
            &autos,
            &stores,
            now + ChronoDuration::seconds(30),
        );
        let result = engine.tick(
            &crate::procs::Snapshot::default(),
            &Default::default(),
            &[],
            &autos,
            &stores,
            now + ChronoDuration::seconds(31),
        );
        assert_eq!(result.finished.len(), 1);
        assert_eq!(
            result.finished[0].duration, 4,
            "the paused gap is not counted, and the pause did not end the session"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_folder_game_that_closes_while_paused_ends_its_session_and_row() {
        let path = std::env::temp_dir().join(format!(
            "gamehours-library-paused-folder-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::remove_file(&path);
        let mut engine = crate::detector::DetectionEngine::new(path.clone(), 60, false, 0);
        let (truck, _, running) = truck_row_and_auto();
        let folder_game = crate::steam::SteamGame {
            appid: "dir:Euro.Truck.Simulator.2.v1.62.4.2-P2P".into(),
            name: truck.name.clone(),
            install_dir: std::path::PathBuf::from(
                r"C:\My_data\Games\Euro.Truck.Simulator.2.v1.62.4.2-P2P",
            ),
            store: "Other".into(),
        };
        let key = folder_game.key();
        let games = vec![folder_game];
        let stores = std::collections::HashMap::from([(key, "Other".to_string())]);
        let now = chrono::Utc::now();
        assert_eq!(
            engine
                .tick(&running, &Default::default(), &games, &[], &stores, now)
                .started
                .len(),
            1
        );
        assert!(is_running_now(&truck, &engine.live(), &[]));
        // Hotkey pause while the game is still open keeps the session, but
        // clears the running row. Closing the game while still paused ends it.
        engine.pause_all();
        assert!(engine.finish_exited(&running).is_empty());
        assert_eq!(engine.live().len(), 1);
        let finished = engine.finish_exited(&crate::procs::Snapshot::default());
        assert_eq!(
            finished.len(),
            1,
            "a game closed while paused ends its session at once"
        );
        let live = engine.live();
        assert!(live.is_empty(), "no session stays open after the exit");
        assert!(
            !is_running_now(&truck, &live, &[]),
            "the Library row must not stay RUNNING NOW after a paused close"
        );
        let _ = std::fs::remove_file(path);
    }

    #[cfg(windows)]
    #[test]
    fn normalize_dir_strips_extended_prefix() {
        assert_eq!(
            normalize_dir(r"\\?\C:\Games\Fake Game\"),
            r"c:\games\fake game"
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn unix_paths_keep_their_real_separators() {
        assert_eq!(
            normalize_dir("/Users/parth/Steam Library/"),
            "/users/parth/steam library"
        );
        assert_eq!(child_prefix("/Users/parth/games"), "/Users/parth/games/");
        assert_eq!(normalize_dir("//?/Users/parth/game"), "/users/parth/game");
        assert_eq!(
            display_path(Path::new("/Users/parth/Game/run.sh")),
            "/Users/parth/Game/run.sh"
        );
    }

    #[test]
    fn heroic_and_legendary_catalogues_parse_real_fields() {
        let legendary = r#"{
            "QuestApp": {
                "app_name": "QuestApp",
                "title": "Fixture Quest",
                "install_path": "/Users/parth/Games/Fixture Quest",
                "executable": "FixtureQuest.exe"
            }
        }"#;
        let parsed = parse_local_installs(legendary);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "Fixture Quest");
        assert_eq!(parsed[0].appid.as_deref(), Some("QuestApp"));
        assert_eq!(parsed[0].install_dir, "/Users/parth/Games/Fixture Quest");
        assert_eq!(parsed[0].exe, "FixtureQuest.exe");

        let gog = r#"{
            "1234567890": {
                "install_path": "/Users/parth/Games/Old RPG",
                "title": "Old RPG",
                "platform": "windows"
            }
        }"#;
        let parsed = parse_local_installs(gog);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "Old RPG");
        assert_eq!(parsed[0].appid.as_deref(), Some("1234567890"));

        // Entries without a real folder or with broken JSON add nothing.
        assert!(parse_local_installs("{ not json").is_empty());
        assert!(parse_local_installs(r#"{"X":{"title":"No path"}}"#).is_empty());
    }

    #[test]
    fn main_exe_skips_installers_and_prefers_folder_match() {
        let dir = std::env::temp_dir().join(format!("gh-scan-{}", uuid::Uuid::new_v4()));
        let game_dir = dir.join("Cool Game");
        fs::create_dir_all(&game_dir).expect("temp dir");
        fs::write(game_dir.join("uninstall.exe"), vec![0u8; 9000]).expect("write");
        fs::write(game_dir.join("setup.exe"), vec![0u8; 8000]).expect("write");
        fs::write(game_dir.join("coolgame.exe"), vec![0u8; 100]).expect("write");
        let exe = find_main_exe(&game_dir).expect("exe");
        assert_eq!(exe.file_name().unwrap().to_string_lossy(), "coolgame.exe");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn main_exe_chooses_cs2_over_a_larger_vconsole2() {
        let root = std::env::temp_dir().join(format!("gh-scan-cs2-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("Counter-Strike Global Offensive");
        let bin = game_dir.join("game").join("bin").join("win64");
        fs::create_dir_all(&bin).expect("temp dir");
        let cs2 = bin.join("cs2.exe");
        let vconsole = bin.join("vconsole2.exe");
        fs::write(&cs2, vec![0u8; 2000]).expect("write cs2");
        fs::write(&vconsole, vec![0u8; 8000]).expect("write vconsole2");
        fs::write(bin.join("game_helper.exe"), vec![0u8; 9000]).expect("write helper");
        fs::write(bin.join("leveleditor.exe"), vec![0u8; 9000]).expect("write editor");
        assert!(fs::metadata(&vconsole).unwrap().len() > fs::metadata(&cs2).unwrap().len());
        let named = find_main_exe_named(&game_dir, "Counter-Strike 2").expect("named exe");
        assert_eq!(named.file_name().unwrap().to_string_lossy(), "cs2.exe");
        let by_folder = find_main_exe(&game_dir).expect("folder exe");
        assert_eq!(by_folder.file_name().unwrap().to_string_lossy(), "cs2.exe");
        let game = ScannedGame {
            name: "Counter-Strike 2".into(),
            store: "Steam".into(),
            source: "Steam",
            install_dir: display_path(&game_dir),
            exe_path: display_path(&named),
            appid: Some("730".into()),
            kind: ScanKind::Steam,
            running: false,
        };
        match crate::launcher::plan_launch(&game).expect("launch plan") {
            crate::launcher::LaunchAction::Exe { program, .. } => {
                assert_eq!(program.file_name().unwrap().to_string_lossy(), "cs2.exe");
            }
            other => panic!("unexpected launch action: {other:?}"),
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn main_exe_prefers_the_game_name_over_a_larger_unrelated_tool() {
        let root = std::env::temp_dir().join(format!("gh-scan-name-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("Install Folder");
        fs::create_dir_all(&game_dir).expect("temp dir");
        fs::write(game_dir.join("starquest.exe"), vec![0u8; 2000]).expect("write game");
        fs::write(game_dir.join("bigtool.exe"), vec![0u8; 9000]).expect("write tool");
        let exe = find_main_exe_named(&game_dir, "Star Quest").expect("named exe");
        assert_eq!(exe.file_name().unwrap().to_string_lossy(), "starquest.exe");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_with_a_store_appid_passes_the_scan_gate() {
        let dir = std::env::temp_dir().join(format!("gh-scan-id-{}", uuid::Uuid::new_v4()));
        let game_dir = dir.join("Fixture Game");
        fs::create_dir_all(&game_dir).expect("temp dir");
        fs::write(game_dir.join("fixturegame.exe"), vec![0u8; 10]).expect("write");
        fs::write(game_dir.join("steam_appid.txt"), "900001").expect("appid");
        let found = folder_game(&game_dir, "Folder", 9, ScanKind::Folder, "Other".into())
            .expect("store app id game");
        assert_eq!(found.game.appid.as_deref(), Some("900001"));
        assert_eq!(found.game.kind, ScanKind::Folder);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn scan_finds_configured_folder_games() {
        let dir = std::env::temp_dir().join(format!("gh-scan2-{}", uuid::Uuid::new_v4()));
        let game_dir = dir.join("Fake Game");
        fs::create_dir_all(&game_dir).expect("temp dir");
        fs::write(game_dir.join("fakegame.exe"), vec![0u8; 10]).expect("write");
        let config = Config {
            game_folders: vec![game_dir.to_string_lossy().to_string()],
            ..Config::default()
        };
        let found = scan_system(&config)
            .into_iter()
            .any(|game| game.name == "Fake Game" && game.kind == ScanKind::Folder);
        assert!(found);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_game_folder_can_come_from_its_files() {
        let dir = std::env::temp_dir().join(format!("gh-scan3-{}", uuid::Uuid::new_v4()));
        let game_dir = dir.join("Some Copied Game");
        fs::create_dir_all(&game_dir).expect("temp dir");
        fs::write(game_dir.join("game.exe"), vec![0u8; 10]).expect("write");
        fs::write(game_dir.join("unityplayer.dll"), vec![0u8; 10]).expect("write");
        assert!(has_game_marker(&game_dir));
        assert_eq!(title_for(&game_dir, None), "Some Copied Game");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_plain_game_in_a_program_folder_passes_the_folder_scan() {
        let dir = std::env::temp_dir().join(format!("gh-scan5-{}", uuid::Uuid::new_v4()));
        let game_dir = dir.join("SomeGame");
        fs::create_dir_all(&game_dir).expect("temp dir");
        fs::write(game_dir.join("SomeGame.exe"), vec![0u8; 10]).expect("write");
        let found = folder_game(&game_dir, "Disk folder", 9, ScanKind::Folder, String::new());
        assert!(
            found.is_some(),
            "a plain game in a program folder must pass the scan"
        );
        // The same rule is the gate for a game under Program Files.
        assert_eq!(
            crate::nongames::reason_for_install(
                "SomeGame",
                "Some Studio",
                r"C:\Program Files\SomeStudio\SomeGame"
            ),
            None
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn scan_never_lists_the_same_game_twice() {
        let dir = std::env::temp_dir().join(format!("gh-scan4-{}", uuid::Uuid::new_v4()));
        let game_dir = dir.join("Single Game");
        fs::create_dir_all(&game_dir).expect("temp dir");
        fs::write(game_dir.join("singlegame.exe"), vec![0u8; 10]).expect("write");
        let config = Config {
            game_folders: vec![game_dir.to_string_lossy().to_string()],
            ..Config::default()
        };
        let found = scan_system(&config);
        let count = found
            .iter()
            .filter(|game| game.name.eq_ignore_ascii_case("Single Game"))
            .count();
        assert!(count <= 1, "listed {count} times");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn by_source_counts_each_source_once() {
        let games = vec![
            game(ScanKind::Steam, Some("1")),
            ScannedGame {
                source: "Epic",
                ..game(ScanKind::Store, None)
            },
        ];
        let counts = by_source(&games);
        assert!(counts.contains(&("Steam".to_string(), 1)));
        assert!(counts.contains(&("Epic".to_string(), 1)));
    }

    fn fixture_marked_game(dir: &Path, exe_name: &str) {
        fs::create_dir_all(dir).expect("fixture game dir");
        fs::write(dir.join(exe_name), vec![0u8; 4 * 1024 * 1024 + 1]).expect("fixture exe");
        fs::write(dir.join("fmod.dll"), b"dll").expect("fixture marker");
    }

    fn fixture_itch_receipt(folder: &Path, json: &str) {
        use flate2::write::GzEncoder;
        use std::io::Write;
        let itch_dir = folder.join(".itch");
        fs::create_dir_all(&itch_dir).expect("itch dir");
        let mut encoder = GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(json.as_bytes()).expect("gzip write");
        let bytes = encoder.finish().expect("gzip finish");
        fs::write(itch_dir.join("receipt.json.gz"), bytes).expect("receipt");
    }

    #[test]
    fn a_heroic_game_in_the_windows_heroic_config_folder_is_found() {
        let root = std::env::temp_dir().join(format!("gh-scan-heroic-{}", uuid::Uuid::new_v4()));
        let heroic = root.join("AppData").join("Roaming").join("heroic");
        let quest = root.join("Games").join("Heroic Quest");
        fixture_marked_game(&quest, "HeroicQuest.exe");
        let rune = root.join("Games").join("Heroic Rune");
        fixture_marked_game(&rune, "HeroicRune.exe");
        let zoom = root.join("Games").join("Heroic Zoom");
        fixture_marked_game(&zoom, "HeroicZoom.exe");
        // Legendary: object keyed by app name.
        let legendary = heroic.join("legendaryConfig").join("legendary");
        fs::create_dir_all(&legendary).expect("legendary dir");
        fs::write(
            legendary.join("installed.json"),
            format!(
                "{{\"QuestApp\":{{\"app_name\":\"QuestApp\",\"title\":\"Heroic Quest\",\"install_path\":\"{}\",\"executable\":\"HeroicQuest.exe\"}}}}",
                quest.to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .expect("legendary file");
        // GOG and Zoom: {"installed": [...]} list.
        let gog = heroic.join("gog_store");
        fs::create_dir_all(&gog).expect("gog dir");
        fs::write(
            gog.join("installed.json"),
            format!(
                "{{\"installed\":[{{\"appName\":\"1234567890\",\"title\":\"Heroic Rune\",\"install_path\":\"{}\"}}]}}",
                rune.to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .expect("gog file");
        let zoom_dir = heroic.join("zoom_store");
        fs::create_dir_all(&zoom_dir).expect("zoom dir");
        fs::write(
            zoom_dir.join("installed.json"),
            format!(
                "{{\"installed\":[{{\"appName\":\"555\",\"install_path\":\"{}\"}}]}}",
                zoom.to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .expect("zoom file");

        let roots = vec![heroic.clone()];
        let epic = local_store_games(heroic_epic_files_in(&roots), "Epic", "Epic", 1);
        assert_eq!(epic.len(), 1, "{epic:?}");
        assert_eq!(epic[0].game.name, "Heroic Quest");
        assert_eq!(epic[0].game.store, "Epic");
        // Compare in the same short or long path form the temp path has, so
        // a Windows runner with an 8.3 user folder (RUNNER~1) matches too.
        assert_eq!(
            normalize_dir(&epic[0].game.install_dir),
            normalize_dir(&display_path(&quest))
        );
        assert!(
            normalize_dir(&epic[0].game.exe_path)
                .replace('\\', "/")
                .to_lowercase()
                .ends_with("heroic quest/heroicquest.exe"),
            "{}",
            epic[0].game.exe_path
        );
        let gog_found = local_store_games(heroic_gog_files_in(&roots), "GOG", "GOG", 2);
        assert_eq!(gog_found.len(), 1, "{gog_found:?}");
        assert_eq!(gog_found[0].game.name, "Heroic Rune");
        let extra = local_store_games(heroic_extra_files_in(&roots), "Heroic", "Heroic", 2);
        assert_eq!(extra.len(), 1, "{extra:?}");
        assert_eq!(extra[0].game.name, "Heroic Zoom");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_itch_game_is_found_and_titled_from_its_receipt() {
        let root = std::env::temp_dir().join(format!("gh-scan-itch-{}", uuid::Uuid::new_v4()));
        let apps = root
            .join("AppData")
            .join("Roaming")
            .join("itch")
            .join("apps");
        let folder = apps.join("fixture-quest");
        fixture_marked_game(&folder, "FixtureQuest.exe");
        fixture_itch_receipt(
            &folder,
            r#"{"game":{"id":123,"title":"Fixture Quest"},"upload":{"id":55}}"#,
        );
        // A folder without a game marker is not a game, even with a receipt.
        let tool = apps.join("fixture-tool");
        fs::create_dir_all(&tool).expect("tool dir");
        fs::write(tool.join("tool.exe"), vec![0u8; 4 * 1024 * 1024 + 1]).expect("tool exe");
        fixture_itch_receipt(&tool, r#"{"game":{"id":124,"title":"Fixture Tool"}}"#);

        let found = itch_games_in(&apps);
        assert_eq!(found.len(), 1, "{found:?}");
        let game = &found[0].game;
        assert_eq!(game.name, "Fixture Quest");
        assert_eq!(game.source, "itch");
        assert_eq!(game.store, "itch");
        assert_eq!(game.appid.as_deref(), Some("itch:123"));
        assert_eq!(
            normalize_dir(&game.install_dir),
            normalize_dir(&display_path(&folder))
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_missing_heroic_or_itch_folder_stays_quiet() {
        let root = std::env::temp_dir().join(format!("gh-scan-missing-{}", uuid::Uuid::new_v4()));
        let roots = vec![root.join("heroic")];
        assert!(local_store_games(heroic_epic_files_in(&roots), "Epic", "Epic", 1).is_empty());
        assert!(local_store_games(heroic_gog_files_in(&roots), "GOG", "GOG", 2).is_empty());
        assert!(local_store_games(heroic_extra_files_in(&roots), "Heroic", "Heroic", 2).is_empty());
        assert!(itch_games_in(&root.join("itch").join("apps")).is_empty());
        // An existing but empty folder is quiet too.
        let empty = root.join("empty");
        fs::create_dir_all(&empty).expect("empty dir");
        assert!(itch_games_in(&empty).is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_malformed_heroic_entry_and_a_bad_itch_receipt_are_skipped() {
        let root = std::env::temp_dir().join(format!("gh-scan-bad-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("Games").join("Heroic Good");
        fixture_marked_game(&game_dir, "HeroicGood.exe");
        let gog = root.join("heroic").join("gog_store");
        fs::create_dir_all(&gog).expect("gog dir");
        let body = format!(
            "{{\"installed\":[\"not an object\",{{\"appName\":\"7\"}},\"not an object\",{{\"appName\":\"8\",\"install_path\":\"{}\"}}]}}",
            game_dir.to_string_lossy().replace('\\', "\\\\")
        );
        fs::write(gog.join("installed.json"), &body).expect("gog file");
        let (installs, skipped) = parse_local_installs_report(&body);
        assert_eq!(installs.len(), 1);
        assert_eq!(skipped, 3);
        let found = local_store_games(heroic_gog_files_in(&[root.join("heroic")]), "GOG", "GOG", 2);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].game.name, "Heroic Good");

        // itch: one good receipt, one broken receipt, one folder without a receipt.
        let apps = root.join("itch").join("apps");
        let good = apps.join("good-game");
        fixture_marked_game(&good, "GoodGame.exe");
        fixture_itch_receipt(&good, r#"{"game":{"id":1,"title":"Good Itch Game"}}"#);
        let broken = apps.join("broken-game");
        fixture_marked_game(&broken, "BrokenGame.exe");
        fs::create_dir_all(broken.join(".itch")).expect("broken itch dir");
        fs::write(broken.join(".itch").join("receipt.json.gz"), b"not gzip")
            .expect("broken receipt");
        let bare = apps.join("no-receipt");
        fixture_marked_game(&bare, "NoReceipt.exe");
        let itch = itch_games_in(&apps);
        let names: Vec<&str> = itch.iter().map(|item| item.game.name.as_str()).collect();
        assert_eq!(names, vec!["Good Itch Game"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn heroic_gog_titles_and_sideload_library_entries_are_found_with_skips() {
        let root = std::env::temp_dir().join(format!("gh-scan-sideload-{}", uuid::Uuid::new_v4()));
        let heroic = root.join("heroic");
        let gog_dir = root.join("Games").join("gog-product-folder");
        fixture_marked_game(&gog_dir, "GogQuest.exe");
        let cache = heroic.join("store_cache");
        fs::create_dir_all(&cache).expect("store cache");
        fs::write(
            cache.join("gog_library.json"),
            r#"{"games":[{"app_name":"1963513391","title":"GOG Quest Title"}]}"#,
        )
        .expect("gog cache");
        let gog = heroic.join("gog_store");
        fs::create_dir_all(&gog).expect("gog store");
        fs::write(
            gog.join("installed.json"),
            format!(
                "{{\"installed\":[{{\"appName\":\"1963513391\",\"install_path\":\"{}\",\"platform\":\"windows\"}}]}}",
                gog_dir.to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .expect("gog installed");

        let side_dir = root.join("Games").join("Sideload Quest");
        fixture_marked_game(&side_dir, "SideloadQuest.exe");
        let fallback_dir = root.join("Games").join("Fallback Sideload");
        fixture_marked_game(&fallback_dir, "FallbackSideload.exe");
        let uninstalled = root.join("Games").join("Not Installed Sideload");
        fixture_marked_game(&uninstalled, "NotInstalled.exe");
        let dead = root.join("Games").join("Dead Sideload");
        let sideload = heroic.join("sideload_apps");
        fs::create_dir_all(&sideload).expect("sideload dir");
        let body = format!(
            r#"{{"games":[
                {{"app_name":"side1","title":"Sideload Quest","is_installed":true,"folder_name":"{}","install":{{"executable":"SideloadQuest.exe","platform":"windows"}}}},
                {{"app_name":"side2","title":"Not Installed Sideload","is_installed":false,"folder_name":"{}","install":{{"executable":"NotInstalled.exe","platform":"windows"}}}},
                {{"app_name":"side3","title":"Dead Sideload","is_installed":true,"folder_name":"{}","install":{{"executable":"Dead.exe","platform":"windows"}}}},
                {{"app_name":"side4","title":"Fallback Sideload","is_installed":true,"install":{{"executable":"{}","platform":"windows"}}}}
            ]}}"#,
            side_dir.to_string_lossy().replace('\\', "\\\\"),
            uninstalled.to_string_lossy().replace('\\', "\\\\"),
            dead.to_string_lossy().replace('\\', "\\\\"),
            fallback_dir
                .join("FallbackSideload.exe")
                .to_string_lossy()
                .replace('\\', "\\\\")
        );
        fs::write(sideload.join("library.json"), body).expect("sideload library");

        let roots = vec![heroic.clone()];
        let gog_found = local_store_games_with_titles(
            heroic_gog_files_in(&roots),
            "GOG",
            "GOG",
            2,
            &gog_store_titles(&roots),
        );
        assert_eq!(gog_found.len(), 1, "{gog_found:?}");
        assert_eq!(gog_found[0].game.name, "GOG Quest Title");
        assert_eq!(
            normalize_dir(&gog_found[0].game.install_dir),
            normalize_dir(&display_path(&gog_dir))
        );
        let extra = local_store_games(heroic_extra_files_in(&roots), "Heroic", "Heroic", 2);
        let mut names: Vec<&str> = extra.iter().map(|item| item.game.name.as_str()).collect();
        names.sort();
        assert_eq!(
            names,
            vec!["Fallback Sideload", "Sideload Quest"],
            "uninstalled and dead sideload entries must be skipped: {extra:?}"
        );
        let side = extra
            .iter()
            .find(|item| item.game.name == "Sideload Quest")
            .expect("side game");
        assert_eq!(
            normalize_dir(&side.game.install_dir),
            normalize_dir(&display_path(&side_dir))
        );
        let fallback = extra
            .iter()
            .find(|item| item.game.name == "Fallback Sideload")
            .expect("fallback game");
        assert_eq!(
            normalize_dir(&fallback.game.install_dir),
            normalize_dir(&display_path(&fallback_dir))
        );
        // A game another scanner already found is a duplicate.
        let dirs = vec![normalize_dir(&side.game.install_dir)];
        let names_set: HashSet<String> = [crate::nongames::norm(&side.game.name)]
            .into_iter()
            .collect();
        assert!(already_listed(
            &side.game,
            &dirs,
            &names_set,
            &HashSet::new()
        ));

        // Malformed cache and libraries give no games and do not panic.
        let bad = root.join("bad-heroic");
        let bad_sideload = bad.join("sideload_apps");
        fs::create_dir_all(&bad_sideload).expect("bad sideload dir");
        fs::write(bad_sideload.join("library.json"), "{ not json").expect("bad sideload file");
        let bad_cache = bad.join("store_cache");
        fs::create_dir_all(&bad_cache).expect("bad cache dir");
        fs::write(bad_cache.join("gog_library.json"), "{ not json").expect("bad cache");
        let bad_roots = vec![bad.clone()];
        assert!(gog_store_titles(&bad_roots).is_empty());
        assert!(
            local_store_games(heroic_extra_files_in(&bad_roots), "Heroic", "Heroic", 2).is_empty()
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn itch_butler_database_finds_games_skips_dead_rows_and_handles_bad_files() {
        let root = std::env::temp_dir().join(format!("gh-scan-butler-{}", uuid::Uuid::new_v4()));
        let itch = root.join("itch");
        let db_dir = itch.join("db");
        fs::create_dir_all(&db_dir).expect("itch db dir");
        let apps = itch.join("apps");
        let normal = apps.join("butler-quest");
        fixture_marked_game(&normal, "ButlerQuest.exe");
        fixture_itch_receipt(
            &normal,
            r#"{"game":{"id":77,"title":"Butler Quest Receipt"}}"#,
        );
        let custom = root.join("Custom Itch").join("Custom Game");
        fixture_marked_game(&custom, "CustomGame.exe");

        let db = db_dir.join("butler.db");
        {
            let connection = rusqlite::Connection::open(&db).expect("create butler db");
            connection
                .execute_batch(
                    "CREATE TABLE games (id INTEGER PRIMARY KEY, title TEXT, classification TEXT);\n\
                     CREATE TABLE install_locations (id TEXT PRIMARY KEY, path TEXT);\n\
                     CREATE TABLE caves (id INTEGER PRIMARY KEY, game_id INTEGER, install_location_id TEXT, install_folder_name TEXT, custom_install_folder TEXT);",
                )
                .expect("butler tables");
            connection
                .execute(
                    "INSERT INTO install_locations (id, path) VALUES (?1, ?2)",
                    rusqlite::params!["appdata", apps.to_string_lossy().to_string()],
                )
                .expect("location");
            connection
                .execute(
                    "INSERT INTO games (id, title, classification) VALUES (77, ?1, 'game'), (78, ?2, 'game'), (79, 'Dead Itch Game', 'game'), (80, 'Soundtrack', 'soundtrack')",
                    rusqlite::params![
                        "Butler Quest",
                        "Custom Itch Game"
                    ],
                )
                .expect("games");
            connection
                .execute(
                    "INSERT INTO caves (id, game_id, install_location_id, install_folder_name, custom_install_folder) VALUES\n\
                     (1, 77, 'appdata', 'butler-quest', ''),\n\
                     (2, 78, 'appdata', '', ?1),\n\
                     (3, 79, 'appdata', 'dead-itch-game', ''),\n\
                     (4, 80, 'appdata', 'soundtrack', '')",
                    rusqlite::params![custom.to_string_lossy().to_string()],
                )
                .expect("caves");
        }

        let found = itch_butler_games_in(&db);
        let mut names: Vec<&str> = found.iter().map(|item| item.game.name.as_str()).collect();
        names.sort();
        assert_eq!(
            names,
            vec!["Butler Quest", "Custom Itch Game"],
            "dead and non-game rows must be skipped: {found:?}"
        );
        let game = found
            .iter()
            .find(|item| item.game.name == "Butler Quest")
            .expect("butler game");
        assert_eq!(game.game.source, "itch");
        assert_eq!(game.game.store, "itch");
        assert_eq!(game.game.appid.as_deref(), Some("itch:77"));
        assert_eq!(
            normalize_dir(&game.game.install_dir),
            normalize_dir(&display_path(&normal))
        );

        // The same folder in the database and its receipt is listed once.
        let combined = itch_games_from(&itch);
        let same: Vec<&Found> = combined
            .iter()
            .filter(|item| {
                normalize_dir(&item.game.install_dir) == normalize_dir(&game.game.install_dir)
            })
            .collect();
        assert_eq!(same.len(), 1, "duplicate folder listed: {combined:?}");
        // Missing and malformed database files stay quiet.
        assert!(itch_butler_games_in(&db_dir.join("missing.db")).is_empty());
        let bad = db_dir.join("bad.db");
        fs::write(&bad, b"not a sqlite database").expect("bad db");
        assert!(itch_butler_games_in(&bad).is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_found_by_heroic_and_itch_is_listed_once() {
        let root = std::env::temp_dir().join(format!("gh-scan-once-{}", uuid::Uuid::new_v4()));
        let heroic = root.join("heroic");
        let apps = root.join("itch").join("apps");
        let shared = apps.join("Shared Game");
        fixture_marked_game(&shared, "SharedGame.exe");
        fixture_itch_receipt(&shared, r#"{"game":{"id":9,"title":"Shared Game"}}"#);
        let legendary = heroic.join("legendaryConfig").join("legendary");
        fs::create_dir_all(&legendary).expect("legendary dir");
        let body = format!(
            "{{\"SharedApp\":{{\"app_name\":\"SharedApp\",\"title\":\"Shared Game\",\"install_path\":\"{}\"}}}}",
            shared.to_string_lossy().replace('\\', "\\\\")
        );
        fs::write(legendary.join("installed.json"), &body).expect("legendary file");

        let heroic_found = local_store_games(
            heroic_epic_files_in(std::slice::from_ref(&heroic)),
            "Epic",
            "Epic",
            1,
        );
        let itch_found = itch_games_in(&apps);
        assert_eq!(heroic_found.len(), 1, "{heroic_found:?}");
        assert_eq!(itch_found.len(), 1, "{itch_found:?}");
        assert_eq!(
            normalize_dir(&heroic_found[0].game.install_dir),
            normalize_dir(&itch_found[0].game.install_dir)
        );
        // Whichever reader comes first keeps the row; the second is a duplicate.
        let first = &heroic_found[0].game;
        let dirs = vec![normalize_dir(&first.install_dir)];
        let names: HashSet<String> = [crate::nongames::norm(&first.name)].into_iter().collect();
        let exes: HashSet<String> = [first.exe_path.to_lowercase()].into_iter().collect();
        assert!(already_listed(&itch_found[0].game, &dirs, &names, &exes));
        let other = ScannedGame {
            name: "Other Game".into(),
            store: "itch".into(),
            source: "itch",
            install_dir: r"C:\Other".into(),
            exe_path: r"C:\Other\other.exe".into(),
            appid: None,
            kind: ScanKind::Folder,
            running: false,
        };
        assert!(!already_listed(&other, &dirs, &names, &exes));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_rom_in_a_configured_folder_appears_in_found_games_with_title_and_family() {
        let root = std::env::temp_dir().join(format!("gh-rom-found-{}", uuid::Uuid::new_v4()));
        let configured = root.join("games");
        let switch_dir = configured.join("Switch Games");
        let snes_dir = configured.join("Snes Games");
        fs::create_dir_all(&switch_dir).expect("switch dir");
        fs::create_dir_all(&snes_dir).expect("snes dir");
        fs::write(switch_dir.join("Metroid Dread.nsp"), b"rom").expect("switch rom");
        fs::write(snes_dir.join("Super Metroid.sfc"), b"rom").expect("snes rom");
        let discovery =
            crate::roms::discover(&[configured.to_string_lossy().to_string()], &[], &[]);
        let found = rom_games_from(&discovery);
        let switch = found
            .iter()
            .find(|item| item.game.name == "Metroid Dread")
            .unwrap_or_else(|| panic!("Metroid Dread missing: {found:?}"));
        assert_eq!(switch.game.store, "yuzu");
        assert_eq!(switch.game.source, "Emulator ROM");
        assert_eq!(switch.game.kind, ScanKind::Folder);
        assert_eq!(
            normalize_dir(&switch.game.install_dir),
            normalize_dir(&display_path(&switch_dir))
        );
        let exe_path = normalize_dir(&switch.game.exe_path)
            .replace('\\', "/")
            .to_lowercase();
        assert!(
            exe_path.ends_with("switch games/metroid dread.nsp"),
            "{exe_path}"
        );
        let appid = switch.game.appid.as_deref().expect("stable rom id");
        assert!(appid.starts_with("dir:rom:yuzu:"), "{appid}");
        assert!(!crate::stores::is_store_appid(appid), "{appid}");
        let snes = found
            .iter()
            .find(|item| item.game.name == "Super Metroid")
            .unwrap_or_else(|| panic!("Super Metroid missing: {found:?}"));
        assert_eq!(snes.game.store, "retroarch");
        assert_eq!(found.len(), 2, "{found:?}");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_second_discovery_run_does_not_duplicate_a_rom_game() {
        let root = std::env::temp_dir().join(format!("gh-rom-twice-{}", uuid::Uuid::new_v4()));
        let configured = root.join("games");
        let roms = configured.join("Switch");
        fs::create_dir_all(&roms).expect("rom dir");
        fs::write(roms.join("Metroid Dread.nsp"), b"rom").expect("rom");
        let configure = [configured.to_string_lossy().to_string()];
        let first = rom_games_from(&crate::roms::discover(&configure, &[], &[]));
        let second = rom_games_from(&crate::roms::discover(&configure, &[], &[]));
        assert_eq!(first.len(), 1, "{first:?}");
        assert_eq!(second.len(), 1, "{second:?}");
        let game = &first[0].game;
        let dirs = vec![normalize_dir(&game.install_dir)];
        let names: HashSet<String> = [crate::nongames::norm(&game.name)].into_iter().collect();
        let exes: HashSet<String> = [game.exe_path.to_lowercase()].into_iter().collect();
        assert!(
            already_listed(&second[0].game, &dirs, &names, &exes),
            "the second run must be a duplicate"
        );
        // The same folder named by two families still gives one ROM entry.
        let twice = crate::roms::EmulatorDiscovery {
            rom_folders: vec![
                crate::roms::RomFolder {
                    family: "yuzu".into(),
                    path: display_path(&roms),
                    source: "game folder scan".into(),
                },
                crate::roms::RomFolder {
                    family: "ryujinx".into(),
                    path: display_path(&roms),
                    source: "Ryujinx games folder".into(),
                },
            ],
            ..Default::default()
        };
        let once = rom_games_from(&twice);
        assert_eq!(
            once.len(),
            1,
            "one ROM must not appear under two families: {once:?}"
        );
        assert_eq!(once[0].game.store, "yuzu");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_discovered_rom_folder_with_two_roms_is_listed_once() {
        let root = std::env::temp_dir().join(format!("gh-rom-folder-two-{}", uuid::Uuid::new_v4()));
        let configured = root.join("games");
        let roms = configured.join("Super_Metroid_(USA)");
        fs::create_dir_all(&roms).expect("rom dir");
        fs::write(roms.join("Metroid Dread.nsp"), b"rom").expect("rom one");
        fs::write(roms.join("Metroid Fusion.nsp"), b"rom").expect("rom two");
        let discovery =
            crate::roms::discover(&[configured.to_string_lossy().to_string()], &[], &[]);
        assert_eq!(discovery.rom_folders.len(), 1, "{discovery:?}");
        let found = rom_games_from_discovery(&discovery);
        assert_eq!(found.len(), 1, "{found:?}");
        let game = &found[0].game;
        assert_eq!(game.name, "Super Metroid");
        assert_eq!(game.store, "yuzu");
        assert_eq!(game.source, "Emulator ROM");
        assert_eq!(game.kind, ScanKind::Folder);
        assert_eq!(
            normalize_dir(&game.install_dir),
            normalize_dir(&display_path(&roms))
        );
        let exe_path = normalize_dir(&game.exe_path)
            .replace('\\', "/")
            .to_lowercase();
        assert!(
            exe_path.ends_with("metroid dread.nsp"),
            "first ROM in sorted order must be the row target: {exe_path}"
        );
        let appid = game.appid.as_deref().expect("stable folder rom id");
        assert!(appid.starts_with("dir:rom:yuzu:"), "{appid}");
        assert!(!crate::stores::is_store_appid(appid), "{appid}");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_rom_folder_also_found_by_the_disk_scan_is_listed_once() {
        let root =
            std::env::temp_dir().join(format!("gh-rom-folder-disk-{}", uuid::Uuid::new_v4()));
        let roms = root.join("Switch Games");
        fs::create_dir_all(&roms).expect("rom dir");
        fs::write(roms.join("Game One.nsp"), b"rom").expect("rom one");
        fs::write(roms.join("Game Two.nsp"), b"rom").expect("rom two");
        fixture_marked_game(&roms, "FixtureGame.exe");
        let discovery = crate::roms::discover(&[root.to_string_lossy().to_string()], &[], &[]);
        let folder_found = rom_games_from_discovery(&discovery);
        assert_eq!(folder_found.len(), 1, "{folder_found:?}");
        let disk = disk_scan_from(std::slice::from_ref(&root));
        assert_eq!(disk.found.len(), 1, "{:?}", disk.found);
        assert_eq!(
            normalize_dir(&disk.found[0].game.install_dir),
            normalize_dir(&folder_found[0].game.install_dir)
        );
        let dirs = vec![normalize_dir(&folder_found[0].game.install_dir)];
        assert!(
            already_listed(&disk.found[0].game, &dirs, &HashSet::new(), &HashSet::new()),
            "the disk row must be a duplicate of the ROM folder row"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_bios_only_rom_folder_is_not_listed() {
        let root =
            std::env::temp_dir().join(format!("gh-rom-folder-bios-{}", uuid::Uuid::new_v4()));
        let bios = root.join("Roms");
        fs::create_dir_all(&bios).expect("bios dir");
        fs::write(bios.join("gba_bios.bin"), b"bios").expect("gba bios");
        fs::write(bios.join("scph1001.bin"), b"bios").expect("ps bios");
        let discovery = crate::roms::EmulatorDiscovery {
            rom_folders: vec![crate::roms::RomFolder {
                family: "retroarch".into(),
                path: bios.to_string_lossy().to_string(),
                source: "test".into(),
            }],
            ..Default::default()
        };
        assert!(rom_games_from_discovery(&discovery).is_empty());
        let named_bios = root.join("bios");
        fs::create_dir_all(&named_bios).expect("named bios dir");
        fs::write(named_bios.join("Game.gba"), b"rom").expect("rom");
        let discovery = crate::roms::EmulatorDiscovery {
            rom_folders: vec![crate::roms::RomFolder {
                family: "retroarch".into(),
                path: named_bios.to_string_lossy().to_string(),
                source: "test".into(),
            }],
            ..Default::default()
        };
        assert!(rom_games_from_discovery(&discovery).is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_empty_rom_folder_is_not_listed() {
        let root =
            std::env::temp_dir().join(format!("gh-rom-folder-empty-{}", uuid::Uuid::new_v4()));
        let empty = root.join("Empty Roms");
        fs::create_dir_all(&empty).expect("empty dir");
        fs::write(empty.join("README.txt"), b"notes").expect("readme");
        let discovery = crate::roms::EmulatorDiscovery {
            rom_folders: vec![crate::roms::RomFolder {
                family: "retroarch".into(),
                path: empty.to_string_lossy().to_string(),
                source: "test".into(),
            }],
            ..Default::default()
        };
        assert!(rom_games_from_discovery(&discovery).is_empty());
        let empty = root.join("Actually Empty");
        fs::create_dir_all(&empty).expect("actually empty dir");
        let discovery = crate::roms::EmulatorDiscovery {
            rom_folders: vec![crate::roms::RomFolder {
                family: "retroarch".into(),
                path: empty.to_string_lossy().to_string(),
                source: "test".into(),
            }],
            ..Default::default()
        };
        assert!(rom_games_from_discovery(&discovery).is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_missing_rom_folder_logs_nothing_and_panics_nothing() {
        let root = std::env::temp_dir().join(format!("gh-rom-gone-{}", uuid::Uuid::new_v4()));
        let missing = root.join("Gone Roms");
        let discovery = crate::roms::EmulatorDiscovery {
            rom_folders: vec![crate::roms::RomFolder {
                family: "yuzu".into(),
                path: missing.to_string_lossy().to_string(),
                source: "config".into(),
            }],
            ..Default::default()
        };
        assert!(rom_games_from(&discovery).is_empty());
        let config = Config {
            game_folders: vec![missing.to_string_lossy().to_string()],
            ..Config::default()
        };
        assert!(rom_games(&config).is_empty());
    }

    #[test]
    fn a_non_rom_file_in_a_rom_folder_is_ignored() {
        let root = std::env::temp_dir().join(format!("gh-rom-other-{}", uuid::Uuid::new_v4()));
        let folder = root.join("Roms");
        fs::create_dir_all(&folder).expect("rom dir");
        fs::write(folder.join("README.txt"), b"notes").expect("readme");
        fs::write(folder.join("cover.jpg"), b"image").expect("cover");
        let mut discovery = crate::roms::EmulatorDiscovery {
            rom_folders: vec![crate::roms::RomFolder {
                family: "retroarch".into(),
                path: folder.to_string_lossy().to_string(),
                source: "config".into(),
            }],
            ..Default::default()
        };
        // Only non-ROM files: no game is guessed from the folder name.
        assert!(rom_games_from(&discovery).is_empty());
        fs::write(folder.join("Metroid Fusion.gba"), b"rom").expect("gba rom");
        discovery.rom_folders[0].path = folder.to_string_lossy().to_string();
        let found = rom_games_from(&discovery);
        let names: Vec<&str> = found.iter().map(|item| item.game.name.as_str()).collect();
        assert_eq!(names, vec!["Metroid Fusion"]);
        assert_eq!(found[0].game.store, "retroarch");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_rom_game_the_library_already_has_as_a_normal_game_is_skipped() {
        let root = std::env::temp_dir().join(format!("gh-rom-dup-{}", uuid::Uuid::new_v4()));
        let roms = root.join("Switch");
        fs::create_dir_all(&roms).expect("rom dir");
        fs::write(roms.join("Metroid Dread.nsp"), b"rom").expect("rom");
        let discovery = crate::roms::EmulatorDiscovery {
            rom_folders: vec![crate::roms::RomFolder {
                family: "yuzu".into(),
                path: roms.to_string_lossy().to_string(),
                source: "config".into(),
            }],
            ..Default::default()
        };
        let found = rom_games_from(&discovery);
        assert_eq!(found.len(), 1, "{found:?}");
        // A normal game with the same title keeps its row.
        let store_game = ScannedGame {
            name: "Metroid Dread".into(),
            store: "Steam".into(),
            source: "Steam",
            install_dir: r"C:\SteamLibrary\steamapps\common\Metroid Dread".into(),
            exe_path: r"C:\SteamLibrary\steamapps\common\Metroid Dread\game.exe".into(),
            appid: Some("900500".into()),
            kind: ScanKind::Steam,
            running: false,
        };
        let names: HashSet<String> = [crate::nongames::norm(&store_game.name)]
            .into_iter()
            .collect();
        assert!(already_listed(&found[0].game, &[], &names, &HashSet::new()));
        // A normal game in the same folder also wins by folder.
        let dirs = vec![normalize_dir(&found[0].game.install_dir)];
        assert!(already_listed(
            &found[0].game,
            &dirs,
            &HashSet::new(),
            &HashSet::new()
        ));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rom_extensions_and_folder_platforms_are_recognized_with_clean_titles() {
        let root = std::env::temp_dir().join(format!("gh-rom-ext-{}", uuid::Uuid::new_v4()));
        let ps2 = root.join("PS2 Roms");
        let ps1 = root.join("PS1 Roms");
        let snes = root.join("Snes Games");
        let misc = root.join("Roms");
        for dir in [&ps2, &ps1, &snes, &misc] {
            fs::create_dir_all(dir).expect("rom dir");
        }
        for (dir, name) in [
            (&ps2, "Shadow of the Colossus.iso"),
            (&ps2, "Bioshock.iso"),
            (&ps2, "Disc Image.bin"),
            (&ps1, "Final_Fantasy_VII_(USA)_(Disc_1).bin"),
            (&snes, "Super_Metroid_(USA)_[!].sfc"),
            (&misc, "Metroid Fusion.gba"),
            (&misc, "Kirby.nds"),
            (&misc, "Zelda.z64"),
            (&misc, "Contra.nes"),
            (&misc, "Chrono Trigger.cue"),
            (&misc, "Resident Evil.chd"),
        ] {
            fs::write(dir.join(name), b"rom").expect("rom file");
        }
        let discovery = crate::roms::EmulatorDiscovery {
            rom_folders: vec![
                crate::roms::RomFolder {
                    family: "pcsx2".into(),
                    path: ps2.to_string_lossy().to_string(),
                    source: "test".into(),
                },
                crate::roms::RomFolder {
                    family: "duckstation".into(),
                    path: ps1.to_string_lossy().to_string(),
                    source: "test".into(),
                },
                crate::roms::RomFolder {
                    family: "retroarch".into(),
                    path: snes.to_string_lossy().to_string(),
                    source: "test".into(),
                },
                crate::roms::RomFolder {
                    family: "retroarch".into(),
                    path: misc.to_string_lossy().to_string(),
                    source: "test".into(),
                },
            ],
            ..Default::default()
        };
        let found = rom_games_from(&discovery);
        let by_name: std::collections::HashMap<&str, &ScannedGame> = found
            .iter()
            .map(|item| (item.game.name.as_str(), &item.game))
            .collect();
        assert_eq!(found.len(), 11, "{found:?}");
        assert_eq!(by_name["Shadow of the Colossus"].store, "pcsx2");
        assert_eq!(
            by_name["Bioshock"].store, "pcsx2",
            "bioshock is not a BIOS file"
        );
        assert_eq!(by_name["Disc Image"].store, "pcsx2");
        assert_eq!(by_name["Final Fantasy VII"].store, "duckstation");
        assert_eq!(by_name["Super Metroid"].store, "retroarch");
        assert_eq!(by_name["Metroid Fusion"].store, "retroarch");
        assert_eq!(by_name["Kirby"].store, "desmume");
        assert_eq!(by_name["Zelda"].store, "retroarch");
        assert_eq!(by_name["Contra"].store, "retroarch");
        assert_eq!(by_name["Chrono Trigger"].store, "duckstation");
        assert_eq!(by_name["Resident Evil"].store, "duckstation");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_messy_rom_file_name_gets_a_clean_title() {
        let root = std::env::temp_dir().join(format!("gh-rom-title-{}", uuid::Uuid::new_v4()));
        let folder = root.join("Roms");
        fs::create_dir_all(&folder).expect("rom dir");
        fs::write(folder.join("super_mario_world_(USA)_[!].sfc"), b"rom").expect("messy rom");
        fs::write(
            folder.join("The_Legend_of_Zelda_-_Ocarina_of_Time_(U)_[!].z64"),
            b"rom",
        )
        .expect("messy zelda");
        let discovery = crate::roms::EmulatorDiscovery {
            rom_folders: vec![crate::roms::RomFolder {
                family: "retroarch".into(),
                path: folder.to_string_lossy().to_string(),
                source: "test".into(),
            }],
            ..Default::default()
        };
        let found = rom_games_from(&discovery);
        let mut names: Vec<&str> = found.iter().map(|item| item.game.name.as_str()).collect();
        names.sort();
        assert_eq!(
            names,
            vec!["Super Mario World", "The Legend of Zelda - Ocarina of Time"],
            "{found:?}"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn the_same_rom_in_two_folders_is_listed_once() {
        let root = std::env::temp_dir().join(format!("gh-rom-two-dirs-{}", uuid::Uuid::new_v4()));
        let first = root.join("A PS2 Roms");
        let second = root.join("B PS2 Backup");
        fs::create_dir_all(&first).expect("first dir");
        fs::create_dir_all(&second).expect("second dir");
        for dir in [&first, &second] {
            fs::write(dir.join("Shadow of the Colossus.iso"), b"rom").expect("same rom");
        }
        let discovery = crate::roms::EmulatorDiscovery {
            rom_folders: vec![
                crate::roms::RomFolder {
                    family: "pcsx2".into(),
                    path: second.to_string_lossy().to_string(),
                    source: "test".into(),
                },
                crate::roms::RomFolder {
                    family: "pcsx2".into(),
                    path: first.to_string_lossy().to_string(),
                    source: "test".into(),
                },
            ],
            ..Default::default()
        };
        let found = rom_games_from(&discovery);
        assert_eq!(found.len(), 1, "{found:?}");
        let game = &found[0].game;
        assert_eq!(game.name, "Shadow of the Colossus");
        assert_eq!(game.store, "pcsx2");
        assert_eq!(
            normalize_dir(&game.install_dir),
            normalize_dir(&display_path(&first)),
            "the first folder in sorted order keeps the row"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rom_scan_skips_bios_save_cover_and_partial_temp_files() {
        let root = std::env::temp_dir().join(format!("gh-rom-skip-{}", uuid::Uuid::new_v4()));
        let folder = root.join("Roms");
        let bios_folder = folder.join("bios");
        fs::create_dir_all(&bios_folder).expect("rom dir");
        fs::write(folder.join("Metroid Fusion.gba"), b"rom").expect("good rom");
        for name in [
            "gba_bios.bin",
            "scph1001.bin",
            "bios.bin",
            "Metroid Fusion.srm",
            "Metroid Fusion.sav",
            "Metroid Fusion.state",
            "Metroid Fusion.png",
            "Metroid Fusion.jpg",
            "Metroid Fusion.gba.part",
            "Metroid Fusion.part.gba",
            "Metroid Fusion.tmp.gba",
            "Metroid Fusion.temp.gba",
            "~Metroid Fusion.nsp",
            "Metroid Fusion.nsp.crdownload",
        ] {
            fs::write(folder.join(name), b"not a game").expect("skipped file");
        }
        fs::write(bios_folder.join("Hidden.gba"), b"not a game").expect("bios folder rom");
        let discovery = crate::roms::EmulatorDiscovery {
            rom_folders: vec![
                crate::roms::RomFolder {
                    family: "retroarch".into(),
                    path: folder.to_string_lossy().to_string(),
                    source: "test".into(),
                },
                crate::roms::RomFolder {
                    family: "retroarch".into(),
                    path: bios_folder.to_string_lossy().to_string(),
                    source: "test".into(),
                },
            ],
            ..Default::default()
        };
        let found = rom_games_from(&discovery);
        let names: Vec<&str> = found.iter().map(|item| item.game.name.as_str()).collect();
        assert_eq!(names, vec!["Metroid Fusion"], "{found:?}");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_rom_file_deleted_before_the_scan_is_not_listed() {
        let root = std::env::temp_dir().join(format!("gh-rom-dead-file-{}", uuid::Uuid::new_v4()));
        let folder = root.join("Roms");
        fs::create_dir_all(&folder).expect("rom dir");
        let rom = folder.join("Gone.gba");
        fs::write(&rom, b"rom").expect("rom file");
        let discovery = crate::roms::EmulatorDiscovery {
            rom_folders: vec![crate::roms::RomFolder {
                family: "retroarch".into(),
                path: folder.to_string_lossy().to_string(),
                source: "test".into(),
            }],
            ..Default::default()
        };
        fs::remove_file(&rom).expect("delete rom before scan");
        assert!(rom_games_from(&discovery).is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_epic_launcher_manifest_is_found_with_its_title_and_folder() {
        let root = std::env::temp_dir().join(format!("gh-epic-ok-{}", uuid::Uuid::new_v4()));
        let manifests = root.join("Manifests");
        fs::create_dir_all(&manifests).expect("manifests dir");
        let game_dir = root.join("Games").join("Fixture Epic Game");
        fs::create_dir_all(&game_dir).expect("epic game dir");
        fs::write(game_dir.join("FixtureEpic.exe"), b"MZ").expect("epic exe");
        fs::write(
            manifests.join("FixtureEpic.item"),
            format!(
                "{{\"AppName\":\"FixtureEpic\",\"DisplayName\":\"Fixture Epic Game\",\"InstallLocation\":\"{}\",\"LaunchExecutable\":\"FixtureEpic.exe\"}}",
                game_dir.to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .expect("epic manifest");
        let found = epic_manifest_games_in(&manifests);
        assert_eq!(found.len(), 1, "{found:?}");
        let game = &found[0].game;
        assert_eq!(game.name, "Fixture Epic Game");
        assert_eq!(game.store, "Epic");
        assert_eq!(game.appid.as_deref(), Some("FixtureEpic"));
        assert_eq!(
            normalize_dir(&game.install_dir),
            normalize_dir(&display_path(&game_dir))
        );
        let exe_path = normalize_dir(&game.exe_path)
            .replace('\\', "/")
            .to_lowercase();
        assert!(
            exe_path.ends_with("fixture epic game/fixtureepic.exe"),
            "{exe_path}"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_epic_manifest_with_a_missing_install_folder_is_skipped() {
        let root = std::env::temp_dir().join(format!("gh-epic-missing-{}", uuid::Uuid::new_v4()));
        let manifests = root.join("Manifests");
        fs::create_dir_all(&manifests).expect("manifests dir");
        let gone = root.join("Games").join("Gone Epic Game");
        fs::write(
            manifests.join("GoneEpic.item"),
            format!(
                "{{\"AppName\":\"GoneEpic\",\"DisplayName\":\"Gone Epic Game\",\"InstallLocation\":\"{}\"}}",
                gone.to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .expect("epic manifest");
        assert!(epic_manifest_games_in(&manifests).is_empty());
        // A missing manifests folder itself stays quiet.
        assert!(epic_manifest_games_in(&root.join("NoManifests")).is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_broken_epic_manifest_is_skipped_without_panicking() {
        let root = std::env::temp_dir().join(format!("gh-epic-bad-{}", uuid::Uuid::new_v4()));
        let manifests = root.join("Manifests");
        fs::create_dir_all(&manifests).expect("manifests dir");
        let game_dir = root.join("Games").join("Fixture Epic Good");
        fs::create_dir_all(&game_dir).expect("epic game dir");
        fs::write(game_dir.join("FixtureGood.exe"), b"MZ").expect("exe");
        fs::write(
            manifests.join("FixtureBad.item"),
            "{ \"DisplayName\": \"Broken\", ",
        )
        .expect("broken manifest");
        fs::write(
            manifests.join("FixtureGood.item"),
            format!(
                "{{\"AppName\":\"FixtureGood\",\"DisplayName\":\"Fixture Epic Good\",\"InstallLocation\":\"{}\"}}",
                game_dir.to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .expect("good manifest");
        let found = epic_manifest_games_in(&manifests);
        let names: Vec<&str> = found.iter().map(|item| item.game.name.as_str()).collect();
        assert_eq!(names, vec!["Fixture Epic Good"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_epic_manifest_with_a_partial_record_is_skipped() {
        let root = std::env::temp_dir().join(format!("gh-epic-partial-{}", uuid::Uuid::new_v4()));
        let manifests = root.join("Manifests");
        fs::create_dir_all(&manifests).expect("manifests dir");
        let game_dir = root.join("Games").join("Fixture Epic Partial Good");
        fs::create_dir_all(&game_dir).expect("epic game dir");
        fs::write(game_dir.join("FixturePartialGood.exe"), b"MZ").expect("exe");
        fs::write(
            manifests.join("Partial.item"),
            "{\"AppName\":\"PartialEpic\",\"DisplayName\":\"Partial Epic\"}",
        )
        .expect("partial manifest");
        fs::write(
            manifests.join("BlankPath.item"),
            "{\"AppName\":\"BlankEpic\",\"DisplayName\":\"Blank Epic\",\"InstallLocation\":\"   \"}",
        )
        .expect("blank path manifest");
        fs::write(
            manifests.join("Good.item"),
            format!(
                "{{\"AppName\":\"GoodEpic\",\"DisplayName\":\"Fixture Epic Partial Good\",\"InstallLocation\":\"{}\"}}",
                game_dir.to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .expect("good manifest");
        let found = epic_manifest_games_in(&manifests);
        let names: Vec<&str> = found.iter().map(|item| item.game.name.as_str()).collect();
        assert_eq!(names, vec!["Fixture Epic Partial Good"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_gog_registry_entry_maps_to_the_game_title_and_folder() {
        let root = std::env::temp_dir().join(format!("gh-gog-ok-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("GOG Games").join("Fixture RPG");
        fs::create_dir_all(&game_dir).expect("gog game dir");
        fs::write(game_dir.join("FixtureRPG.exe"), b"MZ").expect("exe");
        // The registry key name is the store id, `gameName` the title and
        // `path` (quoted) the install folder.
        let found = gog_registry_game(
            "1234567890",
            &format!("\"{}\"", game_dir.to_string_lossy()),
            "Fixture RPG",
        )
        .expect("gog game");
        assert_eq!(found.game.name, "Fixture RPG");
        assert_eq!(found.game.store, "GOG");
        assert_eq!(
            normalize_dir(&found.game.install_dir),
            normalize_dir(&display_path(&game_dir))
        );
        let exe_path = normalize_dir(&found.game.exe_path)
            .replace('\\', "/")
            .to_lowercase();
        assert!(
            exe_path.ends_with("fixture rpg/fixturerpg.exe"),
            "{exe_path}"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_gog_registry_entry_with_a_missing_folder_is_skipped() {
        let root = std::env::temp_dir().join(format!("gh-gog-gone-{}", uuid::Uuid::new_v4()));
        let gone = root.join("GOG Games").join("Gone RPG");
        assert!(gog_registry_game("123", &gone.to_string_lossy(), "Gone RPG").is_none());
        assert!(gog_registry_game("123", "", "Empty Path").is_none());
    }

    #[test]
    fn a_gog_registry_entry_with_a_partial_id_or_bad_path_is_skipped() {
        let root = std::env::temp_dir().join(format!("gh-gog-partial-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("GOG Games").join("Fixture RPG");
        fs::create_dir_all(&game_dir).expect("gog game dir");
        fs::write(game_dir.join("FixtureRPG.exe"), b"MZ").expect("exe");
        let quoted = format!("\"{}\"", game_dir.to_string_lossy());
        let found = gog_registry_game("", &quoted, "Fixture RPG").expect("partial gog entry");
        assert_eq!(found.game.name, "Fixture RPG");
        assert!(found.game.appid.is_none());
        let file = root.join("not-a-folder.txt");
        fs::write(&file, b"not a directory").expect("file");
        assert!(gog_registry_game("123", &file.to_string_lossy(), "Fixture RPG").is_none());
        assert!(gog_registry_game("123", "  \"\"  ", "Fixture RPG").is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_ubisoft_install_registry_entry_produces_the_game_title() {
        let root = std::env::temp_dir().join(format!("gh-ubi-install-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("Games").join("Fixture Creed");
        fs::create_dir_all(&game_dir).expect("ubisoft game dir");
        fs::write(game_dir.join("FixtureCreed.exe"), b"MZ").expect("exe");
        // HKLM\...\Ubisoft\Launcher\Installs\<id> value "InstallDir".
        let found = registry_store_game("Ubisoft", "1234", &game_dir.to_string_lossy())
            .expect("ubisoft install entry");
        assert_eq!(found.game.name, "Fixture Creed");
        assert_eq!(found.game.store, "Ubisoft");
        assert_eq!(found.game.source, "Ubisoft");
        assert_eq!(
            normalize_dir(&found.game.install_dir),
            normalize_dir(&display_path(&game_dir))
        );
        // Missing folder: skipped.
        let gone = root.join("Games").join("Gone Creed");
        assert!(registry_store_game("Ubisoft", "1235", &gone.to_string_lossy()).is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_ubisoft_uninstall_registry_entry_takes_the_title_from_display_name() {
        let root = std::env::temp_dir().join(format!("gh-ubi-uninstall-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("Games").join("UbisoftFixtureFolder");
        fs::create_dir_all(&game_dir).expect("ubisoft game dir");
        fs::write(game_dir.join("FixtureCreed.exe"), b"MZ").expect("exe");
        fs::write(game_dir.join("fmod.dll"), b"dll").expect("game marker");
        // Uninstall key: DisplayName is the title, InstallLocation the folder.
        let found = installed_program(
            "Fixture Creed Remastered",
            "Ubisoft",
            &game_dir.to_string_lossy(),
            "",
            "",
        )
        .expect("ubisoft uninstall entry");
        assert_eq!(found.game.name, "Fixture Creed Remastered");
        assert_eq!(found.game.source, "Installed app");
        assert_eq!(
            normalize_dir(&found.game.install_dir),
            normalize_dir(&display_path(&game_dir))
        );
        // A folder that no longer exists is skipped, and so is DisplayIcon
        // pointing into a missing folder.
        let gone = root.join("Games").join("Gone Creed");
        assert!(installed_program(
            "Fixture Creed Remastered",
            "Ubisoft",
            &gone.to_string_lossy(),
            &gone.join("icon.ico").to_string_lossy(),
            "",
        )
        .is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_ubisoft_registry_entry_with_a_partial_id_or_bad_folder_is_skipped() {
        let root = std::env::temp_dir().join(format!("gh-ubi-partial-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("Games").join("Fixture Creed");
        fs::create_dir_all(&game_dir).expect("ubisoft game dir");
        fs::write(game_dir.join("FixtureCreed.exe"), b"MZ").expect("exe");
        let found = registry_store_game("Ubisoft", "", &game_dir.to_string_lossy())
            .expect("partial ubisoft entry");
        assert_eq!(found.game.name, "Fixture Creed");
        assert_eq!(found.game.store, "Ubisoft");
        assert!(found.game.appid.is_none());
        let file = root.join("not-a-folder.txt");
        fs::write(&file, b"not a directory").expect("file");
        assert!(registry_store_game("Ubisoft", "77", &file.to_string_lossy()).is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_ea_or_origin_registry_entry_produces_the_game_title() {
        let root = std::env::temp_dir().join(format!("gh-ea-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("Games").join("Fixture EA Game");
        fs::create_dir_all(&game_dir).expect("ea game dir");
        fs::write(game_dir.join("FixtureEA.exe"), b"MZ").expect("exe");
        // HKLM\...\Origin Games\<id> and ...\EA Games\<game> value "Install Dir".
        let found = registry_store_game("EA", "Fixture EA Game", &game_dir.to_string_lossy())
            .expect("ea registry entry");
        assert_eq!(found.game.name, "Fixture EA Game");
        assert_eq!(found.game.store, "EA");
        assert_eq!(found.game.source, "EA");
        assert_eq!(
            normalize_dir(&found.game.install_dir),
            normalize_dir(&display_path(&game_dir))
        );
        let gone = root.join("Games").join("Gone EA Game");
        assert!(registry_store_game("EA", "Gone", &gone.to_string_lossy()).is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_ea_registry_entry_with_a_partial_id_or_bad_folder_is_skipped() {
        let root = std::env::temp_dir().join(format!("gh-ea-partial-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("Games").join("Fixture EA Game");
        fs::create_dir_all(&game_dir).expect("ea game dir");
        fs::write(game_dir.join("FixtureEA.exe"), b"MZ").expect("exe");
        let found =
            registry_store_game("EA", "", &game_dir.to_string_lossy()).expect("partial ea entry");
        assert_eq!(found.game.name, "Fixture EA Game");
        assert_eq!(found.game.store, "EA");
        assert!(found.game.appid.is_none());
        let file = root.join("not-a-folder.txt");
        fs::write(&file, b"not a directory").expect("file");
        assert!(registry_store_game("EA", "78", &file.to_string_lossy()).is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn registry_scan_roots_and_value_names_match_the_stores() {
        for expected in [
            (
                r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs",
                "Ubisoft",
                "InstallDir",
            ),
            (
                r"SOFTWARE\WOW6432Node\Electronic Arts\EA Games",
                "EA",
                "Install Dir",
            ),
            (r"SOFTWARE\WOW6432Node\Origin Games", "EA", "Install Dir"),
        ] {
            assert!(STORE_REGISTRY_ROOTS.contains(&expected), "{expected:?}");
        }
        assert_eq!(UNINSTALL_PATHS.len(), 3);
        assert_eq!(
            UNINSTALL_PATHS
                .iter()
                .filter(|(_, machine)| *machine)
                .count(),
            2
        );
        assert!(UNINSTALL_PATHS
            .iter()
            .any(|(path, machine)| { !*machine && path.ends_with("CurrentVersion\\Uninstall") }));
    }

    #[test]
    fn registry_string_values_skip_blanks_and_trim_quotes() {
        let values = [
            ("InstallLocation", "  \"D:\\Games\\Fallback\"  "),
            ("Install Dir", r"D:\Games\Last"),
        ];
        let picked =
            first_registry_string(&["InstallDir", "InstallLocation", "Install Dir"], |name| {
                values
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| (*value).to_string())
            });
        assert_eq!(picked, r"D:\Games\Fallback");
        assert_eq!(
            first_registry_string(&["InstallDir"], |_| Some("   ".into())),
            ""
        );
        assert_eq!(first_registry_string(&["Missing"], |_| None), "");
    }

    #[test]
    fn registry_store_game_trims_quoted_installs_and_skips_blanks() {
        let root = std::env::temp_dir().join(format!("gh-reg-quoted-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("Games").join("Quoted Game");
        fs::create_dir_all(&game_dir).expect("game dir");
        fs::write(game_dir.join("QuotedGame.exe"), b"MZ").expect("exe");
        let quoted = format!("\"{}\"", game_dir.to_string_lossy());
        let found = registry_store_game("Ubisoft", "42", &quoted).expect("quoted install");
        assert_eq!(found.game.name, "Quoted Game");
        assert_eq!(found.game.store, "Ubisoft");
        assert!(registry_store_game("Ubisoft", "42", "   ").is_none());
        let gone = root.join("Games").join("Gone Game");
        assert!(registry_store_game("EA", "43", &gone.to_string_lossy()).is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn installed_program_uses_display_icon_and_skips_non_games() {
        let root = std::env::temp_dir().join(format!("gh-reg-icon-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("Games").join("Icon Fallback");
        fs::create_dir_all(&game_dir).expect("game dir");
        let exe = game_dir.join("IconFallback.exe");
        fs::write(&exe, b"MZ").expect("exe");
        fs::write(game_dir.join("fmod.dll"), b"dll").expect("game marker");
        let icon = format!("{},0", exe.to_string_lossy());
        let found =
            installed_program("Icon Fallback", "", "", &icon, "").expect("display icon fallback");
        assert_eq!(found.game.name, "Icon Fallback");
        assert_eq!(found.game.source, "Installed app");
        assert_eq!(
            normalize_dir(&found.game.install_dir),
            normalize_dir(&display_path(&game_dir))
        );
        assert!(installed_program("VLC media player", "VideoLAN", "", &icon, "").is_none());
        assert!(installed_program("", "", "", &icon, "").is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn installed_program_skips_partial_uninstall_entries() {
        let root = std::env::temp_dir().join(format!("gh-reg-partial-{}", uuid::Uuid::new_v4()));
        let empty_dir = root.join("Games").join("No Exe Game");
        fs::create_dir_all(&empty_dir).expect("empty game dir");
        fs::write(empty_dir.join("fmod.dll"), b"dll").expect("marker");
        assert!(installed_program(
            "Partial Ubi Game",
            "Ubisoft",
            &empty_dir.to_string_lossy(),
            "",
            "",
        )
        .is_none());
        let file = root.join("not-a-folder.txt");
        fs::write(&file, b"not a directory").expect("file");
        assert!(
            installed_program("Partial Ubi Game", "", &file.to_string_lossy(), "", "",).is_none()
        );
        assert!(installed_program("Partial Game", "", "   ", "   ", "").is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_steam_shortcut_pointing_at_a_game_folder_with_markers_is_found() {
        let root = std::env::temp_dir().join(format!("gh-scan-shortcut-{}", uuid::Uuid::new_v4()));
        let steam = root.join("Steam");
        let game_dir = root.join("Copied Games").join("Shortcut Quest");
        fs::create_dir_all(&game_dir).expect("game dir");
        let game_exe = game_dir.join("ShortcutQuest.exe");
        fs::write(&game_exe, vec![0u8; 4 * 1024 * 1024 + 1]).expect("game exe");
        fs::write(game_dir.join("fmod.dll"), b"dll").expect("game marker");
        // A big exe with no game marker is a tool, not a game.
        let tool_dir = root.join("Tools").join("Browser");
        fs::create_dir_all(&tool_dir).expect("tool dir");
        let tool_exe = tool_dir.join("browser.exe");
        fs::write(&tool_exe, vec![0u8; 4 * 1024 * 1024 + 1]).expect("tool exe");

        let key = |text: &str| {
            let mut bytes = text.as_bytes().to_vec();
            bytes.push(0);
            bytes
        };
        let text_field = |name: &str, value: &str| {
            let mut bytes = vec![0x01];
            bytes.extend(key(name));
            bytes.extend(key(value));
            bytes
        };
        let entry = |index: i32, appid: i32, name: &str, exe: &Path, start: &Path| {
            // Real Steam layout: 0x00, index, 0x00, then the fields.
            let mut bytes = vec![0x00];
            bytes.extend(key(&index.to_string()));
            bytes.push(0x02);
            bytes.extend(key("appid"));
            bytes.extend(appid.to_le_bytes());
            bytes.extend(text_field("AppName", name));
            bytes.extend(text_field("Exe", &format!("\"{}\"", exe.to_string_lossy())));
            bytes.extend(text_field(
                "StartDir",
                &format!("\"{}\"", start.to_string_lossy()),
            ));
            bytes.push(0x08);
            bytes
        };
        let mut vdf = vec![0x00];
        vdf.extend(key("shortcuts"));
        vdf.extend(entry(0, -99, "Shortcut Quest", &game_exe, &game_dir));
        vdf.extend(entry(1, 5, "Browser", &tool_exe, &tool_dir));
        vdf.push(0x08);
        vdf.push(0x08);
        let config_dir = steam.join("userdata").join("4242").join("config");
        fs::create_dir_all(&config_dir).expect("steam userdata");
        fs::write(config_dir.join("shortcuts.vdf"), &vdf).expect("shortcuts file");

        let found = shortcut_games_in(&steam);
        assert_eq!(found.len(), 1, "found: {found:?}");
        let game = &found[0].game;
        assert_eq!(game.name, "Shortcut Quest");
        assert_eq!(game.source, "Steam shortcut");
        assert_eq!(game.appid.as_deref(), Some("shortcut:-99"));
        assert_eq!(
            normalize_dir(&game.install_dir),
            normalize_dir(&display_path(
                &fs::canonicalize(&game_dir).expect("real game dir")
            ))
        );
        let exe_path = normalize_dir(&game.exe_path)
            .replace('\\', "/")
            .to_lowercase();
        assert!(
            exe_path.ends_with("shortcut quest/shortcutquest.exe"),
            "{exe_path}"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_steam_shortcut_duplicate_of_a_normal_game_is_skipped_and_a_dead_exe_is_ignored() {
        let root =
            std::env::temp_dir().join(format!("gh-scan-shortcut-dup-{}", uuid::Uuid::new_v4()));
        let steam = root.join("Steam");
        let steamapps = steam.join("steamapps");
        let normal_dir = steamapps.join("common").join("Steam Normal Game");
        fixture_marked_game(&normal_dir, "SteamNormal.exe");
        fs::create_dir_all(&steamapps).expect("steamapps");
        fs::write(
            steamapps.join("appmanifest_900001.acf"),
            "\"AppState\"\n{\n  \"appid\" \"900001\"\n  \"name\" \"Steam Normal Game\"\n  \"installdir\" \"Steam Normal Game\"\n}\n",
        )
        .expect("manifest");
        let hand_dir = root.join("Hand Games").join("Hand Added Game");
        fixture_marked_game(&hand_dir, "HandAdded.exe");
        let dead_exe = root
            .join("Gone Games")
            .join("Dead Game")
            .join("DeadGame.exe");

        // Small real-format binary shortcuts.vdf byte sample built here.
        let key = |text: &str| {
            let mut bytes = text.as_bytes().to_vec();
            bytes.push(0);
            bytes
        };
        let text_field = |name: &str, value: &str| {
            let mut bytes = vec![0x01];
            bytes.extend(key(name));
            bytes.extend(key(value));
            bytes
        };
        let entry = |index: i32, appid: i32, name: &str, exe: &Path, start: &Path| {
            let mut bytes = vec![0x00];
            bytes.extend(key(&index.to_string()));
            bytes.push(0x02);
            bytes.extend(key("appid"));
            bytes.extend(appid.to_le_bytes());
            bytes.extend(text_field("AppName", name));
            bytes.extend(text_field("Exe", &format!("\"{}\"", exe.to_string_lossy())));
            bytes.extend(text_field(
                "StartDir",
                &format!("\"{}\"", start.to_string_lossy()),
            ));
            bytes.push(0x08);
            bytes
        };
        let mut vdf = vec![0x00];
        vdf.extend(key("shortcuts"));
        vdf.extend(entry(
            0,
            -7,
            "Steam Normal Game",
            &normal_dir.join("SteamNormal.exe"),
            &normal_dir,
        ));
        vdf.extend(entry(
            1,
            -8,
            "Hand Added Game",
            &hand_dir.join("HandAdded.exe"),
            &hand_dir,
        ));
        vdf.extend(entry(2, -9, "Dead Exe Game", &dead_exe, &root));
        vdf.push(0x08);
        vdf.push(0x08);
        let config_dir = steam.join("userdata").join("4242").join("config");
        fs::create_dir_all(&config_dir).expect("steam userdata");
        fs::write(config_dir.join("shortcuts.vdf"), &vdf).expect("shortcuts file");

        let shortcuts = shortcut_games_in(&steam);
        let names: Vec<&str> = shortcuts
            .iter()
            .map(|item| item.game.name.as_str())
            .collect();
        assert_eq!(
            names,
            vec!["Steam Normal Game", "Hand Added Game"],
            "dead exe must be skipped: {shortcuts:?}"
        );
        let hand = shortcuts
            .iter()
            .find(|item| item.game.name == "Hand Added Game")
            .expect("hand added game");
        assert_eq!(hand.game.source, "Steam shortcut");
        assert_eq!(hand.game.appid.as_deref(), Some("shortcut:-8"));
        assert_eq!(
            hand.game.store,
            crate::stores::from_path(&hand.game.install_dir)
        );
        assert_eq!(
            normalize_dir(&hand.game.install_dir),
            normalize_dir(&display_path(
                &fs::canonicalize(&hand_dir).expect("real hand dir")
            ))
        );

        // The normal appmanifest scan keeps its row; the shortcut copy is a duplicate.
        let normal = crate::steam::games(Some(&steam));
        assert_eq!(normal.len(), 1, "{normal:?}");
        assert_eq!(normal[0].appid, "900001");
        let normal_exe = find_main_exe_named(&normal[0].install_dir, &normal[0].name)
            .map(|path| display_path(&path))
            .unwrap_or_default();
        let normal_game = ScannedGame {
            name: normal[0].name.clone(),
            store: normal[0].store.clone(),
            source: "Steam",
            install_dir: display_path(&normal[0].install_dir),
            exe_path: normal_exe,
            appid: Some(normal[0].appid.clone()),
            kind: ScanKind::Steam,
            running: false,
        };
        let duplicate = shortcuts
            .iter()
            .find(|item| item.game.name == "Steam Normal Game")
            .expect("shortcut copy of the normal game");
        assert!(
            duplicate.rank > 0,
            "the normal Steam game keeps priority by rank"
        );
        let dirs = vec![normalize_dir(&normal_game.install_dir)];
        let names: HashSet<String> = [crate::nongames::norm(&normal_game.name)]
            .into_iter()
            .collect();
        let exes: HashSet<String> = [normal_game.exe_path.to_lowercase()].into_iter().collect();
        assert!(
            already_listed(&duplicate.game, &dirs, &names, &exes),
            "the shortcut copy must not be listed twice"
        );
        assert!(
            !already_listed(&hand.game, &dirs, &names, &exes),
            "the hand added game is not a duplicate"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_game_under_games_steamlibrary_steamapps_common_is_found() {
        let root = std::env::temp_dir().join(format!("gh-scan-nested-{}", uuid::Uuid::new_v4()));
        let first = root
            .join("Games")
            .join("SteamLibrary")
            .join("steamapps")
            .join("common")
            .join("Some Game");
        fixture_marked_game(&first, "SomeGame.exe");
        let second = root
            .join("Library")
            .join("Games")
            .join("Steam")
            .join("steamapps")
            .join("common")
            .join("Other Game");
        fixture_marked_game(&second, "OtherGame.exe");
        let scan = disk_scan_from(std::slice::from_ref(&root));
        let mut names: Vec<&str> = scan
            .found
            .iter()
            .map(|item| item.game.name.as_str())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec!["Other Game", "Some Game"],
            "found: {:?}",
            scan.found
        );
        assert_eq!(
            scan.visited, 11,
            "each container and game folder is visited once"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn the_same_tree_is_not_scanned_twice() {
        let root = std::env::temp_dir().join(format!("gh-scan-once-{}", uuid::Uuid::new_v4()));
        let games = root.join("Games");
        let game_dir = games
            .join("SteamLibrary")
            .join("steamapps")
            .join("common")
            .join("Some Game");
        fixture_marked_game(&game_dir, "SomeGame.exe");
        let single = disk_scan_from(std::slice::from_ref(&root));
        // The same tree offered twice (a root and a folder inside it) still
        // visits each folder once and lists the game once.
        let overlap = disk_scan_from(&[root.clone(), games]);
        assert_eq!(single.visited, 5);
        assert_eq!(overlap.visited, single.visited);
        assert_eq!(overlap.found.len(), 1, "found: {:?}", overlap.found);
        assert_eq!(overlap.found[0].game.name, "Some Game");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn the_disk_scan_budget_still_stops_a_huge_tree() {
        let root = std::env::temp_dir().join(format!("gh-scan-budget-{}", uuid::Uuid::new_v4()));
        for index in 0..40 {
            fs::create_dir_all(root.join(format!("Folder {index:02}"))).expect("folder");
        }
        let limited = disk_scan_limited(std::slice::from_ref(&root), 10, Duration::from_secs(60));
        assert!(
            limited.visited <= 11 && limited.visited >= 10,
            "stopped near the budget, visited {}",
            limited.visited
        );
        // The default budget reaches all 40 folders.
        let all = disk_scan_from(std::slice::from_ref(&root));
        assert_eq!(all.visited, 40);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_system_folder_is_still_skipped_in_the_disk_scan() {
        let root = std::env::temp_dir().join(format!("gh-scan-system-{}", uuid::Uuid::new_v4()));
        fixture_marked_game(&root.join("Windows").join("Some Game"), "WinGame.exe");
        fixture_marked_game(
            &root.join("$Recycle.Bin").join("Recycled Game"),
            "RecycledGame.exe",
        );
        fixture_marked_game(
            &root.join("Program Files").join("Some Game"),
            "ProgramGame.exe",
        );
        // A top-level SteamLibrary stays skipped; the Steam reader owns it.
        fixture_marked_game(
            &root
                .join("SteamLibrary")
                .join("steamapps")
                .join("common")
                .join("Root Steam Game"),
            "RootSteam.exe",
        );
        let scan = disk_scan_from(std::slice::from_ref(&root));
        assert!(scan.found.is_empty(), "found: {:?}", scan.found);
        assert_eq!(scan.visited, 0);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_copied_game_under_a_games_subfolder_is_found_by_the_disk_scan() {
        let root = std::env::temp_dir().join(format!("gh-scan-games-sub-{}", uuid::Uuid::new_v4()));
        let game_dir = root.join("Games").join("Some Game");
        let exe_dir = game_dir.join("bin").join("win_x64");
        fs::create_dir_all(&exe_dir).expect("temp exe dir");
        fs::write(exe_dir.join("game.exe"), vec![0u8; 4 * 1024 * 1024 + 1]).expect("write exe");
        fs::write(game_dir.join("base.scs"), b"scs").expect("write scs");
        fs::write(exe_dir.join("fmod.dll"), b"dll").expect("write dll");
        let found = disk_games_from(std::slice::from_ref(&root));
        let names: Vec<&str> = found.iter().map(|item| item.game.name.as_str()).collect();
        assert_eq!(names, vec!["Some Game"], "found: {found:?}");
        let exe_path = normalize_dir(&found[0].game.exe_path).replace('\\', "/");
        assert!(exe_path.ends_with("bin/win_x64/game.exe"), "{exe_path}");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn games_three_and_four_folders_deep_are_found_but_deeper_than_the_limit_is_not() {
        let root = std::env::temp_dir().join(format!("gh-scan-depth-{}", uuid::Uuid::new_v4()));
        let level1 = root.join("Level1");
        let level2 = level1.join("Level2");
        let level3 = level2.join("Level3");
        let level4 = level3.join("Level4");
        fixture_marked_game(&level2.join("Game Three"), "GameThree.exe");
        fixture_marked_game(&level3.join("Game Four"), "GameFour.exe");
        fixture_marked_game(&level4.join("Game Too Deep"), "GameTooDeep.exe");
        let scan = disk_scan_from(std::slice::from_ref(&root));
        let mut names: Vec<&str> = scan
            .found
            .iter()
            .map(|item| item.game.name.as_str())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec!["Game Four", "Game Three"],
            "found: {:?}",
            scan.found
        );
        assert!(
            !scan
                .found
                .iter()
                .any(|item| item.game.name == "Game Too Deep"),
            "a folder below the depth limit must not be scanned"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn disk_scan_does_not_enter_skipped_or_downloads_folders() {
        let root = std::env::temp_dir().join(format!("gh-scan-skips-{}", uuid::Uuid::new_v4()));
        fixture_marked_game(&root.join("Games").join("Good Game"), "GoodGame.exe");
        for path in [
            root.join("Downloads").join("Sub").join("Deep Game"),
            root.join("node_modules").join("pkg").join("Node Game"),
            root.join("Cache").join("Cached Game"),
            root.join("saves").join("Save Game"),
            root.join("Temp").join("Temp Game"),
            root.join("Windows").join("OS Game"),
            root.join("Program Files").join("Vendor").join("Prog Game"),
        ] {
            fixture_marked_game(&path, "Skipped.exe");
        }
        let scan = disk_scan_from(std::slice::from_ref(&root));
        let names: Vec<&str> = scan
            .found
            .iter()
            .map(|item| item.game.name.as_str())
            .collect();
        assert_eq!(names, vec!["Good Game"], "found: {:?}", scan.found);
        assert_eq!(
            scan.visited, 2,
            "only the Games container and Good Game are entered"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn the_same_deep_game_found_twice_is_listed_once() {
        let root = std::env::temp_dir().join(format!("gh-scan-deep-dup-{}", uuid::Uuid::new_v4()));
        let nested = root.join("Level1").join("Level2").join("Level3");
        fixture_marked_game(&nested.join("Same Game"), "SameGame.exe");
        let scan = disk_scan_from(&[root.clone(), root.join("Level1").join("Level2")]);
        assert_eq!(scan.found.len(), 1, "found: {:?}", scan.found);
        assert_eq!(scan.found[0].game.name, "Same Game");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_dead_game_folder_is_reported_and_not_used_as_a_scan_root() {
        let root = std::env::temp_dir().join(format!("gh-scan-dead-{}", uuid::Uuid::new_v4()));
        let live = root.join("Live Game");
        fs::create_dir_all(&live).expect("temp game dir");
        fs::write(live.join("LiveGame.exe"), b"stub").expect("write exe");
        let dead = root.join("Euro Truck Simulator 2 Latest");
        let live_text = live.to_string_lossy().to_string();
        let dead_text = dead.to_string_lossy().to_string();
        let folders = vec![live_text.clone(), dead_text.clone()];
        // The dead path is reported by name, and the saved list is unchanged.
        assert_eq!(dead_game_folders(&folders), vec![dead_text.clone()]);
        let config = Config {
            game_folders: folders.clone(),
            ..Config::default()
        };
        // The live folder is scanned; the dead one is not offered as a root.
        let found = configured_folders(&config);
        assert_eq!(found.len(), 1, "found: {found:?}");
        assert_eq!(found[0].game.name, "Live Game");
        assert!(
            found
                .iter()
                .all(|item| normalize_dir(&item.game.install_dir) != normalize_dir(&dead_text)),
            "a dead folder must not be a scan root"
        );
        // A "From tracking" row never edits the saved folder list.
        let mut results = Vec::new();
        add_tracked_session_games(&mut results, &config, &[]);
        assert_eq!(config.game_folders, folders);
        let _ = fs::remove_dir_all(root);
    }
}
