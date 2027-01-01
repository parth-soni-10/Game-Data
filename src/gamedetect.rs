use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use sha1::{Digest, Sha1};

use crate::procs::{ProcEntry, Snapshot};

// ---------------------------------------------------------------- exclusions

// The one list of known non-games lives in `nongames`. These aliases keep the
// detector readable; nothing else may hold a second copy.
const NON_GAME_COMPANIES: &[&str] = crate::nongames::PUBLISHERS;
#[cfg(test)]
const NON_GAME_NAMES: &[&str] = crate::nongames::KNOWN;

const GAME_PATH_HINTS: &[&str] = &[
    "\\steamapps\\common\\",
    "\\steamapps\\workshop\\",
    "\\steamapps\\downloading\\",
    "\\epic games\\",
    "\\gog games\\",
    "\\gog galaxy\\games\\",
    "\\xboxgames\\",
    "\\modifiablewindowsapps\\",
    "\\riot games\\",
    "\\ubisoft game launcher\\games\\",
    "\\ubisoft\\",
    "\\ea games\\",
    "\\origin games\\",
    "\\battle.net\\",
    "\\rockstar games\\",
    "\\amazon games\\",
    "\\itch.io\\",
    "\\my games\\",
    "\\gamelibrary\\",
    "\\game library\\",
    "\\games\\",
    "\\game\\",
    "\\yoyo games\\",
];

const CRACK_HINTS: &[&str] = &[
    "fitgirl",
    "dodi",
    "repack",
    "codex",
    "plaza",
    "skidrow",
    "empress",
    "razor1911",
    "reloaded",
    "prophet",
    "cpy",
    "goldberg",
    "steamemu",
    "onlinefix",
    "crack",
    "cracked",
    "elamigos",
    "masquerade",
    "tenoke",
    "gog-games",
    "rune",
    "hoodlum",
];

const GAME_WINDOW_CLASSES: &[&str] = &[
    "unitywndclass",
    "unrealwindow",
    "sdl_app",
    "glfw30",
    "glfw40",
    "valve001",
    "riotwindowclass",
    "launchunrealuwindowsclient",
    "eaglwindow",
    "cryengine",
    "gamewindowclass",
    "sfml",
    "aalayerwindow",
    "bwengine",
];

const THREE_D_MODULES: &[&str] = &[
    "d3d9.dll",
    "d3d10.dll",
    "d3d11.dll",
    "d3d12.dll",
    "dxgi.dll",
    "opengl32.dll",
    "vulkan-1.dll",
    "d3d8.dll",
    "ddraw.dll",
];
const ENGINE_MODULES: &[&str] = &[
    "unityplayer.dll",
    "ue4-",
    "ue5-",
    "mono-2.0",
    "gameassembly.dll",
    "cryengine",
];
const GAME_MODULES: &[&str] = &[
    "steam_api.dll",
    "steam_api64.dll",
    "gameoverlayrenderer",
    "xinput",
    "bink2",
    "fmod",
    "wwise",
    "sdl2.dll",
    "sdl.dll",
    "sfml",
    "allegro",
    "godot",
    "libgdx",
    "openal32.dll",
];
const ANTICHEAT_MODULES: &[&str] = &[
    "easyanticheat",
    "battleye",
    "vgk",
    "vanguard",
    "nprotect",
    "anticheat",
];
const GENERIC_FOLDERS: &[&str] = &[
    "bin",
    "binaries",
    "win64",
    "win32",
    "x64",
    "x86",
    "game",
    "data",
    "content",
    "engine",
    "build",
    "release",
    "debug",
    "platforms",
    "assets",
    "shipping",
    "retail",
    "app",
    "application",
    "program files",
    "program files (x86)",
    "steamapps",
    "common",
    "games",
    "game files",
    "client",
];

const EMULATORS: &[&str] = &[
    "retroarch",
    "retroarch_debug",
    "dolphin",
    "dolphin-emu",
    "pcsx2",
    "pcsx2-qt",
    "rpcs3",
    "yuzu",
    "yuzu-cmd",
    "ryujinx",
    "citra",
    "citra-qt",
    "ppsspp",
    "ppssppwindows",
    "ppssppwindows64",
    "project64",
    "project64k",
    "mupen64",
    "mupen64plus",
    "snes9x",
    "snes9x-x64",
    "mgba",
    "visualboyadvance",
    "visualboyadvance-m",
    "duckstation",
    "xemu",
    "cemu",
    "xenia",
    "vita3k",
    "shadps4",
    "melonds",
    "desmume",
    "flycast",
    "gzdoom",
    "zdoom",
    "lzdoom",
    "prboom",
    "chocolate-doom",
    "mame",
    "mame64",
    "fbneo",
    "mednafen",
    "sameboy",
    "bsnes",
    "higan",
    "ares",
    "kegs",
    "dosbox",
    "dosbox-x",
    "scummvm",
    "openemu",
];

const SCORE_THRESHOLD: i32 = 8;
const MODULE_TTL: Duration = Duration::from_secs(90);
const FILE_CACHE_TTL: Duration = Duration::from_secs(600);
const RECENT_SECONDS: Duration = Duration::from_secs(900);

#[derive(Clone, Debug)]
pub struct AutoGame {
    pub key: String,
    pub name: String,
    /// Raw visible window title, used to match the known-games list.
    pub window_title: String,
    /// True when the process owns a visible window right now.
    pub has_visible_window: bool,
    pub exe_path: String,
    pub score: i32,
    pub reasons: Vec<String>,
    pub store: String,
}

#[derive(Clone, Debug)]
struct Recent {
    game: AutoGame,
    last_seen: Instant,
}

/// A recent entry that is a helper or overlay identity must never be handed
/// to a real game through the splash/process chain.
fn chain_recent_is_non_game(recent: &Recent) -> bool {
    let name = recent.game.name.as_str();
    crate::nongames::reason_for_process(name).is_some() || crate::nongames::is_non_game_title(name)
}

#[derive(Clone, Debug, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
struct WindowInfo {
    title: String,
    class_name: String,
    width: i32,
    height: i32,
    fullscreen: bool,
    foreground: bool,
    visible: bool,
}

struct ProcessContext<'a, 'b> {
    windows: &'a HashMap<u32, WindowInfo>,
    children: &'a HashMap<u32, Vec<&'b ProcEntry>>,
    by_pid: &'a HashMap<u32, &'b ProcEntry>,
    suppressed_children: &'a HashSet<u32>,
}

pub struct AutoDetector {
    recent: HashMap<String, Recent>,
    /// Process id -> game key for the current/recent chain, so splash windows
    /// and child processes stay on one session key and display name.
    recent_pids: HashMap<u32, (String, Instant)>,
    modules: HashMap<(u32, u64), (Instant, HashSet<String>)>,
    versions: HashMap<PathBuf, (Instant, HashMap<String, String>)>,
    game_files: HashMap<PathBuf, (Instant, bool)>,
    chromium: HashMap<PathBuf, (Instant, bool)>,
    windows_games: HashMap<PathBuf, (Instant, bool)>,
    last_prune: Instant,
}

impl AutoDetector {
    pub fn new() -> Self {
        Self {
            recent: HashMap::new(),
            recent_pids: HashMap::new(),
            modules: HashMap::new(),
            versions: HashMap::new(),
            game_files: HashMap::new(),
            chromium: HashMap::new(),
            windows_games: HashMap::new(),
            last_prune: Instant::now(),
        }
    }

    pub fn games(
        &mut self,
        snapshot: &Snapshot,
        ignored_names: &[String],
        ignored_paths: &[String],
        aggressive: bool,
        user_rules: &[crate::userrules::UserGameRule],
    ) -> Vec<AutoGame> {
        let windows = collect_windows();
        let games =
            self.games_with_windows(snapshot, &windows, ignored_names, ignored_paths, aggressive);
        apply_user_rules_with_windows(snapshot, games, user_rules, &windows)
    }

    fn games_with_windows(
        &mut self,
        snapshot: &Snapshot,
        windows: &HashMap<u32, WindowInfo>,
        ignored_names: &[String],
        ignored_paths: &[String],
        aggressive: bool,
    ) -> Vec<AutoGame> {
        let ignored_names = ignored_names
            .iter()
            .map(|name| name.to_lowercase())
            .collect::<HashSet<_>>();
        let ignored_paths = ignored_paths
            .iter()
            .map(|path| norm_path(path))
            .filter(|path| !path.is_empty())
            .collect::<Vec<_>>();
        let mut children: HashMap<u32, Vec<&ProcEntry>> = HashMap::new();
        for entry in &snapshot.entries {
            if let Some(parent) = entry.parent_pid {
                children.entry(parent).or_default().push(entry);
            }
        }
        let suppressed_children = launcher_suppressed_children(snapshot, windows, &children);
        let by_pid = snapshot
            .entries
            .iter()
            .map(|entry| (entry.pid, entry))
            .collect::<HashMap<_, _>>();
        let context = ProcessContext {
            windows,
            children: &children,
            by_pid: &by_pid,
            suppressed_children: &suppressed_children,
        };
        let now = Instant::now();
        // Parents start before their children, so evaluating oldest first
        // lets a splash/child process inherit the game key from its parent in
        // the same scan.
        let mut ordered = snapshot.entries.iter().collect::<Vec<_>>();
        ordered.sort_by_key(|entry| (entry.start_time, entry.pid));
        for entry in ordered {
            self.evaluate(
                entry,
                &context,
                &ignored_names,
                &ignored_paths,
                aggressive,
                now,
            );
        }
        self.prune(now);
        self.recent
            .values()
            .map(|recent| recent.game.clone())
            .collect()
    }

