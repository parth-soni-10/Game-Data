use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const SKIP_APPIDS: [&str; 6] = [
    "228980", "1070560", "1391110", "1628350", "1493710", "2180100",
];
const SKIP_NAME_PREFIXES: [&str; 3] = ["proton", "steamworks common redistributables", "steamvr"];
const SKIP_INSTALL_DIRS: [&str; 3] = ["steamworks shared", "steam controller configs", "steamvr"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SteamGame {
    pub appid: String,
    pub name: String,
    pub install_dir: PathBuf,
    pub store: String,
}

/// Normalize a path for process matching: use backslashes, lower-case and
/// remove the Windows verbatim prefix (`\\?\`) and a trailing separator.
/// The registry can give Steam paths with `/`, while process paths use `\`.
pub fn normalize_match_path(path: &str) -> String {
    let mut text = path.replace('/', "\\").to_lowercase();
    if let Some(stripped) = text.strip_prefix("\\\\?\\") {
        text = stripped.to_string();
    }
    text.trim_end_matches('\\').to_string()
}

pub fn prefix_for(install_dir: &Path) -> String {
    let base = normalize_match_path(&install_dir.to_string_lossy());
    if base.is_empty() {
        String::new()
    } else {
        format!("{base}\\")
    }
}

impl SteamGame {
    pub fn key(&self) -> String {
        format!("steam:{}", self.appid)
    }
    pub fn prefix(&self) -> String {
        prefix_for(&self.install_dir)
    }
}

pub fn steam_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY};
        use winreg::RegKey;
        // The user key first, then the machine key. These are Steam's own
        // install records, not a drive or folder chosen by this PC.
        let sources = [
            (
                HKEY_CURRENT_USER,
                "Software\\Valve\\Steam",
                "SteamPath",
                KEY_READ,
            ),
            (
                HKEY_LOCAL_MACHINE,
                "SOFTWARE\\WOW6432Node\\Valve\\Steam",
                "InstallPath",
                KEY_READ | KEY_WOW64_32KEY,
            ),
            (
                HKEY_LOCAL_MACHINE,
                "SOFTWARE\\Valve\\Steam",
                "InstallPath",
                KEY_READ,
            ),
        ];
        for (root, key_path, value, flags) in sources {
            if let Ok(key) = RegKey::predef(root).open_subkey_with_flags(key_path, flags) {
                if let Ok(value) = key.get_value::<String, _>(value) {
                    let path = PathBuf::from(value);
                    if path.is_dir() {
                        return Some(path);
                    }
                }
            }
        }
    }
    #[cfg(windows)]
    let guesses: [String; 2] = [
        std::env::var("ProgramFiles(x86)")
            .map(|base| format!("{base}\\Steam"))
            .unwrap_or_default(),
        std::env::var("ProgramFiles")
            .map(|base| format!("{base}\\Steam"))
            .unwrap_or_default(),
    ];
    #[cfg(not(windows))]
    let guesses: [&str; 0] = [];
    for guess in guesses {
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

/// The library paths a `libraryfolders.vdf` body names, with the Steam root
/// first. The text is read as written, so a path on another drive keeps its
/// letter even when that drive is not mounted on this PC.
fn parsed_library_folders(text: &str, root: &Path) -> Vec<PathBuf> {
    let mut folders = vec![root.to_path_buf()];
    for (key, value) in flat_pairs(text) {
        if key != "path" || value.is_empty() {
            continue;
        }
        let candidate = PathBuf::from(value);
        if !folders.contains(&candidate) {
            folders.push(candidate);
        }
    }
    folders
}

pub fn library_folders(root: &Path) -> Vec<PathBuf> {
    let vdf = root.join("steamapps").join("libraryfolders.vdf");
    let text = fs::read_to_string(vdf).unwrap_or_default();
    parsed_library_folders(&text, root)
        .into_iter()
        .filter(|path| path == root || path.is_dir())
        .collect()
}

fn read_manifest(path: &Path) -> Option<SteamGame> {
    let text = fs::read_to_string(path).ok()?;
    let fields: BTreeMap<String, String> = flat_pairs(&text).into_iter().collect();
    let name = fields
        .get("name")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let install_dir_name = fields
        .get("installdir")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let appid = fields
        .get("appid")
        .map(|s| s.trim().to_string())
        .or_else(|| {
            path.file_stem().map(|s| {
                s.to_string_lossy()
                    .split('_')
                    .next_back()
                    .unwrap_or("")
                    .to_string()
            })
        })
        .unwrap_or_default();
    if name.is_empty() || install_dir_name.is_empty() || appid.is_empty() {
        log::warn!(
            "Steam manifest is missing its name, install folder or app id: {}",
            path.display()
        );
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
        let name_lower = entry.file_name().to_string_lossy().to_lowercase();
        let is_exe = {
            #[cfg(windows)]
            {
                name_lower.ends_with(".exe")
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                entry
                    .file_type()
                    .map(|kind| kind.is_file())
                    .unwrap_or(false)
                    && entry
                        .metadata()
                        .map(|meta| meta.permissions().mode() & 0o111 != 0)
                        .unwrap_or(false)
            }
            #[cfg(not(any(windows, unix)))]
            {
                name_lower.ends_with(".exe")
            }
        };
        if is_exe {
            return true;
        }
        if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            dirs.push(entry.path());
        }
    }
    if depth <= 1 {
        return false;
    }
    dirs.into_iter()
        .any(|dir| contains_executable(&dir, depth - 1))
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

fn install_dir_key(path: &Path) -> String {
    // Windows can name the same folder in long and 8.3 short form. Resolve the
    // real path first, then normalize separators and case.
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    normalize_match_path(&resolved.to_string_lossy())
}

/// Merge folder-based games into manifest games without adding a second entry
/// for a folder a manifest already covers. The same game can be named both by
/// Steam and by a configured game folder.
pub fn merge_games(mut games: Vec<SteamGame>, more: Vec<SteamGame>) -> Vec<SteamGame> {
    let mut seen: HashSet<String> = games
        .iter()
        .map(|game| install_dir_key(&game.install_dir))
        .filter(|key| !key.is_empty())
        .collect();
    for game in more {
        let key = install_dir_key(&game.install_dir);
        if !key.is_empty() && seen.insert(key) {
            games.push(game);
        }
    }
    games
}

// ---------------------------------------------------------- non-Steam shortcuts

/// One entry from Steam's `userdata/<accountid>/config/shortcuts.vdf`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SteamShortcut {
    pub appid: String,
    pub name: String,
    pub exe: String,
    pub start_dir: String,
}

