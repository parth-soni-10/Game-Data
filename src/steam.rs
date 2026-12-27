use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const SKIP_APPIDS: [&str; 6] = [
    "228980", "1070560", "1391110", "1628350", "1493710", "2180100",
];
const SKIP_NAME_PREFIXES: [&str; 4] = [
    "proton",
    "steam linux runtime",
    "steamworks common redistributables",
    "steamvr",
];
const SKIP_INSTALL_DIRS: [&str; 6] = [
    "steamworks shared",
    "steam controller configs",
    "steamvr",
    "steam linux runtime",
    "steam linux runtime - soldier",
    "steam linux runtime - sniper",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SteamGame {
    pub appid: String,
    pub name: String,
    pub install_dir: PathBuf,
    pub store: String,
}

/// Normalize a path for process matching: use backslashes, lower-case and
/// remove the Windows verbatim prefix (`\\?\`) and a trailing separator.
/// The registry can give Steam paths with `/`, while process paths use `\`.
pub fn normalize_match_path(path: &str) -> String {
    let mut text = path.replace('/', "\\").to_lowercase();
    if let Some(stripped) = text.strip_prefix("\\\\?\\") {
        text = stripped.to_string();
    }
    text.trim_end_matches('\\').to_string()
}

pub fn prefix_for(install_dir: &Path) -> String {
    let base = normalize_match_path(&install_dir.to_string_lossy());
    if base.is_empty() {
        String::new()
    } else {
        format!("{base}\\")
    }
}

impl SteamGame {
    pub fn key(&self) -> String {
        format!("steam:{}", self.appid)
    }
    pub fn prefix(&self) -> String {
        prefix_for(&self.install_dir)
    }
}

/// Linux Steam roots, including Steam Deck native, Flatpak and Snap installs.
/// Kept as a pure helper so the list is tested on every platform.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn linux_steam_roots(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join(".steam/steam"),
        home.join(".local/share/Steam"),
        home.join(".steam/root"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        home.join(".var/app/com.valvesoftware.Steam/.steam/steam"),
        home.join("snap/steam/common/.local/share/Steam"),
    ]
}

pub fn steam_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY};
        use winreg::RegKey;
        // The user key first, then the machine key. These are Steam's own
        // install records, not a drive or folder chosen by this PC.
        let sources = [
            (
                HKEY_CURRENT_USER,
                "Software\\Valve\\Steam",
                "SteamPath",
                KEY_READ,
            ),
            (
                HKEY_LOCAL_MACHINE,
                "SOFTWARE\\WOW6432Node\\Valve\\Steam",
                "InstallPath",
                KEY_READ | KEY_WOW64_32KEY,
            ),
            (
                HKEY_LOCAL_MACHINE,
                "SOFTWARE\\Valve\\Steam",
                "InstallPath",
                KEY_READ,
            ),
        ];
        for (root, key_path, value, flags) in sources {
            if let Ok(key) = RegKey::predef(root).open_subkey_with_flags(key_path, flags) {
                if let Ok(value) = key.get_value::<String, _>(value) {
                    let path = PathBuf::from(value);
                    if path.is_dir() {
                        return Some(path);
                    }
                }
            }
        }
    }
    #[cfg(windows)]
    let guesses: [String; 2] = [
        std::env::var("ProgramFiles(x86)")
            .map(|base| format!("{base}\\Steam"))
            .unwrap_or_default(),
        std::env::var("ProgramFiles")
            .map(|base| format!("{base}\\Steam"))
            .unwrap_or_default(),
    ];
    #[cfg(target_os = "linux")]
    let guesses: Vec<String> = {
        let mut paths = Vec::new();
        if let Some(custom) = std::env::var_os("STEAM_ROOT") {
            paths.push(PathBuf::from(custom));
        }
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            paths.extend(linux_steam_roots(&home));
        }
        paths
            .iter()
            .map(|path| path.display().to_string())
            .collect()
    };
    #[cfg(target_os = "macos")]
    let guesses: Vec<String> = {
        let mut paths = Vec::new();
        if let Some(custom) = std::env::var_os("STEAM_ROOT") {
            paths.push(PathBuf::from(custom));
        }
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            paths.push(home.join("Library/Application Support/Steam"));
        }
        paths
            .iter()
            .map(|path| path.display().to_string())
            .collect()
    };
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    let guesses: [&str; 0] = [];
    for guess in guesses {
        let path = PathBuf::from(guess);
        if path.is_dir() {
            return Some(path);
        }
    }
    None
}

