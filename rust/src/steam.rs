use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::timeutil::format_iso;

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
        format!("{}{}", text.trim_end_matches(['\\', '/']), std::path::MAIN_SEPARATOR)
    }
}

#[derive(Clone, Debug)]
pub struct SteamPlaytime {
    pub appid: String,
    pub minutes: i64,
    pub last_played: String,
}

impl SteamPlaytime {
    pub fn hours(&self) -> f64 {
        self.minutes as f64 / 60.0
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
    for guess in [
        r"C:\Program Files (x86)\Steam",
        r"C:\Program Files\Steam",
    ] {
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
    let name = fields.get("name").map(|s| s.trim().to_string()).unwrap_or_default();
    let install_dir_name = fields
        .get("installdir")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let appid = fields
        .get("appid")
        .map(|s| s.trim().to_string())
        .or_else(|| path.file_stem().map(|s| {
            s.to_string_lossy().split('_').next_back().unwrap_or("").to_string()
        }))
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
        if entry
            .file_name()
            .to_string_lossy()
            .to_lowercase()
            .ends_with(".exe")
        {
            return true;
        }
        if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            dirs.push(entry.path());
        }
    }
    if depth <= 1 {
        return false;
    }
    dirs.into_iter().any(|dir| contains_executable(&dir, depth - 1))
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
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    found
}

// ------------------------------------------------------------------ playtime
#[derive(Clone, Debug)]
enum Vdf {
    Str(String),
    Map(BTreeMap<String, Vdf>),
}

#[derive(Clone, Debug)]
enum Token {
    Str(String),
    Open,
    Close,
}

fn tokenize(text: &str) -> Vec<Token> {
    let chars = text.as_bytes();
    let mut index = 0;
    let mut tokens = Vec::new();
    while index < chars.len() {
        match chars[index] {
            b'"' => {
                index += 1;
                let mut value = String::new();
                while index < chars.len() {
                    match chars[index] {
                        b'"' => {
                            index += 1;
                            break;
                        }
                        b'\\' if index + 1 < chars.len() => {
                            value.push(chars[index + 1] as char);
                            index += 2;
                        }
                        other => {
                            value.push(other as char);
                            index += 1;
                        }
                    }
                }
                tokens.push(Token::Str(value));
            }
            b'{' => {
                tokens.push(Token::Open);
                index += 1;
            }
            b'}' => {
                tokens.push(Token::Close);
                index += 1;
            }
            b'/' if index + 1 < chars.len() && chars[index + 1] == b'/' => {
                while index < chars.len() && chars[index] != b'\n' {
                    index += 1;
                }
            }
            _ => index += 1,
        }
    }
    tokens
}

fn parse_object(tokens: &[Token], index: &mut usize) -> BTreeMap<String, Vdf> {
    let mut map = BTreeMap::new();
    while *index < tokens.len() {
        match &tokens[*index] {
            Token::Close => {
                *index += 1;
                break;
            }
            Token::Str(key) => {
                let key = key.clone();
                *index += 1;
                if *index >= tokens.len() {
                    break;
                }
                match &tokens[*index] {
                    Token::Open => {
                        *index += 1;
                        map.insert(key, Vdf::Map(parse_object(tokens, index)));
                    }
                    Token::Str(value) => {
                        map.insert(key, Vdf::Str(value.clone()));
                        *index += 1;
                    }
                    Token::Close => {
                        *index += 1;
                        break;
                    }
                }
            }
            Token::Open => *index += 1,
        }
    }
    map
}

fn parse_vdf(text: &str) -> Vdf {
    let tokens = tokenize(text);
    let mut index = 0;
    Vdf::Map(parse_object(&tokens, &mut index))
}

fn find_apps(node: &Vdf, depth: usize) -> Option<BTreeMap<String, Vdf>> {
    if depth > 12 {
        return None;
    }
    let Vdf::Map(map) = node else { return None };
    for (key, value) in map {
        if key.eq_ignore_ascii_case("apps") {
            if let Vdf::Map(children) = value {
                if children.values().any(|child| matches!(child, Vdf::Map(_))) {
                    return Some(children.clone());
                }
            }
        }
        if let Some(found) = find_apps(value, depth + 1) {
            return Some(found);
        }
    }
    None
}

fn vdf_string(node: &Vdf, key: &str) -> Option<String> {
    match node {
        Vdf::Map(map) => map.get(key).and_then(|value| match value {
            Vdf::Str(text) => Some(text.clone()),
            _ => None,
        }),
        _ => None,
    }
}

pub fn localconfig_path(root: Option<&Path>) -> Option<PathBuf> {
    let root = root.map(Path::to_path_buf).or_else(steam_root)?;
    let userdata = root.join("userdata");
    let mut paths = fs::read_dir(userdata)
        .ok()?
        .flatten()
        .map(|entry| entry.path().join("config").join("localconfig.vdf"))
        .filter(|path| path.is_file())
        .collect::<Vec<_>>();
    paths.sort_by_key(|path| {
        fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs())
            .unwrap_or(0)
    });
    paths.pop()
}

pub fn read_playtime(root: Option<&Path>) -> BTreeMap<String, SteamPlaytime> {
    let Some(path) = localconfig_path(root) else {
        return BTreeMap::new();
    };
    let Ok(text) = fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let tree = parse_vdf(&text);
    let Some(apps) = find_apps(&tree, 0) else {
        return BTreeMap::new();
    };
    let mut found = BTreeMap::new();
    for (appid, node) in apps {
        if !appid.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let minutes = vdf_string(&node, "Playtime")
            .and_then(|text| text.parse::<f64>().ok())
            .unwrap_or(0.0) as i64;
        let last_played = vdf_string(&node, "LastPlayed")
            .and_then(|text| text.parse::<i64>().ok())
            .filter(|stamp| *stamp > 0)
            .and_then(|stamp| chrono::DateTime::from_timestamp(stamp, 0))
            .map(format_iso)
            .unwrap_or_default();
        if minutes <= 0 && last_played.is_empty() {
            continue;
        }
        found.insert(
            appid.clone(),
            SteamPlaytime {
                appid,
                minutes: minutes.max(0),
                last_played,
            },
        );
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_playtime() {
        let sample = r#"
"UserLocalConfigStore"
{
  "Software"
  {
    "Valve"
    {
      "Steam"
      {
        "apps"
        {
          "1245620"
          {
            "LastPlayed" "1700000000"
            "Playtime" "125"
          }
        }
      }
    }
  }
}"#;
        let tree = parse_vdf(sample);
        let apps = find_apps(&tree, 0).expect("apps block");
        let node = apps.get("1245620").expect("app");
        assert_eq!(vdf_string(node, "Playtime").as_deref(), Some("125"));
        assert_eq!(vdf_string(node, "LastPlayed").as_deref(), Some("1700000000"));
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
        assert_eq!(map.get("name").map(String::as_str), Some("Counter-Strike 2"));
        assert_eq!(map.get("appid").map(String::as_str), Some("730"));
    }
}
