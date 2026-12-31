//! Remembers the "Wrapped is ready" popup so it shows once per app build and
//! wrap year. The key is `<year>@<build>`, stored in `wrapped_notice.json`
//! next to `window.json`. When the file is missing or unreadable, the notice
//! is treated as not shown yet.

use std::fs;
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct NoticeState {
    last_seen: String,
}

/// The remembered key for one build and one wrap year.
pub fn key(build: &str, year: i32) -> String {
    format!("{year}@{}", build.trim())
}

/// The last key the popup was closed for, or None when nothing is stored.
pub fn load_seen(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let state: NoticeState = serde_json::from_str(&text).ok()?;
    let seen = state.last_seen.trim().to_string();
    (!seen.is_empty()).then_some(seen)
}

/// Save the key through a temporary file, so a stop in the middle never
/// leaves a half-written file.
pub fn record_seen(path: &Path, seen: &str) -> std::io::Result<()> {
    let seen = seen.trim();
    if seen.is_empty() {
        return Ok(());
    }
    let state = NoticeState {
        last_seen: seen.to_string(),
    };
    let text = serde_json::to_string_pretty(&state).map_err(std::io::Error::other)? + "\n";
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)
}

/// True only when the user has real wrapped data and this build has not
/// shown the notice for this wrap year yet.
pub fn should_show(build: &str, year: i32, last_seen: Option<&str>, has_data: bool) -> bool {
    if !has_data || build.trim().is_empty() {
        return false;
    }
    let wanted = key(build, year);
    last_seen.map(str::trim) != Some(wanted.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("gh-wrapped-notice-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        dir.join(name)
    }

    #[test]
    fn shows_once_per_build_and_per_wrap_year() {
        let build = "2.26.0-build.301";
        // No data: never show.
        assert!(!should_show(build, 2026, None, false));
        // First open with real data: show.
        assert!(should_show(build, 2026, None, true));
        // After it was closed for this build and year: stay hidden.
        let seen = key(build, 2026);
        assert!(!should_show(build, 2026, Some(&seen), true));
        // A new build shows again for the same wrap.
        assert!(should_show("2.26.1-build.310", 2026, Some(&seen), true));
        // A new wrap year shows again on the same build.
        assert!(should_show(build, 2027, Some(&seen), true));
        // An empty build never shows.
        assert!(!should_show("  ", 2026, None, true));
    }

    #[test]
    fn remembered_key_survives_reload_and_bad_files_are_ignored() {
        let path = temp_file("wrapped_notice.json");
        assert_eq!(load_seen(&path), None, "missing file is not seen");
        let seen = key("2.26.0-build.301", 2026);
        record_seen(&path, &seen).expect("record seen");
        assert_eq!(load_seen(&path).as_deref(), Some(seen.as_str()));
        assert!(
            !should_show("2.26.0-build.301", 2026, load_seen(&path).as_deref(), true),
            "a saved key hides the popup on the next open"
        );
        fs::write(&path, "{ not json").expect("write bad file");
        assert_eq!(load_seen(&path), None, "bad file is treated as unseen");
        fs::write(&path, "{\"last_seen\":\"  \"}").expect("write empty key");
        assert_eq!(load_seen(&path), None, "blank key is unseen");
        record_seen(&path, "  ").expect("blank key is a no-op");
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }
}
