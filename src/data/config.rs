use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[cfg(windows)]
use base64::engine::general_purpose::STANDARD as BASE64;
#[cfg(windows)]
use base64::Engine;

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
    pub fn active_file(&self) -> PathBuf {
        self.root.join("active_sessions.json")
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
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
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
    #[cfg(target_os = "macos")]
    if let Some(home) = env::var_os("HOME") {
        let path = PathBuf::from(home)
            .join("Library/Application Support")
            .join("GameHours");
        if is_writable(&path) {
            return Some(path);
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(base) = env::var_os("XDG_DATA_HOME") {
            let path = PathBuf::from(base).join("GameHours");
            if is_writable(&path) {
                return Some(path);
            }
        }
        if let Some(home) = env::var_os("HOME") {
            let path = PathBuf::from(home).join(".local/share/GameHours");
            if is_writable(&path) {
                return Some(path);
            }
        }
    }
    None
}

/// A save that failed must not look like a save that worked. The reason goes
/// to the window (see `crate::shared::take_save_error`) and to the log, and the
/// caller still gets the error.
fn report_io_failure(path: &Path, result: std::io::Result<()>) -> std::io::Result<()> {
    if let Err(err) = &result {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        crate::shared::report_save_error(format!("{name} was not saved: {err}"));
    }
    result
}

/// Write JSON through a temporary file. When serialising fails, nothing is
/// written, so a good file is never replaced by `{}` or `[]`; the error is
/// reported by `report_io_failure`.
pub(crate) fn write_json<T: Serialize + ?Sized>(path: &Path, value: &T) -> std::io::Result<()> {
    let text = match serde_json::to_string_pretty(value) {
        Ok(text) => text + "\n",
        Err(err) => {
            let err = std::io::Error::new(std::io::ErrorKind::InvalidData, err);
            return report_io_failure(path, Err(err));
        }
    };
    report_io_failure(path, write_atomic(path, &text))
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

#[cfg(windows)]
fn protect(value: &str) -> String {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    if value.trim().is_empty() || value.starts_with("dpapi:") {
        return value.to_string();
    }
    let bytes = value.as_bytes();
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return value.to_string();
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let encoded = BASE64.encode(slice);
    unsafe {
        LocalFree(output.pbData as *mut _);
    }
    format!("dpapi:{encoded}")
}

#[cfg(windows)]
fn unprotect(value: &str) -> String {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let Some(encoded) = value.strip_prefix("dpapi:") else {
        return value.to_string();
    };
    let Ok(data) = BASE64.decode(encoded) else {
        return value.to_string();
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return value.to_string();
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let text = String::from_utf8_lossy(slice).to_string();
    unsafe {
        LocalFree(output.pbData as *mut _);
    }
    text
}

#[cfg(not(windows))]
fn protect(value: &str) -> String {
    value.to_string()
}

#[cfg(not(windows))]
fn unprotect(value: &str) -> String {
    value.to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GithubConfig {
    pub username: String,
    pub repo: String,
    pub branch: String,
    pub path: String,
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

/// The one list of sync modes. An unknown value is an error, not GitHub.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SyncMode {
    #[default]
    Local,
    Github,
    Cloud,
    Folder,
}

impl SyncMode {
    pub const ALL: [Self; 4] = [Self::Local, Self::Github, Self::Cloud, Self::Folder];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Github => "github",
            Self::Cloud => "cloud",
            Self::Folder => "folder",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        Self::ALL
            .into_iter()
            .find(|mode| mode.as_str().eq_ignore_ascii_case(value))
    }
}

impl std::fmt::Display for SyncMode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl Serialize for SyncMode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for SyncMode {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown sync_mode: {text}")))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub github: GithubConfig,
    pub sync_mode: SyncMode,
    pub cloud: CloudConfig,
    pub sync_folder: String,
    pub notifications: bool,
    pub poll_seconds: u64,
    pub grace_seconds: u64,
    pub detect_all_games: bool,
    pub aggressive_detection: bool,
    pub detect_steam: bool,
    pub count_only_focused: bool,
    pub idle_pause_seconds: u64,
    pub daily_goal_minutes: u64,
    pub start_minimized: bool,
    pub theme_mode: String,
    pub disabled_stores: Vec<String>,
    pub ignored_processes: Vec<String>,
    pub ignored_paths: Vec<String>,
    pub game_folders: Vec<String>,
    pub steam_ignored: Vec<String>,
    /// Titles the user hid. They stop tracking and leave the charts, but the
    /// sessions stay in the ledger and can be shown again at any time.
    pub hidden_titles: Vec<String>,
    /// 0 until the non-game history cleanup has run once.
    pub non_game_purge_version: u32,
    /// Look at every fixed disk for plain game folders, not only Known ones.
    pub scan_all_disks: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            github: GithubConfig::default(),
            sync_mode: SyncMode::Local,
            cloud: CloudConfig::default(),
            sync_folder: String::new(),
            notifications: true,
            poll_seconds: 5,
            grace_seconds: 60,
            detect_all_games: true,
            aggressive_detection: true,
            detect_steam: true,
            count_only_focused: false,
            idle_pause_seconds: 300,
            daily_goal_minutes: 0,
            start_minimized: true,
            theme_mode: "system".into(),
            disabled_stores: Vec::new(),
            ignored_processes: Vec::new(),
            ignored_paths: Vec::new(),
            game_folders: Vec::new(),
            steam_ignored: Vec::new(),
            hidden_titles: Vec::new(),
            non_game_purge_version: 0,
            scan_all_disks: true,
            extra: Map::new(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Self {
        if !path.exists() {
            let config = Self::default();
            let _ = config.save(path);
            return config;
        }
        match fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Self>(&text) {
                Ok(mut config) => {
                    config.github.token = unprotect(&config.github.token);
                    config.cloud.token = unprotect(&config.cloud.token);
                    config
                }
                Err(err) => {
                    log::error!("config.json unreadable: {err}");
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut copy = self.clone();
        copy.github.token = protect(&self.github.token);
        copy.cloud.token = protect(&self.cloud.token);
        write_json(path, &copy)
    }

    pub fn is_ignored_path(&self, path: &str) -> bool {
        let lower = path.replace('/', "\\").to_lowercase();
        self.ignored_paths.iter().any(|item| {
            let prefix = item.replace('/', "\\").to_lowercase();
            !prefix.is_empty() && (lower == prefix || lower.starts_with(&prefix))
        })
    }

    pub fn is_hidden_title(&self, title: &str) -> bool {
        let title = crate::nongames::norm(title);
        !title.is_empty()
            && self
                .hidden_titles
                .iter()
                .any(|item| crate::nongames::norm(item) == title)
    }

    pub fn set_title_hidden(&mut self, title: &str, hidden: bool) {
        let title = title.trim();
        if title.is_empty() {
            return;
        }
        self.hidden_titles
            .retain(|item| !item.eq_ignore_ascii_case(title));
        if hidden {
            self.hidden_titles.push(title.to_string());
        }
    }

    pub fn is_ignored_process(&self, name: &str) -> bool {
        self.ignored_processes
            .iter()
            .any(|item| item.eq_ignore_ascii_case(name))
    }

    pub fn sync_enabled(&self) -> bool {
        match self.sync_mode {
            SyncMode::Cloud => self.cloud.configured(),
            SyncMode::Github => self.github.configured(),
            SyncMode::Folder => !self.sync_folder.trim().is_empty(),
            SyncMode::Local => false,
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
        write_json(&self.path, &self.games)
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
        let before = self.games.clone();
        if let Some(existing) = self
            .games
            .keys()
            .find(|key| key.eq_ignore_ascii_case(process))
            .cloned()
        {
            self.games.remove(&existing);
        }
        self.games.insert(process.to_string(), display);
        if let Err(err) = self.save() {
            // Put back what was on screen and in the file before the attempt.
            self.games = before;
            return Err(err.to_string());
        }
        Ok(())
    }

    pub fn remove(&mut self, process: &str) -> bool {
        let target = self
            .games
            .keys()
            .find(|key| key.eq_ignore_ascii_case(process))
            .cloned();
        if let Some(target) = target {
            let before = self.games.clone();
            self.games.remove(&target);
            if self.save().is_err() {
                // Keep the last good list in memory when the file could not
                // be written; the window shows the reason.
                self.games = before;
                return false;
            }
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_local_first() {
        let config = Config::default();
        assert_eq!(config.sync_mode, SyncMode::Local);
        assert_eq!(config.theme_mode, "system");
        assert!(config.start_minimized);
        assert!(config.aggressive_detection);
        assert!(config.detect_all_games);
    }

    #[test]
    fn folder_sync_requires_a_path() {
        let mut config = Config {
            sync_mode: SyncMode::Folder,
            ..Config::default()
        };
        assert!(!config.sync_enabled());
        config.sync_folder = "C:\\Users\\Example\\OneDrive\\GameHours".into();
        assert!(config.sync_enabled());
    }

    #[test]
    fn an_unknown_sync_mode_fails_to_load() {
        let error = serde_json::from_str::<Config>(r#"{"sync_mode":"githbu"}"#)
            .expect_err("an unknown mode must fail");
        assert!(error.to_string().contains("unknown sync_mode"), "{error}");
        assert_eq!(SyncMode::parse("github"), Some(SyncMode::Github));
        assert_eq!(SyncMode::parse("off"), None);
    }

    #[test]
    fn missing_fields_keep_defaults() {
        let config: Config = serde_json::from_str("{}").expect("config");
        assert_eq!(config.sync_mode, SyncMode::Local);
        assert_eq!(config.theme_mode, "system");
        assert!(config.detect_steam);
    }

    #[test]
    fn unknown_fields_are_preserved_in_extra() {
        let config: Config = serde_json::from_str(r#"{"future_option": 42}"#).expect("config");
        assert_eq!(
            config.extra.get("future_option").and_then(Value::as_i64),
            Some(42)
        );
    }

    #[cfg(windows)]
    #[test]
    fn token_encryption_round_trip() {
        let secret = "ghp_test_token";
        let protected = protect(secret);
        assert!(protected.starts_with("dpapi:"));
        assert_ne!(protected, secret);
        assert_eq!(unprotect(&protected), secret);
        assert_eq!(unprotect("plain"), "plain");
    }

    #[cfg(windows)]
    #[test]
    fn saved_tokens_are_not_plaintext() {
        let dir = std::env::temp_dir().join(format!("gh-config-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("config.json");
        let mut config = Config::default();
        config.github.token = "ghp_secret".into();
        config.save(&path).expect("save");
        let raw = fs::read_to_string(&path).expect("read");
        assert!(!raw.contains("ghp_secret"));
        let loaded = Config::load(&path);
        assert_eq!(loaded.github.token, "ghp_secret");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn hidden_titles_can_be_hidden_and_restored() {
        let mut config = Config::default();
        assert!(!config.is_hidden_title("Elden Ring"));
        config.set_title_hidden("Elden Ring", true);
        assert!(config.is_hidden_title("elden  ring"));
        config.set_title_hidden("ELDEN RING", true);
        assert_eq!(config.hidden_titles.len(), 1);
        config.set_title_hidden("Elden Ring", false);
        assert!(!config.is_hidden_title("Elden Ring"));
    }

    #[test]
    fn new_settings_have_safe_defaults() {
        let config: Config = serde_json::from_str("{}").expect("config");
        assert!(config.hidden_titles.is_empty());
        assert_eq!(config.non_game_purge_version, 0);
        assert!(config.scan_all_disks);
    }

    struct NeverSerialises;

    impl Serialize for NeverSerialises {
        fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
        where
            S: serde::Serializer,
        {
            Err(<S::Error as serde::ser::Error>::custom("test"))
        }
    }

    #[test]
    fn a_serialise_error_leaves_the_good_file_alone() {
        let _guard = crate::shared::save_error_test_lock();
        let _ = crate::shared::take_save_error();
        let dir = std::env::temp_dir().join(format!("gh-json-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("games.json");
        fs::write(&path, "{\"old\":\"good\"}\n").expect("seed");
        assert!(write_json(&path, &NeverSerialises).is_err());
        assert_eq!(
            fs::read_to_string(&path).expect("read"),
            "{\"old\":\"good\"}\n",
            "a serialise error must not replace the good file"
        );
        let message = crate::shared::take_save_error().expect("the error must be shown");
        assert!(message.contains("games.json"), "{message}");
        assert!(message.contains("was not saved"), "{message}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn theme_and_store_choices_round_trip() {
        let mut config = Config {
            theme_mode: "light".into(),
            ..Config::default()
        };
        config.disabled_stores.push("Epic".into());
        let text = serde_json::to_string(&config).expect("serialize");
        let loaded: Config = serde_json::from_str(&text).expect("deserialize");
        assert_eq!(loaded.theme_mode, "light");
        assert_eq!(loaded.disabled_stores, vec!["Epic".to_string()]);
    }
}
