//! The Add-game picker list.
//!
//! A game is often not running when a person wants to add it. The list comes
//! from the programs Windows lists as installed, the stores' own install
//! lists, the game folders the app already knows, and the programs running
//! now. All four go through the same non-game rule, and one program path is
//! listed only once. Store rows carry their app id.
//!
//! The read happens on a worker thread when the picker opens, so the main
//! window never waits for the registry or for the game folders.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::nongames;

/// One row in the picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerEntry {
    pub name: String,
    pub path: String,
    pub appid: Option<String>,
    /// Store name from the real library row or path, when one is known.
    pub store: Option<String>,
}

/// The rows and how many programs the game rule refused.
#[derive(Clone, Debug, Default)]
pub struct PickerList {
    pub entries: Vec<PickerEntry>,
    pub hidden: usize,
}

#[derive(Clone, Debug)]
struct Candidate {
    name: String,
    path: String,
    publisher: String,
    /// A store app id makes the candidate a game without a name test.
    appid: Option<String>,
    /// Store name read from the library row, when known.
    store: Option<String>,
    /// Running is 0, a store or library row is 1, an installed program is 2.
    /// When two sources have the same path, the higher number names the row.
    priority: u8,
}

/// Read everything once. Call this from a worker thread, never the UI thread.
pub fn load(folders: &[String]) -> PickerList {
    let running = running_candidates();
    let installed = installed_candidates();
    let libraries = library_candidates(folders);
    assemble(running, installed, libraries)
}

fn running_candidates() -> Vec<Candidate> {
    let snapshot = crate::procs::current_snapshot();
    snapshot
        .entries
        .into_iter()
        .filter(|entry| !entry.exe.trim().is_empty())
        .map(|entry| {
            // The publisher is only useful inside a program folder.
            let publisher = if nongames::is_program_path(&entry.exe) {
                crate::gamedetect::file_publisher(Path::new(&entry.exe))
            } else {
                String::new()
            };
            Candidate {
                name: entry.name,
                path: entry.exe,
                publisher,
                appid: None,
                store: None,
                priority: 0,
            }
        })
        .collect()
}

/// Store install rows and the game folders the app already knows. A missing
/// folder is normal after a disk change.
fn library_candidates(folders: &[String]) -> Vec<Candidate> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    // The stores' own install lists. The scan already reads these; the picker
    // now carries the same app ids, so its rule does not need a name guess.
    for game in crate::scan::store_installs() {
        let path = game.exe_path.trim();
        if path.is_empty() {
            continue;
        }
        let appid = game.appid.filter(|id| crate::stores::is_store_appid(id));
        found.push(Candidate {
            name: game.name,
            path: path.to_string(),
            publisher: crate::gamedetect::file_publisher(Path::new(path)),
            appid,
            store: Some(game.store.clone()).filter(|store| store != "Other"),
            priority: 1,
        });
    }
    for raw in folders {
        let dir = Path::new(raw.trim());
        if !dir.is_dir() || !seen.insert(norm_path(raw)) {
            continue;
        }
        let Some(exe) = main_exe(dir) else {
            continue;
        };
        let name = dir
            .file_name()
            .map(|name| crate::gamedetect::clean_name(&name.to_string_lossy()))
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let publisher = crate::gamedetect::file_publisher(&exe);
        found.push(Candidate {
            name,
            path: exe.to_string_lossy().to_string(),
            publisher,
            appid: crate::stores::appid_from_dir(dir),
            store: None,
            priority: 1,
        });
    }
    found
}

#[cfg(windows)]
fn installed_candidates() -> Vec<Candidate> {
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    };
    use winreg::RegKey;

    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    // Both views of the machine key, then the per-user key. Do not use the
    // WOW6432Node path directly; the 32-bit view is the supported way.
    let sources = [
        (true, KEY_READ | KEY_WOW64_64KEY),
        (true, KEY_READ | KEY_WOW64_32KEY),
        (false, KEY_READ),
    ];
    let mut rows = Vec::new();
    for (machine, flags) in sources {
        let root = if machine {
            RegKey::predef(HKEY_LOCAL_MACHINE)
        } else {
            RegKey::predef(HKEY_CURRENT_USER)
        };
        let Ok(key) = root.open_subkey_with_flags(UNINSTALL, flags) else {
            continue;
        };
        for sub_name in key.enum_keys().flatten() {
            let Ok(sub) = key.open_subkey(&sub_name) else {
                continue;
            };
            if let Some(row) = registry_row(&sub) {
                rows.push(row);
            }
        }
    }
    registry_candidates(rows)
}