fn unescape(value: &str) -> String {
    value.replace("\\\"", "\"").replace("\\\\", "\\")
}

fn flat_pairs(text: &str) -> Vec<(String, String)> {
    let re = regex::Regex::new(r#"(?m)^\s*"((?:[^"\\]|\\.)*)"\s+"((?:[^"\\]|\\.)*)""#)
        .expect("valid regex");
    re.captures_iter(text)
        .map(|caps| (unescape(&caps[1]), unescape(&caps[2])))
        .collect()
}

/// The library paths a `libraryfolders.vdf` body names, with the Steam root
/// first. The text is read as written, so a path on another drive keeps its
/// letter even when that drive is not mounted on this PC.
fn parsed_library_folders(text: &str, root: &Path) -> Vec<PathBuf> {
    let mut folders = vec![root.to_path_buf()];
    for (key, value) in flat_pairs(text) {
        if key != "path" || value.is_empty() {
            continue;
        }
        let candidate = PathBuf::from(value);
        if !folders.contains(&candidate) {
            folders.push(candidate);
        }
    }
    folders
}

pub fn library_folders(root: &Path) -> Vec<PathBuf> {
    let vdf = root.join("steamapps").join("libraryfolders.vdf");
    let text = fs::read_to_string(vdf).unwrap_or_default();
    parsed_library_folders(&text, root)
        .into_iter()
        .filter(|path| path == root || path.is_dir())
        .collect()
}

fn read_manifest(path: &Path) -> Option<SteamGame> {
    let text = fs::read_to_string(path).ok()?;
    let fields: BTreeMap<String, String> = flat_pairs(&text).into_iter().collect();
    let name = fields
        .get("name")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let install_dir_name = fields
        .get("installdir")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let appid = fields
        .get("appid")
        .map(|s| s.trim().to_string())
        .or_else(|| {
            path.file_stem().map(|s| {
                s.to_string_lossy()
                    .split('_')
                    .next_back()
                    .unwrap_or("")
                    .to_string()
            })
        })
        .unwrap_or_default();
    if name.is_empty() || install_dir_name.is_empty() || appid.is_empty() {
        return None;
    }
    if SKIP_APPIDS.contains(&appid.as_str())
        || SKIP_NAME_PREFIXES
            .iter()
            .any(|prefix| name.to_lowercase().starts_with(prefix))
    {
        return None;
    }
    let install_dir = path.parent()?.join("common").join(install_dir_name);
    if !install_dir.is_dir() {
        return None;
    }
    Some(SteamGame {
        appid,
        name,
        install_dir,
        store: "Steam".into(),
    })
}

fn contains_executable(folder: &Path, depth: usize) -> bool {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(_) => return false,
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let name_lower = entry.file_name().to_string_lossy().to_lowercase();
        // Shared libraries can carry the executable bit on Linux/macOS. They
        // are runtime files, not the game launcher.
        if name_lower.ends_with(".so") || name_lower.contains(".so.") {
            continue;
        }
        let is_exe = {
            #[cfg(windows)]
            {
                name_lower.ends_with(".exe")
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                entry
                    .file_type()
                    .map(|kind| kind.is_file())
                    .unwrap_or(false)
                    && entry
                        .metadata()
                        .map(|meta| meta.permissions().mode() & 0o111 != 0)
                        .unwrap_or(false)
            }
            #[cfg(not(any(windows, unix)))]
            {
                name_lower.ends_with(".exe")
            }
        };
        if is_exe {
            return true;
        }
        if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            dirs.push(entry.path());
        }
    }
    if depth <= 1 {
        return false;
    }
    dirs.into_iter()
        .any(|dir| contains_executable(&dir, depth - 1))
}

