//! Per-app "this is not a game" rules.
//!
//! One rule is keyed by the executable file name plus a path pattern. The
//! pattern keeps the drive and user name open and turns version folders into
//! `*`, so an app update in the same place still matches. Rules are saved in
//! `config.json` and synced through the account key with the web dashboard.
//!
//! A removed rule stays as a tombstone (`deleted = true`) with a newer
//! `updated` time. That lets an undo reach every device without the other
//! device putting the old rule back.

use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

fn is_false(value: &bool) -> bool {
    !*value
}

/// One ignored app. `name` is the display title used in the Ignored apps list
/// and to hide already-saved sessions that have no executable path.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppRule {
    /// Lower-case executable file name, for example `vlc.exe`.
    pub exe: String,
    /// Lower-case path pattern with `*` wildcards.
    #[serde(alias = "pathPattern")]
    pub path: String,
    /// Display name of the app.
    pub name: String,
    /// Publisher (CompanyName) when it was known, lower case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    /// True for a removed rule (tombstone), so undo syncs to every device.
    #[serde(skip_serializing_if = "is_false")]
    pub deleted: bool,
    /// True when a user-added tracking rule is paused but kept.
    #[serde(skip_serializing_if = "is_false")]
    pub paused: bool,
    /// Milliseconds since the Unix epoch of the last change.
    pub updated: i64,
}

pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// Lower-case file name of a path, or a trimmed bare process name.
pub fn exe_name(path: &str) -> String {
    let text = path.trim().trim_matches('"');
    if text.is_empty() {
        return String::new();
    }
    let cut = text.rsplit(['\\', '/']).next().unwrap_or(text);
    cut.trim().to_lowercase()
}

/// Normalise a path for matching: backslashes, no `\\?\`, lower case, no
/// trailing separator.
pub fn normalize_path(path: &str) -> String {
    let mut text = path.trim().replace('/', "\\");
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        text = format!(r"\\{rest}");
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        text = rest.to_string();
    }
    text.trim_end_matches('\\').to_lowercase()
}

/// A folder segment that looks like a version, for example `app-1.2.3`,
/// `v2.0` or `1.0.0.9003`.
fn is_version_segment(segment: &str) -> bool {
    static VERSION: OnceLock<regex::Regex> = OnceLock::new();
    let re = VERSION
        .get_or_init(|| regex::Regex::new(r"^(?:app-)?v?\d+(?:[._-]\d+)*$").expect("valid regex"));
    re.is_match(segment)
}

/// A path pattern that matches this path on another drive or under another
/// user folder, and still matches after an app update changes a version
/// folder. `C:\Users\me\AppData\Local\Discord\app-1.0.9\Discord.exe` becomes
/// `*\users\*\appdata\local\discord\app-*\discord.exe`.
pub fn path_pattern(path: &str) -> String {
    let normalized = normalize_path(path);
    if normalized.is_empty() {
        return String::new();
    }
    let mut segments = normalized
        .split('\\')
        .map(|segment| segment.to_string())
        .collect::<Vec<_>>();
    if let Some(first) = segments.first_mut() {
        let bytes = first.as_bytes();
        if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            *first = "*".into();
        }
    }
    let mut index = 0;
    while index < segments.len() {
        if segments[index] == "users" && index + 1 < segments.len() {
            segments[index + 1] = "*".into();
            index += 1;
        } else if is_version_segment(&segments[index]) {
            segments[index] = if segments[index].starts_with("app-") {
                "app-*".into()
            } else {
                "*".into()
            };
        }
        index += 1;
    }
    segments.join("\\")
}

/// A pattern for a whole install folder: every executable below it.
pub fn dir_pattern(dir: &str) -> String {
    let pattern = path_pattern(dir);
    if pattern.is_empty() {
        String::new()
    } else if pattern.ends_with("\\*") {
        pattern
    } else {
        format!("{pattern}\\*")
    }
}

