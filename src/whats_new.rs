//! What's-new notes for the running build.
//!
//! The notes come from `CHANGELOG.md` at the repository root, which is the
//! real change text the releases describe. Each `## X.Y.Z` section holds the
//! notes for that version. The build number (`2.12.0-build.201`) is compared
//! with the last build the user closed the dialog for, stored in
//! `whats_new.json` next to `window.json`. When the file is missing, or the
//! running build is newer, the notes are offered once. A build with no
//! changelog section gets no dialog instead of placeholder text.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const CHANGELOG: &str = include_str!("../CHANGELOG.md");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// The bold lead of the bullet, or empty when the bullet has no lead.
    pub title: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseNotes {
    pub version: String,
    pub notes: Vec<Note>,
}

fn clean_text(text: &str) -> String {
    text.replace("**", "")
        .replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn make_note(raw: &str) -> Option<Note> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Some(rest) = raw.strip_prefix("**") {
        if let Some((lead, tail)) = rest.split_once("**") {
            let title = clean_text(lead.trim().trim_end_matches('.'));
            let body = clean_text(tail);
            if !title.is_empty() {
                return Some(Note { title, body });
            }
        }
    }
    let body = clean_text(raw);
    if body.is_empty() {
        None
    } else {
        Some(Note {
            title: String::new(),
            body,
        })
    }
}

/// Read the `## version` sections of the changelog in file order. A bullet
/// continues across wrapped lines that start with spaces.
pub fn parse_changelog(markdown: &str) -> Vec<ReleaseNotes> {
    let mut releases = Vec::new();
    let mut current: Option<ReleaseNotes> = None;
    let mut bullet: Option<String> = None;

    fn flush_bullet(bullet: &mut Option<String>, current: &mut Option<ReleaseNotes>) {
        if let Some(text) = bullet.take() {
            if let Some(release) = current.as_mut() {
                if let Some(note) = make_note(&text) {
                    release.notes.push(note);
                }
            }
        }
    }

    for line in markdown.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("## ") {
            flush_bullet(&mut bullet, &mut current);
            if let Some(release) = current.take() {
                releases.push(release);
            }
            let version = heading.split_whitespace().next().unwrap_or("").to_string();
            if !version.is_empty() {
                current = Some(ReleaseNotes {
                    version,
                    notes: Vec::new(),
                });
            }
            continue;
        }
        if trimmed.is_empty() {
            flush_bullet(&mut bullet, &mut current);
            continue;
        }
        if let Some(rest) = line.strip_prefix("- ") {
            flush_bullet(&mut bullet, &mut current);
            bullet = Some(rest.trim().to_string());
        } else if line.starts_with("  ") || line.starts_with('\t') {
            if let Some(text) = bullet.as_mut() {
                text.push(' ');
                text.push_str(trimmed);
            }
        } else {
            flush_bullet(&mut bullet, &mut current);
        }
    }
    flush_bullet(&mut bullet, &mut current);
    if let Some(release) = current.take() {
        releases.push(release);
    }
    releases
}

fn version_of(build: &str) -> &str {
    build
        .trim()
        .trim_start_matches('v')
        .split('-')
        .next()
        .unwrap_or("")
}

/// The real notes for the version of this build, from the given changelog.
/// Returns `None` when the changelog has no section with notes for it.
pub fn notes_for(build: &str, changelog: &str) -> Option<Vec<Note>> {
    let version = version_of(build);
    if version.is_empty() {
        return None;
    }
    parse_changelog(changelog)
        .into_iter()
        .find(|release| release.version == version)
        .map(|release| release.notes)
        .filter(|notes| !notes.is_empty())
}

/// The real notes for the version of this build, from the bundled changelog.
pub fn current_notes(build: &str) -> Option<Vec<Note>> {
    notes_for(build, CHANGELOG)
}

/// `(major, minor, patch, build)` from a display version such as
/// `2.12.0-build.201` or `2.12.0`.
fn parse_build(text: &str) -> Option<(u64, u64, u64, u64)> {
    let text = text.trim().trim_start_matches('v');
    if text.is_empty() {
        return None;
    }
    let mut parts = text.split('-');
    let core = parts.next()?;
    let mut numbers = core.split('.');
    let major = numbers.next()?.parse().ok()?;
    let minor = numbers.next()?.parse().ok()?;
    let patch = numbers.next()?.parse().ok()?;
    let mut build = 0;
    for part in parts {
        if let Some(number) = part.strip_prefix("build.") {
            build = number.parse().ok()?;
            break;
        }
    }
    Some((major, minor, patch, build))
}

/// True when `current` is newer than `last_seen`. A missing or unreadable
/// last-seen value counts as older, so the dialog shows once after the
/// feature reaches an existing install.
pub fn is_newer_build(current: &str, last_seen: Option<&str>) -> bool {
    let Some(current) = parse_build(current) else {
        return false;
    };
    match last_seen
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(parse_build)
    {
        Some(last) => current > last,
        None => true,
    }
}

