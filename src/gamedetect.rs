use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use sha1::{Digest, Sha1};

use crate::procs::{ProcEntry, Snapshot};

// ---------------------------------------------------------------- exclusions
const NON_GAME_NAMES: &[&str] = &[
    "chrome",
    "msedge",
    "firefox",
    "brave",
    "opera",
    "opera_gx",
    "vivaldi",
    "iexplore",
    "chromium",
    "thorium",
    "waterfox",
    "librewolf",
    "floorp",
    "discord",
    "discordcanary",
    "discordptb",
    "slack",
    "teams",
    "ms-teams",
    "zoom",
    "skype",
    "telegram",
    "whatsapp",
    "signal",
    "element",
    "messenger",
    "guilded",
    "mumble",
    "ts3client_win64",
    "ts3client_win32",
    "spotify",
    "vlc",
    "mpv",
    "potplayermini64",
    "potplayermini",
    "wmplayer",
    "itunes",
    "musicbee",
    "foobar2000",
    "plex",
    "plexmediaplayer",
    "obs64",
    "obs32",
    "obs-browser-page",
    "streamlabs obs",
    "handbrake",
    "resolve",
    "photoshop",
    "illustrator",
    "aftereffects",
    "audition",
    "lightroom",
    "code",
    "cursor",
    "windsurf",
    "sublime_text",
    "notepad++",
    "idea64",
    "pycharm64",
    "webstorm64",
    "rider64",
    "clion64",
    "studio64",
    "devenv",
    "eclipse",
    "androidstudio64",
    "postman",
    "insomnia",
    "winword",
    "powerpoint",
    "outlook",
    "onenote",
    "msaccess",
    "mspub",
    "visio",
    "acrobat",
    "acrord32",
    "foxitreader",
    "notepad",
    "wordpad",
    "explorer",
    "taskmgr",
    "regedit",
    "mmc",
    "systemsettings",
    "steam",
    "steamwebhelper",
    "steamservice",
    "steamerrorreporter",
    "epicgameslauncher",
    "epicwebhelper",
    "riotclientservices",
    "riotclientux",
    "riotclientcrashhandler",
    "battle.net",
    "battle.net helper",
    "agent",
    "origin",
    "eaapp",
    "eadesktop",
    "ubisoftconnect",
    "upc",
    "uplay",
    "galaxyclient",
    "galaxyclienthelper",
    "goggalaxy",
    "itch",
    "rockstarlauncher",
    "socialclub",
    "playnite",
    "amazon games",
    "bethesdanetlauncher",
    "rundll32",
    "dllhost",
    "sihost",
    "conhost",
    "gamebar",
    "gamebarftserver",
    "nvidia share",
    "nvcontainer",
    "amdow",
    "radeonsoftware",
    "rtkngui64",
    "igfxem",
    "ctfmon",
    "lockapp",
    "logonui",
    "dwm",
    "securityhealthsystray",
    "wallpaper32",
    "wallpaper64",
    "rainmeter",
    "lightshot",
    "sharex",
    "everything",
    "7zfm",
    "winrar",
    "searchhost",
    "gamingservices",
    "gamingservicesnet",
    "crossdeviceservice",
    "widgetservice",
    "microsoftstartfeedprovider",
    "snippingtool",
    "quickassist",
    "todo",
    "rtkuwp",
    "nahimic3",
    "nahimicservice",
    "applicationframehost",
    "nvidia app",
    "nvsphelper64",
    "geforce experience",
    "nvidia broadcast",
    "amdrsserv",
    "rtss",
    "rivatuner",
    "msiafterburner",
    "msi afterburner",
    "asusframework",
    "armourycrate",
    "lightingservice",
    "logioptionsplus",
    "lghub",
    "logitechg",
    "synapse",
    "razer synapse",
    "icue",
    "corsair",
    "signalrgb",
    "wallpaper engine",
    "voicemod",
    "elgato",
    "wave link",
    "overwolf",
    "medal",
    "outplayed",
    "obs",
    "streamlabs",
    "elgato studio",
    "calculator",
    "calculatorapp",
    "photos",
    "photosapp",
    "microsoft.photos",
    "video.ui",
    "movies",
    "netflix",
    "hulu",
    "disney",
    "primevideo",
    "todos",
    "screensketch",
    "yourphone",
    "phoneexperiencehost",
    "msteams",
    "winstore",
    "xboxapp",
    "xboxpcapp",
    "gamingapp",
    "gamepass",
    "mail",
    "calendar",
    "people",
    "camera",
    "soundrecorder",
    "mediaplayer",
    "stickynotes",
    "paint",
    "clock",
    "alarms",
    "maps",
    "weather",
    "news",
    "feedbackhub",
    "gethelp",
    "officehub",
    "microsoftstore",
    "microsoftstart",
    "unity",
    "unityhub",
    "unrealeditor",
    "ue4editor",
    "ue5editor",
    "godot",
    "gamemaker",
    "gms2",
    "rpgmaker",
    "blender",
    "krita",
    "aseprite",
    "vortex",
    "modorganizer",
    "mo2",
    "easyanticheat",
    "easyanticheat_eos",
    "easyanticheat_setup",
    "beservice",
    "battleye",
    "vgc",
    "vgk",
    "vgtray",
    "riotvanguard",
    "anticheatexpert",
    "crashpad_handler",
    "crashreporter",
    "werfault",
    "dxsetup",
    "vcredist_x64",
    "vcredist_x86",
    "msiexec",
    "unins000",
    "uninstall",
    "setup",
    "installer",
    "update",
    "updater",
    "patcher",
    "launcher_installer",
    "python",
    "pythonw",
    "py",
    "gamehours",
    "freebuff",
];