fn folder_games_in(steamapps: &Path, covered: &HashSet<String>) -> Vec<SteamGame> {
    let common = steamapps.join("common");
    let mut entries = match fs::read_dir(&common) {
        Ok(entries) => entries.flatten().collect::<Vec<_>>(),
        Err(_) => return Vec::new(),
    };
    entries.sort_by_key(|entry| entry.file_name().to_string_lossy().to_lowercase());
    let mut found = Vec::new();
    for entry in entries {
        if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if covered.contains(&name.to_lowercase())
            || SKIP_INSTALL_DIRS
                .iter()
                .any(|item| item.eq_ignore_ascii_case(&name))
        {
            continue;
        }
        if !contains_executable(&entry.path(), 5) {
            continue;
        }
        found.push(SteamGame {
            appid: format!("dir:{name}"),
            name,
            install_dir: entry.path(),
            store: "Steam".into(),
        });
    }
    found
}

pub fn folder_games(folders: &[String]) -> Vec<SteamGame> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for raw in folders {
        let text = raw.trim();
        if text.is_empty() {
            continue;
        }
        let path = PathBuf::from(text);
        if !path.is_dir() {
            continue;
        }
        let path = path.canonicalize().unwrap_or(path);
        let key = path.to_string_lossy().to_lowercase();
        if !seen.insert(key) {
            continue;
        }
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| path.to_string_lossy().to_string());
        let store = crate::stores::from_path(&path.to_string_lossy());
        found.push(SteamGame {
            appid: format!("dir:{name}"),
            name,
            install_dir: path,
            store,
        });
    }
    found
}

fn install_dir_key(path: &Path) -> String {
    // Windows can name the same folder in long and 8.3 short form. Resolve the
    // real path first, then normalize separators and case.
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    normalize_match_path(&resolved.to_string_lossy())
}

/// Merge folder-based games into manifest games without adding a second entry
/// for a folder a manifest already covers. The same game can be named both by
/// Steam and by a configured game folder.
pub fn merge_games(mut games: Vec<SteamGame>, more: Vec<SteamGame>) -> Vec<SteamGame> {
    let mut seen: HashSet<String> = games
        .iter()
        .map(|game| install_dir_key(&game.install_dir))
        .filter(|key| !key.is_empty())
        .collect();
    for game in more {
        let key = install_dir_key(&game.install_dir);
        if !key.is_empty() && seen.insert(key) {
            games.push(game);
        }
    }
    games
}