#[cfg(not(windows))]
fn installed_candidates() -> Vec<Candidate> {
    Vec::new()
}

/// One uninstall entry, as Windows records it. Keeping the values in one
/// plain struct lets a test build a second PC's registry list with no real
/// registry on this machine.
#[cfg(windows)]
#[derive(Clone, Debug, Default)]
struct RegistryRow {
    name: String,
    publisher: String,
    install: String,
    icon: String,
    uninstall: String,
    steam_appid: String,
    system_component: u32,
    parent_key: String,
    release_type: String,
}

#[cfg(windows)]
fn registry_row(sub: &winreg::RegKey) -> Option<RegistryRow> {
    let name = sub.get_value::<String, _>("DisplayName").ok()?;
    Some(RegistryRow {
        name,
        publisher: sub.get_value::<String, _>("Publisher").unwrap_or_default(),
        install: sub
            .get_value::<String, _>("InstallLocation")
            .unwrap_or_default(),
        icon: sub
            .get_value::<String, _>("DisplayIcon")
            .unwrap_or_default(),
        uninstall: sub
            .get_value::<String, _>("UninstallString")
            .unwrap_or_default(),
        steam_appid: sub
            .get_value::<String, _>("Steam AppId")
            .unwrap_or_default(),
        system_component: sub.get_value::<u32, _>("SystemComponent").unwrap_or(0),
        parent_key: sub
            .get_value::<String, _>("ParentKeyName")
            .unwrap_or_default(),
        release_type: sub
            .get_value::<String, _>("ReleaseType")
            .unwrap_or_default(),
    })
}

#[cfg(windows)]
fn registry_candidates(rows: Vec<RegistryRow>) -> Vec<Candidate> {
    let mut found = Vec::new();
    for row in rows {
        if let Some(candidate) = registry_candidate(row) {
            found.push(candidate);
        }
    }
    found
}

#[cfg(windows)]
fn registry_candidate(row: RegistryRow) -> Option<Candidate> {
    let name = row.name.trim();
    // A component is often named after its own file. A game has a title.
    if name.is_empty() || name.to_lowercase().ends_with(".exe") {
        return None;
    }
    // Windows components, updates and patches are not games.
    let release = row.release_type.to_lowercase();
    if row.system_component == 1
        || !row.parent_key.trim().is_empty()
        || release.contains("update")
        || release.contains("hotfix")
    {
        return None;
    }
    if is_system_package(name) {
        return None;
    }
    let exe = program_path(&row.install, &row.icon, &row.uninstall)?;
    let appid = Some(row.steam_appid.trim().to_string())
        .filter(|id| crate::stores::is_store_appid(id))
        .or_else(|| exe.parent().and_then(crate::stores::appid_from_dir));
    let label = crate::gamedetect::clean_name(name);
    let label = if label.is_empty() {
        name.to_string()
    } else {
        label
    };
    Some(Candidate {
        name: label,
        path: exe.to_string_lossy().to_string(),
        publisher: row.publisher,
        appid,
        store: (!row.steam_appid.trim().is_empty()).then(|| "Steam".to_string()),
        priority: 2,
    })
}

/// The program to add for one uninstall entry. A real file must exist; an
/// entry with only an icon resource or an uninstall command is left out.
#[cfg(windows)]
fn program_path(install: &str, icon: &str, uninstall: &str) -> Option<std::path::PathBuf> {
    let install_dir = trimmed_dir(install);
    let icon_exe = icon_path(icon).filter(|path| is_exe(path));
    let uninstall_dir = uninstall_dir(uninstall);
    let dir = install_dir
        .or_else(|| {
            icon_exe
                .as_ref()
                .and_then(|path| path.parent())
                .filter(|path| path.is_dir())
                .map(Path::to_path_buf)
        })
        .or(uninstall_dir)?;
    // The icon is usually the app's own exe. When it is an icon resource or a
    // helper, use the main exe in the install folder instead.
    let icon_exe = icon_exe.filter(|path| !is_helper_exe(path));
    let main = icon_exe.or_else(|| main_exe(&dir));
    main.filter(|exe| exe.is_file())
}