/// The notes to show for `current`, or `None` when this build is not newer or
/// the changelog has no notes for it.
pub fn pending_notes(current: &str, last_seen: Option<&str>) -> Option<Vec<Note>> {
    if !is_newer_build(current, last_seen) {
        return None;
    }
    current_notes(current)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct SeenState {
    last_seen_build: String,
}

/// The last build the user closed the what's-new dialog for.
pub fn load_seen(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let state: SeenState = serde_json::from_str(&text).ok()?;
    let build = state.last_seen_build.trim().to_string();
    if build.is_empty() {
        None
    } else {
        Some(build)
    }
}

/// Save the build as seen through a temporary file, so a stop in the middle
/// never leaves a half-written file.
pub fn record_seen(path: &Path, build: &str) -> std::io::Result<()> {
    let build = build.trim();
    if build.is_empty() {
        return Ok(());
    }
    let state = SeenState {
        last_seen_build: build.to_string(),
    };
    let text = serde_json::to_string_pretty(&state).map_err(std::io::Error::other)? + "\n";
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_real_changelog_lists_notes_for_the_running_version() {
        let notes = current_notes(&crate::updater::app_version())
            .expect("the running version must have real notes in CHANGELOG.md");
        assert!(!notes.is_empty());
        assert!(notes
            .iter()
            .any(|note| note.title.contains("Steam non-Steam shortcuts now import from real files")));
        assert!(!notes
            .iter()
            .any(|note| note.title.contains("AI session notes")));
        assert!(notes.iter().all(|note| !note.body.is_empty()));
        let releases = parse_changelog(CHANGELOG);
        assert!(releases.len() > 10, "{} releases", releases.len());
        assert_eq!(releases[0].version, "2.22.0");
        assert_eq!(releases[1].version, "2.21.0");
    }

    #[test]
    fn a_version_without_a_changelog_section_gets_no_notes() {
        assert!(notes_for("9.9.9-build.1", CHANGELOG).is_none());
        assert!(notes_for("", CHANGELOG).is_none());
        assert!(notes_for("2.12.0-build.1", "# Changelog\n\n## 2.12.0\n").is_none());
    }

    #[test]
    fn notes_keep_the_real_text_and_drop_markdown_marks() {
        let markdown = "# Changelog\n\n## 1.2.3\n\n- **First line.** It wraps\n  onto a second line.\n- Plain bullet with `code`.\n\n## 1.0.0\n\n- Old note.\n";
        let notes = notes_for("1.2.3-build.7", markdown).expect("notes");
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].title, "First line");
        assert_eq!(notes[0].body, "It wraps onto a second line.");
        assert_eq!(notes[1].title, "");
        assert_eq!(notes[1].body, "Plain bullet with code.");
        assert_eq!(notes_for("1.0.0", markdown).expect("old notes").len(), 1);
    }

    #[test]
    fn a_newer_build_is_offered_once_and_an_older_one_is_not() {
        assert!(is_newer_build("2.12.0-build.201", Some("2.12.0-build.200")));
        assert!(!is_newer_build(
            "2.12.0-build.201",
            Some("2.12.0-build.201")
        ));
        assert!(!is_newer_build(
            "2.12.0-build.199",
            Some("2.12.0-build.200")
        ));
        assert!(is_newer_build("2.12.0-build.1", None));
        assert!(is_newer_build("2.12.0-build.1", Some("  ")));
        assert!(is_newer_build("2.13.0-build.1", Some("2.12.0-build.200")));
        assert!(!is_newer_build("2.12.0", Some("2.12.0-build.1")));
        assert!(!is_newer_build("junk", None));

        let first = pending_notes("2.12.0-build.201", Some("2.12.0-build.200"));
        assert!(first.is_some());
        assert!(pending_notes("2.12.0-build.201", Some("2.12.0-build.201")).is_none());
        assert!(pending_notes("2.12.0-build.201", Some("2.12.0-build.202")).is_none());
    }

    #[test]
    fn the_seen_build_is_saved_next_to_window_json() {
        let dir = std::env::temp_dir().join(format!("gh-whats-new-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("whats_new.json");
        assert_eq!(load_seen(&path), None);
        record_seen(&path, "2.12.0-build.201").expect("save seen build");
        let text = fs::read_to_string(&path).expect("read seen build");
        assert!(text.contains("2.12.0-build.201"), "{text}");
        assert!(!dir.join("whats_new.json.tmp").exists());
        assert_eq!(load_seen(&path).as_deref(), Some("2.12.0-build.201"));
        // A bad file is ignored, so the next launch offers the notes again.
        fs::write(&path, "not json").expect("write bad file");
        assert_eq!(load_seen(&path), None);
        record_seen(&path, "  ").expect("empty build is a no-op");
        let _ = fs::remove_dir_all(dir);
    }
}