pub fn games(root: Option<&Path>) -> Vec<SteamGame> {
    let root = match root.map(Path::to_path_buf).or_else(steam_root) {
        Some(root) => root,
        None => return Vec::new(),
    };
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for library in library_folders(&root) {
        let steamapps = library.join("steamapps");
        if !steamapps.is_dir() {
            continue;
        }
        let mut covered = HashSet::new();
        let mut manifests = fs::read_dir(&steamapps)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.file_name()
                            .map(|name| {
                                let name = name.to_string_lossy().to_lowercase();
                                name.starts_with("appmanifest_") && name.ends_with(".acf")
                            })
                            .unwrap_or(false)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        manifests.sort();
        for manifest in manifests {
            if let Some(game) = read_manifest(&manifest) {
                covered.insert(
                    game.install_dir
                        .file_name()
                        .map(|s| s.to_string_lossy().to_lowercase())
                        .unwrap_or_default(),
                );
                if seen.insert(game.appid.clone()) {
                    found.push(game);
                }
            }
        }
        for game in folder_games_in(&steamapps, &covered) {
            if seen.insert(game.appid.clone()) {
                found.push(game);
            }
        }
    }
    found.sort_by_key(|game| game.name.to_lowercase());
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_pc_steam_library_reads_its_own_folder_list_and_app_id() {
        let root = std::env::temp_dir().join(format!("gh-steam-pc2-{}", uuid::Uuid::new_v4()));
        let steam = root.join("Steam");
        let library = root.join("SteamLibrary");
        let common = library
            .join("steamapps")
            .join("common")
            .join("Fixture Quest");
        fs::create_dir_all(&common).expect("fixture folder");
        fs::write(common.join("FixtureQuest.exe"), vec![0u8; 64]).expect("fixture exe");
        fs::create_dir_all(steam.join("steamapps")).expect("steam folder");
        let library_text = library.to_string_lossy().replace('\\', "/");
        fs::write(
            steam.join("steamapps").join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n  \"1\"\n  {{\n    \"path\" \"{library_text}\"\n  }}\n}}\n"
            ),
        )
        .expect("library file");
        fs::write(
            library.join("steamapps").join("appmanifest_900001.acf"),
            "\"AppState\"\n{\n  \"appid\" \"900001\"\n  \"name\" \"Fixture Quest\"\n  \"installdir\" \"Fixture Quest\"\n}\n",
        )
        .expect("manifest");
        let games = games(Some(&steam));
        assert_eq!(games.len(), 1, "{games:?}");
        assert_eq!(games[0].name, "Fixture Quest");
        assert_eq!(games[0].appid, "900001");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_shared_family_library_folder_is_scanned_and_merged() {
        let root = std::env::temp_dir().join(format!("gh-steam-family-{}", uuid::Uuid::new_v4()));
        let steam = root.join("Steam");
        let shared = root.join("SteamFamilyLibrary");
        let family_game = shared.join("steamapps").join("common").join("Family Quest");
        fs::create_dir_all(&family_game).expect("family game folder");
        fs::write(family_game.join("FamilyQuest.exe"), vec![0u8; 64]).expect("exe");
        let loose_game = shared
            .join("steamapps")
            .join("common")
            .join("Shared Loose Game");
        fs::create_dir_all(&loose_game).expect("loose shared folder");
        let loose_exe = loose_game.join("SharedLooseGame.exe");
        fs::write(&loose_exe, vec![0u8; 64]).expect("exe");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = fs::metadata(&loose_exe).expect("meta").permissions();
            permissions.set_mode(0o755);
            fs::set_permissions(&loose_exe, permissions).expect("exec bit");
        }
        fs::create_dir_all(steam.join("steamapps")).expect("steam folder");
        let library_text = shared.to_string_lossy().replace('\\', "/");
        fs::write(
            steam.join("steamapps").join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n  \"1\"\n  {{\n    \"path\" \"{library_text}\"\n    \"label\" \"Shared family\"\n  }}\n  \"2\"\n  {{\n    \"path\" \"{library_text}\"\n  }}\n}}\n"
            ),
        )
        .expect("library file");
        fs::write(
            shared.join("steamapps").join("appmanifest_900002.acf"),
            "\"AppState\"\n{\n  \"appid\" \"900002\"\n  \"name\" \"Family Quest\"\n  \"installdir\" \"Family Quest\"\n}\n",
        )
        .expect("manifest");
        let games = games(Some(&steam));
        let names: Vec<&str> = games.iter().map(|game| game.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["Family Quest", "Shared Loose Game"],
            "{games:?}"
        );
        assert_eq!(games[0].appid, "900002");
        assert_eq!(games[0].store, "Steam");
        assert_eq!(games[1].appid, "dir:Shared Loose Game");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn linux_steam_roots_cover_deck_flatpak_and_native() {
        let home = Path::new("/home/deck");
        let roots = linux_steam_roots(home);
        for expected in [
            home.join(".steam/steam"),
            home.join(".local/share/Steam"),
            home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
            home.join("snap/steam/common/.local/share/Steam"),
        ] {
            assert!(
                roots.contains(&expected),
                "missing {expected:?} in {roots:?}"
            );
        }
    }

    #[test]
    fn a_windows_steam_prefix_matches_the_process_path() {
        let game = SteamGame {
            appid: "730".into(),
            name: "Counter-Strike 2".into(),
            install_dir: PathBuf::from(
                "c:/program files (x86)/steam/steamapps/common/Counter-Strike Global Offensive",
            ),
            store: "Steam".into(),
        };
        let exe = r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe";
        assert!(
            normalize_match_path(exe).starts_with(&game.prefix()),
            "prefix {} must match {exe}",
            game.prefix()
        );
        let verbatim = format!(r"\\?\{exe}");
        assert!(
            normalize_match_path(&verbatim).starts_with(&game.prefix()),
            "verbatim path {verbatim} must match {}",
            game.prefix()
        );
        let linux = SteamGame {
            appid: "dir:Fixture Quest".into(),
            name: "Fixture Quest".into(),
            install_dir: PathBuf::from("/tmp/SteamLibrary/steamapps/common/Fixture Quest"),
            store: "Steam".into(),
        };
        assert!(
            normalize_match_path(
                "/tmp/SteamLibrary/steamapps/common/Fixture Quest/FixtureQuest.exe"
            )
            .starts_with(&linux.prefix()),
            "linux prefix {} must match",
            linux.prefix()
        );
    }

    #[test]
    fn a_manifest_game_and_its_configured_folder_are_one_entry() {
        let root = std::env::temp_dir().join(format!("gh-steam-merge-{}", uuid::Uuid::new_v4()));
        let steam = root.join("Steam");
        let steamapps = steam.join("steamapps");
        let common = steamapps
            .join("common")
            .join("Counter-Strike Global Offensive");
        std::fs::create_dir_all(&common).expect("game folder");
        std::fs::write(common.join("cs2.exe"), vec![0u8; 64]).expect("cs2 exe");
        std::fs::create_dir_all(&steamapps).expect("steamapps");
        std::fs::write(
            steamapps.join("appmanifest_730.acf"),
            "\"AppState\"\n{\n  \"appid\" \"730\"\n  \"name\" \"Counter-Strike 2\"\n  \"installdir\" \"Counter-Strike Global Offensive\"\n}\n",
        )
        .expect("manifest");
        let manifest = games(Some(&steam));
        assert_eq!(manifest.len(), 1, "{manifest:?}");
        assert_eq!(manifest[0].key(), "steam:730");
        let extra = root.join("Another Game");
        std::fs::create_dir_all(&extra).expect("extra game folder");
        let folders = vec![
            common.to_string_lossy().to_string(),
            extra.to_string_lossy().to_string(),
        ];
        let merged = merge_games(manifest, folder_games(&folders));
        assert_eq!(merged.len(), 2, "{merged:?}");
        assert!(merged.iter().any(|game| game.key() == "steam:730"));
        assert!(merged.iter().any(|game| game.name == "Another Game"));
        assert!(
            !merged
                .iter()
                .any(|game| game.key().starts_with("steam:dir:Counter-Strike")),
            "the configured CS2 folder must not duplicate the Steam entry"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_library_on_another_drive_keeps_its_letter() {
        let text = "\"libraryfolders\"\n{\n  \"0\"\n  {\n    \"path\" \"D:\\\\Steam\"\n  }\n  \"1\"\n  {\n    \"path\" \"E:\\\\SteamLibrary\"\n  }\n}\n";
        let folders = parsed_library_folders(text, Path::new(r"D:\Steam"));
        assert!(
            folders
                .iter()
                .any(|path| path == Path::new(r"E:\SteamLibrary")),
            "{folders:?}"
        );
        assert!(
            folders.iter().any(|path| path == Path::new(r"D:\Steam")),
            "the Steam root is always first"
        );
    }

    #[test]
    fn reads_flat_manifest_pairs() {
        let pairs = flat_pairs(
            r#"
            "appid" "730"
            "name" "Counter-Strike 2"
            "installdir" "Counter-Strike Global Offensive"
        "#,
        );
        let map: BTreeMap<_, _> = pairs.into_iter().collect();
        assert_eq!(
            map.get("name").map(String::as_str),
            Some("Counter-Strike 2")
        );
        assert_eq!(map.get("appid").map(String::as_str), Some("730"));
    }
}