/// Names that are only non-games when they come from a system/Windows app path.
/// A real game can legitimately be called "Settings", "Store", "Arc", etc.
const GENERIC_NON_GAME_NAMES: &[&str] =
    &["arc", "zen", "store", "word", "excel", "xbox", "settings"];

const NON_GAME_SUBSTRINGS: &[&str] = &[
    "freebuff",
    "crashhandler",
    "crashreport",
    "crashpad",
    "bugreport",
    "unins",
    "installer",
    "updater",
    "patcher",
    "redist",
    "dxsetup",
    "vcredist",
    "dotnet",
    "webview",
    "gamebar",
    "overlay",
    "cef",
    "easyanticheat",
    "battleye",
    "vgc",
    "vgk",
    "headless",
    "service",
];

const NON_GAME_COMPANIES: &[&str] = &[
    "google llc",
    "google inc.",
    "mozilla corporation",
    "adobe inc.",
    "adobe systems",
    "slack technologies",
    "discord inc.",
    "zoom video communications, inc.",
    "microsoft corporation",
    "apple inc.",
    "valence media",
    "netflix, inc.",
    "spotify ab",
    "obs project",
    "valve corporation",
    "nvidia corporation",
    "advanced micro devices, inc.",
    "razer inc.",
    "logitech",
    "corsair memory, inc.",
    "realtek semiconductor corp.",
    "micro-star international",
    "asustek computer inc.",
    "signalrgb",
    "overwolf ltd.",
    "elgato",
    "logitech europe s.a.",
];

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