/// Result of reading one `shortcuts.vdf` body.
#[derive(Debug, Default)]
pub struct ParsedShortcuts {
    pub entries: Vec<SteamShortcut>,
    /// Entries that were malformed and skipped.
    pub skipped: usize,
    /// The file ended in the middle of an entry.
    pub truncated: bool,
}

enum VdfValue {
    Object,
    Text(String),
    Int(i32),
    Raw,
}

struct VdfReader<'a> {
    data: &'a [u8],
    pos: usize,
    eof: bool,
}

impl<'a> VdfReader<'a> {
    fn byte(&mut self) -> Option<u8> {
        let value = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(value)
    }

    fn skip(&mut self, count: usize) -> Option<()> {
        if self.pos.checked_add(count)? > self.data.len() {
            self.eof = true;
            return None;
        }
        self.pos += count;
        Some(())
    }

    /// Null-terminated UTF-8 string.
    fn text(&mut self) -> Option<String> {
        let start = self.pos;
        let rest = self.data.get(start..)?;
        let end = rest.iter().position(|byte| *byte == 0)?;
        self.pos = start + end + 1;
        Some(String::from_utf8_lossy(&rest[..end]).to_string())
    }

    fn int(&mut self) -> Option<i32> {
        let bytes = self.data.get(self.pos..self.pos.checked_add(4)?)?;
        self.pos += 4;
        Some(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// Null-terminated UTF-16 string, little endian.
    fn wstring(&mut self) -> Option<()> {
        loop {
            let low = self.byte()?;
            let high = self.byte()?;
            if low == 0 && high == 0 {
                return Some(());
            }
        }
    }

    /// Binary VDF object: type byte, key, value; 0x08 closes the object.
    fn object(&mut self, depth: usize) -> Option<Vec<(String, VdfValue)>> {
        if depth > 12 {
            return None;
        }
        let mut fields = Vec::new();
        loop {
            let kind = self.byte()?;
            match kind {
                0x08 => return Some(fields),
                0x00 => {
                    // A map is 0x00, key, then its fields up to 0x08.
                    let key = self.text()?;
                    let _ = self.object(depth + 1)?;
                    fields.push((key, VdfValue::Object));
                }
                0x01 => {
                    let key = self.text()?;
                    let value = self.text()?;
                    fields.push((key, VdfValue::Text(value)));
                }
                0x02 => {
                    let key = self.text()?;
                    let value = self.int()?;
                    fields.push((key, VdfValue::Int(value)));
                }
                // float, pointer, color: 4 bytes.
                0x03 | 0x04 | 0x06 => {
                    let key = self.text()?;
                    self.skip(4)?;
                    fields.push((key, VdfValue::Raw));
                }
                // uint64, int64: 8 bytes.
                0x07 | 0x0a => {
                    let key = self.text()?;
                    self.skip(8)?;
                    fields.push((key, VdfValue::Raw));
                }
                0x05 => {
                    let key = self.text()?;
                    self.wstring()?;
                    fields.push((key, VdfValue::Raw));
                }
                _ => return None,
            }
        }
    }
}

/// Strip the surrounding quotes Steam writes around shortcut paths.
pub fn shortcut_path(text: &str) -> String {
    let trimmed = text.trim();
    let trimmed = trimmed.strip_prefix('"').unwrap_or(trimmed);
    let trimmed = trimmed.strip_suffix('"').unwrap_or(trimmed);
    trimmed.trim().to_string()
}

fn shortcut_from_fields(fields: &[(String, VdfValue)]) -> Option<SteamShortcut> {
    let field = |key: &str| -> Option<String> {
        fields
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .and_then(|(_, value)| match value {
                VdfValue::Text(text) => Some(text.trim().to_string()),
                VdfValue::Int(number) => Some(number.to_string()),
                _ => None,
            })
    };
    let name = field("AppName").unwrap_or_default();
    let exe = field("Exe").unwrap_or_default();
    if name.is_empty() || exe.is_empty() {
        return None;
    }
    Some(SteamShortcut {
        appid: field("appid").unwrap_or_default(),
        name,
        exe,
        start_dir: field("StartDir").unwrap_or_default(),
    })
}

/// True for a binary VDF value type byte the reader knows.
fn is_value_type(byte: u8) -> bool {
    matches!(byte, 0x00..=0x07 | 0x0a)
}

/// Offset of the next `0x00 "<digits>" 0x00 <field type>` entry header at or
/// after `from`, used to resume after a malformed entry.
fn next_shortcut_start(data: &[u8], from: usize) -> Option<usize> {
    let mut index = from;
    while index + 4 < data.len() {
        if data[index] == 0x00 && data[index + 1].is_ascii_digit() {
            let mut end = index + 1;
            while end < data.len() && data[end].is_ascii_digit() {
                end += 1;
            }
            if end + 1 < data.len() && data[end] == 0x00 && is_value_type(data[end + 1]) {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

/// Parse a binary `shortcuts.vdf` body. A malformed or cut-off entry is
/// skipped; the entries that parsed still come back.
pub fn parse_shortcuts(data: &[u8]) -> ParsedShortcuts {
    let mut parsed = ParsedShortcuts::default();
    if data.is_empty() {
        return parsed;
    }
    let mut reader = VdfReader {
        data,
        pos: 0,
        eof: false,
    };
    // Header: 0x00 "shortcuts" 0x00. The first entry's type byte follows.
    let header = reader.byte() == Some(0x00)
        && reader
            .text()
            .is_some_and(|key| key.eq_ignore_ascii_case("shortcuts"));
    if !header {
        parsed.truncated = true;
        return parsed;
    }
    loop {
        let Some(kind) = data.get(reader.pos).copied() else {
            // The closing 0x08 of the shortcuts object is missing.
            parsed.truncated = true;
            break;
        };
        if kind == 0x08 {
            break;
        }
        if kind != 0x00 {
            // Garbage between entries.
            parsed.skipped += 1;
            match next_shortcut_start(data, reader.pos + 1) {
                Some(start) => {
                    reader.pos = start;
                    continue;
                }
                None => {
                    parsed.truncated = true;
                    break;
                }
            }
        }
        let start = reader.pos;
        reader.eof = false;
        let entry = (|| -> Option<SteamShortcut> {
            // Entry: 0x00 "<index>" 0x00, then the fields up to 0x08.
            reader.byte()?;
            let key = reader.text()?;
            if key.is_empty() || !key.chars().all(|ch| ch.is_ascii_digit()) {
                return None;
            }
            let fields = reader.object(1)?;
            shortcut_from_fields(&fields)
        })();
        match entry {
            Some(shortcut) => parsed.entries.push(shortcut),
            None if reader.eof => {
                parsed.truncated = true;
                break;
            }
            None => {
                parsed.skipped += 1;
                match next_shortcut_start(data, start + 1) {
                    Some(next) => reader.pos = next,
                    None => {
                        let closes = data.get(start..).is_some_and(|rest| rest.contains(&0x08));
                        if !closes {
                            parsed.truncated = true;
                        }
                        break;
                    }
                }
            }
        }
    }
    parsed
}

/// Read the `shortcuts.vdf` file of every Steam user under one Steam root.
/// A missing, empty, cut-off or malformed file never stops the scan: it logs
/// one line naming the file and keeps what parsed.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn shortcuts_in(root: &Path) -> Vec<SteamShortcut> {
    let userdata = root.join("userdata");
    let Ok(accounts) = fs::read_dir(&userdata) else {
        return Vec::new();
    };
    let mut accounts: Vec<PathBuf> = accounts.flatten().map(|entry| entry.path()).collect();
    accounts.sort();
    let mut entries = Vec::new();
    for account in accounts {
        let file = account.join("config").join("shortcuts.vdf");
        if !file.is_file() {
            log::warn!("Steam shortcuts file not found: {}", file.display());
            continue;
        }
        let data = match fs::read(&file) {
            Ok(data) => data,
            Err(error) => {
                log::warn!(
                    "Steam shortcuts file cannot be read: {} ({error})",
                    file.display()
                );
                continue;
            }
        };
        if data.is_empty() {
            log::warn!("Steam shortcuts file is empty: {}", file.display());
            continue;
        }
        let parsed = parse_shortcuts(&data);
        if parsed.truncated {
            log::warn!("Steam shortcuts file is truncated: {}", file.display());
        } else if parsed.skipped > 0 {
            log::warn!(
                "Steam shortcuts file has {} malformed entry(s) skipped: {}",
                parsed.skipped,
                file.display()
            );
        }
        entries.extend(parsed.entries);
    }
    entries
}

fn shortcut_files_in(root: &Path) -> Vec<PathBuf> {
    let userdata = root.join("userdata");
    let Ok(accounts) = fs::read_dir(&userdata) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for account in accounts.flatten() {
        let path = account.path().join("config").join("shortcuts.vdf");
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    files
}

/// Import real Steam shortcut entries from one Steam root into tracked games.
pub fn import_shortcuts_from_root(
    shared: &crate::shared::Shared,
    root: &Path,
) -> Result<(usize, String), String> {
    if shortcut_files_in(root).is_empty() {
        return Err("No Steam userdata shortcuts.vdf was found on this PC.".into());
    }
    let entries = shortcuts_in(root);
    if entries.is_empty() {
        return Err("No non-Steam shortcuts with a real name and executable were found.".into());
    }
    let total = entries.len();
    let mut added = 0usize;
    for shortcut in entries {
        let name = shortcut.name.trim();
        let exe = shortcut_path(&shortcut.exe);
        if name.is_empty() || exe.is_empty() {
            continue;
        }
        let dir = Path::new(&exe)
            .parent()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        let before = shared.config().active_allowed_apps().len();
        shared.allow_exe_as_game(name, &exe, &dir);
        if shared.config().active_allowed_apps().len() > before {
            added += 1;
        }
    }
    Ok((
        added,
        format!("Read {total} Steam shortcut(s); {added} added as tracked games."),
    ))
}

impl crate::shared::Shared {
    /// Import Steam non-Steam shortcuts from real local shortcuts.vdf files.
    pub fn import_steam_shortcuts(&self) -> Result<(usize, String), String> {
        let Some(root) = steam_root() else {
            return Err("Steam was not found on this PC.".into());
        };
        import_shortcuts_from_root(self, &root)
    }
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
    found.sort_by_key(|game| game.name.to_lowercase());
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_pc_steam_library_reads_its_own_folder_list_and_app_id() {
        let root = std::env::temp_dir().join(format!("gh-steam-pc2-{}", uuid::Uuid::new_v4()));
        let steam = root.join("Steam");
        let library = root.join("SteamLibrary");
        let common = library
            .join("steamapps")
            .join("common")
            .join("Fixture Quest");
        fs::create_dir_all(&common).expect("fixture folder");
        fs::write(common.join("FixtureQuest.exe"), vec![0u8; 64]).expect("fixture exe");
        fs::create_dir_all(steam.join("steamapps")).expect("steam folder");
        let library_text = library.to_string_lossy().replace('\\', "/");
        fs::write(
            steam.join("steamapps").join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n  \"1\"\n  {{\n    \"path\" \"{library_text}\"\n  }}\n}}\n"
            ),
        )
        .expect("library file");
        fs::write(
            library.join("steamapps").join("appmanifest_900001.acf"),
            "\"AppState\"\n{\n  \"appid\" \"900001\"\n  \"name\" \"Fixture Quest\"\n  \"installdir\" \"Fixture Quest\"\n}\n",
        )
        .expect("manifest");
        let games = games(Some(&steam));
        assert_eq!(games.len(), 1, "{games:?}");
        assert_eq!(games[0].name, "Fixture Quest");
        assert_eq!(games[0].appid, "900001");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_bad_appmanifest_line_is_skipped_while_the_library_game_loads() {
        let root = std::env::temp_dir().join(format!("gh-steam-bad-{}", uuid::Uuid::new_v4()));
        let steam = root.join("Steam");
        let library = root.join("SteamLibrary");
        let common = library.join("steamapps").join("common");
        let good = common.join("Good Game");
        fs::create_dir_all(&good).expect("good game folder");
        fs::write(good.join("GoodGame.exe"), vec![0u8; 64]).expect("good exe");
        // A broken manifest: one line has no closing quote, so its name is
        // unreadable and the installdir is missing.
        fs::write(
            library.join("steamapps").join("appmanifest_900010.acf"),
            "\"AppState\"\n{\n  \"appid\" \"900010\"\n  \"name\" \"Broken Game\n  \"installdir\"\n}\n",
        )
        .expect("bad manifest");
        fs::write(
            library.join("steamapps").join("appmanifest_900011.acf"),
            "\"AppState\"\n{\n  \"appid\" \"900011\"\n  \"name\" \"Good Game\"\n  \"installdir\" \"Good Game\"\n}\n",
        )
        .expect("good manifest");
        fs::create_dir_all(steam.join("steamapps")).expect("steam folder");
        let library_text = library.to_string_lossy().replace('\\', "/");
        fs::write(
            steam.join("steamapps").join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n  \"1\"\n  {{\n    \"path\" \"{library_text}\"\n  }}\n}}\n"
            ),
        )
        .expect("library file");
        let games = games(Some(&steam));
        let names: Vec<&str> = games.iter().map(|game| game.name.as_str()).collect();
        assert_eq!(names, vec!["Good Game"]);
        assert_eq!(games[0].appid, "900011");
        let _ = fs::remove_dir_all(root);
    }

    #[test]

    fn a_windows_steam_prefix_matches_the_process_path() {
        let game = SteamGame {
            appid: "730".into(),
            name: "Counter-Strike 2".into(),
            install_dir: PathBuf::from(
                "c:/program files (x86)/steam/steamapps/common/Counter-Strike Global Offensive",
            ),
            store: "Steam".into(),
        };
        let exe = r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe";
        assert!(
            normalize_match_path(exe).starts_with(&game.prefix()),
            "prefix {} must match {exe}",
            game.prefix()
        );
        let verbatim = format!(r"\\?\{exe}");
        assert!(
            normalize_match_path(&verbatim).starts_with(&game.prefix()),
            "verbatim path {verbatim} must match {}",
            game.prefix()
        );
        let unix = SteamGame {
            appid: "dir:Fixture Quest".into(),
            name: "Fixture Quest".into(),
            install_dir: PathBuf::from("/Users/parth/SteamLibrary/steamapps/common/Fixture Quest"),
            store: "Steam".into(),
        };
        assert!(
            normalize_match_path(
                "/Users/parth/SteamLibrary/steamapps/common/Fixture Quest/FixtureQuest.exe"
            )
            .starts_with(&unix.prefix()),
            "unix prefix {} must match",
            unix.prefix()
        );
    }

    #[test]
    fn a_manifest_game_and_its_configured_folder_are_one_entry() {
        let root = std::env::temp_dir().join(format!("gh-steam-merge-{}", uuid::Uuid::new_v4()));
        let steam = root.join("Steam");
        let steamapps = steam.join("steamapps");
        let common = steamapps
            .join("common")
            .join("Counter-Strike Global Offensive");
        std::fs::create_dir_all(&common).expect("game folder");
        std::fs::write(common.join("cs2.exe"), vec![0u8; 64]).expect("cs2 exe");
        std::fs::create_dir_all(&steamapps).expect("steamapps");
        std::fs::write(
            steamapps.join("appmanifest_730.acf"),
            "\"AppState\"\n{\n  \"appid\" \"730\"\n  \"name\" \"Counter-Strike 2\"\n  \"installdir\" \"Counter-Strike Global Offensive\"\n}\n",
        )
        .expect("manifest");
        let manifest = games(Some(&steam));
        assert_eq!(manifest.len(), 1, "{manifest:?}");
        assert_eq!(manifest[0].key(), "steam:730");
        let extra = root.join("Another Game");
        std::fs::create_dir_all(&extra).expect("extra game folder");
        let folders = vec![
            common.to_string_lossy().to_string(),
            extra.to_string_lossy().to_string(),
        ];
        let merged = merge_games(manifest, folder_games(&folders));
        assert_eq!(merged.len(), 2, "{merged:?}");
        assert!(merged.iter().any(|game| game.key() == "steam:730"));
        assert!(merged.iter().any(|game| game.name == "Another Game"));
        assert!(
            !merged
                .iter()
                .any(|game| game.key().starts_with("steam:dir:Counter-Strike")),
            "the configured CS2 folder must not duplicate the Steam entry"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_library_on_another_drive_keeps_its_letter() {
        let text = "\"libraryfolders\"\n{\n  \"0\"\n  {\n    \"path\" \"D:\\\\Steam\"\n  }\n  \"1\"\n  {\n    \"path\" \"E:\\\\SteamLibrary\"\n  }\n}\n";
        let folders = parsed_library_folders(text, Path::new(r"D:\Steam"));
        assert!(
            folders
                .iter()
                .any(|path| path == Path::new(r"E:\SteamLibrary")),
            "{folders:?}"
        );
        assert!(
            folders.iter().any(|path| path == Path::new(r"D:\Steam")),
            "the Steam root is always first"
        );
    }

    #[test]
    fn real_steam_layout_without_padding_bytes_parses() {
        // Raw bytes in Steam's own layout: no extra 0x00 after "shortcuts" or
        // after the entry index. Tags are a nested map ending in 0x08.
        let mut data = Vec::new();
        data.extend(b"\x00shortcuts\x00");
        data.extend(b"\x000\x00");
        data.extend(vdf_int("appid", -42));
        data.extend(vdf_text("AppName", "Real Layout Game"));
        data.extend(vdf_text("Exe", "\"D:\\Games\\Real\\real.exe\""));
        data.extend(vdf_text("StartDir", "\"D:\\Games\\Real\""));
        data.extend(vdf_text("LaunchOptions", ""));
        data.extend(b"\x00tags\x00");
        data.extend(vdf_text("0", "favorite"));
        data.extend(b"\x08\x08\x08");
        let parsed = parse_shortcuts(&data);
        assert!(!parsed.truncated);
        assert_eq!(parsed.skipped, 0);
        assert_eq!(parsed.entries.len(), 1, "{:?}", parsed.entries);
        assert_eq!(parsed.entries[0].appid, "-42");
        assert_eq!(parsed.entries[0].name, "Real Layout Game");
        assert_eq!(
            shortcut_path(&parsed.entries[0].exe),
            "D:\\Games\\Real\\real.exe"
        );
        assert_eq!(
            shortcut_path(&parsed.entries[0].start_dir),
            "D:\\Games\\Real"
        );
    }

    fn vdf_key(key: &str) -> Vec<u8> {
        let mut bytes = key.as_bytes().to_vec();
        bytes.push(0);
        bytes
    }

    fn vdf_text(key: &str, value: &str) -> Vec<u8> {
        let mut bytes = vec![0x01];
        bytes.extend(vdf_key(key));
        bytes.extend(vdf_key(value));
        bytes
    }

    fn vdf_int(key: &str, value: i32) -> Vec<u8> {
        let mut bytes = vec![0x02];
        bytes.extend(vdf_key(key));
        bytes.extend(value.to_le_bytes());
        bytes
    }

    /// One entry as Steam writes it: 0x00, index, 0x00, then the fields.
    fn shortcut_entry(index: usize, appid: i32, name: &str, exe: &str, start_dir: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.push(0x00);
        bytes.extend(vdf_key(&index.to_string()));
        bytes.extend(vdf_int("appid", appid));
        bytes.extend(vdf_text("AppName", name));
        bytes.extend(vdf_text("Exe", exe));
        bytes.extend(vdf_text("StartDir", start_dir));
        bytes.extend(vdf_text("icon", ""));
        // Nested tags object, written by Steam as 0..n.
        bytes.push(0x00);
        bytes.extend(vdf_key("tags"));
        bytes.extend(vdf_text("0", "favorite"));
        bytes.push(0x08);
        bytes.push(0x08);
        bytes
    }

    /// The whole file: 0x00 "shortcuts" 0x00, the entries, then 0x08 0x08.
    fn shortcuts_file(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = vec![0x00];
        bytes.extend(vdf_key("shortcuts"));
        for entry in entries {
            bytes.extend(entry);
        }
        bytes.push(0x08);
        bytes.push(0x08);
        bytes
    }

    #[test]
    fn binary_shortcuts_vdf_parses_appid_name_exe_and_start_dir() {
        let data = shortcuts_file(&[
            shortcut_entry(
                0,
                -123456789,
                "Fixture Quest",
                "\"D:\\\\Games\\\\Fixture Quest\\\\FixtureQuest.exe\"",
                "\"D:\\\\Games\\\\Fixture Quest\"",
            ),
            shortcut_entry(
                1,
                42,
                "Fixture Racer",
                "\"E:\\\\Games\\\\Racer\\\\racer.exe\"",
                "\"E:\\\\Games\\\\Racer\"",
            ),
        ]);
        let parsed = parse_shortcuts(&data);
        assert!(!parsed.truncated);
        assert_eq!(parsed.skipped, 0);
        assert_eq!(parsed.entries.len(), 2, "{:?}", parsed.entries);
        assert_eq!(parsed.entries[0].appid, "-123456789");
        assert_eq!(parsed.entries[0].name, "Fixture Quest");
        assert_eq!(
            parsed.entries[0].exe,
            "\"D:\\\\Games\\\\Fixture Quest\\\\FixtureQuest.exe\""
        );
        assert_eq!(
            parsed.entries[0].start_dir,
            "\"D:\\\\Games\\\\Fixture Quest\""
        );
        assert_eq!(parsed.entries[1].appid, "42");
        assert_eq!(parsed.entries[1].name, "Fixture Racer");
    }

    #[test]
    fn shortcut_exe_quotes_are_stripped() {
        assert_eq!(
            shortcut_path("\"D:\\\\Games\\\\Fixture Quest\\\\FixtureQuest.exe\""),
            "D:\\\\Games\\\\Fixture Quest\\\\FixtureQuest.exe"
        );
        assert_eq!(
            shortcut_path("  \"D:\\\\Games\\\\Racer\\\\racer.exe\"  "),
            "D:\\\\Games\\\\Racer\\\\racer.exe"
        );
        assert_eq!(
            shortcut_path("D:\\\\Games\\\\Racer\\\\racer.exe"),
            "D:\\\\Games\\\\Racer\\\\racer.exe"
        );
    }

    #[test]
    fn a_malformed_shortcut_entry_is_skipped_while_good_entries_parse() {
        let good_first = shortcut_entry(
            0,
            111,
            "First Game",
            "\"C:\\\\G\\\\First.exe\"",
            "\"C:\\\\G\"",
        );
        // Entry 1 has an unknown value type (0x09) after AppName.
        let mut bad = vec![0x00];
        bad.extend(vdf_key("1"));
        bad.extend(vdf_text("AppName", "Broken Game"));
        bad.push(0x09);
        bad.extend(vdf_key("broken"));
        bad.push(0x08);
        let good_last = shortcut_entry(
            2,
            333,
            "Last Game",
            "\"C:\\\\G\\\\Last.exe\"",
            "\"C:\\\\G\"",
        );
        let data = shortcuts_file(&[good_first, bad, good_last]);
        let parsed = parse_shortcuts(&data);
        assert!(!parsed.truncated);
        assert_eq!(parsed.skipped, 1);
        let names: Vec<&str> = parsed
            .entries
            .iter()
            .map(|item| item.name.as_str())
            .collect();
        assert_eq!(names, vec!["First Game", "Last Game"]);
    }

    #[test]
    fn a_missing_empty_or_truncated_shortcuts_file_does_not_panic() {
        let root =
            std::env::temp_dir().join(format!("gh-steam-shortcuts-{}", uuid::Uuid::new_v4()));
        // Account 1 has no shortcuts.vdf; account 2 has an empty file;
        // account 3 has a file cut off in the middle of an entry.
        fs::create_dir_all(root.join("userdata").join("1").join("config"))
            .expect("missing fixture");
        let empty = root.join("userdata").join("2").join("config");
        fs::create_dir_all(&empty).expect("empty fixture");
        fs::write(empty.join("shortcuts.vdf"), b"").expect("empty file");
        let cut = root.join("userdata").join("3").join("config");
        fs::create_dir_all(&cut).expect("cut fixture");
        let mut whole = shortcuts_file(&[
            shortcut_entry(
                0,
                7,
                "Whole Game",
                "\"C:\\\\G\\\\whole.exe\"",
                "\"C:\\\\G\"",
            ),
            shortcut_entry(1, 8, "Cut Game", "\"C:\\\\G\\\\cut.exe\"", "\"C:\\\\G\""),
        ]);
        whole.truncate(whole.len() - 30);
        fs::write(cut.join("shortcuts.vdf"), &whole).expect("cut file");
        let entries = shortcuts_in(&root);
        let names: Vec<&str> = entries.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, vec!["Whole Game"]);
        // An empty file and garbage bytes give no entries and no panic.
        assert!(parse_shortcuts(b"").entries.is_empty());
        assert!(parse_shortcuts(&[0x00, 0x01, 0x02, 0xff, 0xff])
            .entries
            .is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn every_steam_account_shortcuts_file_is_read() {
        let root = std::env::temp_dir().join(format!("gh-steam-accounts-{}", uuid::Uuid::new_v4()));
        for (account, appid, name, exe) in [
            ("111", 11, "Account One Game", "C:\\\\G\\\\one.exe"),
            ("222", 22, "Account Two Game", "C:\\\\G\\\\two.exe"),
        ] {
            let config_dir = root.join("userdata").join(account).join("config");
            fs::create_dir_all(&config_dir).expect("userdata config");
            let data = shortcuts_file(&[shortcut_entry(
                0,
                appid,
                name,
                &format!("\"{exe}\""),
                "\"C:\\\\G\"",
            )]);
            fs::write(config_dir.join("shortcuts.vdf"), data).expect("shortcuts file");
        }
        let mut entries = shortcuts_in(&root);
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<&str> = entries.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, vec!["Account One Game", "Account Two Game"]);
        assert_eq!(entries[0].appid, "11");
        assert_eq!(entries[1].appid, "22");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_shortcut_entry_without_exe_and_a_text_vdf_file_are_skipped() {
        let mut missing_exe = Vec::new();
        missing_exe.push(0x00);
        missing_exe.extend(vdf_key("0"));
        missing_exe.extend(vdf_int("appid", -5));
        missing_exe.extend(vdf_text("AppName", "No Exe Game"));
        missing_exe.extend(vdf_text("StartDir", "\"C:\\\\G\""));
        missing_exe.push(0x08);
        let good = shortcut_entry(1, 7, "Good Game", "\"C:\\\\G\\\\good.exe\"", "\"C:\\\\G\"");
        let parsed = parse_shortcuts(&shortcuts_file(&[missing_exe, good]));
        assert!(!parsed.truncated);
        assert_eq!(parsed.skipped, 1);
        let names: Vec<&str> = parsed
            .entries
            .iter()
            .map(|item| item.name.as_str())
            .collect();
        assert_eq!(names, vec!["Good Game"]);
        // Valve's text VDF format is not the shortcuts format and must not panic.
        let text = br#""shortcuts" { "0" { "AppName" "Text Game" "Exe" "C:\G\text.exe" } }"#;
        let parsed = parse_shortcuts(text);
        assert!(parsed.entries.is_empty());
    }

    #[test]
    fn import_shortcuts_adds_real_games_from_shortcuts_vdf_and_rejects_missing_files() {
        let root = std::env::temp_dir().join(format!("gh-steam-import-{}", uuid::Uuid::new_v4()));
        let steam = root.join("Steam");
        let config_dir = steam.join("userdata").join("123").join("config");
        fs::create_dir_all(&config_dir).expect("userdata config");
        let data = shortcuts_file(&[
            shortcut_entry(
                0,
                111,
                "Fixture Quest",
                "\"D:\\\\Games\\\\Fixture Quest\\\\FixtureQuest.exe\"",
                "\"D:\\\\Games\\\\Fixture Quest\"",
            ),
            shortcut_entry(
                1,
                222,
                "Second Game",
                "E:\\\\Games\\\\Second.exe",
                "E:\\\\Games",
            ),
        ]);
        fs::write(config_dir.join("shortcuts.vdf"), data).expect("shortcuts file");
        let home = root.join("home");
        fs::create_dir_all(&home).expect("home");
        let shared = crate::shared::Shared::new(
            crate::config::AppPaths { root: home.clone() },
            crate::config::Config::default(),
            crate::config::GameList::load(home.join("games.json")),
            crate::store::SessionStore::load(home.join("sessions.json")),
        );
        let (added, message) = import_shortcuts_from_root(&shared, &steam).expect("import");
        assert_eq!(added, 2, "{message}");
        assert!(message.contains("Read 2 Steam shortcut(s); 2 added"));
        let rules = shared.config().active_allowed_apps();
        assert!(rules.iter().any(|rule| rule.exe == "fixturequest.exe"));
        assert!(rules.iter().any(|rule| rule.exe == "second.exe"));
        let missing = import_shortcuts_from_root(&shared, &root.join("missing")).unwrap_err();
        assert!(missing.contains("shortcuts.vdf"));
        let _ = fs::remove_dir_all(root);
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
        assert_eq!(
            map.get("name").map(String::as_str),
            Some("Counter-Strike 2")
        );
        assert_eq!(map.get("appid").map(String::as_str), Some("730"));
    }
}
