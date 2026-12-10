use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::gamedetect::AutoGame;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanKind {
    Steam,
    Folder,
    Registry,
    Running,
}

#[derive(Clone, Debug)]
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
}

pub fn normalize_dir(path: &str) -> String {
    let trimmed = path.trim();
    // Strip Windows extended-length prefixes from canonicalized paths.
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

pub fn dir_appid(install_dir: &str) -> String {
    let name = Path::new(install_dir)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    format!("dir:{name}")
}

pub fn is_tracked(
    game: &ScannedGame,
    config: &Config,
    manual: &BTreeMap<String, String>,
    detected: &[AutoGame],
) -> bool {
    if game.kind == ScanKind::Steam {
        if let Some(appid) = &game.appid {
            return !config
                .steam_ignored
                .iter()
                .any(|item| item.eq_ignore_ascii_case(appid));
        }
    }
    let dir_norm = normalize_dir(&game.install_dir);
    if !dir_norm.is_empty()
        && config
            .game_folders
            .iter()
            .any(|folder| normalize_dir(folder) == dir_norm)
    {
        let dir_id = dir_appid(&game.install_dir);
        return !config
            .steam_ignored
            .iter()
            .any(|item| item.eq_ignore_ascii_case(&dir_id));
    }
    if !game.exe_path.is_empty() {
        if let Some(base) = Path::new(&game.exe_path).file_name() {
            if manual.contains_key(&base.to_string_lossy().to_lowercase()) {
                return true;
            }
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

pub fn find_main_exe(dir: &Path) -> Option<PathBuf> {
    let folder = dir
        .file_name()
        .map(|name| alnum(&name.to_string_lossy()))
        .unwrap_or_default();
    let mut candidates: Vec<(bool, u64, PathBuf)> = Vec::new();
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
            if !name.ends_with(".exe") && !is_executable(&entry) {
                continue;
            }
            if SKIP_EXE_PARTS.iter().any(|part| name.contains(part)) {
                continue;
            }
            let stem = alnum(
                &Path::new(&name)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy())
                    .unwrap_or_default(),
            );
            let matches =
                !folder.is_empty() && (stem == folder || folder.contains(&stem) && stem.len() >= 4);
            let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            candidates.push((matches, size, path));
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    candidates.into_iter().next().map(|(_, _, path)| path)
}

fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy().to_string();
    text.strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| text.strip_prefix(r"\\?\").map(str::to_string))
        .unwrap_or(text)
}

fn is_running(snapshot: &crate::procs::Snapshot, install_dir: &str, exe_path: &str) -> bool {
    let dir_norm = normalize_dir(install_dir);
    snapshot.entries.iter().any(|entry| {
        let exe = entry.exe.to_lowercase();
        (!exe_path.is_empty() && exe.eq_ignore_ascii_case(exe_path))
            || (!dir_norm.is_empty() && exe.starts_with(&format!("{dir_norm}\\")))
    })
}

pub fn scan_system(config: &Config) -> Vec<ScannedGame> {
    let snapshot = crate::procs::current_snapshot();
    let mut found: Vec<ScannedGame> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |game: ScannedGame, found: &mut Vec<ScannedGame>| {
        let key = if !game.install_dir.trim().is_empty() {
            normalize_dir(&game.install_dir)
        } else {
            game.exe_path.to_lowercase()
        };
        if !key.is_empty() && seen.insert(key) {
            found.push(game);
        }
    };

    for game in crate::steam::games(None) {
        let exe = find_main_exe(&game.install_dir)
            .map(|path| display_path(&path))
            .unwrap_or_default();
        let install = display_path(&game.install_dir);
        let running = is_running(&snapshot, &install, &exe);
        push(
            ScannedGame {
                name: game.name.clone(),
                store: game.store.clone(),
                source: "Steam",
                install_dir: install,
                exe_path: exe,
                appid: Some(game.appid.clone()),
                kind: ScanKind::Steam,
                running,
            },
            &mut found,
        );
    }

    for game in crate::steam::folder_games(&config.game_folders) {
        let exe = find_main_exe(&game.install_dir)
            .map(|path| display_path(&path))
            .unwrap_or_default();
        let install = display_path(&game.install_dir);
        let running = is_running(&snapshot, &install, &exe);
        push(
            ScannedGame {
                name: game.name.clone(),
                store: game.store.clone(),
                source: "Folder",
                install_dir: install,
                exe_path: exe,
                appid: Some(game.appid.clone()),
                kind: ScanKind::Folder,
                running,
            },
            &mut found,
        );
    }

    for game in registry_games() {
        let running = is_running(&snapshot, &game.install_dir, &game.exe_path);
        push(ScannedGame { running, ..game }, &mut found);
    }

    for game in root_folder_games() {
        let running = is_running(&snapshot, &game.install_dir, &game.exe_path);
        push(ScannedGame { running, ..game }, &mut found);
    }

    // Games detected running right now (universal detector).
    let mut detector = crate::gamedetect::AutoDetector::new();
    let detected = detector.games(
        &snapshot,
        &config.ignored_processes,
        &config.ignored_paths,
        config.aggressive_detection,
    );
    for game in detected {
        let install = Path::new(&game.exe_path)
            .parent()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        push(
            ScannedGame {
                name: game.name.clone(),
                store: game.store.clone(),
                source: "Running",
                install_dir: install,
                exe_path: game.exe_path.clone(),
                appid: None,
                kind: ScanKind::Running,
                running: true,
            },
            &mut found,
        );
    }

    found.sort_by(|a, b| {
        b.running
            .cmp(&a.running)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    found
}

fn default_roots() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        ["C:\\Games", "D:\\Games", "E:\\Games", "F:\\Games"]
            .iter()
            .map(PathBuf::from)
            .collect()
    }
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("HOME")
            .map(|home| vec![PathBuf::from(home).join("Games")])
            .unwrap_or_default()
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(|home| {
                vec![
                    PathBuf::from(home.clone()).join("Games"),
                    PathBuf::from(home).join("Library/Application Support/Steam"),
                ]
            })
            .unwrap_or_default()
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        Vec::new()
    }
}

fn root_folder_games() -> Vec<ScannedGame> {
    let mut found = Vec::new();
    for root in default_roots() {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            let Some(exe) = find_main_exe(&path) else {
                continue;
            };
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            found.push(ScannedGame {
                name,
                store: crate::stores::from_path(&path.to_string_lossy()),
                source: "Folder",
                install_dir: path.to_string_lossy().to_string(),
                exe_path: exe.to_string_lossy().to_string(),
                appid: None,
                kind: ScanKind::Folder,
                running: false,
            });
        }
    }
    found
}

#[cfg(windows)]
fn registry_games() -> Vec<ScannedGame> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    const PATHS: &[(&str, bool)] = &[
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
    const DENY_NAME_PARTS: &[&str] = &[
        "redistributable",
        "runtime",
        "directx",
        ".net runtime",
        "microsoft office",
        "visual c++",
        "webview",
        "easyanticheat",
        "battleye",
        "vanguard",
        "driver",
        "sdk",
        "toolkit",
    ];
    const LAUNCHERS: &[&str] = &[
        "steam",
        "epic games launcher",
        "gog galaxy",
        "xbox",
        "xbox app",
        "riot client",
        "battle.net",
        "ea app",
        "origin",
        "ubisoft connect",
        "itch",
        "rockstar games launcher",
    ];
    const GAME_PUBLISHERS: &[&str] = &[
        "valve",
        "epic games",
        "riot games",
        "blizzard",
        "ubisoft",
        "electronic arts",
        "gog",
        "xbox game studios",
        "bethesda",
        "rockstar games",
        "cd projekt",
        "bandai namco",
        "sega",
        "capcom",
        "konami",
        "square enix",
        "2k games",
        "take-two",
        "activision",
        "hoyoverse",
        "mihoyo",
    ];
    const PATH_HINTS: &[&str] = &[
        "\\steamapps\\",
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
        "\\game\\",
    ];

    fn store_for(publisher: &str, path: &str) -> String {
        let from_path = crate::stores::from_path(path);
        if from_path != "Other" {
            return from_path;
        }
        let lower = publisher.to_lowercase();
        for (needle, store) in [
            ("valve", "Steam"),
            ("steam", "Steam"),
            ("epic", "Epic"),
            ("gog", "GOG"),
            ("riot", "Riot"),
            ("blizzard", "Battle.net"),
            ("battle.net", "Battle.net"),
            ("ubisoft", "Ubisoft"),
            ("electronic arts", "EA"),
            ("xbox", "Xbox"),
        ] {
            if lower.contains(needle) {
                return store.to_string();
            }
        }
        "Other".to_string()
    }

    let mut found = Vec::new();
    for (path, machine) in PATHS {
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
            let name = name.trim().to_string();
            if name.is_empty()
                || LAUNCHERS.contains(&name.to_lowercase().as_str())
                || DENY_NAME_PARTS
                    .iter()
                    .any(|part| name.to_lowercase().contains(part))
            {
                continue;
            }
            let publisher = sub.get_value::<String, _>("Publisher").unwrap_or_default();
            let mut install = sub
                .get_value::<String, _>("InstallLocation")
                .unwrap_or_default()
                .trim()
                .trim_matches('"')
                .to_string();
            if install.is_empty() || !Path::new(&install).is_dir() {
                if let Ok(icon) = sub.get_value::<String, _>("DisplayIcon") {
                    let raw = icon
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
            }
            if install.is_empty() || !Path::new(&install).is_dir() {
                continue;
            }
            let path_norm = format!("\\{}\\", normalize_dir(&install).trim_matches('\\'));
            let publisher_lower = publisher.to_lowercase();
            let looks_like_game = PATH_HINTS.iter().any(|hint| path_norm.contains(hint))
                || GAME_PUBLISHERS
                    .iter()
                    .any(|hint| publisher_lower.contains(hint));
            if !looks_like_game {
                continue;
            }
            let Some(exe) = find_main_exe(Path::new(&install)) else {
                continue;
            };
            found.push(ScannedGame {
                name,
                store: store_for(&publisher, &install),
                source: "Registry",
                install_dir: install,
                exe_path: exe.to_string_lossy().to_string(),
                appid: None,
                kind: ScanKind::Registry,
                running: false,
            });
        }
    }
    found
}

#[cfg(not(windows))]
fn registry_games() -> Vec<ScannedGame> {
    Vec::new()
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
    fn folder_tracking_follows_game_folders() {
        let manual = BTreeMap::new();
        let mut config = Config::default();
        config.game_folders.push(r"c:\games\test game".into());
        assert!(is_tracked(
            &game(ScanKind::Folder, None),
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
    fn normalize_dir_strips_extended_prefix() {
        assert_eq!(
            normalize_dir(r"\\?\C:\Games\Fake Game\"),
            r"c:\games\fake game"
        );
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
}