#[cfg(windows)]
fn trimmed_dir(raw: &str) -> Option<std::path::PathBuf> {
    let text = raw.trim().trim_matches('"');
    let path = std::path::PathBuf::from(text);
    path.is_dir().then_some(path)
}

#[cfg(windows)]
fn icon_path(raw: &str) -> Option<std::path::PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    // "C:\App\app.exe,0" and "C:\App\app.ico" are both common.
    let base = match raw.rsplit_once(',') {
        Some((left, right)) if right.trim().chars().all(|ch| ch.is_ascii_digit()) => left,
        _ => raw,
    };
    let path = std::path::PathBuf::from(base.trim().trim_matches('"').trim_start_matches('@'));
    path.is_file().then_some(path)
}

#[cfg(windows)]
fn is_exe(path: &Path) -> bool {
    path.extension()
        .map(|ext| ext.to_string_lossy().eq_ignore_ascii_case("exe"))
        .unwrap_or(false)
}

/// The game exe, not a console or crash tool that happens to be larger.
fn main_exe(dir: &Path) -> Option<std::path::PathBuf> {
    let exe = crate::scan::find_main_exe(dir)?;
    #[cfg(windows)]
    if is_helper_exe(&exe) {
        return sibling_program(&exe).or(Some(exe));
    }
    Some(exe)
}

#[cfg(windows)]
fn sibling_program(exe: &Path) -> Option<std::path::PathBuf> {
    let parent = exe.parent()?;
    std::fs::read_dir(parent)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_exe(path) && !is_helper_exe(path))
        .max_by_key(|path| std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0))
}

#[cfg(windows)]
fn is_helper_exe(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    const PARTS: &[&str] = &[
        "console",
        "server",
        "editor",
        "tool",
        "debug",
        "crash",
        "report",
        "helper",
        "service",
        "launcher",
        "config",
        "setup",
        "install",
        "uninstall",
        "unins",
        "update",
        "updater",
        "patcher",
        "redist",
    ];
    PARTS.iter().any(|part| stem.contains(part))
}

#[cfg(windows)]
fn uninstall_dir(raw: &str) -> Option<std::path::PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let exe = if let Some(rest) = raw.strip_prefix('"') {
        rest.split('"').next()
    } else {
        raw.split_whitespace().next()
    }?;
    let lower = exe.to_lowercase();
    if lower.contains("msiexec") || lower.contains("rundll32") {
        return None;
    }
    let path = std::path::PathBuf::from(exe);
    let dir = path.parent().filter(|dir| dir.is_dir())?;
    // A system or tool-folder uninstaller is not the game folder.
    if nongames::reason_for_path(&dir.to_string_lossy()).is_some() {
        return None;
    }
    Some(dir.to_path_buf())
}

