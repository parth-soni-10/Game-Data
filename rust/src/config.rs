use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub root: PathBuf,
}

impl AppPaths {
    pub fn default() -> Self {
        if let Some(root) = env::var_os("GAMEHOURS_HOME").map(PathBuf::from) {
            let _ = fs::create_dir_all(&root);
            return Self { root };
        }
        let preferred = if cfg!(debug_assertions) {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("data")
        } else {
            env::current_exe()
                .ok()
                .and_then(|path| path.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| PathBuf::from("."))
        };
        let root = if is_writable(&preferred) {
            preferred
        } else {
            appdata_dir().unwrap_or(preferred)
        };
        let _ = fs::create_dir_all(&root);
        Self { root }
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.json")
    }
    pub fn games_file(&self) -> PathBuf {
        self.root.join("games.json")
    }
    pub fn sessions_file(&self) -> PathBuf {
        self.root.join("sessions.json")
    }
    pub fn library_file(&self) -> PathBuf {
        self.root.join("library.json")
    }
    pub fn active_file(&self) -> PathBuf {
        self.root.join("active_sessions.json")
    }
    pub fn covers_dir(&self) -> PathBuf {
        self.root.join("covers")
    }
    pub fn exports_dir(&self) -> PathBuf {
        self.root.join("exports")
    }
    pub fn log_file(&self) -> PathBuf {
        self.root.join("logs").join("gamehours.log")
    }
}

fn is_writable(path: &Path) -> bool {
    if fs::create_dir_all(path).is_err() {
        return false;
    }
    let probe = path.join(".gamehours-write-test");
    match fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(probe);
            true
        }
        Err(_) => false,
    }
}

fn appdata_dir() -> Option<PathBuf> {
    if let Some(base) = env::var_os("APPDATA") {
        let path = PathBuf::from(base).join("GameHours");
        if is_writable(&path) {
            return Some(path);
        }
    }
    if let Some(base) = env::var_os("LOCALAPPDATA") {
        let path = PathBuf::from(base).join("GameHours");
        if is_writable(&path) {
            return Some(path);
        }
    }
    None
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    {
        let mut handle = fs::File::create(&tmp)?;
        handle.write_all(text.as_bytes())?;
        handle.flush()?;
        handle.sync_all()?;
    }
    fs::rename(tmp, path)
}

