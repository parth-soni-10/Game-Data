//! Steam non-Steam shortcuts import from the real `shortcuts.vdf` binary format.
//!
//! Only real records from the user's own Steam shortcuts file are returned:
//! the display name and executable path. Missing or malformed files report an
//! honest error and never invent games.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub name: String,
    pub exe: String,
}

fn read_cstr(bytes: &[u8], start: usize) -> Option<(String, usize)> {
    let end = bytes.get(start..)?.iter().position(|byte| *byte == 0)? + start;
    let text = String::from_utf8_lossy(&bytes[start..end]).to_string();
    Some((text, end + 1))
}

/// Parse the binary VDF shortcuts map. The file starts with byte 0, the key
/// "shortcuts", byte 0, then numbered entries containing AppName and Exe.
pub fn parse_shortcuts(bytes: &[u8]) -> Result<Vec<Shortcut>, String> {
    if !bytes.starts_with(b"\0shortcuts\0") {
        return Err("That file is not a Steam shortcuts.vdf file.".into());
    }
    let mut shortcuts = Vec::new();
    let mut current_name: Option<String> = None;
    let mut current_exe: Option<String> = None;
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == 1 {
            let Some((key, next)) = read_cstr(bytes, index + 1) else {
                break;
            };
            if let Some((value, after)) = read_cstr(bytes, next) {
                if key == "AppName" {
                    if current_name.is_some() || current_exe.is_some() {
                        // A new entry starts; flush only complete pairs.
                        if let (Some(name), Some(exe)) = (current_name.take(), current_exe.take()) {
                            if !name.trim().is_empty() && !exe.trim().is_empty() {
                                shortcuts.push(Shortcut { name, exe });
                            }
                        }
                    }
                    current_name = Some(value.trim().to_string());
                } else if key == "Exe" {
                    current_exe = Some(value.trim().trim_matches('"').to_string());
                }
                index = after;
                continue;
            }
        }
        if bytes[index] == 8 {
            // End of a shortcut entry: flush a complete pair.
            if let (Some(name), Some(exe)) = (current_name.take(), current_exe.take()) {
                if !name.trim().is_empty() && !exe.trim().is_empty() {
                    shortcuts.push(Shortcut { name, exe });
                }
            }
        }
        index += 1;
    }
    if let (Some(name), Some(exe)) = (current_name, current_exe) {
        if !name.trim().is_empty() && !exe.trim().is_empty() {
            shortcuts.push(Shortcut { name, exe });
        }
    }
    if shortcuts.is_empty() {
        return Err("No non-Steam shortcuts with a real name and executable were found.".into());
    }
    shortcuts.sort_by_key(|item| item.name.to_lowercase());
    shortcuts.dedup_by(|a, b| {
        a.name.eq_ignore_ascii_case(&b.name) && a.exe.eq_ignore_ascii_case(&b.exe)
    });
    Ok(shortcuts)
}

/// Find real shortcuts.vdf files under a Steam root's userdata folders.
pub fn find_shortcut_files(steam_root: &Path) -> Vec<PathBuf> {
    let userdata = steam_root.join("userdata");
    let Ok(entries) = std::fs::read_dir(userdata) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path().join("config").join("shortcuts.vdf");
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    files
}

impl crate::shared::Shared {
    /// Import Steam non-Steam shortcuts from real local shortcuts.vdf files.
    /// Returns the number added and a plain message. Nothing is guessed.
    pub fn import_steam_shortcuts(&self) -> Result<(usize, String), String> {
        let Some(root) = crate::steam::steam_root() else {
            return Err("Steam was not found on this PC.".into());
        };
        let files = find_shortcut_files(&root);
        if files.is_empty() {
            return Err("No Steam userdata shortcuts.vdf was found on this PC.".into());
        }
        let mut added = 0usize;
        let mut total = 0usize;
        for file in files {
            let bytes = std::fs::read(&file)
                .map_err(|err| format!("Could not read {}: {err}", file.display()))?;
            let list = parse_shortcuts(&bytes)?;
            total += list.len();
            for shortcut in list {
                let dir = std::path::Path::new(&shortcut.exe)
                    .parent()
                    .map(|path| path.to_string_lossy().to_string())
                    .unwrap_or_default();
                let before = self.config().active_allowed_apps().len();
                self.allow_exe_as_game(&shortcut.name, &shortcut.exe, &dir);
                let after = self.config().active_allowed_apps().len();
                if after > before {
                    added += 1;
                }
            }
        }
        Ok((
            added,
            format!("Read {total} Steam shortcut(s); {added} added as tracked games."),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut bytes = b"\0shortcuts\0".to_vec();
        bytes.push(0);
        bytes.extend_from_slice(b"0\0");
        bytes.extend_from_slice(b"\x01AppName\0My Indie Game\0");
        bytes.extend_from_slice(b"\x01Exe\0C:\\Games\\My Indie\\game.exe\0");
        bytes.push(8);
        bytes.push(8);
        bytes.extend_from_slice(b"1\0");
        bytes.extend_from_slice(b"\x01AppName\0Portal Shortcut\0");
        bytes.extend_from_slice(b"\x01Exe\0C:\\Games\\Portal\\portal.exe\0");
        bytes.push(8);
        bytes.push(8);
        bytes.push(8);
        bytes
    }

    #[test]
    fn parses_real_binary_shortcuts_and_keeps_name_and_exe_pairs() {
        let bytes = fixture();
        let list = parse_shortcuts(&bytes).expect("shortcuts");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "My Indie Game");
        assert_eq!(list[0].exe, r"C:\Games\My Indie\game.exe");
        assert_eq!(list[1].name, "Portal Shortcut");
        assert_eq!(list[1].exe, r"C:\Games\Portal\portal.exe");
    }

    #[test]
    fn rejects_non_shortcut_files_and_empty_lists() {
        assert!(parse_shortcuts(b"not a vdf").is_err());
        let mut empty = b"\0shortcuts\0".to_vec();
        empty.extend_from_slice(b"\x08\x08");
        assert!(parse_shortcuts(&empty).is_err());
        assert!(find_shortcut_files(std::path::Path::new(r"C:\NoSteamHere")).is_empty());
    }
}
