//! Redacted detection log for bug reports.
//!
//! Records what Game Hours saw and why it counted or ignored an app. Paths and
//! usernames are redacted before an entry is stored or written to
//! `detection-log.txt`, which is separate from the crash/application log. The
//! log is copyable from Settings and stays on this PC.

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use regex::Regex;

pub const MAX_ENTRIES: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Counted,
    Ignored,
    NotCounted,
    Tracker,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Self::Counted => "COUNTED",
            Self::Ignored => "IGNORED",
            Self::NotCounted => "NOT COUNTED",
            Self::Tracker => "TRACKER",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub at: String,
    pub process: String,
    pub window: String,
    pub path: String,
    pub action: Action,
    pub reason: String,
}

struct State {
    entries: VecDeque<Entry>,
    path: Option<PathBuf>,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(State {
            entries: VecDeque::new(),
            path: None,
        })
    })
}

/// Remember where to append the redacted log on this PC.
pub fn set_path(path: PathBuf) {
    if let Ok(mut state) = state().lock() {
        state.path = Some(path);
    }
}

/// Redact a file path to a placeholder and its final component. No drive,
/// username, install folder or folder name survives.
pub fn redact_path(path: &str) -> String {
    let trimmed = path.trim().trim_matches('"');
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with('<') || trimmed.starts_with("steam:") {
        return trimmed.chars().take(80).collect();
    }
    if !trimmed.contains('\\') && !trimmed.contains('/') {
        return trimmed.chars().take(80).collect();
    }
    let name = trimmed
        .rsplit(['\\', '/'])
        .find(|part| !part.trim().is_empty())
        .unwrap_or("file")
        .chars()
        .take(80)
        .collect::<String>();
    format!("<redacted-path>\\{name}")
}