/// Case-insensitive wildcard match where `*` matches any run of characters.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern = pattern.as_bytes();
    let text = text.as_bytes();
    let mut pi = 0usize;
    let mut ti = 0usize;
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while ti < text.len() {
        if pi < pattern.len() && (pattern[pi] == b'?' || pattern[pi] == text[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < pattern.len() && pattern[pi] == b'*' {
            star = Some(pi);
            pi += 1;
            mark = ti;
        } else if let Some(star_index) = star {
            pi = star_index + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < pattern.len() && pattern[pi] == b'*' {
        pi += 1;
    }
    pi == pattern.len()
}

impl AppRule {
    /// Build a rule from a display name and the program path or install folder.
    pub fn new(name: &str, exe_path: &str, install_dir: &str) -> Self {
        let exe = exe_name(exe_path);
        let path = if !exe_path.trim().is_empty() {
            path_pattern(exe_path)
        } else if !install_dir.trim().is_empty() {
            dir_pattern(install_dir)
        } else {
            String::new()
        };
        Self {
            exe,
            path,
            name: name.trim().to_string(),
            publisher: None,
            deleted: false,
            paused: false,
            updated: now_millis(),
        }
    }

    /// Add the publisher taken from the executable's version info, if known.
    pub fn with_publisher(mut self, publisher: Option<String>) -> Self {
        self.publisher = publisher
            .map(|value| value.trim().to_lowercase())
            .filter(|value| !value.is_empty());
        self
    }

    /// Short plain label for the rule that matched an app, for the UI.
    pub fn label(&self) -> String {
        if let Some(publisher) = self.publisher.as_deref().filter(|value| !value.is_empty()) {
            return format!("publisher {publisher}");
        }
        if self.path.ends_with("\\*") && !self.path.is_empty() {
            return format!(
                "folder {}",
                self.path.trim_end_matches("\\*").trim_start_matches("*\\")
            );
        }
        if !self.exe.is_empty() {
            return self.exe.clone();
        }
        if !self.name.is_empty() {
            return format!("title {}", self.name);
        }
        "app rule".into()
    }

    /// The identity key used to merge rules from two devices.
    pub fn key(&self) -> String {
        format!(
            "{}\u{1f}{}",
            self.exe.trim().to_lowercase(),
            self.path.trim().to_lowercase()
        )
    }

    pub fn normalized(mut self) -> Self {
        self.exe = exe_name(&self.exe);
        self.path = self.path.trim().to_lowercase();
        self.name = self.name.trim().to_string();
        self.publisher = self
            .publisher
            .map(|value| value.trim().to_lowercase())
            .filter(|value| !value.is_empty());
        self
    }

    /// True when this active rule matches an app by title, executable path or
    /// install folder.
    pub fn matches_app(&self, name: &str, exe_path: &str, install_dir: &str) -> bool {
        if self.deleted {
            return false;
        }
        // A title only decides when the rule has no exe+path, or the caller
        // has no exe path (an old session stored without one). Two apps with
        // the same title in different folders stay separate.
        let title_decides =
            self.exe.is_empty() || self.path.is_empty() || exe_path.trim().is_empty();
        if title_decides && !self.name.is_empty() && !name.trim().is_empty() {
            let left = crate::nongames::norm(&self.name);
            let right = crate::nongames::norm(name);
            if !left.is_empty() && left == right {
                return true;
            }
        }
        if let Some(publisher) = self.publisher.as_deref().filter(|value| !value.is_empty()) {
            if let Some(found) = crate::gamedetect::publisher_for_exe(exe_path) {
                if found.eq_ignore_ascii_case(publisher) {
                    return true;
                }
            }
        }
        if self.exe.is_empty() {
            return false;
        }
        if !exe_path.trim().is_empty() {
            let exe = exe_name(exe_path);
            let path = normalize_path(exe_path);
            // Match by exe file name even when the app moved to another folder,
            // and by the saved path pattern as before.
            if exe == self.exe {
                return true;
            }
            if !self.path.is_empty() && wildcard_match(&self.path, &path) {
                return true;
            }
        }
        if !install_dir.trim().is_empty() && self.path.ends_with("\\*") {
            let dir = normalize_path(install_dir);
            let probe = format!("{dir}\\x");
            if wildcard_match(&self.path, &probe) {
                return true;
            }
        }
        false
    }

    /// True when this active rule matches a saved session. New sessions carry
    /// `exePath`; older sessions only have a title, which is matched by name.
    pub fn matches_session(&self, game: &str, exe_path: &str, exe_key: &str) -> bool {
        if self.matches_app(game, exe_path, "") {
            return true;
        }
        if !self.exe.is_empty() && !exe_key.trim().is_empty() && exe_name(exe_key) == self.exe {
            return true;
        }
        false
    }
}

/// Build a rule for an app and keep its publisher when the exe reports one.
pub fn rule_for_app(name: &str, exe_path: &str, install_dir: &str) -> AppRule {
    AppRule::new(name, exe_path, install_dir)
        .with_publisher(crate::gamedetect::publisher_for_exe(exe_path))
}

/// Label of the first active rule that matches the app, for display.
pub fn matching_rule_label(
    rules: &[AppRule],
    name: &str,
    exe_path: &str,
    install_dir: &str,
) -> Option<String> {
    rules
        .iter()
        .find(|rule| rule.matches_app(name, exe_path, install_dir))
        .map(AppRule::label)
}

/// True when any active rule matches the app.
pub fn app_is_ignored(rules: &[AppRule], name: &str, exe_path: &str, install_dir: &str) -> bool {
    rules
        .iter()
        .any(|rule| rule.matches_app(name, exe_path, install_dir))
}

/// True when any active rule matches the session.
pub fn session_is_ignored(rules: &[AppRule], game: &str, exe_path: &str, exe_key: &str) -> bool {
    rules
        .iter()
        .any(|rule| rule.matches_session(game, exe_path, exe_key))
}

/// Merge two rule lists by key. The newer `updated` value wins; when the
/// times tie, a removal wins so an undo cannot be undone by an old copy.
/// Returns true when `local` changed.
pub fn merge_rules(local: &mut Vec<AppRule>, remote: &[AppRule]) -> bool {
    let before = sorted_rules(local);
    let mut merged: BTreeMap<String, AppRule> = BTreeMap::new();
    for rule in local.iter().cloned().chain(remote.iter().cloned()) {
        let rule = rule.normalized();
        let key = rule.key();
        match merged.get(&key) {
            Some(current) => {
                let take = rule.updated > current.updated
                    || (rule.updated == current.updated && rule.deleted && !current.deleted);
                if take {
                    merged.insert(key, rule);
                }
            }
            None => {
                merged.insert(key, rule);
            }
        }
    }
    let mut next = merged.into_values().collect::<Vec<_>>();
    next.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.exe.cmp(&b.exe))
            .then_with(|| a.path.cmp(&b.path))
    });
    if next == before {
        return false;
    }
    *local = next;
    true
}