    fn evaluate(
        &mut self,
        proc: &ProcEntry,
        context: &ProcessContext<'_, '_>,
        ignored_names: &HashSet<String>,
        ignored_paths: &[String],
        aggressive: bool,
        now: Instant,
    ) {
        let windows = context.windows;
        let win_title = windows
            .get(&proc.pid)
            .map(|window| window.title.as_str())
            .unwrap_or("");
        let children = context.children;
        let suppressed_children = context.suppressed_children;
        let name_lower = proc.name.to_lowercase();
        if ignored_names.contains(&name_lower)
            || ignored_names.contains(&crate::nongames::stem(&proc.name))
        {
            crate::detlog::record(
                &proc.name,
                win_title,
                &proc.exe,
                crate::detlog::Action::Ignored,
                "ignored process name (Settings)",
            );
            return;
        }
        let path = if proc.exe.is_empty() {
            String::new()
        } else {
            proc.exe.clone()
        };
        let norm = norm_path(&path);
        if !norm.is_empty() && ignored_paths.iter().any(|prefix| norm.starts_with(prefix)) {
            crate::detlog::record(
                &proc.name,
                win_title,
                &path,
                crate::detlog::Action::Ignored,
                "ignored folder path (Settings)",
            );
            return;
        }
        // Console, helper and developer-tool processes are never a game,
        // even when they run inside a known game folder or a launcher window.
        if crate::nongames::helper_process(&proc.name) {
            crate::detlog::record(
                &proc.name,
                win_title,
                &path,
                crate::detlog::Action::Ignored,
                "helper or console process",
            );
            crate::nongames::note_skipped(&proc.name, "helper process");
            return;
        }
        let launcher_layer = launcher_family(&proc.name);
        if launcher_layer.is_none() && suppressed_children.contains(&proc.pid) {
            // The compatible game child is recorded through its launcher
            // process, so one game is not counted twice.
            crate::detlog::record(
                &proc.name,
                win_title,
                &path,
                crate::detlog::Action::Ignored,
                "child of a launcher process; tracked through the launcher",
            );
            return;
        }
        // Name, app type and known vendor folder all decide here. A known
        // non-game cannot reach the score, whatever the folder or window says.
        // The curated launcher map is the one exception: VODKA is also on the
        // non-game list, but its process can carry a real game.
        if let (None, Some(reason)) = (
            launcher_layer,
            crate::nongames::reason_for_install(&proc.name, "", &path),
        ) {
            crate::detlog::record(
                &proc.name,
                win_title,
                &path,
                crate::detlog::Action::Ignored,
                reason,
            );
            crate::nongames::note_skipped(&proc.name, reason);
            return;
        }
        if !path.is_empty() && crate::nongames::is_system_path(&path) {
            return;
        }
        let path_lower = path.to_lowercase();
        if is_generic_non_game_name(&proc.name)
            && (path.is_empty()
                || crate::nongames::is_system_path(&path)
                || path_lower.contains("\\windowsapps\\")
                || path_lower.contains("\\microsoft office\\"))
        {
            crate::detlog::record(
                &proc.name,
                win_title,
                &path,
                crate::detlog::Action::Ignored,
                "generic non-game name in a system folder",
            );
            return;
        }
        if path_lower.contains("\\site-packages\\") || path_lower.contains("\\node_modules\\") {
            return;
        }

        let window = windows.get(&proc.pid);
        if window
            .map(|w| is_freebuff(&proc.name, &w.title))
            .unwrap_or_else(|| is_non_game_name(&proc.name))
        {
            crate::detlog::record(
                &proc.name,
                win_title,
                &path,
                crate::detlog::Action::Ignored,
                "known non-game window or name",
            );
            return;
        }
        let has_window = window.map(|w| w.visible).unwrap_or(false);
        let fullscreen = window.map(|w| w.fullscreen).unwrap_or(false);
        let foreground = window.map(|w| w.foreground).unwrap_or(false);

        let uwp = path_lower.contains("\\windowsapps\\");
        if !path.is_empty() && uwp && !self.windows_game(&path) && !aggressive {
            crate::detlog::record(
                &proc.name,
                win_title,
                &path,
                crate::detlog::Action::Ignored,
                "WindowsApps package without MicrosoftGame.config",
            );
            return;
        }
        let windows_game = !path.is_empty() && self.windows_game(&path);
        let launcher = !path.is_empty()
            && (crate::nongames::launcher_game_folder(&path).is_some()
                || crate::nongames::launcher_manifest(&path).is_some()
                || windows_game);
        let path_hint = !path.is_empty() && (path_hint(&path) || windows_game);
        let crack_hint = !path.is_empty() && crack_hint(&path);
        if !path.is_empty()
            && self.is_chromium(&path)
            && !(path_hint || crack_hint)
            && launcher_layer.is_none()
        {
            crate::detlog::record(
                &proc.name,
                win_title,
                &path,
                crate::detlog::Action::Ignored,
                "Chromium/Electron app",
            );
            return;
        }
        if !has_window {
            return;
        }
        let raw_window_title = window.map(|w| w.title.as_str()).unwrap_or("");
        let launcher_game = launcher_layer.and_then(|_| launcher_game_for(proc, windows, children));
        if let (Some(family), None) = (launcher_layer, launcher_game.as_ref()) {
            let prefix = format!("auto:launcher:{family}:");
            self.recent.retain(|key, _| !key.starts_with(&prefix));
            crate::detlog::record(
                &proc.name,
                win_title,
                &path,
                crate::detlog::Action::NotCounted,
                "launcher window with no game title",
            );
            return;
        }
        let window_title = launcher_game
            .as_ref()
            .map(|game| game.window_title.clone())
            .unwrap_or_else(|| raw_window_title.to_string());
        let exe_game = if launcher_layer.is_none() {
            known_game_for_process(&path, &proc.name, &window_title)
        } else {
            None
        };
        // A helper or overlay process (an agent cursor overlay, for example)
        // can carry a 3D engine, a fullscreen window and game-sized memory and
        // score like a game. With no known game exe, launcher game or emulator
        // to vouch for it, a helper process name or a helper/overlay window
        // title is never a game session.
        if launcher_layer.is_none()
            && launcher_game.is_none()
            && exe_game.is_none()
            && emulator_family(&proc.name).is_none()
        {
            let helper = crate::nongames::reason_for_process(&proc.name).or_else(|| {
                if raw_window_title.trim().is_empty() {
                    None
                } else {
                    crate::nongames::reason_for_process(raw_window_title)
                }
            });
            if let Some(reason) = helper {
                crate::detlog::record(
                    &proc.name,
                    win_title,
                    &path,
                    crate::detlog::Action::Ignored,
                    &format!("helper or overlay process ({reason})"),
                );
                crate::nongames::note_skipped(&proc.name, reason);
                return;
            }
        }
        let has_title = window
            .map(|w| {
                !w.title.trim().is_empty()
                    || GAME_WINDOW_CLASSES.contains(&w.class_name.to_lowercase().as_str())
                    || crate::nongames::window_class_is_non_game(&w.class_name)
            })
            .unwrap_or(false);
        let game_class = window
            .map(|w| GAME_WINDOW_CLASSES.contains(&w.class_name.to_lowercase().as_str()))
            .unwrap_or(false);
        if !has_title
            && launcher_game.is_none()
            && exe_game.is_none()
            && !path_hint
            && !fullscreen
            && !game_class
        {
            return;
        }

        let version = if path.is_empty() {
            HashMap::new()
        } else {
            self.version_info(&path)
        };
        let company = version
            .get("CompanyName")
            .map(|value| value.to_lowercase())
            .unwrap_or_default();
        if !path_hint
            && !crack_hint
            && !fullscreen
            && !(aggressive && uwp)
            && launcher_game.is_none()
            && exe_game.is_none()
            && NON_GAME_COMPANIES.contains(&company.as_str())
        {
            crate::detlog::record(
                &proc.name,
                win_title,
                &path,
                crate::detlog::Action::Ignored,
                "non-game publisher metadata",
            );
            return;
        }
        let modules = if has_window || path_hint || crack_hint || proc.memory > 400 * 1024 * 1024 {
            self.loaded_modules(proc)
        } else {
            HashSet::new()
        };
        if modules
            .iter()
            .any(|module| crate::nongames::module_is_non_game(module))
            && !(path_hint || crack_hint)
            && launcher_game.is_none()
            && exe_game.is_none()
        {
            crate::detlog::record(
                &proc.name,
                win_title,
                &path,
                crate::detlog::Action::Ignored,
                "known non-game module loaded",
            );
            return;
        }
        let game_files = if !path.is_empty() && (has_window || path_hint || crack_hint) {
            self.has_game_files(&path)
        } else {
            false
        };

        let mut score = 0;
        let mut reasons = Vec::new();
        if launcher {
            score += 5;
            reasons.push("launcher game folder".to_string());
        }
        if path_hint {
            score += 5;
            reasons.push("game folder".to_string());
        }
        if crack_hint {
            score += 4;
            reasons.push("repack/crack folder".to_string());
        }
        if game_files {
            score += 3;
            reasons.push("game files".to_string());
        }
        if fullscreen {
            score += 4;
            reasons.push("fullscreen".to_string());
        }
        if let Some(window) = window {
            let class = window.class_name.to_lowercase();
            if GAME_WINDOW_CLASSES.contains(&class.as_str()) {
                score += 3;
                reasons.push("game window".to_string());
            }
            if crate::nongames::window_class_is_non_game(&class)
                && !(path_hint || crack_hint || fullscreen)
                && launcher_game.is_none()
                && exe_game.is_none()
            {
                return;
            }
        }
        if modules
            .iter()
            .any(|module| THREE_D_MODULES.iter().any(|marker| module.contains(marker)))
        {
            score += 4;
            reasons.push("3D engine".to_string());
        }
        if modules
            .iter()
            .any(|module| ENGINE_MODULES.iter().any(|marker| module.contains(marker)))
        {
            score += 2;
            reasons.push("game engine".to_string());
        }
        if modules
            .iter()
            .any(|module| GAME_MODULES.iter().any(|marker| module.contains(marker)))
        {
            score += 2;
            reasons.push("game runtime".to_string());
        }
        if modules.iter().any(|module| {
            ANTICHEAT_MODULES
                .iter()
                .any(|marker| module.contains(marker))
        }) {
            score += 5;
            reasons.push("anti-cheat".to_string());
        }
        if proc.memory >= 3 * 1024 * 1024 * 1024 {
            score += 4;
            reasons.push("large memory".to_string());
        } else if proc.memory >= 1500 * 1024 * 1024 {
            score += 3;
        } else if proc.memory >= 500 * 1024 * 1024 {
            score += 2;
        } else if proc.memory >= 150 * 1024 * 1024 {
            score += 1;
        }
        if proc.cpu >= 50.0 {
            score += 2;
        } else if proc.cpu >= 15.0 {
            score += 1;
        }
        if foreground {
            score += 1;
        }
        if has_window {
            score += 1;
        }
        if foreground && !path_hint && !crack_hint && !fullscreen {
            score += 2;
            if !in_program_files(&path_lower) {
                score += 2;
            }
            reasons.push("foreground app".to_string());
        }
        if version.contains_key("ProductName") || version.contains_key("FileDescription") {
            score += 1;
        }
        if !path.is_empty() {
            if let Ok(meta) = fs::metadata(&path) {
                if meta.len() >= 4 * 1024 * 1024 {
                    score += 1;
                }
            }
            if !in_program_files(&path_lower) {
                score += 1;
            }
        }
        if let Some(window) = window {
            let title = window.title.to_lowercase();
            let stem = crate::nongames::stem(&proc.name);
            if !title.is_empty() && (title.contains(&stem) || stem.contains(&title)) {
                score += 1;
            }
        }

        // Keep the heuristic when no launcher is present, but downweight it:
        // only a strong score from other evidence passes without a launcher.
        score = downweight_without_launcher(score, launcher);
        if let Some(game) = &exe_game {
            score += 8;
            reasons.push(format!("known game executable: {game}"));
        }
        if let Some(game) = &launcher_game {
            score += 8;
            reasons.push(format!("launcher game: {}", game.name));
        }
        // The six supported console emulators are tracked as the game inside
        // them, never as the emulator window itself. Menu titles with no game
        // are skipped, so idle emulator time is not recorded as a game.
        let emulated = if emulator_family(&proc.name).is_some() {
            let cmdline = if !proc.command_line.trim().is_empty() {
                Some(proc.command_line.clone())
            } else {
                process_cmdline(proc.pid)
            };
            match emulator_game_for(
                &proc.name,
                window.map(|w| w.title.as_str()).unwrap_or(""),
                cmdline.as_deref(),
            ) {
                Some(game) => {
                    score += 8;
                    reasons.push(format!("emulator: {}", game.emulator));
                    Some(game)
                }
                None => {
                    // Back at the emulator menu: forget the game that ran in
                    // this emulator, so menu time is not added to it.
                    let current = norm_path(&path);
                    self.recent
                        .retain(|_, recent| norm_path(&recent.game.exe_path) != current);
                    crate::detlog::record(
                        &proc.name,
                        win_title,
                        &path,
                        crate::detlog::Action::NotCounted,
                        "emulator menu with no game title",
                    );
                    return;
                }
            }
        } else {
            None
        };
        let strong = launcher
            || path_hint
            || crack_hint
            || game_files
            || fullscreen
            || reasons.iter().any(|reason| reason == "anti-cheat");
        let threshold = if foreground && has_window {
            6
        } else {
            SCORE_THRESHOLD
        };
        let strong_pass = score >= threshold || (score >= 6 && strong);
        let bad_class = window
            .map(|window| crate::nongames::window_class_is_non_game(&window.class_name))
            .unwrap_or(false);
        let age_seconds = chrono::Utc::now()
            .timestamp()
            .saturating_sub(proc.start_time as i64);
        let fallback_pass = aggressive
            && has_window
            && !bad_class
            && (has_title || fullscreen || game_class)
            && proc.memory >= 8 * 1024 * 1024
            && age_seconds >= 2;
        if !strong_pass && !fallback_pass {
            if has_window {
                crate::detlog::record(
                    &proc.name,
                    win_title,
                    &path,
                    crate::detlog::Action::NotCounted,
                    &format!(
                        "detection score {score} below threshold; signals: {}",
                        reasons.join(", ")
                    ),
                );
            }
            return;
        }
        if !strong_pass && fallback_pass {
            reasons.push("aggressive: visible window".to_string());
            score = score.max(1);
        }
        let path = if path.is_empty() {
            if !has_window
                || (!fullscreen && proc.memory < 700 * 1024 * 1024 && !(aggressive && has_title))
            {
                return;
            }
            format!("<protected>\\{}", proc.name)
        } else {
            path
        };
        let mut key = format!("auto:{}", short_hash(&norm_path(&path)));
        let mut display = display_name(
            &path,
            window.map(|w| w.title.as_str()).unwrap_or(""),
            &version,
        );
        if let Some(game) = &emulated {
            display = crate::known_games::canonical_for_title(&game.name)
                .map(str::to_string)
                .unwrap_or_else(|| game.name.clone());
            key = emulator_session_key(game);
        } else if let Some(game) = &launcher_game {
            display = game.name.clone();
            key = launcher_session_key(launcher_layer.unwrap_or("vodka"), &game.name);
        } else if let Some(game) = &exe_game {
            display = game.clone();
        } else if EMULATORS.contains(&crate::nongames::stem(&proc.name).as_str()) {
            if let Some(window) = window {
                if !window.title.trim().is_empty() {
                    let mut emulated = clean_name(&window.title);
                    if let Some(suffix) = [
                        "retroarch",
                        "dolphin",
                        "pcsx2",
                        "rpcs3",
                        "yuzu",
                        "ryujinx",
                        "citra",
                        "ppsspp",
                        "project64",
                        "mupen64",
                        "snes9x",
                        "mgba",
                        "duckstation",
                        "xemu",
                        "cemu",
                        "xenia",
                        "vita3k",
                        "shadps4",
                        "melonds",
                        "desmume",
                        "flycast",
                        "gzdoom",
                        "zdoom",
                        "mame",
                        "mednafen",
                        "bsnes",
                        "ares",
                        "dosbox",
                        "scummvm",
                    ]
                    .iter()
                    .find(|suffix| emulated.to_lowercase().ends_with(**suffix))
                    {
                        let keep = emulated.len() - suffix.len();
                        emulated = emulated[..keep]
                            .trim_matches(['-', '–', '—', ' '])
                            .to_string();
                    }
                    if !emulated.is_empty() {
                        display = emulated;
                    }
                }
            }
        }
        if emulated.is_none() && launcher_game.is_none() && exe_game.is_none() {
            if let Some(known) = crate::known_games::canonical_for_title(&window_title) {
                display = known.to_string();
            }
        }
        let reasons = reasons
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let store = crate::stores::from_path(&path);
        let game_path = launcher_game
            .as_ref()
            .and_then(|game| game.exe_path.clone())
            .filter(|path| !path.trim().is_empty())
            .unwrap_or_else(|| path.clone());
        // Splash-screen chain: a visible splash window or child process keeps
        // the game identity of its parent or of the same install root, so the
        // launch chain does not split into a second game/session key.
        let mut chained = false;
        if let Some((chain_key, chain_name)) = self.splash_chain_for(proc, context, &path, now) {
            // A known game exe, launcher game or emulated game keeps its own
            // name and key unless the chain belongs to the same game.
            let own_name = exe_game
                .as_deref()
                .or_else(|| launcher_game.as_ref().map(|game| game.name.as_str()))
                .or_else(|| emulated.as_ref().map(|game| game.name.as_str()));
            let keep_own = own_name
                .map(|own| !own.eq_ignore_ascii_case(&chain_name))
                .unwrap_or(false);
            if !keep_own {
                key = chain_key;
                display = chain_name;
                chained = true;
            }
        }
        let mut reasons = reasons;
        if chained {
            reasons.push("splash/process chain".to_string());
        }
        let game = AutoGame {
            key: key.clone(),
            name: display,
            window_title,
            has_visible_window: window.map(|window| window.visible).unwrap_or(false),
            exe_path: game_path,
            score,
            reasons,
            store,
        };
        crate::detlog::record(
            &proc.name,
            &game.window_title,
            &game.exe_path,
            crate::detlog::Action::Counted,
            &format!(
                "{} [{}] score {}: {}",
                game.name,
                game.store,
                game.score,
                game.reasons.join(", ")
            ),
        );
        if emulated.is_some() {
            // One emulator process plays one game at a time. Drop the previous
            // game's recent entry for this exe, or the tracker would see both
            // games running from the same emulator path at once.
            let current = norm_path(&game.exe_path);
            self.recent.retain(|old_key, recent| {
                old_key == &key || norm_path(&recent.game.exe_path) != current
            });
        }
        if let (Some(family), Some(_)) = (launcher_layer, launcher_game.as_ref()) {
            // The launcher and compatibility layer share one key per game, so
            // two VODKA processes cannot count the same game twice.
            let prefix = format!("auto:launcher:{family}:");
            self.recent
                .retain(|old_key, _| old_key == &key || !old_key.starts_with(&prefix));
        }
        self.recent
            .entry(key.clone())
            .and_modify(|recent| {
                recent.game = game.clone();
                recent.last_seen = now;
            })
            .or_insert(Recent {
                game,
                last_seen: now,
            });
        self.recent_pids.insert(proc.pid, (key, now));
    }

