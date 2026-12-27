//! Software tracking page data: real classification of running apps and saved
//! rules, with the reason each app is tracked or ignored from the detection
//! rules and the account's own rules.

use std::collections::{BTreeMap, BTreeSet};

use crate::config::Config;
use crate::shared::Shared;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoftwareStatus {
    Tracked,
    Allowed,
    NotAGame,
    Hidden,
    Ignored,
    Removed,
}

impl SoftwareStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tracked => "TRACKED",
            Self::Allowed => "TRACKED (ALLOWED)",
            Self::NotAGame => "NOT A GAME",
            Self::Hidden => "HIDDEN",
            Self::Ignored => "IGNORED",
            Self::Removed => "REMOVED",
        }
    }

    pub fn is_tracked(self) -> bool {
        matches!(self, Self::Tracked | Self::Allowed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoftwareEntry {
    pub name: String,
    pub exe: String,
    pub status: SoftwareStatus,
    pub reason: String,
}

/// Classify one app from the real rules. Pure so it can be tested directly.
pub fn classify_software(
    name: &str,
    exe_path: &str,
    install_dir: &str,
    config: &Config,
    manual_games: &BTreeSet<String>,
    tracked: bool,
) -> (SoftwareStatus, String) {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return (SoftwareStatus::Ignored, "No app name.".into());
    }
    if config.is_hidden_title(trimmed) {
        return (
            SoftwareStatus::Hidden,
            "Hidden in Settings → Titles. Its sessions stay saved; new play is not tracked.".into(),
        );
    }
    if config.is_app_removed(trimmed, exe_path, install_dir) {
        return (
            SoftwareStatus::Removed,
            "Deleted from the library for good. Rescans and tracking skip it.".into(),
        );
    }
    if config.is_app_ignored(trimmed, exe_path, install_dir) {
        let rule = config
            .ignored_apps
            .iter()
            .find(|rule| !rule.deleted && rule.matches_app(trimmed, exe_path, install_dir));
        let suffix = rule
            .map(|rule| format!(" Rule: {}.", rule.label()))
            .unwrap_or_default();
        return (
            SoftwareStatus::NotAGame,
            format!("Marked “not a game” by you.{suffix}"),
        );
    }
    if let Some(reason) = crate::nongames::reason_for_install(trimmed, "", install_dir)
        .or_else(|| crate::nongames::reason_for_process(trimmed))
    {
        return (
            SoftwareStatus::Ignored,
            format!("Built-in non-game rule: {reason}."),
        );
    }
    if config.is_app_allowed(trimmed, exe_path, install_dir) {
        return (
            SoftwareStatus::Allowed,
            "You said this is a game, so it is tracked even while unknown.".into(),
        );
    }
    if manual_games.contains(&trimmed.to_lowercase()) {
        return (
            SoftwareStatus::Tracked,
            "Added as a manual game in games.json.".into(),
        );
    }
    if tracked {
        return (
            SoftwareStatus::Tracked,
            "Tracked by automatic detection (store record, game files or window).".into(),
        );
    }
    (
        SoftwareStatus::Ignored,
        "Not tracked: no game rule matched.".into(),
    )
}

impl Shared {
    /// The software list: apps seen running now plus every saved rule, with
    /// deduplication by name. Tracked items come first, then ignored ones.
    pub fn software_report(&self) -> Vec<SoftwareEntry> {
        let config = self.config();
        let manual_games: BTreeSet<String> = self
            .games
            .lock()
            .map(|games| {
                games
                    .normalized()
                    .into_values()
                    .map(|name| name.to_lowercase())
                    .collect()
            })
            .unwrap_or_default();
        let snapshot = self.snapshot();
        let tracked_names: BTreeSet<String> = snapshot
            .tracked
            .values()
            .map(|name| name.to_lowercase())
            .collect();
        let processes = crate::procs::current_snapshot();
        let mut entries: BTreeMap<String, SoftwareEntry> = BTreeMap::new();
        let mut consider = |name: &str, exe: &str| {
            let key = name.trim().to_lowercase();
            if key.is_empty() || entries.contains_key(&key) {
                return;
            }
            let install = std::path::Path::new(exe)
                .parent()
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_default();
            let tracked = tracked_names.contains(&key);
            let (status, reason) =
                classify_software(name, exe, &install, &config, &manual_games, tracked);
            if status == SoftwareStatus::Ignored && !tracked {
                // Only list ignored apps that a real rule or saved list names.
                let named = crate::nongames::reason_for_process(name).is_some()
                    || crate::nongames::reason_for_install(name, "", &install).is_some();
                let listed = config
                    .ignored_apps
                    .iter()
                    .any(|rule| rule.matches_app(name, exe, &install))
                    || config
                        .ignored_processes
                        .iter()
                        .any(|item| item.eq_ignore_ascii_case(name));
                if !named && !listed {
                    return;
                }
            }
            entries.insert(
                key,
                SoftwareEntry {
                    name: name.trim().to_string(),
                    exe: exe.to_string(),
                    status,
                    reason,
                },
            );
        };
        let mut seen_process = BTreeSet::new();
        for entry in &processes.entries {
            let key = entry.name.to_lowercase();
            if !seen_process.insert(key) {
                continue;
            }
            let is_known = crate::nongames::reason_for_process(&entry.name).is_some()
                || tracked_names.contains(&entry.name.to_lowercase())
                || config
                    .ignored_processes
                    .iter()
                    .any(|item| item.eq_ignore_ascii_case(&entry.name))
                || config
                    .ignored_apps
                    .iter()
                    .any(|rule| rule.matches_app(&entry.name, &entry.exe, ""));
            if is_known {
                consider(&entry.name, &entry.exe);
            }
        }
        for name in snapshot.tracked.values() {
            consider(name, "");
        }
        for rule in config
            .ignored_apps
            .iter()
            .chain(config.allowed_apps.iter())
            .chain(config.removed_apps.iter())
            .filter(|rule| !rule.deleted)
        {
            consider(&rule.name, "");
        }
        let mut list: Vec<SoftwareEntry> = entries.into_values().collect();
        list.sort_by(|a, b| {
            b.status
                .is_tracked()
                .cmp(&a.status.is_tracked())
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        list.truncate(400);
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::GameList;

    #[test]
    fn built_in_non_game_rules_are_reported_with_their_reason() {
        let config = Config::default();
        let manual = BTreeSet::new();
        let (status, reason) = classify_software(
            "vlc.exe",
            r"C:\Program Files\VideoLAN\VLC\vlc.exe",
            "",
            &config,
            &manual,
            false,
        );
        assert_eq!(status, SoftwareStatus::Ignored);
        assert!(reason.starts_with("Built-in non-game rule:"), "{reason}");
    }

    #[test]
    fn user_rules_hidden_titles_manual_and_tracked_apps_are_classified() {
        let mut config = Config::default();
        let manual: BTreeSet<String> = ["hades ii".to_string()].into_iter().collect();
        let rule =
            crate::apprules::AppRule::new("Some Tool", r"D:\Tools\sometool.exe", r"D:\Tools");
        config.ignored_apps.push(rule.clone());
        config.hidden_titles.push("Old Game".into());
        let (status, reason) = classify_software(
            "Some Tool",
            r"D:\Tools\sometool.exe",
            r"D:\Tools",
            &config,
            &manual,
            false,
        );
        assert_eq!(status, SoftwareStatus::NotAGame);
        assert!(reason.contains("not a game"));
        let (status, _) = classify_software("Old Game", "", "", &config, &manual, false);
        assert_eq!(status, SoftwareStatus::Hidden);
        let (status, reason) = classify_software("Hades II", "", "", &config, &manual, false);
        assert_eq!(status, SoftwareStatus::Tracked);
        assert!(reason.contains("manual game"));
        let (status, _) = classify_software("Mystery App", "", "", &config, &manual, true);
        assert_eq!(status, SoftwareStatus::Tracked);
        let (status, _) = classify_software("Not Running", "", "", &config, &manual, false);
        assert_eq!(status, SoftwareStatus::Ignored);
    }

    #[test]
    fn software_report_lists_saved_rules_without_fake_entries() {
        let root = std::env::temp_dir().join(format!("gh-software-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let mut config = Config::default();
        config
            .ignored_apps
            .push(crate::apprules::AppRule::new("Some Tool", "", ""));
        let shared = Shared::new(
            crate::config::AppPaths { root: root.clone() },
            config,
            GameList::load(root.join("games.json")),
            crate::store::SessionStore::load(root.join("sessions.json")),
        );
        let list = shared.software_report();
        let tool = list
            .iter()
            .find(|entry| entry.name == "Some Tool")
            .expect("saved rule listed");
        assert_eq!(tool.status, SoftwareStatus::NotAGame);
        assert!(tool.reason.contains("not a game"));
        let _ = std::fs::remove_dir_all(root);
    }
}