fn sorted_rules(rules: &[AppRule]) -> Vec<AppRule> {
    let mut out = rules
        .iter()
        .cloned()
        .map(AppRule::normalized)
        .collect::<Vec<_>>();
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.exe.cmp(&b.exe))
            .then_with(|| a.path.cmp(&b.path))
    });
    out
}

/// A sibling helper in the same folder that looks like part of the same app:
/// an updater, service, helper, agent, tray or crash handler.
fn sibling_looks_like_helper(stem: &str) -> bool {
    crate::nongames::helper_process(stem)
        || [
            "update", "updater", "service", "svc", "agent", "daemon", "tray", "watchdog", "crash",
            "unins", "setup", "install",
        ]
        .iter()
        .any(|word| stem.contains(word))
}

fn sibling_display_name(stem: &str) -> String {
    let spaced = stem.replace(['_', '-'], " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Files next to the chosen app in the same folder that look like its own
/// updater, service or helper. Each one becomes an ignore rule the user can
/// accept, so the same install does not ask again for its helper processes.
pub fn suggested_siblings(install_dir: &str, exe_path: &str) -> Vec<AppRule> {
    let dir = install_dir.trim();
    if dir.is_empty() {
        return Vec::new();
    }
    let chosen = exe_name(exe_path);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_lowercase();
        let is_exe = path
            .extension()
            .map(|ext| ext.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);
        if !is_exe || file_name == chosen {
            continue;
        }
        let stem = crate::nongames::stem(&file_name);
        if stem.is_empty() || !sibling_looks_like_helper(&stem) {
            continue;
        }
        let name = sibling_display_name(&stem);
        let rule = AppRule::new(&name, &path.to_string_lossy(), dir);
        if !out.iter().any(|item: &AppRule| item.key() == rule.key()) {
            out.push(rule);
        }
    }
    out.sort_by(|a, b| a.exe.cmp(&b.exe));
    out.truncate(12);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drive_and_user_folder_are_open_and_version_folders_are_wild() {
        assert_eq!(
            exe_name(r"D:\SteamLibrary\steamapps\common\A Game\Game.EXE"),
            "game.exe"
        );
        assert_eq!(
            path_pattern(r"C:\Users\Example\AppData\Local\Discord\app-1.0.9003\Discord.exe"),
            r"*\users\*\appdata\local\discord\app-*\discord.exe"
        );
        assert_eq!(
            path_pattern(r"C:\Program Files\VideoLAN\VLC\vlc.exe"),
            r"*\program files\videolan\vlc\vlc.exe"
        );
        assert!(dir_pattern(r"C:\Games\VLC").ends_with(r"\*"));
    }

    #[test]
    fn a_rule_keeps_matching_after_an_app_update_and_on_another_pc() {
        // No display name: this test checks the exe + path pattern alone.
        let rule = AppRule::new(
            "",
            r"C:\Users\Parth\AppData\Local\Discord\app-1.0.9003\Discord.exe",
            "",
        );
        assert!(rule.matches_app(
            "Discord",
            r"C:\Users\Parth\AppData\Local\Discord\app-1.0.9100\Discord.exe",
            ""
        ));
        assert!(rule.matches_app(
            "Discord",
            r"E:\Users\Other\AppData\Local\Discord\app-2.0.1\Discord.exe",
            ""
        ));
        // A different exe stays separate.
        assert!(!rule.matches_app(
            "Other",
            r"C:\Users\Parth\AppData\Local\Other\app-1.0.9003\Other.exe",
            ""
        ));
        // The same exe in another folder matches by exe file name.
        assert!(rule.matches_app(
            "Other",
            r"C:\Users\Parth\AppData\Local\Other\app-1.0.9003\Discord.exe",
            ""
        ));
        assert!(!rule.matches_app("Discordia", "", ""));
        // A display name still matches without a path.
        let named = AppRule::new("Discord", "", "");
        assert!(named.matches_app("discord", "", ""));
        assert!(!named.matches_app("Discordia", "", ""));
    }

    #[test]
    fn a_rule_with_an_exe_path_does_not_hide_the_same_title_in_another_folder() {
        let rule = AppRule::new(
            "BatteryHub",
            r"C:\Apps\BatteryHub\BatteryHub.exe",
            r"C:\Apps\BatteryHub",
        );
        assert!(rule.matches_app(
            "BatteryHub",
            r"C:\Apps\BatteryHub\BatteryHub.exe",
            r"C:\Apps\BatteryHub"
        ));
        // The same exe in another folder matches by exe name.
        assert!(rule.matches_app("BatteryHub", r"D:\Copy\BatteryHub.exe", r"D:\Copy"));
        // A different exe with the same title in another folder stays separate.
        assert!(!rule.matches_app("BatteryHub", r"D:\Copy\OtherApp.exe", r"D:\Copy"));
        // An old session without a stored exe path still hides by title.
        assert!(rule.matches_session("BatteryHub", "", ""));
    }

    #[test]
    fn a_rule_hides_a_session_by_title_even_without_a_path() {
        let rule = AppRule::new("VLC media player", "", "");
        assert!(rule.matches_session("VLC media player", "", ""));
        assert!(rule.matches_session("vlc  media   player", "", ""));
        assert!(!rule.matches_session("Elden Ring", "", ""));
    }

    #[test]
    fn merge_keeps_the_newer_change_and_lets_undo_win_a_tie() {
        let mut local = vec![AppRule {
            exe: "vlc.exe".into(),
            path: r"*\program files\videolan\vlc\vlc.exe".into(),
            name: "VLC".into(),
            publisher: None,
            deleted: false,
            updated: 100,
            paused: false,
        }];
        let removed = AppRule {
            deleted: true,
            updated: 200,
            ..local[0].clone()
        };
        assert!(merge_rules(&mut local, std::slice::from_ref(&removed)));
        assert!(local[0].deleted);
        // The older active copy cannot bring it back.
        let old = AppRule {
            deleted: false,
            updated: 100,
            ..local[0].clone()
        };
        assert!(!merge_rules(&mut local, &[old]));
        assert!(local[0].deleted);
        // A tie favours the removal.
        let tied = AppRule {
            deleted: false,
            updated: 200,
            ..local[0].clone()
        };
        assert!(!merge_rules(&mut local, &[tied]));
        assert!(local[0].deleted);
    }

    #[test]
    fn wildcard_match_handles_star_and_text() {
        assert!(wildcard_match(
            r"*\steamapps\common\*\game.exe",
            r"d:\steamlibrary\steamapps\common\my game\game.exe"
        ));
        assert!(!wildcard_match(r"*\a\b.exe", r"c:\a\c\b.exe"));
    }

    #[test]
    fn siblings_suggest_only_helper_like_exes_in_the_same_folder() {
        let dir = std::env::temp_dir().join(format!("gh-siblings-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        for file in [
            "BatteryHub.exe",
            "BatteryHubUpdater.exe",
            "BatteryHubService.exe",
            "BatteryHubHelper.exe",
            "notes.txt",
            "OtherApp.exe",
        ] {
            std::fs::write(dir.join(file), b"fixture").expect("fixture file");
        }
        let main = dir.join("BatteryHub.exe").to_string_lossy().to_string();
        let found = suggested_siblings(&dir.to_string_lossy(), &main);
        let exes: Vec<String> = found.iter().map(|rule| rule.exe.clone()).collect();
        assert_eq!(
            exes,
            vec![
                "batteryhubhelper.exe".to_string(),
                "batteryhubservice.exe".to_string(),
                "batteryhubupdater.exe".to_string()
            ]
        );
        assert_eq!(found[0].name, "Batteryhubhelper");
        assert!(!found.iter().any(|rule| rule.exe == "other app.exe"));
        assert!(!found.iter().any(|rule| rule.exe == "batteryhub.exe"));
        // An unknown folder gives no suggestions and does not fail.
        assert!(suggested_siblings("", &main).is_empty());
        assert!(suggested_siblings(
            &std::env::temp_dir()
                .join(format!("gh-missing-{}", uuid::Uuid::new_v4()))
                .to_string_lossy(),
            &main
        )
        .is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