    /// Resolve a game key for a splash window, child process or main process
    /// that follows its splash: first by walking the real parent process tree,
    /// then by the same install root when a launcher (such as LaunchBox) makes
    /// the splash and main process siblings under one visible chain.
    fn splash_chain_for(
        &self,
        proc: &ProcEntry,
        context: &ProcessContext<'_, '_>,
        path: &str,
        now: Instant,
    ) -> Option<(String, String)> {
        let chain_window = 300;
        let mut parent = proc.parent_pid;
        for _ in 0..6 {
            let Some(pid) = parent else { break };
            if let Some((key, seen)) = self.recent_pids.get(&pid) {
                if now.duration_since(*seen) <= Duration::from_secs(chain_window) {
                    if let Some(recent) = self.recent.get(key) {
                        if !chain_recent_is_non_game(recent) {
                            return Some((key.clone(), recent.game.name.clone()));
                        }
                    }
                }
            }
            parent = context.by_pid.get(&pid).and_then(|entry| entry.parent_pid);
        }
        let candidate_root = install_root(path)?;
        let mut best: Option<(String, String, Instant)> = None;
        for (key, recent) in &self.recent {
            if key == &format!("auto:{}", short_hash(&norm_path(path))) {
                continue;
            }
            if now.duration_since(recent.last_seen) > Duration::from_secs(chain_window) {
                continue;
            }
            if chain_recent_is_non_game(recent) {
                continue;
            }
            let Some(root) = install_root(&recent.game.exe_path) else {
                continue;
            };
            if root == candidate_root {
                let fresher = best
                    .as_ref()
                    .map(|(_, _, seen)| recent.last_seen > *seen)
                    .unwrap_or(true);
                if fresher {
                    best = Some((key.clone(), recent.game.name.clone(), recent.last_seen));
                }
            }
        }
        best.map(|(key, name, _)| (key, name))
    }

    fn prune(&mut self, now: Instant) {
        if now.duration_since(self.last_prune) < Duration::from_secs(60) {
            return;
        }
        self.last_prune = now;
        self.recent_pids
            .retain(|_, (_, seen)| now.duration_since(*seen) <= RECENT_SECONDS);
        self.recent
            .retain(|_, recent| now.duration_since(recent.last_seen) <= RECENT_SECONDS);
        self.modules
            .retain(|_, (seen, _)| now.duration_since(*seen) <= MODULE_TTL * 2);
        self.versions
            .retain(|_, (seen, _)| now.duration_since(*seen) <= FILE_CACHE_TTL * 2);
        self.game_files
            .retain(|_, (seen, _)| now.duration_since(*seen) <= FILE_CACHE_TTL * 2);
        self.chromium
            .retain(|_, (seen, _)| now.duration_since(*seen) <= FILE_CACHE_TTL * 2);
        self.windows_games
            .retain(|_, (seen, _)| now.duration_since(*seen) <= FILE_CACHE_TTL * 2);
    }

    fn loaded_modules(&mut self, proc: &ProcEntry) -> HashSet<String> {
        let key = (proc.pid, proc.start_time);
        if let Some((seen, modules)) = self.modules.get(&key) {
            if seen.elapsed() <= MODULE_TTL {
                return modules.clone();
            }
        }
        let modules = try_loaded_modules(proc.pid);
        self.modules.insert(key, (Instant::now(), modules.clone()));
        modules
    }

    fn version_info(&mut self, path: &str) -> HashMap<String, String> {
        let key = PathBuf::from(path);
        if let Some((seen, cached)) = self.versions.get(&key) {
            if seen.elapsed() < FILE_CACHE_TTL {
                return cached.clone();
            }
        }
        let info = try_file_version(path);
        self.versions.insert(key, (Instant::now(), info.clone()));
        info
    }

    fn has_game_files(&mut self, path: &str) -> bool {
        let key = PathBuf::from(path);
        if let Some((seen, cached)) = self.game_files.get(&key) {
            if seen.elapsed() < FILE_CACHE_TTL {
                return *cached;
            }
        }
        let value = game_files_hint(path);
        self.game_files.insert(key, (Instant::now(), value));
        value
    }

    fn is_chromium(&mut self, path: &str) -> bool {
        let key = PathBuf::from(path);
        if let Some((seen, cached)) = self.chromium.get(&key) {
            if seen.elapsed() < FILE_CACHE_TTL {
                return *cached;
            }
        }
        let value = chromium_app(path);
        self.chromium.insert(key, (Instant::now(), value));
        value
    }

    fn windows_game(&mut self, path: &str) -> bool {
        let key = PathBuf::from(path);
        if let Some((seen, cached)) = self.windows_games.get(&key) {
            if seen.elapsed() < FILE_CACHE_TTL {
                return *cached;
            }
        }
        let value = windows_game_package(path);
        self.windows_games.insert(key, (Instant::now(), value));
        value
    }
}

// ------------------------------------------------------------------ helpers
/// Install root shared by splash/main executables. Generic wrapper folders
/// such as `splash`, `bin`, `win64` and `launcher` climb one level so an exe
/// in `<Game>\splash\splash.exe` matches `<Game>\game.exe`. Two games in
/// different sibling folders never share a root.
/// Add the active user detection rules to the games found by the built-in
/// detector. A running process whose executable name matches an active rule
/// is tracked even when the built-in detector does not know it. The built-in
/// rules are not changed: a built-in non-game still wins.
pub fn apply_user_rules(
    snapshot: &Snapshot,
    games: Vec<AutoGame>,
    rules: &[crate::userrules::UserGameRule],
) -> Vec<AutoGame> {
    apply_user_rules_with_windows(snapshot, games, rules, &HashMap::new())
}

fn apply_user_rules_with_windows(
    snapshot: &Snapshot,
    mut games: Vec<AutoGame>,
    rules: &[crate::userrules::UserGameRule],
    windows: &HashMap<u32, WindowInfo>,
) -> Vec<AutoGame> {
    if rules.is_empty() {
        return games;
    }
    let mut seen_exe: HashSet<String> = HashSet::new();
    for proc in &snapshot.entries {
        let Some(rule) = crate::userrules::active_rule_for_process(rules, &proc.name, &proc.exe)
        else {
            continue;
        };
        if !seen_exe.insert(rule.exe.clone()) {
            continue;
        }
        let path = if proc.exe.trim().is_empty() {
            format!("<protected>\\{}", proc.name)
        } else {
            proc.exe.clone()
        };
        // Built-in not-a-game rules still win and are not changed.
        if crate::nongames::reason_for_install(&proc.name, "", &path).is_some() {
            continue;
        }
        let reason = format!("user rule: {}", rule.exe);
        let matched = games
            .iter()
            .enumerate()
            .filter(|(_, game)| {
                norm_path(&game.exe_path) == norm_path(&path)
                    || crate::apprules::exe_name(&game.exe_path) == rule.exe
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        if !matched.is_empty() {
            for index in matched {
                let game = &mut games[index];
                if !game
                    .reasons
                    .iter()
                    .any(|item| item.starts_with("user rule:"))
                {
                    game.reasons.push(reason.clone());
                    game.reasons.sort();
                    game.reasons.dedup();
                }
            }
            continue;
        }
        let name = if rule.name.trim().is_empty() {
            crate::userrules::display_name_from_exe(&rule.exe)
        } else {
            rule.name.trim().to_string()
        };
        let window = windows.get(&proc.pid);
        let title = window.map(|item| item.title.clone()).unwrap_or_default();
        let visible = window.map(|item| item.visible).unwrap_or(false);
        let store = crate::stores::from_path(&path);
        let game = AutoGame {
            key: format!("auto:{}", short_hash(&norm_path(&path))),
            name: name.clone(),
            window_title: title.clone(),
            has_visible_window: visible,
            exe_path: path.clone(),
            score: 100,
            reasons: vec![reason.clone()],
            store: store.clone(),
        };
        crate::detlog::record(
            &proc.name,
            &title,
            &path,
            crate::detlog::Action::Counted,
            &format!("{name} [{store}] score 100: {reason}"),
        );
        games.push(game);
    }
    games
}

/// The result group shown by the Settings "Test detection" list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetectionVerdict {
    BuiltIn,
    UserRule,
    NotAGame,
    Ignored,
}

impl DetectionVerdict {
    pub fn label(self) -> &'static str {
        match self {
            Self::BuiltIn => "Matched built-in rule",
            Self::UserRule => "User rule",
            Self::NotAGame => "Not a game",
            Self::Ignored => "Ignored",
        }
    }
}

/// One running app and the real reason it is counted or ignored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectionCheck {
    pub process: String,
    pub app: String,
    pub verdict: DetectionVerdict,
    pub reason: String,
}

/// Scan what is running now and report each app whose detection result the
/// user can see. The reasons come from the detector's own signals, the
/// built-in non-game list and the configured ignore/user rules.
pub fn test_detection(config: &crate::config::Config) -> Vec<DetectionCheck> {
    let snapshot = crate::procs::current_snapshot();
    let windows = collect_windows();
    test_detection_with_windows(config, &snapshot, &windows)
}

fn test_detection_with_windows(
    config: &crate::config::Config,
    snapshot: &Snapshot,
    windows: &HashMap<u32, WindowInfo>,
) -> Vec<DetectionCheck> {
    let mut detector = AutoDetector::new();
    let built = if config.enabled(crate::config::Setting::DetectAllGames) {
        detector.games_with_windows(
            snapshot,
            windows,
            &config.ignored_processes,
            &config.ignored_paths,
            config.enabled(crate::config::Setting::AggressiveDetection),
        )
    } else {
        Vec::new()
    };
    let games = apply_user_rules_with_windows(snapshot, built, &config.user_game_rules, windows);
    let mut seen: HashSet<String> = HashSet::new();
    let mut rows = Vec::new();
    for proc in &snapshot.entries {
        let key = if proc.exe.trim().is_empty() {
            format!("name:{}", proc.name.to_lowercase())
        } else {
            norm_path(&proc.exe)
        };
        if !seen.insert(key.clone()) {
            continue;
        }
        let window = windows.get(&proc.pid);
        let title = window.map(|item| item.title.clone()).unwrap_or_default();
        let visible = window.map(|item| item.visible).unwrap_or(false);
        let dir = crate::confirm::install_dir(&proc.exe);
        let ignored_name = config.is_ignored_process(&proc.name)
            || config.is_ignored_process(&crate::nongames::stem(&proc.name));
        let ignored_path = config.is_ignored_path(&proc.exe);
        let ignored_app = config.is_app_ignored(&proc.name, &proc.exe, &dir);
        let removed_app = config.is_app_removed(&proc.name, &proc.exe, &dir);
        let paused_rule =
            crate::userrules::rule_for_process(&config.user_game_rules, &proc.name, &proc.exe)
                .filter(|rule| rule.paused);
        let active_rule = crate::userrules::active_rule_for_process(
            &config.user_game_rules,
            &proc.name,
            &proc.exe,
        );
        let nongame = crate::nongames::reason_for_install(&proc.name, "", &proc.exe);
        let matched = games.iter().find(|game| {
            norm_path(&game.exe_path) == key
                || (proc.exe.trim().is_empty()
                    && norm_path(&game.exe_path)
                        .ends_with(&format!("\\{}", proc.name.to_lowercase())))
        });
        let relevant = matched.is_some()
            || visible
            || ignored_name
            || ignored_path
            || ignored_app
            || removed_app
            || paused_rule.is_some()
            || active_rule.is_some()
            || nongame.is_some();
        if !relevant {
            continue;
        }
        let app = if title.trim().is_empty() {
            proc.name.clone()
        } else {
            title.clone()
        };
        let (verdict, reason) = if removed_app {
            (
                DetectionVerdict::Ignored,
                "Ignored: removed from the library".into(),
            )
        } else if ignored_app {
            let label = crate::apprules::matching_rule_label(
                &config.ignored_apps,
                &proc.name,
                &proc.exe,
                &dir,
            )
            .unwrap_or_else(|| "app rule".into());
            (
                DetectionVerdict::NotAGame,
                format!("Not a game rule: {label}"),
            )
        } else if ignored_name {
            (
                DetectionVerdict::Ignored,
                "Ignored: ignored process name (Settings)".into(),
            )
        } else if ignored_path {
            (
                DetectionVerdict::Ignored,
                "Ignored: ignored folder path (Settings)".into(),
            )
        } else if !title.trim().is_empty() && config.is_hidden_title(&title) {
            (
                DetectionVerdict::Ignored,
                "Ignored: hidden title (Settings)".into(),
            )
        } else if config.is_game_private(&proc.name)
            || (!title.trim().is_empty() && config.is_game_private(&title))
        {
            (
                DetectionVerdict::Ignored,
                "Ignored: private game mode (Settings)".into(),
            )
        } else if let Some(rule) = paused_rule {
            (
                DetectionVerdict::Ignored,
                format!("User rule paused: {}", rule.exe),
            )
        } else if let Some(reason) = nongame {
            (
                DetectionVerdict::NotAGame,
                format!("Built-in not a game: {reason}"),
            )
        } else if let Some(game) = matched {
            let user = game
                .reasons
                .iter()
                .find(|item| item.starts_with("user rule:"))
                .cloned();
            let built_reasons = game
                .reasons
                .iter()
                .filter(|item| !item.starts_with("user rule:"))
                .cloned()
                .collect::<Vec<_>>();
            if let Some(user_reason) = user {
                let reason = if built_reasons.is_empty() {
                    format!("{user_reason} [score {}]", game.score)
                } else {
                    format!("{}; {user_reason}", built_reasons.join(", "))
                };
                (DetectionVerdict::UserRule, reason)
            } else {
                (
                    DetectionVerdict::BuiltIn,
                    format!(
                        "Built-in: {} [score {}]",
                        built_reasons.join(", "),
                        game.score
                    ),
                )
            }
        } else if !config.enabled(crate::config::Setting::DetectAllGames) {
            (
                DetectionVerdict::Ignored,
                "Ignored: Universal detection is off (Settings)".into(),
            )
        } else {
            (
                DetectionVerdict::Ignored,
                "Not counted: no built-in rule matched (AutoDetector returned no match)".into(),
            )
        };
        rows.push(DetectionCheck {
            process: proc.name.clone(),
            app,
            verdict,
            reason,
        });
    }
    rows.sort_by(|a, b| {
        let rank = |verdict| match verdict {
            DetectionVerdict::BuiltIn | DetectionVerdict::UserRule => 0,
            DetectionVerdict::NotAGame => 1,
            DetectionVerdict::Ignored => 2,
        };
        rank(a.verdict)
            .cmp(&rank(b.verdict))
            .then_with(|| a.app.to_lowercase().cmp(&b.app.to_lowercase()))
            .then_with(|| a.process.to_lowercase().cmp(&b.process.to_lowercase()))
    });
    rows
}

fn install_root(path: &str) -> Option<String> {
    let normalized = norm_path(path);
    let mut parent = split_path_parent(&normalized)?;
    let base = split_path_file_name(parent).to_lowercase();
    if GENERIC_FOLDERS.contains(&base.as_str())
        || matches!(
            base.as_str(),
            "splash" | "splashscreen" | "launch" | "boot" | "startup" | "start" | "redist"
        )
    {
        if let Some(up) = split_path_parent(parent) {
            if !split_path_file_name(up).is_empty() {
                parent = up;
            }
        }
    }
    Some(parent.to_lowercase())
}

