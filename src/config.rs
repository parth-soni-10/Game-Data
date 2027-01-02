use std::collections::{BTreeMap, BTreeSet};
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

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub root: PathBuf,
}

impl AppPaths {
    /// Base app data folder before choosing the Windows account and shared PC
    /// profile. Every Windows account gets its own folder under this base.
    pub fn base() -> Self {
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

    /// Active data folder for the Windows account running this process, then
    /// the active shared PC profile inside that account's folder. The first
    /// account to start keeps existing single-user data at the base root, so
    /// legacy data needs no copy or move.
    pub fn default() -> Self {
        let base = Self::base();
        let user_root = crate::user_scope::scoped_root(&base.root);
        let root = crate::profiles::active_root(&user_root);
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
    /// Imported past hours, platform tags, backlog and goals. Kept apart from
    /// the tracked session ledger.
    pub fn extras_file(&self) -> PathBuf {
        self.root.join("extras.json")
    }
    pub fn active_file(&self) -> PathBuf {
        self.root.join("active_sessions.json")
    }
    /// Crash-safe automatic session journal, rewritten while sessions run.
    pub fn session_journal_file(&self) -> PathBuf {
        self.root.join("session_journal.json")
    }
    pub fn window_file(&self) -> PathBuf {
        self.root.join("window.json")
    }
    pub fn whats_new_file(&self) -> PathBuf {
        self.root.join("whats_new.json")
    }
    pub fn wrapped_notice_file(&self) -> PathBuf {
        self.root.join("wrapped_notice.json")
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

fn has_gamehours_data(path: &Path) -> bool {
    [
        "config.json",
        "sessions.db",
        "sessions.json",
        "games.json",
        "identity.json",
    ]
    .iter()
    .any(|name| path.join(name).is_file())
}

/// Pick the user data folder when the EXE folder is not writable. Keep an
/// existing data folder so the portable installer copy in
/// `%LOCALAPPDATA%\GameHours` and an MSIX install use the same real sessions
/// and config. New fallback installs keep the old APPDATA-first order.
fn appdata_dir() -> Option<PathBuf> {
    let roaming = env::var_os("APPDATA").map(|base| PathBuf::from(base).join("GameHours"));
    let local = env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("GameHours"));
    for candidate in [local.as_deref(), roaming.as_deref()].into_iter().flatten() {
        if has_gamehours_data(candidate) && is_writable(candidate) {
            return Some(candidate.to_path_buf());
        }
    }
    for candidate in [roaming.as_deref(), local.as_deref()].into_iter().flatten() {
        if is_writable(candidate) {
            return Some(candidate.to_path_buf());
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
fn protect(value: &str) -> Result<String, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    if value.trim().is_empty() || value.starts_with("dpapi:") {
        return Ok(value.to_string());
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
        return Err("Windows DPAPI could not encrypt the token".into());
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let encoded = BASE64.encode(slice);
    unsafe {
        LocalFree(output.pbData as *mut _);
    }
    Ok(format!("dpapi:{encoded}"))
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
        log::warn!("saved token could not be decoded; enter the token again");
        return String::new();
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
        log::warn!("saved token could not be decrypted on this account; enter the token again");
        return String::new();
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let text = String::from_utf8_lossy(slice).to_string();
    unsafe {
        LocalFree(output.pbData as *mut _);
    }
    text
}

#[cfg(not(windows))]
fn protect(value: &str) -> Result<String, String> {
    Ok(value.to_string())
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

/// One switch in `config.json`. The switches are stored as one list in
/// `settings`. Older config files stored each switch as its own bool key;
/// `migrate_legacy_settings` maps those keys to this enum on load.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Setting {
    Notifications,
    DetectAllGames,
    AggressiveDetection,
    DetectSteam,
    CountOnlyFocused,
    StartMinimized,
    ScanAllDisks,
    GlobalShortcut,
    LongSessionNote,
    AutoUpdate,
    ScreenshotCapture,
    AutoCleanRecycleBin,
}

impl Setting {
    const ALL: [Setting; 12] = [
        Setting::Notifications,
        Setting::DetectAllGames,
        Setting::AggressiveDetection,
        Setting::DetectSteam,
        Setting::CountOnlyFocused,
        Setting::StartMinimized,
        Setting::ScanAllDisks,
        Setting::GlobalShortcut,
        Setting::LongSessionNote,
        Setting::AutoUpdate,
        Setting::ScreenshotCapture,
        Setting::AutoCleanRecycleBin,
    ];

    /// The old bool key that held this setting. The serde name is the same.
    fn legacy_key(self) -> &'static str {
        match self {
            Setting::Notifications => "notifications",
            Setting::DetectAllGames => "detect_all_games",
            Setting::AggressiveDetection => "aggressive_detection",
            Setting::DetectSteam => "detect_steam",
            Setting::CountOnlyFocused => "count_only_focused",
            Setting::StartMinimized => "start_minimized",
            Setting::ScanAllDisks => "scan_all_disks",
            Setting::GlobalShortcut => "global_shortcut",
            Setting::LongSessionNote => "long_session_note",
            Setting::AutoUpdate => "auto_update",
            Setting::ScreenshotCapture => "screenshot_capture",
            Setting::AutoCleanRecycleBin => "auto_clean_recycle_bin",
        }
    }

    fn default_on(self) -> bool {
        !matches!(
            self,
            Setting::CountOnlyFocused
                | Setting::GlobalShortcut
                | Setting::LongSessionNote
                | Setting::ScreenshotCapture
                | Setting::AutoCleanRecycleBin
        )
    }

    fn defaults() -> BTreeSet<Setting> {
        Setting::ALL
            .into_iter()
            .filter(|setting| setting.default_on())
            .collect()
    }

    fn apply(self, settings: &mut BTreeSet<Setting>, on: bool) {
        if on {
            settings.insert(self);
        } else {
            settings.remove(&self);
        }
    }
}

/// Turn the old bool keys of a config object into the `settings` list. Keys
/// that are not there keep their default. A file that already has `settings`
/// keeps that list, and old keys are dropped from `extra`.
fn migrate_legacy_settings(value: &mut Value) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    // The AI session note drafting feature was removed. Drop its old settings
    // so they do not linger in the saved config or the unknown-field map.
    for key in [
        "note_drafts_enabled",
        "note_draft_endpoint",
        "note_draft_model",
        "note_draft_key",
    ] {
        object.remove(key);
    }
    if object.contains_key("settings") {
        for setting in Setting::ALL {
            object.remove(setting.legacy_key());
        }
        return;
    }
    let mut settings = Setting::defaults();
    for setting in Setting::ALL {
        if let Some(old) = object.remove(setting.legacy_key()) {
            let on = old.as_bool().unwrap_or(setting.default_on());
            setting.apply(&mut settings, on);
        }
    }
    let list = settings.into_iter().collect::<Vec<_>>();
    let value = serde_json::to_value(list).unwrap_or(Value::Array(Vec::new()));
    object.insert("settings".into(), value);
}

/// Read the settings list one item at a time. An unknown value from a newer
/// version is skipped and logged, so it cannot reset the whole config.
fn deserialize_settings<'de, D>(deserializer: D) -> Result<BTreeSet<Setting>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    let Value::Array(items) = value else {
        log::warn!("ignoring bad settings list in config.json; using default settings");
        return Ok(Setting::defaults());
    };
    let mut settings = BTreeSet::new();
    for item in items {
        match serde_json::from_value::<Setting>(item.clone()) {
            Ok(setting) => {
                settings.insert(setting);
            }
            Err(_) => log::warn!("ignoring unknown setting in config.json: {item}"),
        }
    }
    Ok(settings)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub github: GithubConfig,
    pub sync_mode: String,
    pub cloud: CloudConfig,
    pub sync_folder: String,
    #[serde(deserialize_with = "deserialize_settings")]
    pub settings: BTreeSet<Setting>,
    /// Configurable global pause/resume shortcut. Supported presets are listed
    /// in `hotkey::PAUSE_HOTKEY_PRESETS`; default is Ctrl+Alt+P.
    #[serde(default = "default_pause_hotkey")]
    pub pause_hotkey: String,
    pub poll_seconds: u64,
    pub grace_seconds: u64,
    pub idle_pause_seconds: u64,
    pub daily_goal_minutes: u64,
    /// Weekly playtime goal in minutes. 0 means no goal.
    pub weekly_goal_minutes: u64,
    /// Optional per-day play limit in minutes. 0 means off (default).
    pub daily_limit_minutes: u64,
    /// Per-weekday play limits in minutes, keyed mon..sun. A present key wins
    /// over `daily_limit_minutes`; 0 means no limit that weekday.
    #[serde(default)]
    pub daily_limits: BTreeMap<String, u64>,
    /// Low-memory tray mode: start hidden in the tray, skip painting while
    /// hidden and wake the hidden window far less often.
    #[serde(default)]
    pub low_memory_tray: bool,
    /// The Monday (YYYY-MM-DD) of the last week the weekly-goal notice was
    /// shown, so the quiet notice shows once per week.
    #[serde(default)]
    pub goal_notice_week: Option<String>,
    pub theme_mode: String,
    /// Show the winter palette in December. On by default; the theme leaves on
    /// New Year's Day by itself.
    #[serde(default = "default_true")]
    pub winter_theme: bool,
    /// Graph colour as #RRGGBB. Empty means the theme accent.
    pub graph_color: String,
    /// UI zoom factor (1.0 is the normal size).
    pub ui_scale: f32,
    /// High-contrast palette and stronger borders.
    #[serde(default)]
    pub high_contrast: bool,
    /// Stop drifting snow and other motion in the app.
    #[serde(default)]
    pub reduce_motion: bool,
    /// Colour-blind-safe chart palette plus pattern fills beyond colour.
    #[serde(default)]
    pub colorblind_charts: bool,
    /// Chosen UI language. Only checked catalogues are offered.
    pub language: String,
    /// Local-only mode: send nothing to the Game Hours server. New installs
    /// start with this off; an older config without the field keeps syncing.
    pub local_only: bool,
    /// True while tracking is paused until the user resumes.
    pub paused: bool,
    /// End of a timed pause, ISO time. None with paused=true means until resumed.
    pub pause_until: Option<String>,
    /// Short note on a game, keyed by normalised title.
    pub game_notes: BTreeMap<String, String>,
    /// Set after the one-time first-run tip was closed.
    pub first_run_tip_seen: bool,
    pub disabled_stores: Vec<String>,
    pub ignored_processes: Vec<String>,
    pub ignored_paths: Vec<String>,
    pub game_folders: Vec<String>,
    pub steam_ignored: Vec<String>,
    /// Titles the user hid. They stop tracking and leave the charts, but the
    /// sessions stay in the ledger and can be shown again at any time.
    pub hidden_titles: Vec<String>,
    /// Per-game private mode: never record hours or last played, keep the game
    /// out of local totals, leaderboard and uploads/sync.
    pub private_games: Vec<String>,
    /// Renamed games: normalised old title -> the name the user chose in the
    /// Library. Used by the Library scan and tracker so the name sticks.
    pub game_names: BTreeMap<String, String>,
    /// Per-app "this is not a game" rules, synced through the account key.
    pub ignored_apps: Vec<crate::apprules::AppRule>,
    /// Per-app "yes, track it" answers for unknown apps. Local only.
    pub allowed_apps: Vec<crate::apprules::AppRule>,
    /// User-edited executable names that are always tracked as games. Local
    /// only, with pause and remove controls in Settings.
    pub user_game_rules: Vec<crate::userrules::UserGameRule>,
    /// Apps deleted from the library for good. They stay out of scans and
    /// tracking; they are not shown in the Ignored apps list.
    pub removed_apps: Vec<crate::apprules::AppRule>,
    /// Tracked-app keys hidden from the Tracked apps list only. They are not
    /// ignored, removed or deleted; a new session for the app shows it again.
    pub tracked_apps_hidden: Vec<String>,
    /// 0 until the non-game history cleanup has run once.
    pub non_game_purge_version: u32,
    /// Cached account state from the web profile. The leaderboard is off by
    /// default; the account endpoint and each upload answer keep this in sync.
    pub leaderboard_username: String,
    pub leaderboard_display_name: String,
    pub leaderboard_opt_in: bool,
    /// Local-only Steam Web API key and SteamID64, used for optional real
    /// achievement lookups. Never uploaded.
    pub steam_api_key: String,
    pub steam_id: String,
    /// Always-on-top compact overlay window for windowed/borderless games.
    #[serde(default)]
    pub overlay_enabled: bool,
    /// Read documented save files for real in-game playtime, read-only.
    /// Off by default.
    #[serde(default)]
    pub save_playtime_enabled: bool,
    /// Global shortcuts chosen in Settings, such as "Ctrl+Alt+F9". Empty uses
    /// the built-in default (Ctrl+Alt+P and Ctrl+Alt+S).
    pub hotkey_pause: String,
    pub hotkey_screenshot: String,
    /// In-app keyboard shortcuts chosen in Settings, such as "Ctrl+Shift+D".
    /// Empty uses the built-in default.
    pub shortcut_home: String,
    pub shortcut_settings: String,
    pub shortcut_search: String,
    pub shortcut_library: String,
    pub shortcut_reload: String,
    pub shortcut_quit: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

pub fn default_pause_hotkey() -> String {
    "Ctrl+Alt+P".into()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            github: GithubConfig::default(),
            sync_mode: "local".into(),
            cloud: CloudConfig::default(),
            sync_folder: String::new(),
            settings: Setting::defaults(),
            pause_hotkey: default_pause_hotkey(),
            poll_seconds: 1,
            grace_seconds: 60,
            idle_pause_seconds: 300,
            daily_goal_minutes: 0,
            weekly_goal_minutes: 0,
            daily_limit_minutes: 0,
            daily_limits: BTreeMap::new(),
            low_memory_tray: false,
            goal_notice_week: None,
            theme_mode: "system".into(),
            winter_theme: true,
            graph_color: String::new(),
            ui_scale: 1.0,
            high_contrast: false,
            reduce_motion: false,
            colorblind_charts: false,
            language: "en".into(),
            local_only: false,
            paused: false,
            pause_until: None,
            game_notes: BTreeMap::new(),
            first_run_tip_seen: false,
            disabled_stores: Vec::new(),
            ignored_processes: Vec::new(),
            ignored_paths: Vec::new(),
            game_folders: Vec::new(),
            steam_ignored: Vec::new(),
            hidden_titles: Vec::new(),
            private_games: Vec::new(),
            game_names: BTreeMap::new(),
            ignored_apps: Vec::new(),
            allowed_apps: Vec::new(),
            user_game_rules: Vec::new(),
            removed_apps: Vec::new(),
            tracked_apps_hidden: Vec::new(),
            non_game_purge_version: 0,
            leaderboard_username: String::new(),
            leaderboard_display_name: String::new(),
            leaderboard_opt_in: false,
            steam_api_key: String::new(),
            steam_id: String::new(),
            overlay_enabled: false,
            save_playtime_enabled: false,
            hotkey_pause: String::new(),
            hotkey_screenshot: String::new(),
            shortcut_home: String::new(),
            shortcut_settings: String::new(),
            shortcut_search: String::new(),
            shortcut_library: String::new(),
            shortcut_reload: String::new(),
            shortcut_quit: String::new(),
            extra: Map::new(),
        }
    }
}

impl Config {
    /// A damaged config must not vanish on the next save. Keep the old file
    /// as `config.json.bak` and put a message in the window and the log.
    fn recover_corrupt(path: &Path, reason: impl std::fmt::Display) -> Self {
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "config.json".into());
        let mut backup_name = path.as_os_str().to_os_string();
        backup_name.push(".bak");
        let backup = PathBuf::from(backup_name);
        let backup_label = backup
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("{file_name}.bak"));
        let message = match fs::copy(path, &backup) {
            Ok(_) => format!(
                "{file_name} could not be read ({reason}). The old file is kept as {backup_label} and default settings are in use."
            ),
            Err(err) => format!(
                "{file_name} could not be read ({reason}). Could not keep a backup ({err}); default settings are in use."
            ),
        };
        crate::shared::report_save_error(message);
        Self::default()
    }

    pub fn load(path: &Path) -> Self {
        if !path.exists() {
            let config = Self::default();
            let _ = config.save(path);
            return config;
        }
        match fs::read_to_string(path) {
            Ok(text) => {
                let mut value: Value = match serde_json::from_str(&text) {
                    Ok(value) => value,
                    Err(err) => return Self::recover_corrupt(path, err),
                };
                migrate_legacy_settings(&mut value);
                // A config written before local-only mode existed keeps its
                // current sync behaviour. Only new installs get the default.
                if let Some(object) = value.as_object_mut() {
                    if !object.contains_key("local_only") {
                        object.insert("local_only".into(), Value::Bool(false));
                    }
                }
                match serde_json::from_value::<Self>(value) {
                    Ok(mut config) => {
                        config.github.token = unprotect(&config.github.token);
                        config.cloud.token = unprotect(&config.cloud.token);
                        config
                    }
                    Err(err) => Self::recover_corrupt(path, err),
                }
            }
            Err(err) => Self::recover_corrupt(path, err),
        }
    }

    pub fn enabled(&self, setting: Setting) -> bool {
        self.settings.contains(&setting)
    }

    pub fn set_enabled(&mut self, setting: Setting, on: bool) {
        setting.apply(&mut self.settings, on);
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        self.save_with(path, protect)
    }

    /// Encrypt both tokens before the atomic write. If encryption fails, the
    /// save returns an error and the previous file stays as it was.
    fn save_with<F>(&self, path: &Path, protect_token: F) -> std::io::Result<()>
    where
        F: Fn(&str) -> Result<String, String>,
    {
        let mut copy = self.clone();
        copy.github.token = protect_token(&self.github.token).map_err(std::io::Error::other)?;
        copy.cloud.token = protect_token(&self.cloud.token).map_err(std::io::Error::other)?;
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

    pub fn is_game_private(&self, title: &str) -> bool {
        let title = crate::nongames::norm(title);
        !title.is_empty()
            && self
                .private_games
                .iter()
                .any(|item| crate::nongames::norm(item) == title)
    }

    pub fn set_game_private(&mut self, title: &str, private: bool) {
        let title = title.trim();
        if title.is_empty() {
            return;
        }
        self.private_games
            .retain(|item| !item.eq_ignore_ascii_case(title));
        if private {
            self.private_games.push(title.to_string());
        }
    }

    pub fn is_ignored_process(&self, name: &str) -> bool {
        self.ignored_processes
            .iter()
            .any(|item| item.eq_ignore_ascii_case(name))
    }

    /// True when an active "this is not a game" rule matches this app.
    pub fn is_app_ignored(&self, name: &str, exe_path: &str, install_dir: &str) -> bool {
        crate::apprules::app_is_ignored(&self.ignored_apps, name, exe_path, install_dir)
    }

    /// True when an active user detection rule names this executable.
    pub fn is_user_game(&self, name: &str, exe_path: &str) -> bool {
        crate::userrules::is_user_game(&self.user_game_rules, name, exe_path)
    }

    /// True when a paused user rule names this executable.
    #[allow(dead_code)]
    pub fn is_user_game_rule_paused(&self, name: &str, exe_path: &str) -> bool {
        crate::userrules::rule_for_process(&self.user_game_rules, name, exe_path)
            .map(|rule| rule.paused)
            .unwrap_or(false)
    }

    /// Add one executable name to the user detection list.
    pub fn add_user_game_rule(
        &mut self,
        input: &str,
    ) -> Result<crate::userrules::UserGameRule, String> {
        crate::userrules::add_rule(&mut self.user_game_rules, input)
    }

    /// Remove one executable name from the user detection list.
    pub fn remove_user_game_rule(&mut self, exe: &str) -> bool {
        crate::userrules::remove_rule(&mut self.user_game_rules, exe)
    }

    /// Pause or resume one user detection rule.
    pub fn set_user_game_rule_paused(&mut self, exe: &str, paused: bool) -> bool {
        crate::userrules::set_paused(&mut self.user_game_rules, exe, paused)
    }

    /// True when an active rule matches a saved session.
    pub fn is_session_ignored(&self, game: &str, exe_path: &str, exe_key: &str) -> bool {
        crate::apprules::session_is_ignored(&self.ignored_apps, game, exe_path, exe_key)
    }

    /// True when the user said Yes to track this unknown app.
    pub fn is_app_allowed(&self, name: &str, exe_path: &str, install_dir: &str) -> bool {
        crate::apprules::app_is_ignored(&self.allowed_apps, name, exe_path, install_dir)
    }

    /// Remember a Yes answer so the app does not ask again for this program.
    pub fn set_app_allowed(&mut self, rule: crate::apprules::AppRule) -> crate::apprules::AppRule {
        let mut rule = rule.normalized();
        let key = rule.key();
        let existing = self
            .allowed_apps
            .iter()
            .find(|item| item.key() == key)
            .cloned();
        rule.deleted = false;
        rule.updated = crate::apprules::now_millis()
            .max(existing.as_ref().map(|item| item.updated + 1).unwrap_or(0));
        if let Some(slot) = self.allowed_apps.iter_mut().find(|item| item.key() == key) {
            *slot = rule.clone();
        } else {
            self.allowed_apps.push(rule.clone());
        }
        self.allowed_apps.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.exe.cmp(&b.exe))
                .then_with(|| a.path.cmp(&b.path))
        });
        rule
    }

    pub fn active_allowed_apps(&self) -> Vec<crate::apprules::AppRule> {
        self.allowed_apps
            .iter()
            .filter(|rule| !rule.deleted && !rule.exe.is_empty())
            .cloned()
            .collect()
    }

    pub fn is_app_removed(&self, name: &str, exe_path: &str, install_dir: &str) -> bool {
        crate::apprules::app_is_ignored(&self.removed_apps, name, exe_path, install_dir)
    }

    /// The rules shown in Settings -> Ignored apps.
    pub fn active_ignored_apps(&self) -> Vec<crate::apprules::AppRule> {
        self.ignored_apps
            .iter()
            .filter(|rule| !rule.deleted)
            .cloned()
            .collect()
    }

    /// Add, keep or undo one rule. The newer timestamp always beats the older
    /// copy, so an undo reaches every device.
    pub fn set_app_ignored(
        &mut self,
        rule: crate::apprules::AppRule,
        ignored: bool,
    ) -> crate::apprules::AppRule {
        let mut rule = rule.normalized();
        let key = rule.key();
        let existing = self
            .ignored_apps
            .iter()
            .find(|item| item.key() == key)
            .cloned();
        rule.deleted = !ignored;
        rule.updated = crate::apprules::now_millis()
            .max(existing.as_ref().map(|item| item.updated + 1).unwrap_or(0));
        if let Some(slot) = self.ignored_apps.iter_mut().find(|item| item.key() == key) {
            *slot = rule.clone();
        } else {
            self.ignored_apps.push(rule.clone());
        }
        self.ignored_apps.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.exe.cmp(&b.exe))
                .then_with(|| a.path.cmp(&b.path))
        });
        rule
    }

    /// Merge rules that came from the account into the local list. Returns
    /// true when anything changed.
    pub fn merge_ignored_apps(&mut self, remote: &[crate::apprules::AppRule]) -> bool {
        crate::apprules::merge_rules(&mut self.ignored_apps, remote)
    }

    /// Remember an app deleted from the library so a rescan does not add it
    /// back. This list is local and has no undo.
    pub fn mark_app_removed(&mut self, rule: crate::apprules::AppRule) {
        let rule = rule.normalized();
        let key = rule.key();
        if !self.removed_apps.iter().any(|item| item.key() == key) {
            self.removed_apps.push(rule);
        }
    }

    /// True when an app was removed from the Tracked apps list only.
    pub fn is_tracked_app_hidden(&self, key: &str) -> bool {
        self.tracked_apps_hidden.iter().any(|item| item == key)
    }

    /// Remove one app row from the Tracked apps list. It does not ignore,
    /// remove or delete the app or any session.
    pub fn hide_tracked_app(&mut self, key: &str) {
        if !key.is_empty() && !self.is_tracked_app_hidden(key) {
            self.tracked_apps_hidden.push(key.to_string());
        }
    }

    /// Show a hidden app row again, for example after a new session.
    pub fn unhide_tracked_app(&mut self, key: &str) {
        self.tracked_apps_hidden.retain(|item| item != key);
    }

    /// Save a Library rename under the normalised old title.
    pub fn set_game_name(&mut self, old: &str, new: &str) {
        self.game_names
            .insert(game_name_key(old), new.trim().to_string());
    }

    /// Follow saved Library renames for a title. Chains are followed so a
    /// game renamed twice still lands on the newest name.
    pub fn renamed_title(&self, name: &str) -> Option<String> {
        let mut current = name.to_string();
        for _ in 0..8 {
            let key = game_name_key(&current);
            if key.is_empty() {
                break;
            }
            let Some(next) = self.game_names.get(&key) else {
                break;
            };
            if next == &current || next.trim().is_empty() {
                break;
            }
            current = next.clone();
        }
        if current != name {
            Some(current)
        } else {
            None
        }
    }

    pub fn display_title(&self, name: &str) -> String {
        self.renamed_title(name).unwrap_or_else(|| name.to_string())
    }

    /// True while tracking is paused either until resumed or until a timed end.
    pub fn is_tracking_paused(&self, now: chrono::DateTime<chrono::Utc>) -> bool {
        if !self.paused {
            return false;
        }
        match self
            .pause_until
            .as_deref()
            .and_then(crate::timeutil::parse_iso)
        {
            Some(until) => now < until,
            None => true,
        }
    }

    /// Short note saved for a game title.
    #[allow(dead_code)]
    pub fn game_note(&self, game: &str) -> Option<String> {
        let key = game_name_key(game);
        self.game_notes
            .get(&key)
            .filter(|note| !note.trim().is_empty())
            .cloned()
    }

    /// Save or clear the short note for a game. Returns true when it changed.
    #[allow(dead_code)]
    pub fn set_game_note(&mut self, game: &str, note: &str) -> bool {
        let key = game_name_key(game);
        let trimmed = note.trim();
        let before = self.game_notes.get(&key).cloned().unwrap_or_default();
        if trimmed.is_empty() {
            self.game_notes.remove(&key);
        } else {
            self.game_notes.insert(key, trimmed.to_string());
        }
        before != trimmed
    }

    pub fn sync_enabled(&self) -> bool {
        if self.sync_mode.eq_ignore_ascii_case("cloud") {
            self.cloud.configured()
        } else if self.sync_mode.eq_ignore_ascii_case("github") {
            self.github.configured()
        } else if self.sync_mode.eq_ignore_ascii_case("folder") {
            !self.sync_folder.trim().is_empty()
        } else {
            false
        }
    }
}