/// Merge the three sources by program path, then run the game rule on each.
fn assemble(
    running: Vec<Candidate>,
    installed: Vec<Candidate>,
    libraries: Vec<Candidate>,
) -> PickerList {
    let mut best: HashMap<String, Candidate> = HashMap::new();
    for candidate in running.into_iter().chain(libraries).chain(installed) {
        let path = candidate.path.trim();
        if path.is_empty() || is_own_program(&candidate.name, path) {
            continue;
        }
        if is_system_package(&candidate.name) || is_system_path(path) {
            continue;
        }
        let key = norm_path(path);
        if key.is_empty() {
            continue;
        }
        // The scan reads a store id from the program folder. Read the same id
        // here, so the picker and the scan use one app id check.
        let mut candidate = candidate;
        if !candidate
            .appid
            .as_deref()
            .is_some_and(crate::stores::is_store_appid)
        {
            candidate.appid = crate::stores::appid_from_dir(Path::new(&candidate.path));
        }
        if candidate
            .store
            .as_deref()
            .map(|store| store.is_empty() || store == "Other")
            .unwrap_or(true)
        {
            let inferred = crate::stores::from_path(&candidate.path);
            if inferred != "Other" {
                candidate.store = Some(inferred);
            }
        }
        match best.get(&key) {
            Some(current) if current.priority >= candidate.priority => {}
            _ => {
                best.insert(key, candidate);
            }
        }
    }
    // One store id is one game. A program in the same folder as a store row
    // carries the same id, because the scan reads the folder the same way.
    let folder_ids = folder_appids(&best);
    let mut merged: HashMap<String, Candidate> = HashMap::new();
    for mut candidate in best.into_values() {
        let has_id = candidate
            .appid
            .as_deref()
            .is_some_and(crate::stores::is_store_appid);
        if !has_id {
            if let Some(id) =
                norm_parent(&candidate.path).and_then(|folder| folder_ids.get(&folder).cloned())
            {
                candidate.appid = Some(id);
            }
        }
        let key = candidate
            .appid
            .as_deref()
            .filter(|id| crate::stores::is_store_appid(id))
            .map(|id| format!("id:{id}"))
            .unwrap_or_else(|| format!("path:{}", norm_path(&candidate.path)));
        match merged.get(&key) {
            Some(current) if !better_row(&candidate, current) => {}
            _ => {
                merged.insert(key, candidate);
            }
        }
    }
    let mut hidden = 0usize;
    let mut entries = Vec::new();
    for candidate in merged.into_values() {
        let trusted = candidate
            .appid
            .as_deref()
            .is_some_and(crate::stores::is_store_appid)
            || crate::stores::has_store_manifest(Path::new(&candidate.path));
        if let Some(reason) = refusal(
            &candidate.name,
            &candidate.publisher,
            &candidate.path,
            trusted,
            candidate.appid.as_deref(),
        ) {
            // The Titles card lists every program the rule refuses.
            nongames::note_skipped(&candidate.name, reason);
            hidden += 1;
        } else {
            entries.push(PickerEntry {
                name: candidate.name,
                path: crate::scan::display_path(Path::new(&candidate.path)),
                appid: candidate.appid,
                store: candidate.store,
            });
        }
    }
    entries.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    PickerList { entries, hidden }
}

/// The folder that holds a program, lowercased.
fn norm_parent(path: &str) -> Option<String> {
    let path = norm_path(path);
    path.rsplit_once('\\').map(|(folder, _)| folder.to_string())
}

/// The store ids that the rows already carry, by program folder.
fn folder_appids(candidates: &HashMap<String, Candidate>) -> HashMap<String, String> {
    let mut ids = HashMap::new();
    for candidate in candidates.values() {
        let Some(appid) = candidate
            .appid
            .as_deref()
            .filter(|id| crate::stores::is_store_appid(id))
        else {
            continue;
        };
        if let Some(folder) = norm_parent(&candidate.path) {
            ids.entry(folder).or_insert_with(|| appid.to_string());
        }
    }
    ids
}

fn helper_rank(path: &str) -> u8 {
    #[cfg(windows)]
    {
        u8::from(is_helper_exe(Path::new(path)))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        0
    }
}

/// Pick the row to keep for one game. The game's own exe beats a console or
/// crash helper, then the source with the higher priority wins, then the
/// shorter path and its text, so the result never depends on map order.
fn better_row(new: &Candidate, current: &Candidate) -> bool {
    match helper_rank(&new.path).cmp(&helper_rank(&current.path)) {
        std::cmp::Ordering::Less => return true,
        std::cmp::Ordering::Greater => return false,
        std::cmp::Ordering::Equal => {}
    }
    if new.priority != current.priority {
        return new.priority > current.priority;
    }
    let new_path = norm_path(&new.path);
    let current_path = norm_path(&current.path);
    (new_path.len(), new_path.as_str()) < (current_path.len(), current_path.as_str())
}

/// The shared game rule for a picker row. The four negative checks run first;
/// then the positive game signal. The display name decides first; the
/// executable name is a second chance, so a mislabelled VLC entry stays out.
fn refusal(
    name: &str,
    publisher: &str,
    path: &str,
    trusted: bool,
    appid: Option<&str>,
) -> Option<&'static str> {
    if let Some(reason) = nongames::reason_for_install(name, publisher, path) {
        return Some(reason);
    }
    if nongames::looks_like_game_with_id(name, publisher, path, trusted, appid) {
        return None;
    }
    let exe = Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy());
    if let Some(exe) = exe {
        if !exe.eq_ignore_ascii_case(name) {
            if let Some(reason) = nongames::reason_for_install(&exe, publisher, path) {
                return Some(reason);
            }
            if nongames::looks_like_game_with_id(&exe, publisher, path, trusted, appid) {
                return None;
            }
        }
    }
    Some("not a game")
}