fn value_string(value: &Option<String>) -> String {
    value.clone().unwrap_or_default()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GithubConfig {
    pub username: String,
    pub repo: String,
    pub branch: String,
    pub path: String,
    pub library_path: String,
    pub token: String,
    pub api_url: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for GithubConfig {
    fn default() -> Self {
        Self {
            username: String::new(),
            repo: String::new(),
            branch: "main".into(),
            path: "sessions.json".into(),
            library_path: "library.json".into(),
            token: String::new(),
            api_url: "https://api.github.com".into(),
            extra: Map::new(),
        }
    }
}

impl GithubConfig {
    pub fn configured(&self) -> bool {
        !self.username.is_empty() && !self.repo.is_empty() && !self.token.is_empty()
    }
    pub fn api(&self) -> String {
        let base = if self.api_url.trim().is_empty() {
            "https://api.github.com"
        } else {
            self.api_url.trim()
        };
        base.trim_end_matches('/').to_string()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudConfig {
    pub api_url: String,
    pub token: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl CloudConfig {
    pub fn configured(&self) -> bool {
        !self.api_url.trim().is_empty() && !self.token.trim().is_empty()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub github: GithubConfig,
    pub sync_mode: String,
    pub cloud: CloudConfig,
    pub dashboard_url: String,
    pub notifications: bool,
    pub poll_seconds: u64,
    pub grace_seconds: u64,
    pub detect_all_games: bool,
    pub aggressive_detection: bool,
    pub detect_steam: bool,
    pub auto_add_games: bool,
    pub wishlist_alerts: bool,
    pub start_minimized: bool,
    pub theme_mode: String,
    pub disabled_stores: Vec<String>,
    pub ignored_processes: Vec<String>,
    pub ignored_paths: Vec<String>,
    pub game_folders: Vec<String>,
    pub steam_ignored: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            github: GithubConfig::default(),
            sync_mode: "local".into(),
            cloud: CloudConfig::default(),
            dashboard_url: String::new(),
            notifications: true,
            poll_seconds: 5,
            grace_seconds: 60,
            detect_all_games: true,
            aggressive_detection: true,
            detect_steam: true,
            auto_add_games: true,
            wishlist_alerts: true,
            start_minimized: true,
            theme_mode: "system".into(),
            disabled_stores: Vec::new(),
            ignored_processes: Vec::new(),
            ignored_paths: Vec::new(),
            game_folders: Vec::new(),
            steam_ignored: Vec::new(),
            extra: Map::new(),
        }
    }
}

impl Config {
    pub fn load(path: &Path, log: Option<&Path>) -> Self {
        if !path.exists() {
            let config = Self::default();
            let _ = config.save(path);
            return config;
        }
        match fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Self>(&text) {
                Ok(config) => config,
                Err(err) => {
                    if let Some(log) = log {
                        let _ = fs::create_dir_all(log.parent().unwrap_or(Path::new(".")));
                        let _ = fs::write(log, format!("config.json unreadable: {err}\n"));
                    }
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into()) + "\n";
        write_atomic(path, &text)
    }

    pub fn set_poll(&mut self, seconds: u64) {
        self.poll_seconds = seconds.max(1);
    }

    pub fn is_ignored_path(&self, path: &str) -> bool {
        let lower = path.replace('/', "\\").to_lowercase();
        self.ignored_paths.iter().any(|item| {
            let prefix = item.replace('/', "\\").to_lowercase();
            !prefix.is_empty() && (lower == prefix || lower.starts_with(&prefix))
        })
    }

    pub fn is_ignored_process(&self, name: &str) -> bool {
        self.ignored_processes
            .iter()
            .any(|item| item.eq_ignore_ascii_case(name))
    }

    pub fn sync_enabled(&self) -> bool {
        if self.sync_mode.eq_ignore_ascii_case("cloud") {
            self.cloud.configured()
        } else if self.sync_mode.eq_ignore_ascii_case("github") {
            self.github.configured()
        } else {
            false
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GameList {
    pub path: PathBuf,
    pub games: BTreeMap<String, String>,
}

impl GameList {
    pub fn load(path: PathBuf) -> Self {
        let games = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<BTreeMap<String, String>>(&text).ok())
            .unwrap_or_default();
        Self { path, games }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(&self.games).unwrap_or_else(|_| "{}".into()) + "\n";
        write_atomic(&self.path, &text)
    }

    pub fn items(&self) -> BTreeMap<String, String> {
        self.games.clone()
    }

    pub fn normalized(&self) -> BTreeMap<String, String> {
        self.games
            .iter()
            .map(|(process, display)| (process.to_lowercase(), display.clone()))
            .collect()
    }

    pub fn add(&mut self, process: &str, display: &str) -> Result<(), String> {
        let process = process.trim();
        if process.is_empty() {
            return Err("process name is required".into());
        }
        let display = if display.trim().is_empty() {
            Path::new(process)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| process.to_string())
        } else {
            display.trim().to_string()
        };
        if let Some(existing) = self
            .games
            .keys()
            .find(|key| key.eq_ignore_ascii_case(process))
            .cloned()
        {
            self.games.remove(&existing);
        }
        self.games.insert(process.to_string(), display);
        self.save().map_err(|err| err.to_string())
    }

    pub fn remove(&mut self, process: &str) -> bool {
        let target = self
            .games
            .keys()
            .find(|key| key.eq_ignore_ascii_case(process))
            .cloned();
        if let Some(target) = target {
            self.games.remove(&target);
            let _ = self.save();
            true
        } else {
            false
        }
    }
}

pub fn configured_github(config: &Config) -> bool {
    config.github.configured()
}

pub fn _unused(value: Option<&String>) -> String {
    value_string(&value.cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_local_first() {
        let config = Config::default();
        assert_eq!(config.sync_mode, "local");
        assert_eq!(config.theme_mode, "system");
        assert!(config.start_minimized);
        assert!(config.aggressive_detection);
        assert!(config.detect_all_games);
    }

    #[test]
    fn missing_fields_keep_defaults() {
        let config: Config = serde_json::from_str("{}").expect("config");
        assert_eq!(config.sync_mode, "local");
        assert_eq!(config.theme_mode, "system");
        assert!(config.detect_steam);
    }

    #[test]
    fn theme_and_store_choices_round_trip() {
        let mut config = Config::default();
        config.theme_mode = "light".into();
        config.disabled_stores.push("Epic".into());
        let text = serde_json::to_string(&config).expect("serialize");
        let loaded: Config = serde_json::from_str(&text).expect("deserialize");
        assert_eq!(loaded.theme_mode, "light");
        assert_eq!(loaded.disabled_stores, vec!["Epic".to_string()]);
    }
}