fn game_name_key(name: &str) -> String {
    let key = crate::covers::normalize_title(name);
    if key.is_empty() {
        name.trim().to_lowercase()
    } else {
        key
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
        assert_eq!(config.sync_mode, "local");
        assert_eq!(config.theme_mode, "system");
        assert_eq!(config.graph_color, "");
        assert!(config.enabled(Setting::StartMinimized));
        assert!(config.enabled(Setting::AggressiveDetection));
        assert!(config.enabled(Setting::DetectAllGames));
        assert!(!config.enabled(Setting::CountOnlyFocused));
    }

    #[test]
    fn folder_sync_requires_a_path() {
        let mut config = Config {
            sync_mode: "folder".into(),
            ..Config::default()
        };
        assert!(!config.sync_enabled());
        config.sync_folder = "C:\\Users\\Example\\OneDrive\\GameHours".into();
        assert!(config.sync_enabled());
    }

    #[test]
    fn removed_ai_note_draft_settings_are_dropped_on_load() {
        let mut value = serde_json::json!({
            "sync_mode": "folder",
            "theme_mode": "light",
            "note_drafts_enabled": true,
            "note_draft_endpoint": "https://api.example.com/v1/chat/completions",
            "note_draft_model": "example-model",
            "note_draft_key": "secret-key"
        });
        migrate_legacy_settings(&mut value);
        let config: Config = serde_json::from_value(value).expect("config");
        assert_eq!(config.sync_mode, "folder");
        assert_eq!(config.theme_mode, "light");
        let saved = serde_json::to_string(&config).expect("saved config");
        for key in [
            "note_drafts_enabled",
            "note_draft_endpoint",
            "note_draft_model",
            "note_draft_key",
        ] {
            assert!(!saved.contains(key), "{key} must not be saved");
        }
        assert!(config.extra.is_empty(), "old draft fields must not linger");
    }

    #[test]
    fn missing_fields_keep_defaults() {
        let config: Config = serde_json::from_str("{}").expect("config");
        assert_eq!(config.sync_mode, "local");
        assert_eq!(config.theme_mode, "system");
        assert_eq!(config.graph_color, "");
        assert!(config.enabled(Setting::DetectSteam));
    }

    #[test]
    fn graph_colour_round_trips_through_json() {
        let config = Config {
            graph_color: "#4C5FE6".into(),
            ..Config::default()
        };
        let text = serde_json::to_string(&config).expect("json");
        let loaded: Config = serde_json::from_str(&text).expect("config");
        assert_eq!(loaded.graph_color, "#4C5FE6");
    }

    #[test]
    fn unknown_fields_are_preserved_in_extra() {
        let config: Config = serde_json::from_str(r#"{"future_option": 42}"#).expect("config");
        assert_eq!(
            config.extra.get("future_option").and_then(Value::as_i64),
            Some(42)
        );
    }

    #[test]
    fn local_only_is_off_for_new_installs_and_saved_values_are_kept() {
        assert!(!Config::default().local_only);
        let dir = std::env::temp_dir().join(format!("gh-local-only-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let fresh = dir.join("fresh.json");
        let created = Config::load(&fresh);
        assert!(
            !created.local_only,
            "a new config starts with local-only off"
        );
        let created_text = fs::read_to_string(&fresh).expect("fresh config file");
        assert!(
            created_text.contains("\"local_only\": false"),
            "a new config file saves local-only as false"
        );
        let old = dir.join("old.json");
        fs::write(&old, r#"{"theme_mode":"dark","daily_goal_minutes":60}"#).expect("old config");
        let loaded = Config::load(&old);
        assert!(
            !loaded.local_only,
            "a config from before this setting keeps its current sync"
        );
        assert_eq!(loaded.daily_goal_minutes, 60);
        let explicit_true = dir.join("explicit-true.json");
        fs::write(&explicit_true, r#"{"local_only":true}"#).expect("explicit true config");
        assert!(
            Config::load(&explicit_true).local_only,
            "an existing local-only true config stays true"
        );
        let explicit_false = dir.join("explicit-false.json");
        fs::write(&explicit_false, r#"{"local_only":false}"#).expect("explicit false config");
        assert!(
            !Config::load(&explicit_false).local_only,
            "an existing local-only false config stays false"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    #[test]
    fn token_encryption_round_trip() {
        let secret = "ghp_test_token";
        let protected = protect(secret).expect("protect");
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
    fn failed_token_encryption_keeps_the_previous_file() {
        let dir = std::env::temp_dir().join(format!("gh-config-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("config.json");
        let mut config = Config::default();
        config.github.token = "old-token".into();
        config.save(&path).expect("first save");
        let before = fs::read_to_string(&path).expect("read first file");

        config.github.token = "new-token".into();
        let err = config
            .save_with(&path, |_| Err("dpapi failed".into()))
            .expect_err("encryption failure must fail the save");
        assert!(err.to_string().contains("dpapi failed"));
        assert_eq!(fs::read_to_string(&path).expect("read kept file"), before);
        assert!(!before.contains("new-token"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn private_games_are_per_title_and_cleaned_up() {
        let mut config = Config::default();
        assert!(!config.is_game_private("Hades II"));
        config.set_game_private("Hades II", true);
        assert!(config.is_game_private(" hades  ii "));
        config.set_game_private("HADES II", true);
        assert_eq!(config.private_games.len(), 1);
        config.set_game_private("Hades II", false);
        assert!(!config.is_game_private("Hades II"));
        config.set_game_private("   ", true);
        assert!(config.private_games.is_empty());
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
    fn user_game_rules_round_trip_and_keep_their_pause_state() {
        let mut config = Config::default();
        let rule = config
            .add_user_game_rule("hollow_knight.exe")
            .expect("add user rule");
        assert_eq!(rule.name, "Hollow Knight");
        assert!(config.is_user_game(
            "hollow_knight.exe",
            r"D:\Games\Hollow Knight\hollow_knight.exe"
        ));
        assert!(config.set_user_game_rule_paused("hollow_knight.exe", true));
        assert!(!config.is_user_game("hollow_knight.exe", ""));
        assert!(config.is_user_game_rule_paused("hollow_knight.exe", ""));
        let text = serde_json::to_string(&config).expect("json");
        let loaded: Config = serde_json::from_str(&text).expect("config");
        assert_eq!(loaded.user_game_rules, config.user_game_rules);
        assert!(loaded.is_user_game_rule_paused("hollow_knight.exe", ""));
        let mut loaded = loaded;
        assert!(loaded.remove_user_game_rule("hollow_knight.exe"));
        assert!(loaded.user_game_rules.is_empty());
    }

    #[test]
    fn new_settings_have_safe_defaults() {
        let config: Config = serde_json::from_str("{}").expect("config");
        assert!(config.hidden_titles.is_empty());
        assert!(config.ignored_apps.is_empty());
        assert!(config.user_game_rules.is_empty());
        assert!(config.removed_apps.is_empty());
        assert_eq!(config.non_game_purge_version, 0);
        assert!(config.enabled(Setting::ScanAllDisks));
        assert!(!config.enabled(Setting::ScreenshotCapture));
        assert!(
            !config.enabled(Setting::AutoCleanRecycleBin),
            "auto-clean Recycle Bin must be off by default"
        );
    }

    #[test]
    fn ignored_app_rules_can_be_added_undone_and_merged() {
        let mut config = Config::default();
        let rule = crate::apprules::AppRule::new(
            "VLC media player",
            r"C:\Program Files\VideoLAN\VLC\vlc.exe",
            "",
        );
        config.set_app_ignored(rule.clone(), true);
        assert!(config.is_app_ignored(
            "VLC media player",
            r"D:\Program Files\VideoLAN\VLC\vlc.exe",
            ""
        ));
        assert_eq!(config.active_ignored_apps().len(), 1);
        config.set_app_ignored(rule.clone(), false);
        assert!(!config.is_app_ignored("VLC media player", "", ""));
        assert!(config.active_ignored_apps().is_empty());
        // An older active copy from another device does not undo the undo.
        let old = crate::apprules::AppRule {
            deleted: false,
            updated: 1,
            ..rule
        };
        assert!(!config.merge_ignored_apps(&[old]));
        assert!(config.active_ignored_apps().is_empty());
    }

    #[test]
    fn old_bool_flags_map_to_settings() {
        let mut value = serde_json::json!({
            "notifications": false,
            "detect_all_games": false,
            "aggressive_detection": false,
            "detect_steam": false,
            "count_only_focused": true,
            "start_minimized": false,
            "scan_all_disks": false,
        });
        migrate_legacy_settings(&mut value);
        let config: Config = serde_json::from_value(value).expect("config");
        for setting in Setting::ALL {
            let expected = matches!(setting, Setting::CountOnlyFocused | Setting::AutoUpdate);
            assert_eq!(config.enabled(setting), expected, "{setting:?}");
        }
    }

    #[test]
    fn an_old_config_file_keeps_every_setting() {
        let dir = std::env::temp_dir().join(format!("gh-config-old-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("config.json");
        fs::write(
            &path,
            r#"{
  "notifications": false,
  "detect_all_games": true,
  "aggressive_detection": false,
  "detect_steam": false,
  "count_only_focused": true,
  "start_minimized": false,
  "scan_all_disks": true,
  "theme_mode": "light",
  "future_option": 42
}"#,
        )
        .expect("seed old config");
        let config = Config::load(&path);
        assert_eq!(config.theme_mode, "light");
        assert!(!config.enabled(Setting::Notifications));
        assert!(config.enabled(Setting::DetectAllGames));
        assert!(!config.enabled(Setting::AggressiveDetection));
        assert!(!config.enabled(Setting::DetectSteam));
        assert!(config.enabled(Setting::CountOnlyFocused));
        assert!(!config.enabled(Setting::StartMinimized));
        assert!(config.enabled(Setting::ScanAllDisks));
        assert_eq!(
            config.extra.get("future_option").and_then(Value::as_i64),
            Some(42)
        );
        for setting in Setting::ALL {
            assert!(
                !config.extra.contains_key(setting.legacy_key()),
                "old key {} must move out of extra",
                setting.legacy_key()
            );
        }
        config.save(&path).expect("save migrated config");
        let saved = fs::read_to_string(&path).expect("read saved config");
        assert!(saved.contains("\"settings\""), "{saved}");
        assert!(!saved.contains("\"notifications\""), "{saved}");
        let loaded = Config::load(&path);
        for setting in Setting::ALL {
            assert_eq!(
                loaded.enabled(setting),
                config.enabled(setting),
                "{setting:?}"
            );
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_corrupt_config_is_kept_as_bak_and_reported() {
        let _guard = crate::shared::SAVE_ERROR_TEST_LOCK
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        let _ = crate::shared::take_save_error();
        let dir = std::env::temp_dir().join(format!("gh-config-bad-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("config.json");
        let corrupt = "{\"theme_mode\": \"light\", ";
        fs::write(&path, corrupt).expect("seed corrupt config");

        let config = Config::load(&path);
        assert_eq!(config.theme_mode, "system");
        let backup = dir.join("config.json.bak");
        assert_eq!(fs::read_to_string(&backup).expect("backup"), corrupt);
        let message = crate::shared::take_save_error().expect("the person must be told");
        assert!(message.contains("config.json"), "{message}");
        assert!(message.contains("config.json.bak"), "{message}");
        assert!(message.contains("default settings"), "{message}");

        // The next save replaces the damaged file but keeps the backup.
        config.save(&path).expect("save defaults");
        assert_eq!(fs::read_to_string(&backup).expect("backup kept"), corrupt);
        let reloaded = Config::load(&path);
        assert_eq!(reloaded.theme_mode, "system");
        assert_eq!(crate::shared::take_save_error(), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn an_unknown_setting_does_not_reset_the_rest_of_the_config() {
        let dir = std::env::temp_dir().join(format!("gh-config-unknown-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("config.json");
        fs::write(
            &path,
            r#"{
  "settings": ["detect_all_games", "future_setting", "start_minimized"],
  "theme_mode": "light",
  "future_option": 42
}"#,
        )
        .expect("seed config");
        let config = Config::load(&path);
        assert!(config.enabled(Setting::DetectAllGames));
        assert!(config.enabled(Setting::StartMinimized));
        assert!(!config.enabled(Setting::Notifications));
        assert!(!config.enabled(Setting::AggressiveDetection));
        assert_eq!(config.theme_mode, "light");
        assert_eq!(
            config.extra.get("future_option").and_then(Value::as_i64),
            Some(42)
        );
        assert!(!dir.join("config.json.bak").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn an_old_config_file_with_some_keys_keeps_defaults_for_the_rest() {
        let dir = std::env::temp_dir().join(format!("gh-config-part-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("config.json");
        fs::write(&path, r#"{"notifications": false}"#).expect("seed old config");
        let config = Config::load(&path);
        assert!(!config.enabled(Setting::Notifications));
        assert!(config.enabled(Setting::DetectAllGames));
        assert!(config.enabled(Setting::AggressiveDetection));
        assert!(config.enabled(Setting::DetectSteam));
        assert!(config.enabled(Setting::StartMinimized));
        assert!(config.enabled(Setting::ScanAllDisks));
        assert!(!config.enabled(Setting::CountOnlyFocused));
        let _ = fs::remove_dir_all(dir);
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
        let _guard = crate::shared::SAVE_ERROR_TEST_LOCK
            .lock()
            .unwrap_or_else(|err| err.into_inner());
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
    fn overlay_defaults_off_and_round_trips_without_staying_in_extra() {
        assert!(!Config::default().overlay_enabled);
        let old: Config = serde_json::from_str(r#"{"overlay_enabled": true}"#).expect("config");
        assert!(old.overlay_enabled);
        assert!(!old.extra.contains_key("overlay_enabled"));
        let text = serde_json::to_string(&Config {
            overlay_enabled: true,
            ..Config::default()
        })
        .expect("json");
        assert!(text.contains("\"overlay_enabled\":true"), "{text}");
        let loaded: Config = serde_json::from_str(&text).expect("config");
        assert!(loaded.overlay_enabled);
        assert!(loaded.extra.is_empty());
    }

    #[test]
    fn save_playtime_defaults_off_and_round_trips_without_staying_in_extra() {
        assert!(!Config::default().save_playtime_enabled);
        let old: Config =
            serde_json::from_str(r#"{"save_playtime_enabled": true}"#).expect("config");
        assert!(old.save_playtime_enabled);
        assert!(!old.extra.contains_key("save_playtime_enabled"));
        let text = serde_json::to_string(&Config {
            save_playtime_enabled: true,
            ..Config::default()
        })
        .expect("json");
        assert!(text.contains("\"save_playtime_enabled\":true"), "{text}");
        let loaded: Config = serde_json::from_str(&text).expect("config");
        assert!(loaded.save_playtime_enabled);
        assert!(loaded.extra.is_empty());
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

    #[test]
    fn daily_goal_minutes_round_trip_through_the_config_file() {
        let dir = std::env::temp_dir().join(format!("gh-goal-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("config.json");
        let mut config = Config {
            daily_goal_minutes: 95,
            ..Config::default()
        };
        config.save(&path).expect("save custom goal");
        assert_eq!(Config::load(&path).daily_goal_minutes, 95);
        config.daily_goal_minutes = 0;
        config.save(&path).expect("save goal off");
        assert_eq!(Config::load(&path).daily_goal_minutes, 0);
        let _ = fs::remove_dir_all(dir);
    }
}