/// Parent directory of a path using either Windows or Unix separators, so
/// saved paths and tests behave the same on every OS.
fn split_path_parent(path: &str) -> Option<&str> {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let index = trimmed.rfind(['\\', '/'])?;
    let parent = &trimmed[..index];
    if parent.is_empty() && index == 0 {
        Some("/")
    } else if parent.is_empty() {
        None
    } else {
        Some(parent)
    }
}

fn split_path_file_name(path: &str) -> &str {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let name = trimmed.rsplit(['\\', '/']).next().unwrap_or("");
    if name.ends_with(':') {
        ""
    } else {
        name
    }
}

fn downweight_without_launcher(score: i32, launcher: bool) -> i32 {
    if launcher {
        score
    } else {
        score * 2 / 3
    }
}

fn norm_path(path: &str) -> String {
    path.replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn short_hash(text: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(text.as_bytes());
    hasher
        .finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn is_non_game_name(name: &str) -> bool {
    crate::nongames::is_non_game_process(name)
}

fn is_freebuff(name: &str, title: &str) -> bool {
    let stem = crate::nongames::stem(name);
    stem.contains("freebuff") || title.to_lowercase().contains("freebuff")
}

fn is_generic_non_game_name(name: &str) -> bool {
    crate::nongames::is_generic_process(name)
}

/// A program under Program Files on any drive. The Windows drive is not
/// always `C:`, so the letter must not decide the score.
fn in_program_files(path: &str) -> bool {
    let lower = path.replace('/', "\\").to_lowercase();
    let bytes = lower.as_bytes();
    let rooted = if bytes.len() >= 2 && bytes[1] == b':' {
        &lower[2..]
    } else {
        lower.as_str()
    };
    rooted.starts_with("\\program files\\") || rooted.starts_with("\\program files (x86)\\")
}

/// A game found inside a supported console emulator.
#[derive(Clone, Debug, PartialEq, Eq)]
struct EmulatedGame {
    /// Lower-case emulator family, for example `dolphin` or `cemu`.
    emulator: &'static str,
    /// Normalised game name used as the game identity.
    id: String,
    /// Display name shown in the Library and sessions.
    name: String,
}

/// Console emulators that get per-game detection. Their exe names and common
/// variants map to one family. This covers Dolphin, PCSX2, PPSSPP, DuckStation,
/// mGBA, Cemu, RetroArch, Switch (yuzu/Ryujinx), PS3 (RPCS3), PS4 (shadPS4),
/// Xbox (xemu) and Xbox 360 (xenia).
fn emulator_family(process_name: &str) -> Option<&'static str> {
    let stem = crate::nongames::stem(process_name).to_lowercase();
    if stem.starts_with("dolphin") {
        Some("dolphin")
    } else if stem.starts_with("pcsx2") {
        Some("pcsx2")
    } else if stem.starts_with("ppsspp") {
        Some("ppsspp")
    } else if stem.starts_with("duckstation") {
        Some("duckstation")
    } else if stem == "mgba" || stem.starts_with("mgba-") || stem.starts_with("mgba_") {
        Some("mgba")
    } else if stem == "cemu" || stem.starts_with("cemu-") || stem.starts_with("cemu_") {
        Some("cemu")
    } else if stem == "retroarch" || stem == "retroarch_debug" || stem.starts_with("retroarch-") {
        Some("retroarch")
    } else if stem.starts_with("ryujinx") {
        Some("ryujinx")
    } else if stem.starts_with("yuzu") || stem.starts_with("suyu") || stem.starts_with("sudachi") {
        Some("yuzu")
    } else if stem.starts_with("rpcs3") {
        Some("rpcs3")
    } else if stem.starts_with("shadps4") {
        Some("shadps4")
    } else if stem.starts_with("xemu") {
        Some("xemu")
    } else if stem.starts_with("xenia") {
        Some("xenia")
    } else if stem.starts_with("citra") || stem.starts_with("lime3ds") || stem.starts_with("azahar")
    {
        Some("citra")
    } else {
        None
    }
}

const EMULATED_EXTENSIONS: &[&str] = &[
    "iso", "gcm", "ciso", "wbfs", "wia", "rvz", "nkit", "gcz", "wad", "chd", "cue", "bin", "gba",
    "gbc", "gb", "nds", "3ds", "3dsx", "cia", "cci", "cxi", "cso", "pbp", "elf", "dol", "rpx",
    "wud", "wux", "zip", "7z", "nro", "nso", "xci", "nsp", "pkg", "xiso", "xex", "nes", "fds",
    "sfc", "smc", "n64", "z64", "v64", "md", "gen", "sms", "gg", "pce", "ws", "wsc", "lnx", "a26",
    "col", "vec", "int", "sfc", "srl",
];

fn has_emulated_extension(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            let lower = ext.to_lowercase();
            EMULATED_EXTENSIONS.iter().any(|known| *known == lower)
        })
        .unwrap_or(false)
}

/// True when a title segment is only an emulator name with an optional version
/// or build tag, for example `PCSX2 2.0.2` or `Dolphin 5.0-21460`.
fn is_emulator_label(family: &str, text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    if lower.is_empty() || !lower.contains(family) {
        return false;
    }
    lower
        .split_whitespace()
        .filter(|word| !word.contains(family))
        .all(|word| {
            word.chars().all(|ch| {
                ch.is_ascii_digit()
                    || matches!(
                        ch,
                        'v' | '.'
                            | '-'
                            | '_'
                            | '('
                            | ')'
                            | '['
                            | ']'
                            | 'x'
                            | 'f'
                            | 'a'
                            | 'b'
                            | 'r'
                            | 'c'
                            | '/'
                    )
            }) || matches!(
                word,
                "qt" | "sdl"
                    | "nogui"
                    | "build"
                    | "x64"
                    | "win64"
                    | "canary"
                    | "early"
                    | "access"
                    | "stable"
                    | "headless"
                    | "ava"
            )
        })
}

/// Removes a leading or trailing emulator label from a window title, keeping
/// the emulator name and version. The result is the game part only.
fn strip_emulator_label(family: &str, title: &str) -> String {
    let mut text = title.trim().to_string();
    for _ in 0..3 {
        let lower = text.to_lowercase();
        let Some(pos) = lower.find(family) else {
            break;
        };
        let before = text[..pos]
            .trim_matches(|c: char| c.is_whitespace() || "|:-–—".contains(c))
            .to_string();
        let rest = &text[pos + family.len()..];
        let after = strip_emulator_suffix(family, rest);
        let next = if after.is_empty() && before.is_empty() {
            return String::new();
        } else if after.is_empty() {
            before
        } else if before.is_empty() || after.chars().count() >= before.chars().count() {
            after
        } else {
            before
        };
        if next == text {
            break;
        }
        text = next;
    }
    text
}

/// After an emulator name, skip an optional version/build and the separator,
/// then return what follows. `rest` starts right after the emulator word.
fn strip_emulator_suffix(family: &str, rest: &str) -> String {
    let trimmed = rest.trim_start();
    let mut skip = 0usize;
    let mut chars = trimmed.char_indices().peekable();
    let starts_version = chars
        .peek()
        .map(|(_, ch)| ch.is_ascii_digit())
        .unwrap_or(false)
        || trimmed
            .to_lowercase()
            .strip_prefix('v')
            .map(|tail| {
                tail.chars()
                    .next()
                    .map(|ch| ch.is_ascii_digit())
                    .unwrap_or(false)
            })
            .unwrap_or(false);
    if starts_version {
        for (idx, ch) in chars {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | '+') {
                skip = idx + ch.len_utf8();
            } else {
                break;
            }
        }
    }
    let mut tail =
        trimmed[skip..].trim_start_matches(|c: char| c.is_whitespace() || "|:---".contains(c));
    // Optional channel tags after the emulator name: `Early Access 4176`,
    // `canary 1.0.0`, `stable`, `headless`, `ava`.
    loop {
        let word = tail
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_lowercase();
        let is_tag = matches!(
            word.as_str(),
            "early" | "access" | "canary" | "stable" | "headless" | "ava" | "nightly"
        );
        if is_tag {
            let cut = tail
                .find(char::is_whitespace)
                .map(|idx| idx + 1)
                .unwrap_or(tail.len());
            tail = &tail[cut..];
            continue;
        }
        let first = tail.split_whitespace().next().unwrap_or_default();
        let version_like = !first.is_empty()
            && first
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_digit() || ch == 'v' || ch == 'V')
            && first
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | '+'));
        if version_like {
            let cut = tail
                .find(char::is_whitespace)
                .map(|idx| idx + 1)
                .unwrap_or(tail.len());
            tail = &tail[cut..];
            continue;
        }
        break;
    }
    let tail = tail.trim_start_matches(|c: char| c.is_whitespace() || "|:---".contains(c));
    let tail = tail.trim();
    if is_emulator_label(family, tail) {
        String::new()
    } else {
        tail.to_string()
    }
}

fn clean_emulated_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches(['"', '\'', ' ']);
    if trimmed.is_empty() {
        return None;
    }
    // A ROM path in a title or command line: take the file stem.
    let file = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).trim();
    let stem = if has_emulated_extension(file) {
        file.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(file)
    } else {
        file
    };
    let stem = stem.to_string();
    let cleaned = clean_name(&stem.replace(['_'], " "));
    if cleaned.chars().count() < 2 || !meaningful(&cleaned) {
        return None;
    }
    Some(cleaned)
}

/// Splits a command line into arguments, keeping quoted paths together.
fn split_command_line(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in text.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

/// Core suffixes RetroArch adds to some window titles, e.g. `Super Mario
/// World (Snes9x)`. Only known core names are removed, and only when they are
/// trailing parentheses, so a real title with brackets is kept.
const RETROARCH_CORE_SUFFIXES: &[&str] = &[
    "snes9x",
    "snes9x - current",
    "bsnes",
    "mesen",
    "nestopia",
    "fceumm",
    "quicknes",
    "genesis plus gx",
    "picodrive",
    "blastem",
    "mgba",
    "vbam",
    "gambatte",
    "sameboy",
    "beetle gba",
    "beetle snes",
    "beetle psx",
    "beetle psx hw",
    "beetle saturn",
    "beetle pce",
    "beetle pce fast",
    "beetle ngp",
    "beetle lynx",
    "beetle wonderswan",
    "mednafen",
    "mupen64plus",
    "parallel n64",
    "cen64",
    "dolphin",
    "flycast",
    "ppsspp",
    "citra",
    "melonDS",
    "desmume",
    "duckstation",
    "swanstation",
    "pcsx rearmed",
    "yabause",
    "kronos",
    "fuse",
    "vice",
    "81",
    "scummvm",
    "dosbox-pure",
    "dosbox pure",
    "stella",
    "prosystem",
    "handy",
    "vba-m",
    "vba next",
    "gpsp",
    "tyrquake",
    "prboom",
    "ecwolf",
    "chocolate doom",
];

fn strip_retroarch_core_suffix(name: &str) -> String {
    let trimmed = name.trim();
    if let Some(open) = trimmed.rfind('(') {
        if trimmed.ends_with(')') {
            let inside = trimmed[open + 1..trimmed.len() - 1].trim().to_lowercase();
            if RETROARCH_CORE_SUFFIXES.contains(&inside.as_str()) {
                return trimmed[..open]
                    .trim_end_matches(['-', '-', ' '])
                    .to_string();
            }
        }
    }
    trimmed.to_string()
}

/// A title-id folder such as `BLUS30443-[Demon's Souls]` or `CUSA00900` becomes
/// the readable game name. Real folder format used by RPCS3 and shadPS4; if no
/// readable title follows the id, the id itself is kept rather than invented.
fn clean_title_id_folder(folder: &str) -> Option<String> {
    let raw = folder.trim().trim_matches(['[', ']']);
    if raw.is_empty() {
        return None;
    }
    let mut rest = raw;
    let bytes = raw.as_bytes();
    if bytes.len() > 9
        && bytes[0..4].iter().all(|b| b.is_ascii_uppercase())
        && bytes[4..9].iter().all(|b| b.is_ascii_digit())
    {
        rest = raw[9..].trim_start_matches(['-', '_', ' ', '[']);
        rest = rest.trim_end_matches(']');
    }
    if rest.trim().is_empty() {
        rest = raw;
    }
    let cleaned = clean_emulated_name(rest)?;
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

fn emulated_name_from_cmdline(cmdline: &str) -> Option<String> {
    for arg in split_command_line(cmdline) {
        let value = arg
            .rsplit_once('=')
            .map(|(_, value)| value)
            .unwrap_or(arg.as_str());
        if !has_emulated_extension(value) {
            continue;
        }
        let file_name = split_path_file_name(value).to_lowercase();
        // PS3 RPCS3: ...\BLUS30443-[Demon's Souls]\PS3_GAME\USRDIR\EBOOT.BIN
        if file_name == "eboot.bin" || file_name == "eboot.elf" {
            let mut cursor = split_path_parent(value);
            for _ in 0..4 {
                let Some(dir) = cursor else { break };
                let name = split_path_file_name(dir);
                if name.eq_ignore_ascii_case("USRDIR") || name.eq_ignore_ascii_case("PS3_GAME") {
                    cursor = split_path_parent(dir);
                    continue;
                }
                if let Some(cleaned) = clean_title_id_folder(name) {
                    return Some(cleaned);
                }
                cursor = split_path_parent(dir);
            }
            continue;
        }
        // Xbox 360 Xenia: ...\4D5307E6\default.xex (or a named .xex)
        if file_name == "default.xex" {
            if let Some(parent) = split_path_parent(value) {
                if let Some(cleaned) = clean_title_id_folder(split_path_file_name(parent)) {
                    return Some(cleaned);
                }
            }
            continue;
        }
        // PS4 shadPS4: ...\CUSA00900\eboot.bin is handled above; a direct
        // titled executable keeps its own clean name.
        if let Some(name) = clean_emulated_name(value) {
            return Some(name);
        }
    }
    None
}

/// Resolve an emulator process and its window title (and optional command
/// line) to the game being played. Returns None for an emulator menu.
fn emulator_game_for(
    process_name: &str,
    window_title: &str,
    cmdline: Option<&str>,
) -> Option<EmulatedGame> {
    let family = emulator_family(process_name)?;
    let title = window_title.trim();
    let mut name = None;
    if family == "retroarch" {
        let stripped = strip_emulator_label(family, title);
        if !stripped.is_empty() && !is_emulator_label(family, &stripped) {
            let without_core = strip_retroarch_core_suffix(&stripped);
            name = clean_emulated_name(&without_core);
        }
    } else if !title.is_empty() {
        let game_part = strip_emulator_label(family, title);
        if !game_part.is_empty() && !is_emulator_label(family, &game_part) {
            // Some titles are `Game | Emulator | extra`; keep the longest
            // piece that is not an emulator label.
            let piece = game_part
                .split('|')
                .map(str::trim)
                .filter(|part| !part.is_empty() && !is_emulator_label(family, part))
                .max_by_key(|part| part.chars().count())
                .unwrap_or(game_part.trim());
            name = clean_emulated_name(piece);
        }
    }
    if name.is_none() {
        name = cmdline.and_then(emulated_name_from_cmdline);
    }
    let name = name?;
    Some(EmulatedGame {
        emulator: family,
        id: name.to_lowercase(),
        name,
    })
}

/// Stable session key: different games in one emulator get different keys, and
/// the same game in two emulators stays separate.
fn emulator_session_key(game: &EmulatedGame) -> String {
    format!("auto:emu:{}:{}", game.emulator, short_hash(&game.id))
}

/// A game started through a curated launcher or compatibility layer.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LauncherGame {
    name: String,
    /// The window title the game came from, so the known-game screen sees it.
    window_title: String,
    /// The real game executable under the launcher, when a child process
    /// identifies it. Running state must follow this exe, not the launcher.
    exe_path: Option<String>,
}

/// Curated launcher map. VODKA has no Discord executable entry; its public
/// setup guide names `vodka.exe` (compatibility layer) and `vodka-launcher.exe`
/// (desktop launcher). The game title comes from the window or a child process,
/// never from the launcher name itself.
fn launcher_family(process_name: &str) -> Option<&'static str> {
    match crate::nongames::stem(process_name).to_lowercase().as_str() {
        "vodka" | "vodka-launcher" => Some("vodka"),
        _ => None,
    }
}