/// Redact any Windows or Unix-style paths inside free text, such as a reason
/// line. Paths are replaced by their redacted last component.
pub fn redact_text(text: &str) -> String {
    static WIN_PATH: OnceLock<Regex> = OnceLock::new();
    static UNIX_HOME: OnceLock<Regex> = OnceLock::new();
    let win = WIN_PATH.get_or_init(|| Regex::new(r#"[A-Za-z]:[\\/][^,;()\r\n]+"#).expect("regex"));
    let unix =
        UNIX_HOME.get_or_init(|| Regex::new(r#"/(?:home|Users)/[^,\s;()\r\n]+"#).expect("regex"));
    let replaced = win.replace_all(text, |caps: &regex::Captures| {
        let matched = caps.get(0).map(|m| m.as_str()).unwrap_or("");
        redact_path(matched)
    });
    let replaced = unix.replace_all(&replaced, "<redacted-path>");
    replaced
        .chars()
        .filter(|ch| !ch.is_control() || *ch == ' ')
        .take(400)
        .collect::<String>()
        .trim()
        .to_string()
}

fn clean_label(text: &str, max: usize) -> String {
    let cleaned: String = text
        .chars()
        .filter(|ch| !ch.is_control())
        .take(max)
        .collect();
    redact_text(cleaned.trim())
}

/// Record one decision, redacted and de-duplicated. The same process, action,
/// reason and window title is stored once so a 1-second tracker does not fill
/// the log with repeats. The newest entries are kept up to `MAX_ENTRIES`.
pub fn record(process: &str, window: &str, path: &str, action: Action, reason: &str) {
    let process = clean_label(process, 80);
    if process.is_empty() {
        return;
    }
    let window = clean_label(window, 120);
    let reason = redact_text(reason);
    let path = redact_path(path);
    let entry = Entry {
        at: chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        process,
        window,
        path,
        action,
        reason,
    };
    let Ok(mut state) = state().lock() else {
        return;
    };
    if state.entries.iter().any(|old| {
        old.process == entry.process
            && old.action == entry.action
            && old.reason == entry.reason
            && old.window == entry.window
            && old.path == entry.path
    }) {
        return;
    }
    while state.entries.len() >= MAX_ENTRIES {
        state.entries.pop_front();
    }
    if let Some(path) = &state.path {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{}", format_entry(&entry, false));
        }
    }
    state.entries.push_back(entry);
}

fn format_entry(entry: &Entry, verbose: bool) -> String {
    let verdict = if entry.window.is_empty() {
        String::new()
    } else {
        format!(" | window: {:?}", entry.window)
    };
    let path = if entry.path.is_empty() {
        String::new()
    } else {
        format!(" | {}", entry.path)
    };
    if verbose {
        format!(
            "[{}] {} {}{}{}\n  why: {}",
            entry.at,
            entry.action.label(),
            entry.process,
            verdict,
            path,
            entry.reason
        )
    } else {
        format!(
            "[{}] {} {} — {}{}",
            entry.at,
            entry.action.label(),
            entry.process,
            entry.reason,
            path
        )
    }
}

/// The copyable bug-report log, newest first, with the app version header.
pub fn report() -> String {
    let entries = state()
        .lock()
        .map(|state| state.entries.iter().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    let mut out = String::new();
    out.push_str("Game Hours detection log (paths redacted)\n");
    out.push_str(&format!(
        "App {} | generated {}\n",
        env!("CARGO_PKG_VERSION"),
        chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ")
    ));
    out.push_str("Separate from the application/crash log. Paths and usernames are redacted.\n\n");
    if entries.is_empty() {
        out.push_str("No detection decisions recorded yet.\n");
        return out;
    }
    for entry in entries.iter().rev() {
        out.push_str(&format_entry(entry, true));
        out.push_str("\n\n");
    }
    out
}

/// Current stored entries (already redacted), oldest first.
pub fn entries() -> Vec<Entry> {
    state()
        .lock()
        .map(|state| state.entries.iter().cloned().collect())
        .unwrap_or_default()
}

/// Test helper: clear entries and forget the persisted path.
#[cfg(test)]
pub fn reset_for_tests() {
    if let Ok(mut state) = state().lock() {
        state.entries.clear();
        state.path = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The detection log keeps one process-wide state, so tests that reset or
    /// write it must not run at the same time.
    static STATE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn paths_and_usernames_are_redacted_everywhere() {
        let redacted = redact_path(r"C:\Users\Parth\Games\Hades II\Hades2.exe");
        assert_eq!(redacted, r"<redacted-path>\Hades2.exe");
        assert!(!redacted.contains("Parth"));
        assert!(!redacted.contains("C:"));
        assert_eq!(
            redact_path("/Users/parth/private/game.exe"),
            "<redacted-path>\\game.exe"
        );
        assert_eq!(redact_path("steam:620"), "steam:620");
        assert_eq!(redact_path(""), "");
        let text = redact_text(r"skipped because D:\Users\Parth\Secret Folder\game.exe is a tool");
        assert!(!text.contains("Parth"), "{text}");
        assert!(!text.contains("Secret Folder"), "{text}");
        assert!(text.contains("is a tool"));
    }

    #[test]
    fn log_records_counted_and_ignored_reasons_once_and_copies_cleanly() {
        let _guard = STATE_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        reset_for_tests();
        record(
            "Hades2.exe",
            "Hades II",
            r"C:\Users\Parth\Games\Hades II\Hades2.exe",
            Action::Counted,
            "score 12: game folder, foreground app",
        );
        record(
            "Hades2.exe",
            "Hades II",
            r"C:\Users\Parth\Games\Hades II\Hades2.exe",
            Action::Counted,
            "score 12: game folder, foreground app",
        );
        record(
            "ParadoxLauncher.exe",
            "Paradox Launcher",
            r"C:\Program Files\Paradox Interactive\ParadoxLauncher.exe",
            Action::Ignored,
            "known non-game program",
        );
        let entries = entries();
        assert_eq!(
            entries
                .iter()
                .filter(|entry| entry.process == "Hades2.exe" && entry.action == Action::Counted)
                .count(),
            1,
            "same decision is not repeated"
        );
        assert!(
            entries
                .iter()
                .any(|entry| entry.process == "ParadoxLauncher.exe"
                    && entry.action == Action::Ignored)
        );
        let report = report();
        assert!(report.contains("Game Hours detection log (paths redacted)"));
        assert!(report.contains("COUNTED Hades2.exe"));
        assert!(report.contains("why: score 12"));
        assert!(report.contains("IGNORED ParadoxLauncher.exe"));
        assert!(report.contains("why: known non-game program"));
        assert!(!report.contains("Parth"), "{report}");
        assert!(!report.contains("C:\\Users"), "{report}");
        assert!(!report.contains("Program Files"), "{report}");
        assert!(report.contains("<redacted-path>\\Hades2.exe"));
    }

    #[test]
    fn persisted_file_is_redacted_and_separate_from_the_app_log() {
        let _guard = STATE_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        reset_for_tests();
        let root = std::env::temp_dir().join(format!("gh-detlog-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("detection-log.txt");
        set_path(path.clone());
        record(
            "game.exe",
            "Game",
            r"D:\Users\Parth\Games\Game\game.exe",
            Action::Tracker,
            r"dropped: ignored path D:\Users\Parth\Games\Game\game.exe",
        );
        let text = fs::read_to_string(&path).expect("detection log written");
        assert!(text.contains("TRACKER game.exe"));
        assert!(!text.contains("Parth"));
        assert!(!text.contains("D:\\Users"));
        assert!(!path.ends_with("logs\\gamehours.log"));
        reset_for_tests();
        let _ = fs::remove_dir_all(root);
    }
}
