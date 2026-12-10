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

impl SteamGame {
    pub fn key(&self) -> String {
        format!("steam:{}", self.appid)
    }
    pub fn prefix(&self) -> String {
        let text = self.install_dir.to_string_lossy().to_lowercase();
        format!(
            "{}{}",
            text.trim_end_matches(['\\', '/']),
            std::path::MAIN_SEPARATOR
        )
    }
}

pub fn steam_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam") {
            if let Ok(value) = key.get_value::<String, _>("SteamPath") {
                let path = PathBuf::from(value);
                if path.is_dir() {
                    return Some(path);
                }
            }
        }
    }
    #[cfg(windows)]
    let guesses: [&str; 2] = [r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"];
    #[cfg(target_os = "linux")]
    let guesses: Vec<String> = std::env::var_os("HOME")
        .map(|home| {
            let home = PathBuf::from(home);
            [
                home.join(".steam/steam"),
                home.join(".local/share/Steam"),
                home.join(".steam/root"),
            ]
            .iter()
            .map(|path| path.display().to_string())
            .collect()
        })
        .unwrap_or_default();
    #[cfg(target_os = "macos")]
    let guesses: Vec<String> = std::env::var_os("HOME")
        .map(|home| {
            let home = PathBuf::from(home);
            vec![home
                .join("Library/Application Support/Steam")
                .display()
                .to_string()]
        })
        .unwrap_or_default();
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

pub fn library_folders(root: &Path) -> Vec<PathBuf> {
    let mut folders = vec![root.to_path_buf()];
    let vdf = root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(text) = fs::read_to_string(vdf) {
        for (key, value) in flat_pairs(&text) {
            if key != "path" || value.is_empty() {
                continue;
            }
            let candidate = PathBuf::from(value);
            if candidate.is_dir() && !folders.contains(&candidate) {
                folders.push(candidate);
            }
        }
    }
    folders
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
        let is_exe = {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            #[cfg(windows)]
            let exe = name.ends_with(".exe");
            #[cfg(unix)]
            let exe = {
                use std::os::unix::fs::PermissionsExt;
                entry
                    .metadata()
                    .map(|meta| meta.permissions().mode() & 0o111 != 0)
                    .unwrap_or(false)
            };
            #[cfg(not(any(windows, unix)))]
            let exe = name.ends_with(".exe");
            exe
        };
        if is_exe && entry.file_type().map(|kind| kind.is_file()).unwrap_or(true) {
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