/// Runtime, redistributable, update, SDK and driver packages are not games.
/// A real title is never removed by the game rule for matching these words.
pub fn is_system_package(name: &str) -> bool {
    let name = nongames::norm(name);
    if name.is_empty() {
        return true;
    }
    const PARTS: &[&str] = &[
        "runtime",
        "openjdk",
        " jdk",
        "jdk ",
        "redistributable",
        "visual c++",
        "net runtime",
        "directx",
        "update for",
        "update helper",
        "security update",
        "hotfix",
        "service pack",
        "language pack",
        "software development kit",
        " sdk",
        "sdk ",
        "windows sdk",
        "driver package",
        "graphics driver",
        "display driver",
        "audio driver",
        "sound driver",
        "chipset",
        "driver updater",
        "driver support",
        "driver installer",
        "windows driver",
        "system software",
        "support software",
        "compatibility pack",
        "windows feature",
    ];
    if PARTS.iter().any(|part| name.contains(part)) {
        return true;
    }
    matches!(
        name.rsplit(' ').next().unwrap_or_default(),
        "update" | "updater" | "sdk" | "runtime"
    )
}

/// A Windows component or a package-cache entry, never a game.
fn is_system_path(path: &str) -> bool {
    let path = path.replace('/', "\\").to_lowercase();
    path.contains("\\windowsapps\\") || path.contains("\\package cache\\")
}

fn is_own_program(name: &str, path: &str) -> bool {
    let stem = Path::new(name)
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if stem.starts_with("gamehours") || stem.starts_with("game hours") {
        return true;
    }
    std::env::current_exe()
        .ok()
        .is_some_and(|own| norm_path(&own.to_string_lossy()) == norm_path(path))
}