fn launcher_game_from_title(title: &str) -> Option<String> {
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    if let Some(known) = crate::known_games::canonical_for_title(title) {
        if known.eq_ignore_ascii_case("VODKA") {
            return None;
        }
        return Some(known.to_string());
    }
    if title
        .split_whitespace()
        .next()
        .is_some_and(|first| first.eq_ignore_ascii_case("vodka"))
    {
        return None;
    }
    let cleaned = clean_name(title);
    if cleaned.chars().count() < 2 || !meaningful(&cleaned) {
        return None;
    }
    if crate::nongames::is_non_game_title(&cleaned) {
        return None;
    }
    Some(cleaned)
}

fn launcher_game_for(
    proc: &ProcEntry,
    windows: &HashMap<u32, WindowInfo>,
    children: &HashMap<u32, Vec<&ProcEntry>>,
) -> Option<LauncherGame> {
    if let Some(window) = windows.get(&proc.pid) {
        if let Some(name) = launcher_game_from_title(&window.title) {
            return Some(LauncherGame {
                window_title: window.title.trim().to_string(),
                name,
                exe_path: None,
            });
        }
    }
    for child in children.get(&proc.pid).into_iter().flatten() {
        let child_title = windows
            .get(&child.pid)
            .map(|window| window.title.as_str())
            .unwrap_or("");
        if let Some(name) = known_game_for_process(&child.exe, &child.name, child_title) {
            let exe_path = (!child.exe.trim().is_empty()).then(|| child.exe.clone());
            return Some(LauncherGame {
                window_title: name.clone(),
                name,
                exe_path,
            });
        }
        if let Some(name) = launcher_game_from_title(child_title) {
            let exe_path = (!child.exe.trim().is_empty()
                && launcher_family(&child.name).is_none()
                && !crate::nongames::helper_process(&child.name))
            .then(|| child.exe.clone());
            return Some(LauncherGame {
                window_title: child_title.trim().to_string(),
                name,
                exe_path,
            });
        }
    }
    None
}

fn launcher_session_key(family: &str, game: &str) -> String {
    format!(
        "auto:launcher:{family}:{}",
        short_hash(&game.to_lowercase())
    )
}

fn known_game_for_process(
    exe_path: &str,
    process_name: &str,
    window_title: &str,
) -> Option<String> {
    let path = if exe_path.trim().is_empty() {
        process_name
    } else {
        exe_path
    };
    crate::known_games::canonical_for_executable(path, window_title).map(str::to_string)
}

/// A non-VODKA child of a visible VODKA process is recorded through that
/// launcher process using the child's game title, so it is skipped here.
fn launcher_suppressed_children(
    snapshot: &Snapshot,
    windows: &HashMap<u32, WindowInfo>,
    children: &HashMap<u32, Vec<&ProcEntry>>,
) -> HashSet<u32> {
    let mut suppressed = HashSet::new();
    for entry in &snapshot.entries {
        if launcher_family(&entry.name).is_none() {
            continue;
        }
        if !windows
            .get(&entry.pid)
            .map(|window| window.visible)
            .unwrap_or(false)
        {
            continue;
        }
        for child in children.get(&entry.pid).into_iter().flatten() {
            if launcher_family(&child.name).is_none() {
                suppressed.insert(child.pid);
            }
        }
    }
    suppressed
}

fn process_cmdline(pid: u32) -> Option<String> {
    let _ = pid;
    None
}

pub fn clean_name(text: &str) -> String {
    static TRADEMARK: OnceLock<regex::Regex> = OnceLock::new();
    static VERSION: OnceLock<regex::Regex> = OnceLock::new();
    static SUFFIX: OnceLock<regex::Regex> = OnceLock::new();
    let trademark = TRADEMARK
        .get_or_init(|| regex::Regex::new(r"\s*(?:\(tm\)|\(r\)|®|™|©)\s*").expect("regex"));
    let version = VERSION
        .get_or_init(|| regex::Regex::new(r"\s*[-–—]\s*(?:v?\d+(?:\.\d+)+.*)$").expect("regex"));
    let suffix = SUFFIX.get_or_init(|| {
        regex::Regex::new(
            r"\s*[-–—]\s*(?:steam|epic|gog|directx|windowed|fullscreen|launcher|version).*$",
        )
        .expect("regex")
    });
    let mut text = trademark.replace_all(text, "").to_string();
    text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    text = version.replace(&text, "").to_string();
    text = suffix.replace(&text, "").to_string();
    text = text
        .trim_matches(|c: char| c.is_whitespace() || matches!(c, '.' | '-' | '_'))
        .to_string();
    if text.chars().all(|c| !c.is_uppercase()) {
        text = text
            .split_whitespace()
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
    }
    text.trim().to_string()
}

fn folder_name(path: &str) -> String {
    let mut parent = Path::new(path).parent();
    for _ in 0..4 {
        let Some(current) = parent else { break };
        let cleaned = clean_name(
            &current
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
        );
        if !cleaned.is_empty() && !GENERIC_FOLDERS.contains(&cleaned.to_lowercase().as_str()) {
            static REPACK: OnceLock<regex::Regex> = OnceLock::new();
            let repack = REPACK.get_or_init(|| {
                regex::Regex::new(
                    r"(?i)^(?:fitgirl(?:\s+repacks)?|dodi(?:\s+repacks)?|codex|plaza|skidrow)\s*[-–—]\s*",
                )
                .expect("regex")
            });
            return repack.replace(&cleaned, "").to_string();
        }
        parent = current.parent();
    }
    String::new()
}

pub fn meaningful(text: &str) -> bool {
    let lower = text.to_lowercase();
    let length = text.chars().count();
    if !(2..=90).contains(&length) {
        return false;
    }
    ![
        "microsoft",
        "windows",
        "runtime",
        "redistributable",
        "driver",
        "installer",
        "setup",
        "updater",
        "launcher",
        "steam client",
        "google",
        "mozilla",
        "electron",
        "node.js",
        "unity crash",
        "crash handler",
        "python",
        "java",
        "directx",
        "visual c++",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

fn display_name(path: &str, title: &str, version: &HashMap<String, String>) -> String {
    for key in ["ProductName", "FileDescription"] {
        if let Some(value) = version.get(key) {
            let candidate = clean_name(value);
            if !candidate.is_empty() && meaningful(&candidate) {
                return candidate;
            }
        }
    }
    let title = clean_name(title);
    if title.chars().count() >= 2 {
        return title;
    }
    let folder = folder_name(path);
    if !folder.is_empty() {
        return folder;
    }
    let raw = Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().replace(['_', '.'], " "))
        .unwrap_or_default();
    static TAIL: OnceLock<regex::Regex> = OnceLock::new();
    let tail = TAIL.get_or_init(|| {
        regex::Regex::new(r"(?i)\s+(?:win64|win32|x64|x86|shipping|client)$").expect("regex")
    });
    clean_name(&tail.replace(&raw, ""))
}

/// The publisher written into an executable's version metadata.
pub fn file_publisher(path: &Path) -> String {
    try_file_version(&path.to_string_lossy())
        .get("CompanyName")
        .cloned()
        .unwrap_or_default()
}

/// A name from version metadata is only a title when it reads like one.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn meaningful_name(text: &str) -> bool {
    meaningful(text)
}

/// The title of an installed game, read from its executable metadata first and
/// its folder second. Store entries are not needed.
pub fn title_for_install(dir: &Path, exe: Option<&Path>) -> String {
    let probe = match exe {
        Some(path) => path.to_path_buf(),
        None => dir.join("game.exe"),
    };
    let version = try_file_version(&probe.to_string_lossy());
    let name = display_name(&probe.to_string_lossy(), "", &version);
    if crate::nongames::is_non_game_title(&name) {
        return String::new();
    }
    name
}

fn path_hint(path: &str) -> bool {
    let lower = path.to_lowercase();
    GAME_PATH_HINTS.iter().any(|hint| lower.contains(hint))
}

fn crack_hint(path: &str) -> bool {
    let lower = path.to_lowercase();
    CRACK_HINTS.iter().any(|hint| lower.contains(hint))
}

fn windows_game_package(path: &str) -> bool {
    let Ok(folder) = Path::new(path).canonicalize() else {
        return false;
    };
    let mut current = folder.parent();
    for _ in 0..6 {
        let Some(dir) = current else { break };
        if dir.join("MicrosoftGame.config").is_file() {
            return true;
        }
        current = dir.parent();
    }
    false
}

fn chromium_app(path: &str) -> bool {
    let Ok(folder) = Path::new(path).canonicalize() else {
        return false;
    };
    let Some(base) = folder.parent() else {
        return false;
    };
    base.join("resources").join("app.asar").exists()
        || base.join("resources").join("default_app.asar").exists()
        || base.join("icudtl.dat").exists()
        || (base.join("resources.pak").exists() && base.join("locales").is_dir())
}

fn game_files_hint(path: &str) -> bool {
    let Ok(folder) = Path::new(path).canonicalize() else {
        return false;
    };
    let Some(base) = folder.parent() else {
        return false;
    };
    let Ok(entries) = fs::read_dir(base) else {
        return false;
    };
    let mut count = 0;
    for entry in entries.flatten() {
        count += 1;
        if count > 3000 {
            break;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if [
            "unityplayer.dll",
            "steam_api.dll",
            "steam_api64.dll",
            "gameassembly.dll",
            "baselib.dll",
            "fmod.dll",
            "wwise",
        ]
        .contains(&name.as_str())
        {
            return true;
        }
        if name.starts_with("ue4-") || name.starts_with("ue5-") || name.starts_with("cri_ware") {
            return true;
        }
        if [
            ".pak", ".uasset", ".umap", ".bundle", ".assets", ".wad", ".pk3", ".vpk", ".pck",
            ".rpa", ".love", ".xp3", ".big", ".ipk", ".obb",
        ]
        .iter()
        .any(|ext| name.ends_with(ext))
        {
            return true;
        }
        if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false)
            && ([
                "content", "binaries", "engine", "data", "assets", "game", "levels", "maps",
            ]
            .contains(&name.as_str())
                || name.ends_with("_data"))
        {
            return true;
        }
    }
    false
}

// --------------------------------------------------------------- Win32 layer
#[cfg(windows)]
fn collect_windows() -> HashMap<u32, WindowInfo> {
    use std::ffi::c_void;
    use std::mem::size_of;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, TRUE};
    use windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
        GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        IsZoomed, GWL_STYLE, GW_OWNER, WS_CAPTION, WS_POPUP,
    };

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
        let windows = &mut *(lparam as *mut HashMap<u32, WindowInfo>);
        if IsWindowVisible(hwnd) == 0 {
            return TRUE;
        }
        let mut cloaked = 0i32;
        let cloaked_ok = DwmGetWindowAttribute(
            hwnd,
            windows_sys::Win32::Graphics::Dwm::DWMWA_CLOAKED as u32,
            &mut cloaked as *mut _ as *mut c_void,
            size_of::<i32>() as u32,
        ) == 0;
        if cloaked_ok && cloaked != 0 {
            return TRUE;
        }
        if !GetWindow(hwnd, GW_OWNER).is_null() {
            return TRUE;
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return TRUE;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        let minimized = IsIconic(hwnd) != 0;
        if (width < 200 || height < 150) && !minimized {
            return TRUE;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return TRUE;
        }
        let length = GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buffer = vec![0u16; length + 1];
        GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        let title = String::from_utf16_lossy(&buffer[..length.min(buffer.len())])
            .trim()
            .to_string();
        let mut class_buffer = [0u16; 256];
        GetClassNameW(hwnd, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
        let class_name = String::from_utf16_lossy(&class_buffer)
            .trim_matches('\0')
            .trim()
            .to_string();
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let mut fullscreen = false;
        if !minimized {
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                rcMonitor: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                rcWork: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                dwFlags: 0,
            };
            if !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0 {
                let monitor_width = info.rcMonitor.right - info.rcMonitor.left;
                let monitor_height = info.rcMonitor.bottom - info.rcMonitor.top;
                if monitor_width > 0 && monitor_height > 0 {
                    let ratio_w = width as f64 / monitor_width as f64;
                    let ratio_h = height as f64 / monitor_height as f64;
                    let borderless = style & WS_POPUP != 0 || style & WS_CAPTION == 0;
                    fullscreen =
                        ratio_w >= 0.92 && ratio_h >= 0.92 && borderless && IsZoomed(hwnd) == 0;
                }
            }
        }
        let foreground_handle = GetForegroundWindow();
        let mut foreground_pid = 0u32;
        if !foreground_handle.is_null() {
            GetWindowThreadProcessId(foreground_handle, &mut foreground_pid);
        }
        let info = WindowInfo {
            title,
            class_name,
            width,
            height,
            fullscreen,
            foreground: pid == foreground_pid,
            visible: true,
        };
        let previous = windows.get(&pid);
        if previous.is_none()
            || width * height > previous.map(|p| p.width * p.height).unwrap_or(0)
            || fullscreen
        {
            windows.insert(pid, info);
        }
        TRUE
    }

    let mut windows = HashMap::new();
    unsafe {
        EnumWindows(Some(callback), &mut windows as *mut _ as LPARAM);
    }
    windows
}

#[cfg(not(windows))]
fn collect_windows() -> HashMap<u32, WindowInfo> {
    HashMap::new()
}