const NON_GAME_WINDOW_CLASSES: &[&str] = &[
    "chrome_widgetwin_1",
    "mozillawindowclass",
    "notepad",
    "cabinetwclass",
    "cascadia_hosting_window_class",
    "mintty",
    "applicationframehost",
    "winuidesktopwin32windowclass",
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
const NON_GAME_MODULES: &[&str] = &[
    "libcef.dll",
    "chrome_elf.dll",
    "electron",
    "node.dll",
    "qt5core",
    "qt6core",
];

const SYSTEM_PATH_PREFIXES: &[&str] = &[
    "c:\\windows\\",
    "c:\\programdata\\microsoft\\windows defender\\",
    "c:\\programdata\\package cache\\",
    "c:\\program files\\common files\\",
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

#[derive(Clone, Debug, Default)]
struct WindowInfo {
    title: String,
    class_name: String,
    width: i32,
    height: i32,
    fullscreen: bool,
    foreground: bool,
    visible: bool,
}

pub struct AutoDetector {
    recent: HashMap<String, Recent>,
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
        let windows = collect_windows();
        let now = Instant::now();
        for entry in &snapshot.entries {
            self.evaluate(
                entry,
                &windows,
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
        windows: &HashMap<u32, WindowInfo>,
        ignored_names: &HashSet<String>,
        ignored_paths: &[String],
        aggressive: bool,
        now: Instant,
    ) {
        let name_lower = proc.name.to_lowercase();
        if ignored_names.contains(&name_lower) || ignored_names.contains(&stem(&proc.name)) {
            return;
        }
        let path = if proc.exe.is_empty() {
            String::new()
        } else {
            proc.exe.clone()
        };
        let norm = norm_path(&path);
        if !norm.is_empty() && ignored_paths.iter().any(|prefix| norm.starts_with(prefix)) {
            return;
        }
        if is_non_game_name(&proc.name) {
            return;
        }
        if !path.is_empty() && is_system_path(&path) {
            return;
        }
        let path_lower = path.to_lowercase();
        if is_generic_non_game_name(&proc.name)
            && (path.is_empty()
                || is_system_path(&path)
                || path_lower.contains("\\windowsapps\\")
                || path_lower.contains("\\microsoft office\\"))
        {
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
            return;
        }
        let has_window = window.map(|w| w.visible).unwrap_or(false);
        let fullscreen = window.map(|w| w.fullscreen).unwrap_or(false);
        let foreground = window.map(|w| w.foreground).unwrap_or(false);

        let uwp = path_lower.contains("\\windowsapps\\");
        if !path.is_empty() && uwp && !self.windows_game(&path) && !aggressive {
            return;
        }
        let path_hint = !path.is_empty() && (path_hint(&path) || self.windows_game(&path));
        let crack_hint = !path.is_empty() && crack_hint(&path);
        if !path.is_empty() && self.is_chromium(&path) && !(path_hint || crack_hint) {
            return;
        }
        if !has_window {
            return;
        }
        let has_title = window
            .map(|w| {
                !w.title.trim().is_empty()
                    || GAME_WINDOW_CLASSES.contains(&w.class_name.to_lowercase().as_str())
            })
            .unwrap_or(false);
        let game_class = window
            .map(|w| GAME_WINDOW_CLASSES.contains(&w.class_name.to_lowercase().as_str()))
            .unwrap_or(false);
        if !has_title && !path_hint && !fullscreen && !game_class {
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
            && NON_GAME_COMPANIES.contains(&company.as_str())
        {
            return;
        }
        let modules = if has_window || path_hint || crack_hint || proc.memory > 400 * 1024 * 1024 {
            self.loaded_modules(proc)
        } else {
            HashSet::new()
        };
        if modules.iter().any(|module| {
            NON_GAME_MODULES
                .iter()
                .any(|marker| module.contains(marker))
        }) && !(path_hint || crack_hint)
        {
            return;
        }
        let game_files = if !path.is_empty() && (has_window || path_hint || crack_hint) {
            self.has_game_files(&path)
        } else {
            false
        };

        let mut score = 0;
        let mut reasons = Vec::new();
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
            if NON_GAME_WINDOW_CLASSES.contains(&class.as_str())
                && !(path_hint || crack_hint || fullscreen)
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
            if !path_lower.starts_with("c:\\program files") {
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
            if !path_lower.starts_with("c:\\program files")
                && !path_lower.starts_with("c:\\program files (x86)")
            {
                score += 1;
            }
        }
        if let Some(window) = window {
            let title = window.title.to_lowercase();
            let stem = stem(&proc.name);
            if !title.is_empty() && (title.contains(&stem) || stem.contains(&title)) {
                score += 1;
            }
        }

        let strong = path_hint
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
            .map(|window| {
                NON_GAME_WINDOW_CLASSES.contains(&window.class_name.to_lowercase().as_str())
            })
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
        let key = format!("auto:{}", short_hash(&norm_path(&path)));
        let mut display = display_name(
            &path,
            window.map(|w| w.title.as_str()).unwrap_or(""),
            &version,
        );
        if EMULATORS.contains(&stem(&proc.name).as_str()) {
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
        let reasons = reasons
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let store = crate::stores::from_path(&path);
        let game = AutoGame {
            key: key.clone(),
            name: display,
            exe_path: path,
            score,
            reasons,
            store,
        };
        self.recent
            .entry(key)
            .and_modify(|recent| {
                recent.game = game.clone();
                recent.last_seen = now;
            })
            .or_insert(Recent {
                game,
                last_seen: now,
            });
    }

    fn prune(&mut self, now: Instant) {
        if now.duration_since(self.last_prune) < Duration::from_secs(60) {
            return;
        }
        self.last_prune = now;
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
fn norm_path(path: &str) -> String {
    path.replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn stem(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| name.to_lowercase())
}

fn short_hash(text: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(text.as_bytes());
    format!("{:x}", hasher.finalize())[..16].to_string()
}

fn is_non_game_name(name: &str) -> bool {
    let stem = stem(name);
    if stem.is_empty() || NON_GAME_NAMES.contains(&stem.as_str()) {
        return true;
    }
    NON_GAME_SUBSTRINGS.iter().any(|part| stem.contains(part))
}

fn is_freebuff(name: &str, title: &str) -> bool {
    let stem = stem(name);
    stem.contains("freebuff") || title.to_lowercase().contains("freebuff")
}

fn is_generic_non_game_name(name: &str) -> bool {
    GENERIC_NON_GAME_NAMES.contains(&stem(name).as_str())
}

fn is_system_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    SYSTEM_PATH_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn clean_name(text: &str) -> String {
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

fn meaningful(text: &str) -> bool {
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

#[cfg(windows)]
fn wide_string(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn freebuff_is_never_a_game() {
        assert!(is_non_game_name("freebuff.exe"));
        assert!(is_non_game_name("Freebuff"));
        assert!(is_freebuff("freebuff.exe", ""));
        assert!(is_freebuff("electron.exe", "Freebuff — chat"));
        assert!(!is_freebuff("eldenring.exe", "ELDEN RING"));
    }
}