fn norm_path(path: &str) -> String {
    crate::scan::display_path(Path::new(path))
        .trim_end_matches('\\')
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(name: &str, path: &str) -> Candidate {
        Candidate {
            name: name.into(),
            path: path.into(),
            publisher: "Some Studio".into(),
            appid: None,
            store: None,
            priority: 1,
        }
    }

    fn installed(name: &str, path: &str) -> Candidate {
        Candidate {
            priority: 2,
            ..candidate(name, path)
        }
    }

    fn installed_by(name: &str, publisher: &str, path: &str) -> Candidate {
        Candidate {
            name: name.into(),
            path: path.into(),
            publisher: publisher.into(),
            appid: None,
            store: None,
            priority: 2,
        }
    }

    fn store_candidate(name: &str, path: &str, appid: &str) -> Candidate {
        Candidate {
            name: name.into(),
            path: path.into(),
            publisher: "Some Studio".into(),
            appid: Some(appid.into()),
            store: None,
            priority: 1,
        }
    }

    #[test]
    fn general_tools_are_not_offered() {
        let tools = vec![
            installed_by("FFmpeg", "Gyan", r"D:\Tools\ffmpeg\bin\ffmpeg.exe"),
            installed_by(
                "GitHub Desktop",
                "GitHub, Inc.",
                r"C:\Users\Example\AppData\Local\GitHubDesktop\GitHubDesktop.exe",
            ),
            installed_by(
                "MySQL Server 8.0",
                "Oracle Corporation",
                r"C:\Program Files\MySQL\MySQL Server 8.0\bin\mysql.exe",
            ),
            installed_by(
                "qBittorrent",
                "The qBittorrent project",
                r"C:\Program Files\qBittorrent\qbittorrent.exe",
            ),
            installed_by(
                "VLC media player",
                "VideoLAN",
                r"C:\Program Files\VideoLAN\VLC\vlc.exe",
            ),
        ];
        let list = assemble(Vec::new(), tools, Vec::new());
        assert!(list.entries.is_empty(), "{:?}", list.entries);
        assert_eq!(list.hidden, 5);
    }

    #[test]
    fn a_store_appid_can_admit_a_plain_folder_game() {
        let list = assemble(
            Vec::new(),
            Vec::new(),
            vec![store_candidate(
                "Console Wars",
                r"D:\Plain Games\Console Wars\ConsoleWars.exe",
                "fixture-appid-42",
            )],
        );
        assert_eq!(list.entries.len(), 1, "{:?}", list.entries);
        assert_eq!(list.entries[0].appid.as_deref(), Some("fixture-appid-42"));
    }

    #[test]
    fn second_pc_fixture_keeps_store_games_and_refuses_tools() {
        let root = std::env::temp_dir().join(format!("gh-picker-pc2-{}", uuid::Uuid::new_v4()));
        let paths = make_second_pc_fixture(&root);
        let games = vec![
            store_candidate("Fixture Quest", &paths[0], "900001"),
            store_candidate("Epic Fixture", &paths[1], "EpicFixtureApp"),
            store_candidate("GOG Fixture", &paths[2], "1207658924"),
            candidate("Copied Game", &paths[3]),
            candidate("Copied Game", &paths[4]),
        ];
        let tools = vec![
            installed_by("FFmpeg", "Gyan", &paths[5]),
            installed_by("GitHub Desktop", "GitHub, Inc.", &paths[6]),
            installed_by("MySQL Server 8.0", "Oracle Corporation", &paths[7]),
            installed_by("qBittorrent", "The qBittorrent project", &paths[8]),
            installed_by("VLC media player", "VideoLAN", &paths[9]),
        ];
        let list = assemble(Vec::new(), tools, games);
        let names = list
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>();
        assert!(names.contains(&"Fixture Quest"));
        assert!(names.contains(&"Epic Fixture"));
        assert!(names.contains(&"GOG Fixture"));
        assert_eq!(
            names.iter().filter(|name| **name == "Copied Game").count(),
            2
        );
        assert_eq!(list.hidden, 5, "{:?}", list.entries);
        let _ = std::fs::remove_dir_all(root);
    }

    /// A second person's machine, built only from temporary folders. No path
    /// or name comes from the developer's PC.
    fn make_second_pc_fixture(root: &Path) -> Vec<String> {
        let files = [
            (
                "SteamLibrary/steamapps/common/Fixture Quest/FixtureQuest.exe",
                "steam",
            ),
            ("Epic Games/EpicFixture/EpicFixture.exe", "epic"),
            ("GOG Games/GOGFixture/GOGFixture.exe", "gog"),
            ("Plain Games/Copy A/CopiedGame.exe", "plain"),
            ("Plain Games/Copy B/CopiedGame.exe", "plain"),
            ("Tools/ffmpeg/ffmpeg.exe", "tool"),
            ("Tools/GitHubDesktop/GitHubDesktop.exe", "tool"),
            ("Tools/MySQL/mysql.exe", "tool"),
            ("Tools/qBittorrent/qbittorrent.exe", "tool"),
            ("Tools/VLC/vlc.exe", "tool"),
        ];
        let mut paths = Vec::new();
        for (relative, _) in files {
            let path = root.join(relative.replace('/', "\\"));
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).expect("fixture folder");
            }
            std::fs::write(&path, vec![0u8; 32]).expect("fixture file");
            paths.push(path.to_string_lossy().to_string());
        }
        paths
    }

    #[test]
    fn a_picker_candidate_reads_the_same_store_id_as_the_scan() {
        let root = std::env::temp_dir().join(format!("gh-picker-appid-{}", uuid::Uuid::new_v4()));
        let with_id = root.join("WithId");
        let without = root.join("WithoutId");
        for dir in [&with_id, &without] {
            std::fs::create_dir_all(dir).expect("fixture folder");
            std::fs::write(dir.join("Flux.exe"), vec![0u8; 64]).expect("fixture exe");
        }
        std::fs::write(with_id.join("steam_appid.txt"), "900123").expect("appid");
        let game = |dir: &Path| Candidate {
            name: "Flux".into(),
            path: dir.join("Flux.exe").to_string_lossy().to_string(),
            publisher: "Fixture Devices".into(),
            appid: None,
            store: None,
            priority: 0,
        };
        let list = assemble(vec![game(&with_id), game(&without)], Vec::new(), Vec::new());
        assert_eq!(list.entries.len(), 1, "{:?}", list.entries);
        assert_eq!(list.entries[0].appid.as_deref(), Some("900123"));
        assert_eq!(list.hidden, 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_game_found_by_two_routes_merges_on_its_store_id() {
        // The same install, listed by Windows and by Steam. The paths differ
        // only in case and in the helper exe, and only the store row knows id
        // 730. The picker must show one row, with the game's own exe.
        let installed = installed_by(
            "Counter-Strike 2",
            "Valve Corporation",
            r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
        );
        let store = store_candidate(
            "Counter-Strike 2",
            r"c:\program files (x86)\steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\console2.exe",
            "730",
        );
        let list = assemble(Vec::new(), vec![installed], vec![store]);
        assert_eq!(list.entries.len(), 1, "{:?}", list.entries);
        assert_eq!(list.entries[0].appid.as_deref(), Some("730"));
        assert!(
            list.entries[0].path.to_lowercase().ends_with("cs2.exe"),
            "{:?}",
            list.entries
        );
        assert_eq!(list.hidden, 0);
    }

    #[test]
    fn a_git_command_tool_is_not_offered() {
        let tool = installed_by(
            "tail",
            "",
            r"C:\Users\Example\AppData\Local\Programs\ExampleApp\resources\git\usr\bin\tail.exe",
        );
        let list = assemble(Vec::new(), vec![tool], Vec::new());
        assert!(list.entries.is_empty(), "{:?}", list.entries);
        assert_eq!(list.hidden, 1);
    }

    #[cfg(windows)]
    #[test]
    fn a_second_pc_registry_list_keeps_games_and_refuses_tools() {
        let root = std::env::temp_dir().join(format!("gh-picker-pc2-reg-{}", uuid::Uuid::new_v4()));
        let home = root.join("Users").join("FixturePerson");
        let game_dir = home
            .join("AppData")
            .join("Local")
            .join("Programs")
            .join("Fixture Quest");
        let vlc_dir = home.join("AppData").join("Local").join("VLC");
        let driver_dir = home
            .join("AppData")
            .join("Local")
            .join("Fixture Devices")
            .join("Display");
        for dir in [&game_dir, &vlc_dir, &driver_dir] {
            std::fs::create_dir_all(dir).expect("fixture folder");
        }
        let game_exe = game_dir.join("FixtureQuest.exe");
        let vlc_exe = vlc_dir.join("vlc.exe");
        let driver_exe = driver_dir.join("FixtureDisplay.exe");
        for exe in [&game_exe, &vlc_exe, &driver_exe] {
            std::fs::write(exe, vec![0u8; 64]).expect("fixture exe");
        }
        let rows = vec![
            RegistryRow {
                name: "Fixture Quest".into(),
                publisher: "Fixture Studio".into(),
                install: game_dir.to_string_lossy().to_string(),
                icon: game_exe.to_string_lossy().to_string(),
                ..RegistryRow::default()
            },
            RegistryRow {
                name: "VLC media player".into(),
                publisher: "VideoLAN".into(),
                install: vlc_dir.to_string_lossy().to_string(),
                icon: vlc_exe.to_string_lossy().to_string(),
                ..RegistryRow::default()
            },
            RegistryRow {
                name: "Fixture Graphics Driver".into(),
                publisher: "Fixture Devices".into(),
                install: driver_dir.to_string_lossy().to_string(),
                icon: driver_exe.to_string_lossy().to_string(),
                ..RegistryRow::default()
            },
            RegistryRow {
                name: "Fixture Quest Update".into(),
                publisher: "Fixture Studio".into(),
                install: game_dir.to_string_lossy().to_string(),
                icon: game_exe.to_string_lossy().to_string(),
                release_type: "Update".into(),
                ..RegistryRow::default()
            },
        ];
        let candidates = registry_candidates(rows);
        assert_eq!(
            candidates.len(),
            2,
            "the update and the driver are dropped as system packages"
        );
        let list = assemble(Vec::new(), candidates, Vec::new());
        let names = list
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["Fixture Quest"], "{:?}", list.entries);
        assert_eq!(list.hidden, 1, "VLC stays out of the picker");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_real_games_are_still_offered() {
        let list = assemble(
            Vec::new(),
            vec![
                installed_by(
                    "Counter-Strike 2",
                    "Valve Corporation",
                    r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
                ),
                installed_by(
                    "Euro Truck Simulator 2",
                    "SCS Software",
                    r"D:\Games\Euro Truck Simulator 2 Latest\bin\win_x64\eurotrucks2.exe",
                ),
            ],
            Vec::new(),
        );
        let names = list
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["Counter-Strike 2", "Euro Truck Simulator 2"]);
        assert_eq!(list.hidden, 0);
    }

    #[test]
    fn the_games_in_the_library_are_still_offered() {
        let games = [
            ("Elden Ring", "FromSoftware"),
            ("Cyberpunk 2077", "CD Projekt Red"),
            ("Hades II", "Supergiant Games"),
            ("Terraria", "Re-Logic"),
            ("Red Dead Redemption 2", "Rockstar Games"),
            ("Hollow Knight", "Team Cherry"),
            ("Baldur's Gate 3", "Larian Studios"),
            ("Stardew Valley", "ConcernedApe"),
            ("DOOM Eternal", "Bethesda Softworks"),
            ("Factorio", "Wube Software"),
        ];
        let candidates = games
            .iter()
            .map(|(name, publisher)| {
                installed_by(
                    name,
                    publisher,
                    &format!(r"D:\SteamLibrary\steamapps\common\{name}\{name}.exe"),
                )
            })
            .collect();
        let list = assemble(Vec::new(), candidates, Vec::new());
        assert_eq!(list.entries.len(), 10, "{:?}", list.entries);
    }

    #[test]
    fn an_installed_game_that_is_not_running_is_listed() {
        let path = r"C:\Program Files\Some Studio\Some Game\SomeGame.exe";
        let list = assemble(Vec::new(), vec![installed("Some Game", path)], Vec::new());
        assert_eq!(list.entries.len(), 1);
        assert_eq!(list.entries[0].name, "Some Game");
        assert_eq!(list.hidden, 0);
    }

    #[test]
    fn a_game_that_is_running_and_installed_is_listed_once() {
        let path = r"C:\Program Files\Some Studio\Some Game\SomeGame.exe";
        let list = assemble(
            vec![candidate("SomeGame.exe", path)],
            vec![installed("Some Game", path)],
            Vec::new(),
        );
        assert_eq!(list.entries.len(), 1);
        assert_eq!(list.entries[0].name, "Some Game");
    }

    #[test]
    fn vlc_and_an_antivirus_entry_are_refused() {
        let list = assemble(
            Vec::new(),
            vec![
                installed("VLC media player", r"C:\Program Files\VideoLAN\VLC\vlc.exe"),
                installed(
                    "Avast Free Antivirus",
                    r"C:\Program Files\Avast Software\Avast\AvastUI.exe",
                ),
            ],
            Vec::new(),
        );
        assert!(list.entries.is_empty(), "{:?}", list.entries);
        assert_eq!(list.hidden, 2);
    }

    #[test]
    fn a_redistributable_is_skipped() {
        let list = assemble(
            Vec::new(),
            vec![installed(
                "Microsoft Visual C++ 2015-2022 Redistributable (x64)",
                r"C:\Program Files\Microsoft Visual Studio\VC\vc_redist.x64.exe",
            )],
            Vec::new(),
        );
        assert!(list.entries.is_empty());
        assert_eq!(list.hidden, 0);
    }

    #[cfg(windows)]
    #[test]
    fn a_console_tool_does_not_hide_the_game_exe() {
        let dir = std::env::temp_dir().join(format!("gh-picker-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        std::fs::write(dir.join("vconsole2.exe"), vec![0u8; 200]).expect("write");
        std::fs::write(dir.join("cs2.exe"), vec![0u8; 100]).expect("write");
        let exe = program_path(&dir.to_string_lossy(), "", "").expect("a program");
        assert!(
            exe.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("cs2.exe")),
            "{exe:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn picker_rows_keep_the_store_name_from_the_library_or_path() {
        let list = assemble(
            vec![candidate(
                "Forza Horizon 5",
                r"C:\XboxGames\Forza Horizon 5\ForzaHorizon5.exe",
            )],
            Vec::new(),
            vec![store_candidate(
                "Hades II",
                r"D:\SteamLibrary\steamapps\common\Hades II\Hades2.exe",
                "1145350",
            )],
        );
        let hades = list
            .entries
            .iter()
            .find(|entry| entry.name == "Hades II")
            .expect("Hades II row");
        assert_eq!(hades.store.as_deref(), Some("Steam"));
        let forza = list
            .entries
            .iter()
            .find(|entry| entry.name == "Forza Horizon 5")
            .expect("Forza row");
        assert_eq!(forza.store.as_deref(), Some("Xbox"));
    }

    #[test]
    fn a_game_with_driver_in_its_name_is_not_a_system_package() {
        assert!(!is_system_package("Driver San Francisco"));
        assert!(!is_system_package("Need for Speed: Hot Pursuit"));
        assert!(is_system_package("NVIDIA Graphics Driver 566.36"));
        assert!(is_system_package("Windows Software Development Kit"));
    }
}