#[cfg(windows)]
fn try_loaded_modules(pid: u32) -> HashSet<String> {
    use std::ffi::c_void;
    use std::mem::size_of;

    use windows_sys::Win32::Foundation::{CloseHandle, HMODULE};
    use windows_sys::Win32::System::ProcessStatus::{EnumProcessModules, GetModuleBaseNameW};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
    };

    let handle = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid) };
    if handle.is_null() {
        return HashSet::new();
    }
    let mut modules = vec![std::ptr::null_mut::<c_void>() as HMODULE; 1024];
    let mut needed = 0u32;
    let mut names = HashSet::new();
    unsafe {
        if EnumProcessModules(
            handle,
            modules.as_mut_ptr(),
            (modules.len() * size_of::<HMODULE>()) as u32,
            &mut needed,
        ) != 0
        {
            let count = ((needed as usize / size_of::<HMODULE>()).min(modules.len())) as usize;
            for module in modules.iter().take(count) {
                let mut buffer = [0u16; 320];
                if GetModuleBaseNameW(handle, *module, buffer.as_mut_ptr(), buffer.len() as u32) > 0
                {
                    names.insert(
                        String::from_utf16_lossy(&buffer)
                            .trim_matches('\0')
                            .to_lowercase(),
                    );
                }
            }
        }
        CloseHandle(handle);
    }
    names
}

#[cfg(not(windows))]
fn try_loaded_modules(_pid: u32) -> HashSet<String> {
    HashSet::new()
}

#[cfg(windows)]
fn try_file_version(path: &str) -> HashMap<String, String> {
    use std::ffi::c_void;
    use std::ptr;

    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };

    let wide = wide_string(path);
    let size = unsafe { GetFileVersionInfoSizeW(wide.as_ptr(), ptr::null_mut()) };
    if size == 0 {
        return HashMap::new();
    }
    let mut buffer = vec![0u8; size as usize];
    if unsafe { GetFileVersionInfoW(wide.as_ptr(), 0, size, buffer.as_mut_ptr() as *mut c_void) }
        == 0
    {
        return HashMap::new();
    }
    let mut values = HashMap::new();
    for lang in ["040904b0", "040904e4", "000004b0"] {
        for key in [
            "ProductName",
            "FileDescription",
            "CompanyName",
            "OriginalFilename",
        ] {
            if values.contains_key(key) {
                continue;
            }
            let query = wide_string(&format!("\\StringFileInfo\\{lang}\\{key}"));
            let mut out: *mut c_void = ptr::null_mut();
            let mut length = 0u32;
            let ok = unsafe {
                VerQueryValueW(
                    buffer.as_ptr() as *const c_void,
                    query.as_ptr(),
                    &mut out,
                    &mut length,
                )
            };
            if ok != 0 && !out.is_null() && length > 0 {
                let text = unsafe {
                    let slice = std::slice::from_raw_parts(out as *const u16, length as usize);
                    String::from_utf16_lossy(slice)
                        .trim_matches('\0')
                        .trim()
                        .to_string()
                };
                if !text.is_empty() {
                    values.insert(key.to_string(), text);
                }
            }
        }
        if values.len() == 4 {
            break;
        }
    }
    values
}

#[cfg(not(windows))]
fn try_file_version(_path: &str) -> HashMap<String, String> {
    HashMap::new()
}

/// Publisher (CompanyName) of an executable, lower case, cached per path.
/// Returns None when the file has no version info or on other platforms.
pub fn publisher_for_exe(path: &str) -> Option<String> {
    use std::collections::HashMap as Map;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<Map<String, Option<String>>>> = OnceLock::new();
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    let cache = CACHE.get_or_init(|| Mutex::new(Map::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(found) = guard.get(path) {
            return found.clone();
        }
    }
    let found = try_file_version(path)
        .get("CompanyName")
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty());
    if let Ok(mut guard) = cache.lock() {
        guard.insert(path.to_string(), found.clone());
    }
    found
}

#[cfg(windows)]
fn wide_string(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_hash_is_16_hex_characters() {
        let hash = short_hash("fixture path");
        assert_eq!(hash.len(), 16);
        assert!(hash.chars().all(|ch| ch.is_ascii_hexdigit()));
    }

    #[test]
    fn ratings_and_names() {
        assert_eq!(clean_name("ELDEN RING™"), "ELDEN RING");
        assert!(meaningful("Elden Ring"));
        assert!(!meaningful("Microsoft Windows"));
    }

    #[test]
    fn path_heuristics() {
        assert!(path_hint(
            r"D:\Steam\steamapps\common\Elden Ring\eldenring.exe"
        ));
        assert!(crack_hint(r"D:\FitGirl Repacks\Setup.exe"));
        assert!(!path_hint(r"C:\Program Files\Google\Chrome\chrome.exe"));
    }

    #[test]
    fn a_real_steam_game_has_launcher_evidence_but_a_tool_does_not() {
        assert_eq!(
            crate::nongames::launcher_game_folder(
                r"D:\SteamLibrary\steamapps\common\Elden Ring\eldenring.exe"
            ),
            Some("Steam")
        );
        assert_eq!(
            crate::nongames::launcher_game_folder(
                r"C:\Program Files\Google\Chrome\Application\chrome.exe"
            ),
            None
        );
        assert_eq!(downweight_without_launcher(15, true), 15);
        assert_eq!(downweight_without_launcher(15, false), 10);
        assert!(downweight_without_launcher(8, false) < 8);
    }

    #[test]
    fn a_deny_listed_or_helper_exe_is_refused_even_in_a_game_folder() {
        for (name, path) in [
            ("vlc.exe", r"C:\Program Files\VideoLAN\VLC\vlc.exe"),
            (
                "chrome.exe",
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            ),
            (
                "MyGame Helper.exe",
                r"D:\SteamLibrary\steamapps\common\MyGame\MyGame Helper.exe",
            ),
            (
                "electron.exe",
                r"D:\SteamLibrary\steamapps\common\MyGame\electron.exe",
            ),
        ] {
            assert!(
                crate::nongames::reason_for_install(name, "", path).is_some(),
                "{name} must be refused"
            );
        }
        assert_eq!(
            crate::nongames::reason_for_install(
                "eldenring.exe",
                "FromSoftware",
                r"D:\SteamLibrary\steamapps\common\Elden Ring\Game\eldenring.exe"
            ),
            None
        );
    }

    #[test]
    fn non_game_names_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for name in NON_GAME_NAMES {
            assert!(seen.insert(*name), "duplicate non-game name: {name}");
        }
    }

    #[test]
    fn generic_names_are_scoped_to_system_apps() {
        assert!(!is_non_game_name("settings"));
        assert!(!is_non_game_name("arc"));
        assert!(is_generic_non_game_name("settings"));
        assert!(is_generic_non_game_name("arc"));
    }

    #[test]
    fn system_and_program_files_folders_do_not_depend_on_the_drive() {
        assert!(crate::nongames::is_system_path(
            r"D:\Windows\System32\app.exe"
        ));
        assert!(crate::nongames::is_system_path(
            r"E:\ProgramData\Package Cache\setup.exe"
        ));
        assert!(!crate::nongames::is_system_path(
            r"D:\Games\Windows\app.exe"
        ));
        assert!(in_program_files(r"C:\Program Files\Fixture\app.exe"));
        assert!(in_program_files(r"E:\Program Files (x86)\Fixture\app.exe"));
        assert!(!in_program_files(r"D:\Games\Program Files\Fixture\app.exe"));
    }

    #[test]
    fn opencode_desktop_is_never_tracked() {
        assert!(is_non_game_name("opencode-desktop.exe"));
        let games = detected_with_windows(
            vec![test_process(
                80,
                "opencode-desktop.exe",
                r"C:\Users\Parth\AppData\Local\Programs\@opencode-aidesktop\opencode-desktop.exe",
                None,
            )],
            vec![(80, "OpenCode")],
        );
        assert!(games.is_empty(), "OpenCode must not be tracked: {games:?}");
    }

    #[test]
    fn freebuff_is_never_a_game() {
        assert!(is_non_game_name("freebuff.exe"));
        assert!(is_non_game_name("Freebuff"));
        assert!(is_freebuff("freebuff.exe", ""));
        assert!(is_freebuff("electron.exe", "Freebuff — chat"));
        assert!(!is_freebuff("eldenring.exe", "ELDEN RING"));
    }

    #[test]
    fn each_supported_emulator_resolves_the_game_from_its_window_title() {
        let cases: &[(&str, &str, &str, &str)] = &[
            (
                "dolphin.exe",
                "Dolphin | The Legend of Zelda: The Wind Waker",
                "dolphin",
                "The Legend of Zelda: The Wind Waker",
            ),
            (
                "Dolphin.exe",
                "Metroid Prime - Dolphin 5.0-21460",
                "dolphin",
                "Metroid Prime",
            ),
            (
                "pcsx2-qt.exe",
                "PCSX2 2.0.2 - Shadow of the Colossus",
                "pcsx2",
                "Shadow of the Colossus",
            ),
            (
                "pcsx2.exe",
                "Final Fantasy X | PCSX2 1.6.0",
                "pcsx2",
                "Final Fantasy X",
            ),
            (
                "PPSSPPWindows64.exe",
                "PPSSPP v1.17.1 - God of War: Chains of Olympus",
                "ppsspp",
                "God of War: Chains of Olympus",
            ),
            (
                "PPSSPP.exe",
                "Monster Hunter Freedom Unite - PPSSPP v1.17.1",
                "ppsspp",
                "Monster Hunter Freedom Unite",
            ),
            (
                "duckstation-qt.exe",
                "DuckStation | Metal Gear Solid",
                "duckstation",
                "Metal Gear Solid",
            ),
            (
                "duckstation.exe",
                "Castlevania: Symphony of the Night - DuckStation 0.1-7145",
                "duckstation",
                "Castlevania: Symphony of the Night",
            ),
            (
                "mGBA.exe",
                "mGBA - Pokemon Emerald",
                "mgba",
                "Pokemon Emerald",
            ),
            ("mGBA.exe", "Golden Sun - mGBA 0.10.3", "mgba", "Golden Sun"),
            (
                "Cemu.exe",
                "Cemu 2.0-33 | Mario Kart 8",
                "cemu",
                "Mario Kart 8",
            ),
            (
                "Cemu.exe",
                "The Legend of Zelda: Breath of the Wild - Cemu 1.26.2f",
                "cemu",
                "The Legend of Zelda: Breath of the Wild",
            ),
        ];
        for (process, title, family, expected) in cases {
            let game = emulator_game_for(process, title, None)
                .unwrap_or_else(|| panic!("{process} / {title} must resolve to a game"));
            assert_eq!(game.emulator, *family, "{process}");
            assert_eq!(game.name, *expected, "{process} / {title}");
        }
    }

    #[test]
    fn wider_emulators_parse_real_title_formats_and_menus_stay_idle() {
        let cases: &[(&str, &str, &str, &str)] = &[
            (
                "retroarch.exe",
                "Super Mario World (Snes9x)",
                "retroarch",
                "Super Mario World",
            ),
            (
                "retroarch.exe",
                "Castlevania: Aria of Sorrow (mGBA)",
                "retroarch",
                "Castlevania: Aria of Sorrow",
            ),
            (
                "Ryujinx.exe",
                "Ryujinx 1.1.0 | The Legend of Zelda: Tears of the Kingdom",
                "ryujinx",
                "The Legend of Zelda: Tears of the Kingdom",
            ),
            (
                "Ryujinx.exe",
                "Metroid Dread | Ryujinx 1.1.0",
                "ryujinx",
                "Metroid Dread",
            ),
            (
                "yuzu.exe",
                "Super Mario Odyssey - yuzu 1734",
                "yuzu",
                "Super Mario Odyssey",
            ),
            (
                "yuzu.exe",
                "yuzu Early Access 4176 | Fire Emblem: Three Houses",
                "yuzu",
                "Fire Emblem: Three Houses",
            ),
            (
                "rpcs3.exe",
                "RPCS3 0.0.30-13400 | Demon's Souls",
                "rpcs3",
                "Demon's Souls",
            ),
            (
                "rpcs3.exe",
                "Metal Gear Solid 4 - RPCS3 0.0.30",
                "rpcs3",
                "Metal Gear Solid 4",
            ),
            (
                "shadPS4.exe",
                "Bloodborne | shadPS4 v0.4.0",
                "shadps4",
                "Bloodborne",
            ),
            (
                "shadPS4.exe",
                "shadPS4 v0.4.0 | Gravity Rush",
                "shadps4",
                "Gravity Rush",
            ),
            (
                "xemu.exe",
                "xemu 0.7.132 | Halo: Combat Evolved",
                "xemu",
                "Halo: Combat Evolved",
            ),
            (
                "xenia_canary.exe",
                "Xenia canary | Blue Dragon",
                "xenia",
                "Blue Dragon",
            ),
            (
                "xenia.exe",
                "Lost Odyssey - Xenia 1.0.0",
                "xenia",
                "Lost Odyssey",
            ),
            (
                "citra.exe",
                "Citra 1694 | Pokemon Ultra Sun",
                "citra",
                "Pokemon Ultra Sun",
            ),
        ];
        for (process, title, family, expected) in cases {
            let game = emulator_game_for(process, title, None)
                .unwrap_or_else(|| panic!("{process} / {title} must resolve to a game"));
            assert_eq!(game.emulator, *family, "{process}");
            assert_eq!(game.name, *expected, "{process} / {title}");
        }
        for (process, title) in [
            ("retroarch.exe", "RetroArch 1.19.0"),
            ("Ryujinx.exe", "Ryujinx 1.1.0"),
            ("yuzu.exe", "yuzu Early Access 4176"),
            ("rpcs3.exe", "RPCS3 0.0.30-13400"),
            ("shadPS4.exe", "shadPS4 v0.4.0"),
            ("xemu.exe", "xemu 0.7.132"),
            ("xenia_canary.exe", "Xenia canary 1.0.0"),
            ("citra.exe", "Citra 1694"),
        ] {
            assert!(
                emulator_game_for(process, title, None).is_none(),
                "{process} / {title:?} is an emulator menu, not a game"
            );
        }
    }

    #[test]
    fn wider_emulators_read_real_command_line_rom_and_title_formats() {
        let banners: &[(&str, &str, &str, &str)] = &[
            (
                "retroarch.exe",
                "RetroArch 1.19.0",
                r#""C:\RetroArch\retroarch.exe" -L "C:\RetroArch\cores\snes9x_libretro.dll" "D:\Roms\SNES\Chrono Trigger.sfc""#,
                "Chrono Trigger",
            ),
            (
                "yuzu.exe",
                "yuzu 1734",
                r#""C:\yuzu\yuzu.exe" "D:\Roms\Switch\Metroid Dread.nsp""#,
                "Metroid Dread",
            ),
            (
                "Ryujinx.exe",
                "Ryujinx 1.1.0",
                r#""C:\Ryujinx\Ryujinx.exe" "D:\Roms\Switch\Luigi's Mansion 3.xci""#,
                "Luigi's Mansion 3",
            ),
            (
                "rpcs3.exe",
                "RPCS3 0.0.30-13400",
                r#""C:\RPCS3\rpcs3.exe" "D:\Games\BLUS30443-[Demon's Souls]\PS3_GAME\USRDIR\EBOOT.BIN""#,
                "Demon's Souls",
            ),
            (
                "shadPS4.exe",
                "shadPS4 v0.4.0",
                r#""C:\shadPS4\shadPS4.exe" "D:\Games\CUSA00900\eboot.bin""#,
                "CUSA00900",
            ),
            (
                "xemu.exe",
                "xemu 0.7.132",
                r#""C:\xemu\xemu.exe" "D:\Roms\Xbox\Halo.iso""#,
                "Halo",
            ),
            (
                "xenia_canary.exe",
                "Xenia canary 1.0.0",
                r#""C:\Xenia\xenia_canary.exe" "D:\Games\Blue Dragon\default.xex""#,
                "Blue Dragon",
            ),
        ];
        for (process, banner, cmdline, expected) in banners {
            let game = emulator_game_for(process, banner, Some(cmdline))
                .unwrap_or_else(|| panic!("{process} command line must resolve"));
            assert_eq!(game.name, *expected, "{process}");
        }
    }

    #[test]
    fn emulator_menu_titles_do_not_count_as_a_game() {
        for (process, title) in [
            ("dolphin.exe", "Dolphin"),
            ("Dolphin.exe", "Dolphin 5.0-21460"),
            ("pcsx2-qt.exe", "PCSX2 2.0.2"),
            ("PPSSPPWindows64.exe", "PPSSPP v1.17.1"),
            ("duckstation-qt.exe", "DuckStation 0.1-7145"),
            ("mGBA.exe", "mGBA 0.10.3"),
            ("Cemu.exe", "Cemu 2.0-33"),
            ("Cemu.exe", ""),
        ] {
            assert!(
                emulator_game_for(process, title, None).is_none(),
                "{process} / {title:?} is only the emulator menu"
            );
        }
    }

    #[test]
    fn command_line_rom_paths_name_the_game_when_the_title_is_bare() {
        assert_eq!(
            emulator_game_for(
                "Dolphin.exe",
                "Dolphin",
                Some(r#""C:\Program Files\Dolphin\Dolphin.exe" -e "D:\Roms\GameCube\Super Mario Sunshine.rvz""#),
            )
            .expect("Dolphin ROM path")
            .name,
            "Super Mario Sunshine"
        );
        assert_eq!(
            emulator_game_for(
                "pcsx2-qt.exe",
                "PCSX2",
                Some(r#""C:\Program Files\PCSX2\pcsx2-qt.exe" "D:\Roms\PS2\God of War II.iso""#),
            )
            .expect("PCSX2 ISO path")
            .name,
            "God of War II"
        );
        assert_eq!(
            emulator_game_for(
                "PPSSPPWindows64.exe",
                "",
                Some(r#""C:\PPSSPP\PPSSPPWindows64.exe" --path="D:\Roms\PSP\Crisis Core.cso""#),
            )
            .expect("PPSSPP --path")
            .name,
            "Crisis Core"
        );
        assert_eq!(
            emulator_game_for(
                "mGBA.exe",
                "mGBA",
                Some(r#""C:\mGBA\mGBA.exe" "D:\Roms\GBA\Golden Sun.gba""#),
            )
            .expect("mGBA ROM")
            .name,
            "Golden Sun"
        );
        assert_eq!(
            emulator_game_for(
                "duckstation-qt.exe",
                "DuckStation",
                Some(r#""C:\DuckStation\duckstation-qt.exe" -- "D:\Roms\PS1\Silent Hill.chd""#),
            )
            .expect("DuckStation CHD")
            .name,
            "Silent Hill"
        );
        assert_eq!(
            emulator_game_for(
                "Cemu.exe",
                "Cemu",
                Some(r#""C:\Cemu\Cemu.exe" -g "D:\Roms\WiiU\Bayonetta 2.wux""#),
            )
            .expect("Cemu WUX")
            .name,
            "Bayonetta 2"
        );
    }

    #[test]
    fn each_game_inside_one_emulator_gets_its_own_session_key() {
        let wind_waker = emulator_game_for(
            "dolphin.exe",
            "Dolphin | The Legend of Zelda: The Wind Waker",
            None,
        )
        .expect("game");
        let metroid =
            emulator_game_for("dolphin.exe", "Metroid Prime - Dolphin 5.0", None).expect("game");
        assert_ne!(
            emulator_session_key(&wind_waker),
            emulator_session_key(&metroid)
        );
        assert!(emulator_session_key(&wind_waker).starts_with("auto:emu:dolphin:"));
        assert_eq!(
            emulator_session_key(&wind_waker),
            emulator_session_key(
                &emulator_game_for(
                    "dolphin.exe",
                    "Dolphin | The Legend of Zelda: The Wind Waker",
                    None
                )
                .expect("same game")
            ),
            "the same game keeps the same key"
        );
        let mgba = emulator_game_for("mGBA.exe", "mGBA - Golden Sun", None).expect("mgba");
        assert_eq!(mgba.name, "Golden Sun");
        assert_ne!(mgba.emulator, wind_waker.emulator);
        assert_ne!(
            emulator_session_key(&mgba),
            emulator_session_key(&wind_waker)
        );
    }

    #[test]
    fn emulator_family_covers_common_exe_variants_but_not_other_apps() {
        assert_eq!(emulator_family("Dolphin.exe"), Some("dolphin"));
        assert_eq!(emulator_family("pcsx2-qtx64.exe"), Some("pcsx2"));
        assert_eq!(emulator_family("PPSSPPWindows64.exe"), Some("ppsspp"));
        assert_eq!(
            emulator_family("duckstation-nogui.exe"),
            Some("duckstation")
        );
        assert_eq!(emulator_family("mGBA.exe"), Some("mgba"));
        assert_eq!(emulator_family("mgba-qt.exe"), Some("mgba"));
        assert_eq!(emulator_family("Cemu.exe"), Some("cemu"));
        assert_eq!(emulator_family("retroarch.exe"), Some("retroarch"));
        assert_eq!(emulator_family("Ryujinx.exe"), Some("ryujinx"));
        assert_eq!(emulator_family("yuzu.exe"), Some("yuzu"));
        assert_eq!(emulator_family("rpcs3.exe"), Some("rpcs3"));
        assert_eq!(emulator_family("shadPS4.exe"), Some("shadps4"));
        assert_eq!(emulator_family("xemu.exe"), Some("xemu"));
        assert_eq!(emulator_family("xenia_canary.exe"), Some("xenia"));
        assert_eq!(emulator_family("notepad.exe"), None);
    }

    fn test_window(title: &str) -> WindowInfo {
        WindowInfo {
            title: title.into(),
            visible: true,
            foreground: true,
            width: 1280,
            height: 720,
            ..WindowInfo::default()
        }
    }

    fn test_process(pid: u32, name: &str, exe: &str, parent: Option<u32>) -> ProcEntry {
        ProcEntry {
            pid,
            name: name.into(),
            exe: exe.into(),
            command_line: String::new(),
            memory: 512 * 1024 * 1024,
            cpu: 10.0,
            start_time: 1,
            parent_pid: parent,
        }
    }

    fn detected_with_windows(
        processes: Vec<ProcEntry>,
        windows: Vec<(u32, &str)>,
    ) -> Vec<AutoGame> {
        let snapshot = Snapshot {
            entries: processes,
            ..Snapshot::default()
        };
        let windows: HashMap<u32, WindowInfo> = windows
            .into_iter()
            .map(|(pid, title)| (pid, test_window(title)))
            .collect();
        let mut detector = AutoDetector::new();
        detector.games_with_windows(&snapshot, &windows, &[], &[], false)
    }

    #[test]
    fn middleware_launcher_left_open_for_hours_is_never_tracked() {
        // The exact failure mode: a launcher/middleware window stays open in
        // the background for hours. Even with a visible window, game-sized
        // memory and a foreground-looking title it must not become a session.
        let games = detected_with_windows(
            vec![test_process(
                70,
                "ParadoxLauncher.exe",
                r"C:\Program Files\Paradox Interactive\Paradox Launcher\ParadoxLauncher.exe",
                None,
            )],
            vec![(70, "Paradox Launcher")],
        );
        assert!(games.is_empty(), "launcher must not be tracked: {games:?}");
        // A launcher exe inside the game's own folder is still excluded while
        // the real game exe is the one tracked.
        let games = detected_with_windows(
            vec![
                test_process(71, "Launcher.exe", r"D:\Games\Hades II\Launcher.exe", None),
                test_process(72, "Hades2.exe", r"D:\Games\Hades II\Hades2.exe", None),
            ],
            vec![(71, "Hades II"), (72, "Hades II")],
        );
        assert!(
            games
                .iter()
                .all(|game| game.name != "Launcher" && !game.exe_path.ends_with("Launcher.exe")),
            "only the game exe is tracked: {games:?}"
        );
        assert!(
            games
                .iter()
                .any(|game| game.exe_path.ends_with("Hades2.exe")),
            "the real game is still tracked: {games:?}"
        );
    }

    #[test]
    fn splash_child_and_grandchild_inherit_the_parent_game_key() {
        let mut parent = test_process(10, "Hades2.exe", r"D:\Games\Hades II\Hades2.exe", None);
        parent.start_time = 100;
        let mut helper = test_process(
            11,
            "helper.exe",
            r"D:\Games\Hades II\bin\helper.exe",
            Some(10),
        );
        helper.start_time = 101;
        let mut splash = test_process(
            12,
            "HadesSplash.exe",
            r"D:\Games\Hades II\splash\HadesSplash.exe",
            Some(11),
        );
        splash.start_time = 102;
        let snapshot = Snapshot {
            entries: vec![parent.clone(), helper, splash],
            ..Snapshot::default()
        };
        let windows: HashMap<u32, WindowInfo> =
            [(10, test_window("Hades II")), (12, test_window("Hades II"))]
                .into_iter()
                .collect();
        let mut detector = AutoDetector::new();
        let games = detector.games_with_windows(&snapshot, &windows, &[], &[], false);
        assert_eq!(games.len(), 1, "one launch chain is one game: {games:?}");
        assert_eq!(games[0].name, "Hades II");
        assert_eq!(
            games[0].key,
            format!("auto:{}", short_hash(&norm_path(&parent.exe))),
            "the main game key wins, not the splash exe key"
        );
        assert!(games[0]
            .reasons
            .iter()
            .any(|reason| reason.contains("splash/process chain")));
    }

    #[test]
    fn launchbox_splash_then_main_process_keeps_one_session_key() {
        assert_eq!(
            install_root(r"D:\Games\Hades II\splash\Splash.exe"),
            install_root(r"D:\Games\Hades II\Hades2.exe"),
            "splash wrapper folder climbs to the game install root"
        );
        let mut launcher = test_process(
            20,
            "LaunchBox.exe",
            r"C:\Program Files\LaunchBox\LaunchBox.exe",
            None,
        );
        launcher.start_time = 100;
        let mut splash = test_process(
            21,
            "Splash.exe",
            r"D:\Games\Hades II\splash\Splash.exe",
            Some(20),
        );
        splash.start_time = 101;
        let snapshot1 = Snapshot {
            entries: vec![launcher.clone(), splash.clone()],
            ..Snapshot::default()
        };
        let windows1: HashMap<u32, WindowInfo> =
            [(21, test_window("Hades II"))].into_iter().collect();
        let mut detector = AutoDetector::new();
        let first = detector.games_with_windows(&snapshot1, &windows1, &[], &[], false);
        assert_eq!(first.len(), 1, "LaunchBox itself is not a game: {first:?}");
        assert_eq!(first[0].name, "Hades II");
        let chain_key = first[0].key.clone();
        // Splash exits, the main process appears as a sibling under LaunchBox.
        let mut main = test_process(22, "Hades2.exe", r"D:\Games\Hades II\Hades2.exe", Some(20));
        main.start_time = 102;
        let snapshot2 = Snapshot {
            entries: vec![launcher, main],
            ..Snapshot::default()
        };
        let windows2: HashMap<u32, WindowInfo> =
            [(22, test_window("Hades II"))].into_iter().collect();
        let second = detector.games_with_windows(&snapshot2, &windows2, &[], &[], false);
        assert_eq!(second.len(), 1, "{second:?}");
        assert_eq!(
            second[0].key, chain_key,
            "the main process after the splash keeps the same game key"
        );
        assert_eq!(second[0].name, "Hades II");
        assert!(second[0]
            .reasons
            .iter()
            .any(|r| r.contains("splash/process chain")));
    }

    #[test]
    fn running_vconsole2_in_a_steam_game_folder_is_not_a_game() {
        let games = detected_with_windows(
            vec![test_process(
                77,
                "vconsole2.exe",
                r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\vconsole2.exe",
                None,
            )],
            vec![(77, "VConsole2 (64-bit)")],
        );
        assert!(
            games.is_empty(),
            "a console helper inside a game folder must not count: {games:?}"
        );
    }

    fn overlay_window() -> WindowInfo {
        WindowInfo {
            title: "Cua.AgentCursorOverlay.default".into(),
            visible: true,
            foreground: true,
            fullscreen: true,
            width: 1920,
            height: 1080,
            ..WindowInfo::default()
        }
    }

    fn cua_driver(pid: u32, start_time: u64, parent: Option<u32>) -> ProcEntry {
        let mut proc = test_process(
            pid,
            "cua-driver.exe",
            r"C:\Users\Parth\.config\freebuff-desktop\runtimes\computer-driver\0.76.3\win32-x64\cua-driver.exe",
            parent,
        );
        proc.start_time = start_time;
        proc
    }

    fn ets2(pid: u32, start_time: u64, parent: Option<u32>) -> ProcEntry {
        let mut proc = test_process(
            pid,
            "eurotrucks2.exe",
            r"C:\My_data\Games\Euro.Truck.Simulator.2.v1.62.4.2-P2P\bin\win_x64\eurotrucks2.exe",
            parent,
        );
        proc.start_time = start_time;
        proc
    }

    #[test]
    fn helper_overlay_seen_first_then_real_game_counts_only_the_game() {
        // The real failure: the agent cursor overlay is counted first, then
        // the game starts as its child and inherits the helper's identity.
        let mut detector = AutoDetector::new();
        let helper_snapshot = Snapshot {
            entries: vec![cua_driver(30, 100, None)],
            ..Snapshot::default()
        };
        let helper_windows: HashMap<u32, WindowInfo> =
            [(30, overlay_window())].into_iter().collect();
        let first = detector.games_with_windows(&helper_snapshot, &helper_windows, &[], &[], false);
        assert!(
            first.is_empty(),
            "the overlay helper alone is not a game: {first:?}"
        );

        let snapshot = Snapshot {
            entries: vec![cua_driver(30, 100, None), ets2(31, 101, Some(30))],
            ..Snapshot::default()
        };
        let windows: HashMap<u32, WindowInfo> = [
            (30, overlay_window()),
            (31, test_window("Euro Truck Simulator 2")),
        ]
        .into_iter()
        .collect();
        let games = detector.games_with_windows(&snapshot, &windows, &[], &[], false);
        assert_eq!(games.len(), 1, "only the real game is counted: {games:?}");
        let game = &games[0];
        assert_eq!(game.name, "Euro Truck Simulator 2");
        assert!(game.exe_path.ends_with("eurotrucks2.exe"), "{game:?}");
        assert_eq!(
            game.key,
            format!("auto:{}", short_hash(&norm_path(&game.exe_path))),
            "the game keeps its own key, not the helper's"
        );
        assert!(
            !game
                .reasons
                .iter()
                .any(|reason| reason.contains("splash/process chain")),
            "the helper chain is not inherited: {game:?}"
        );
        assert!(
            game.reasons
                .iter()
                .any(|reason| reason.contains("known game executable")),
            "detection reasons stay in the log: {game:?}"
        );
    }

    #[test]
    fn real_game_seen_first_then_helper_overlay_keeps_the_game() {
        let snapshot = Snapshot {
            entries: vec![ets2(30, 100, None), cua_driver(31, 101, Some(30))],
            ..Snapshot::default()
        };
        let windows: HashMap<u32, WindowInfo> = [
            (30, test_window("Euro Truck Simulator 2")),
            (31, overlay_window()),
        ]
        .into_iter()
        .collect();
        let mut detector = AutoDetector::new();
        let games = detector.games_with_windows(&snapshot, &windows, &[], &[], false);
        assert_eq!(
            games.len(),
            1,
            "the helper child is not a second game: {games:?}"
        );
        assert_eq!(games[0].name, "Euro Truck Simulator 2");
        assert!(games[0].exe_path.ends_with("eurotrucks2.exe"));
        assert_eq!(
            games[0].key,
            format!("auto:{}", short_hash(&norm_path(&games[0].exe_path)))
        );
    }

    #[test]
    fn helper_overlay_alone_is_never_tracked() {
        let snapshot = Snapshot {
            entries: vec![cua_driver(30, 100, None)],
            ..Snapshot::default()
        };
        let windows: HashMap<u32, WindowInfo> = [(30, overlay_window())].into_iter().collect();
        let mut detector = AutoDetector::new();
        let games = detector.games_with_windows(&snapshot, &windows, &[], &[], false);
        assert!(
            games.is_empty(),
            "a helper overlay with a fullscreen window is not a game: {games:?}"
        );
    }

    #[test]
    fn two_real_games_beside_a_helper_keep_their_own_names_and_keys() {
        let mut hades = test_process(32, "Hades2.exe", r"D:\Games\Hades II\Hades2.exe", None);
        hades.start_time = 102;
        let snapshot = Snapshot {
            entries: vec![cua_driver(30, 100, None), ets2(31, 101, Some(30)), hades],
            ..Snapshot::default()
        };
        let windows: HashMap<u32, WindowInfo> = [
            (30, overlay_window()),
            (31, test_window("Euro Truck Simulator 2")),
            (32, test_window("Hades II")),
        ]
        .into_iter()
        .collect();
        let mut detector = AutoDetector::new();
        let games = detector.games_with_windows(&snapshot, &windows, &[], &[], false);
        assert_eq!(games.len(), 2, "two real games and no helper: {games:?}");
        let mut names: Vec<&str> = games.iter().map(|game| game.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, vec!["Euro Truck Simulator 2", "Hades II"]);
        for game in &games {
            assert_eq!(
                game.key,
                format!("auto:{}", short_hash(&norm_path(&game.exe_path))),
                "{game:?}"
            );
            assert!(
                !game
                    .reasons
                    .iter()
                    .any(|reason| reason.contains("splash/process chain")),
                "two different games do not chain onto each other: {game:?}"
            );
        }
    }

    #[test]
    fn n_plus_plus_launched_from_cmd_is_tracked_by_its_real_executable() {
        let games = detected_with_windows(
            vec![
                test_process(10, "cmd.exe", r"C:\Windows\System32\cmd.exe", None),
                test_process(11, "n++.exe", r"D:\Tools\n++\n++.exe", Some(10)),
            ],
            vec![(11, "Untitled Window")],
        );
        assert_eq!(games.len(), 1, "{games:?}");
        assert_eq!(games[0].name, "N++");
        assert_eq!(games[0].exe_path, r"D:\Tools\n++\n++.exe");
        assert!(games[0]
            .reasons
            .iter()
            .any(|reason| reason.contains("known game executable")));
    }

    #[test]
    fn similar_process_name_is_not_matched_as_n_plus_plus() {
        assert_eq!(
            known_game_for_process(r"D:\Tools\NotN++\n++.exe", "n++.exe", "Untitled Window"),
            None
        );
        let games = detected_with_windows(
            vec![test_process(
                12,
                "n++.exe",
                r"D:\Tools\NotN++\n++.exe",
                None,
            )],
            vec![(12, "Untitled Window")],
        );
        assert!(
            games.iter().all(|game| {
                game.name != "N++"
                    && !game
                        .reasons
                        .iter()
                        .any(|reason| reason.contains("known game executable"))
            }),
            "{games:?}"
        );
    }

    #[test]
    fn n_plus_plus_matched_by_title_and_executable_is_one_game() {
        let games = detected_with_windows(
            vec![test_process(13, "n++.exe", r"D:\Tools\n++\n++.exe", None)],
            vec![(13, "N++")],
        );
        assert_eq!(games.len(), 1, "{games:?}");
        assert_eq!(games[0].name, "N++");
    }

    #[test]
    fn vodka_layer_tracks_the_real_game_not_vodka() {
        let games = detected_with_windows(
            vec![test_process(
                20,
                "vodka.exe",
                r"C:\Games\VODKA\vodka.exe",
                None,
            )],
            vec![(20, "Grand Theft Auto VI")],
        );
        assert_eq!(games.len(), 1, "{games:?}");
        assert_eq!(games[0].name, "Grand Theft Auto VI");
        assert_eq!(games[0].window_title, "Grand Theft Auto VI");
        assert!(games[0].key.starts_with("auto:launcher:vodka:"));
    }

    #[test]
    fn vodka_launcher_without_a_game_is_not_tracked() {
        for (pid, name) in [(30, "vodka-launcher.exe"), (31, "vodka.exe")] {
            let exe = format!(r"C:\Program Files\VODKA\{name}");
            let games = detected_with_windows(
                vec![test_process(pid, name, &exe, None)],
                vec![(pid, "VODKA")],
            );
            assert!(
                games.is_empty(),
                "{name} with only a launcher title: {games:?}"
            );
        }
    }

    #[test]
    fn launcher_game_tracks_the_child_real_exe_not_the_launcher() {
        let games = detected_with_windows(
            vec![
                test_process(42, "vodka.exe", r"C:\Program Files\VODKA\vodka.exe", None),
                test_process(43, "Hades2.exe", r"D:\Games\Hades II\Hades2.exe", Some(42)),
            ],
            vec![(42, "VODKA"), (43, "Hades II")],
        );
        assert_eq!(games.len(), 1, "{games:?}");
        assert_eq!(games[0].name, "Hades II");
        assert!(games[0].key.starts_with("auto:launcher:vodka:"));
        assert_eq!(
            games[0].exe_path, r"D:\Games\Hades II\Hades2.exe",
            "running state follows the real game child, not vodka.exe"
        );
    }

    #[test]
    fn vodka_launcher_takes_game_from_child_without_double_counting() {
        let games = detected_with_windows(
            vec![
                test_process(
                    40,
                    "vodka-launcher.exe",
                    r"C:\Program Files\VODKA\vodka-launcher.exe",
                    None,
                ),
                test_process(
                    41,
                    "vodka.exe",
                    r"C:\Program Files\VODKA\vodka.exe",
                    Some(40),
                ),
            ],
            vec![(40, "VODKA"), (41, "Grand Theft Auto VI")],
        );
        assert_eq!(games.len(), 1, "{games:?}");
        assert_eq!(games[0].name, "Grand Theft Auto VI");
        assert!(games[0].key.starts_with("auto:launcher:vodka:"));
    }

    #[test]
    fn emulator_flow_still_tracks_the_game_inside_the_window() {
        let games = detected_with_windows(
            vec![test_process(
                50,
                "dolphin.exe",
                r"C:\Program Files\Dolphin\Dolphin.exe",
                None,
            )],
            vec![(50, "Dolphin | The Legend of Zelda: The Wind Waker")],
        );
        assert_eq!(games.len(), 1, "{games:?}");
        assert_eq!(games[0].name, "The Legend of Zelda: The Wind Waker");
        assert!(games[0].key.starts_with("auto:emu:dolphin:"));

        let menu = detected_with_windows(
            vec![test_process(
                51,
                "dolphin.exe",
                r"C:\Program Files\Dolphin\Dolphin.exe",
                None,
            )],
            vec![(51, "Dolphin")],
        );
        assert!(
            menu.is_empty(),
            "emulator menu must not be a game: {menu:?}"
        );
    }

    #[test]
    fn a_user_rule_tracks_an_unknown_indie_exe_and_pause_stops_it() {
        let snapshot = Snapshot {
            entries: vec![test_process(
                40,
                "myindie.exe",
                r"C:\Indie\myindie.exe",
                None,
            )],
            ..Default::default()
        };
        let mut rules = Vec::new();
        crate::userrules::add_rule(&mut rules, "myindie.exe").expect("add rule");
        let games = apply_user_rules(&snapshot, Vec::new(), &rules);
        assert_eq!(games.len(), 1, "{games:?}");
        assert_eq!(games[0].name, "Myindie");
        assert!(games[0]
            .reasons
            .iter()
            .any(|reason| reason == "user rule: myindie.exe"));
        assert!(crate::userrules::set_paused(
            &mut rules,
            "myindie.exe",
            true
        ));
        assert!(apply_user_rules(&snapshot, Vec::new(), &rules).is_empty());
    }

    #[test]
    fn a_user_rule_does_not_override_a_built_in_non_game() {
        let snapshot = Snapshot {
            entries: vec![test_process(
                41,
                "vlc.exe",
                r"C:\Program Files\VideoLAN\VLC\vlc.exe",
                None,
            )],
            ..Default::default()
        };
        let mut rules = Vec::new();
        crate::userrules::add_rule(&mut rules, "vlc.exe").expect("add rule");
        assert!(apply_user_rules(&snapshot, Vec::new(), &rules).is_empty());
    }

    #[test]
    fn test_detection_reports_built_in_user_not_a_game_and_ignored() {
        let snapshot = Snapshot {
            entries: vec![
                test_process(
                    50,
                    "FixtureQuest.exe",
                    r"D:\SteamLibrary\steamapps\common\Fixture Quest\FixtureQuest.exe",
                    None,
                ),
                test_process(51, "myindie.exe", r"C:\Indie\myindie.exe", None),
                test_process(
                    52,
                    "vlc.exe",
                    r"C:\Program Files\VideoLAN\VLC\vlc.exe",
                    None,
                ),
                test_process(53, "notes.exe", r"C:\Apps\notes\notes.exe", None),
                test_process(54, "pausedgame.exe", r"C:\Indie\pausedgame.exe", None),
                test_process(55, "unknown.exe", r"C:\Apps\unknown\unknown.exe", None),
            ],
            ..Default::default()
        };
        let windows: HashMap<u32, WindowInfo> = vec![
            (50, test_window("Fixture Quest")),
            (
                51,
                WindowInfo {
                    visible: true,
                    ..WindowInfo::default()
                },
            ),
            (52, test_window("VLC media player")),
            (53, test_window("Notes")),
            (
                54,
                WindowInfo {
                    visible: true,
                    ..WindowInfo::default()
                },
            ),
            (
                55,
                WindowInfo {
                    visible: true,
                    ..WindowInfo::default()
                },
            ),
        ]
        .into_iter()
        .collect();
        let mut config = crate::config::Config::default();
        config.ignored_processes.push("notes.exe".into());
        config.add_user_game_rule("myindie.exe").expect("add rule");
        config
            .add_user_game_rule("pausedgame.exe")
            .expect("add paused rule");
        config.set_user_game_rule_paused("pausedgame.exe", true);
        let rows = test_detection_with_windows(&config, &snapshot, &windows);
        let find = |name: &str| {
            rows.iter()
                .find(|row| row.process.eq_ignore_ascii_case(name))
                .unwrap_or_else(|| panic!("missing row for {name}: {rows:?}"))
        };
        let built = find("FixtureQuest.exe");
        assert_eq!(built.verdict, DetectionVerdict::BuiltIn);
        assert!(built.reason.starts_with("Built-in: "), "{}", built.reason);
        let user = find("myindie.exe");
        assert_eq!(user.verdict, DetectionVerdict::UserRule);
        assert!(user.reason.contains("user rule: myindie.exe"));
        let vlc = find("vlc.exe");
        assert_eq!(vlc.verdict, DetectionVerdict::NotAGame);
        assert!(vlc.reason.starts_with("Built-in not a game: "));
        let notes = find("notes.exe");
        assert_eq!(notes.verdict, DetectionVerdict::Ignored);
        assert!(notes.reason.contains("ignored process name"));
        let paused = find("pausedgame.exe");
        assert_eq!(paused.verdict, DetectionVerdict::Ignored);
        assert!(paused.reason.contains("paused"));
        let unknown = find("unknown.exe");
        assert_eq!(unknown.verdict, DetectionVerdict::Ignored);
        assert!(unknown.reason.contains("AutoDetector returned no match"));
    }

    #[test]
    fn test_detection_honours_a_not_a_game_app_rule() {
        let snapshot = Snapshot {
            entries: vec![test_process(
                60,
                "mystery.exe",
                r"C:\Apps\Mystery\mystery.exe",
                None,
            )],
            ..Default::default()
        };
        let windows: HashMap<u32, WindowInfo> =
            vec![(60, test_window("Mystery"))].into_iter().collect();
        let mut config = crate::config::Config::default();
        let rule = crate::apprules::AppRule::new(
            "Mystery",
            r"C:\Apps\Mystery\mystery.exe",
            r"C:\Apps\Mystery",
        );
        config.set_app_ignored(rule, true);
        let rows = test_detection_with_windows(&config, &snapshot, &windows);
        let row = rows
            .iter()
            .find(|row| row.process.eq_ignore_ascii_case("mystery.exe"))
            .expect("mystery row");
        assert_eq!(row.verdict, DetectionVerdict::NotAGame);
        assert!(row.reason.starts_with("Not a game rule: "));
    }
}
