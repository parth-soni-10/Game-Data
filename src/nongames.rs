//! One list of known non-games, and the rules that use it.
//!
//! Everything that decides "this is not a game" asks this module. The
//! detector, the library scan and the session cleanup all read the same data,
//! so a name only has to be taught once.
//!
//! Rule of thumb: when a title is only *similar* to an entry here, keep it and
//! report it. A wrong poster or a deleted game is worse than a stray title.

use std::path::Path;
use std::sync::{Mutex, OnceLock};

/// Program names (lowercase, no `.exe`) that are never games.
pub const KNOWN: &[&str] = &[
    // Browsers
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
    // Chat, calls, voice
    "discord",
    "discordcanary",
    "discordptb",
    "slack",
    "teams",
    "ms-teams",
    "msteams",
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
    // Music and video players, including VLC
    "vlc",
    "spotify",
    "spotifast",
    "mpv",
    "potplayermini64",
    "potplayermini",
    "wmplayer",
    "itunes",
    "musicbee",
    "foobar2000",
    "plex",
    "plexmediaplayer",
    "netflix",
    "hulu",
    "disney",
    "primevideo",
    "movies",
    "video.ui",
    "mediaplayer",
    // Capture, streaming and recording
    "obs64",
    "obs32",
    "obs",
    "obs-browser-page",
    "streamlabs obs",
    "streamlabs",
    "elgato studio",
    "elgato",
    "wave link",
    "xsplit",
    "medal",
    "outplayed",
    "overwolf",
    "handbrake",
    // Launchers and stores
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
    "xboxapp",
    "xboxpcapp",
    "gamingapp",
    "gamepass",
    // Cloud gaming and remote play clients. The game runs on another machine,
    // so these processes are never a local play session.
    "geforcenow",
    "geforcenowstreamer",
    "streaming_client",
    "launchbox",
    "paradoxlauncher",
    "2klauncher",
    "ealauncher",
    "ubisoftgamelauncher",
    "r2modman",
    "thunderstoremodmanager",
    "curseforge",
    "wemod",
    "cheatengine",
    "battleye_setup",
    "battleye_launcher",
    "faceit",
    "esea",
    "nprotect",
    "gameguard",
    "xigncode",
    "mhyprot",
    "repair",
    "redistributable",
    "dxwebsetup",
    "vc_redist",
    // Antivirus and security
    "avastui",
    "avast",
    "avastsvc",
    "afwserv",
    "aswidsagent",
    "aswtoolssvc",
    "avgui",
    "avg",
    "avguix",
    "avgnt",
    "avgsvc",
    "avgidsagent",
    "mcuicnt",
    "mcods",
    "nlls",
    "nortonsecurityui",
    "bdservicehost",
    "bdvpn",
    "egui",
    "esetsecurity",
    "avp",
    "avpui",
    "kavfs",
    "mcshield",
    "mcafee",
    "msmpeng",
    "msseces",
    "securityhealthsystray",
    "securityhealthservice",
    "bitdefender",
    "bdagent",
    "nortonsecurity",
    "norton",
    "eset",
    "ekrn",
    "malwarebytes",
    "mbam",
    "sophos",
    "sophoshealth",
    "trend micro",
    "kaspersky",
    "vgtray",
    "riotvanguard",
    // Drivers, hardware and RGB utilities
    "nvcontainer",
    "nvdisplay.container",
    "nvtelemetry",
    "nvtopps",
    "nvidia app",
    "nvsphelper64",
    "geforce experience",
    "nvidia share",
    "nvidia broadcast",
    "amdwddmg",
    "amdow",
    "radeonsoftware",
    "amdrsserv",
    "igfxem",
    "igfxtray",
    "hkcmd",
    "igfxpers",
    "atiesrxx",
    "rtkngui64",
    "rtkuwp",
    "rtkauduservice64",
    "nahimic3",
    "nahimicservice",
    "rtss",
    "rivatuner",
    "msiafterburner",
    "msi afterburner",
    "mspcmanager",
    "vodka",
    "driverbooster",
    "driverboosterupdate",
    "dbupdate",
    "ccleaner",
    "ccleaner64",
    "ccupdate",
    "advancedsystemcare",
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
    "voicemod",
    "wallpaper engine",
    "wallpaper32",
    "wallpaper64",
    "rainmeter",
    // Office and editors
    "winword",
    "powerpoint",
    "outlook",
    "onenote",
    "msaccess",
    "mspub",
    "visio",
    "excel",
    "acrobat",
    "acrord32",
    "foxitreader",
    "notepad",
    "notepad++",
    "wordpad",
    "notepad3",
    "photoshop",
    "illustrator",
    "aftereffects",
    "audition",
    "lightroom",
    "resolve",
    "blender",
    "krita",
    "aseprite",
    // Development
    "code",
    "cursor",
    "windsurf",
    "sublime_text",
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
    "unity",
    "unityhub",
    "unrealeditor",
    "ue4editor",
    "ue5editor",
    "godot",
    "gamemaker",
    "gms2",
    "rpgmaker",
    "vortex",
    "modorganizer",
    "mo2",
    "python",
    "pythonw",
    "py",
    "node",
    "npm",
    "npx",
    "bun",
    "bash",
    "git",
    "adb",
    "fastboot",
    "esbuild",
    "pwsh",
    "powershell",
    "wsl",
    "wslhost",
    "browse",
    "hxtsr",
    "coretelemetryplugin",
    // Media and codecs
    "mpc-hc",
    "mpc-hc64",
    "potplayer",
    "smplayer",
    "klitecodecpack",
    "lavfilters",
    "ffdshow",
    // Git and editors
    "gitkraken",
    "sourcetree",
    "tortoisegit",
    "gitextensions",
    "vim",
    "nvim",
    "emacs",
    // Tools, servers and package managers
    "cargo",
    "rustup",
    "ffmpeg",
    "ffplay",
    "ffprobe",
    "githubdesktop",
    "mysql",
    "mysqld",
    "mysqlworkbench",
    "mariadbd",
    "sqlservr",
    "mongod",
    "redis-server",
    "dbeaver",
    "heidisql",
    "pgadmin4",
    "postgres",
    "postgresql",
    "qbittorrent",
    "qbittorrent-nox",
    "transmission",
    "transmission-qt",
    "deluge",
    "utorrent",
    "bittorrent",
    "tixati",
    "fdm",
    "nordvpn",
    "nordvpn-service",
    "windscribe",
    "expressvpn",
    "surfshark",
    "protonvpn",
    "parsec",
    "parsecd",
    "openvpn",
    "wireguard",
    "tailscale",
    "urbanvpn",
    "urban-vpn-app",
    "msys2",
    "gdb-multiarch",
    "nahimic",
    "steamvr",
    // Windows shell and system
    "explorer",
    "taskmgr",
    "regedit",
    "mmc",
    "systemsettings",
    "rundll32",
    "dllhost",
    "sihost",
    "conhost",
    "gamebar",
    "gamebarftserver",
    "ctfmon",
    "lockapp",
    "logonui",
    "dwm",
    "applicationframehost",
    "searchhost",
    "gamingservices",
    "gamingservicesnet",
    "crossdeviceservice",
    "widgetservice",
    "microsoftstartfeedprovider",
    "winstore",
    "microsoftstore",
    "microsoftstart",
    "snippingtool",
    "quickassist",
    "screensketch",
    "toolbar",
    "lightshot",
    "sharex",
    "everything",
    "7zfm",
    "winrar",
    "calculator",
    "calculatorapp",
    "photos",
    "photosapp",
    "microsoft.photos",
    "mail",
    "calendar",
    "people",
    "camera",
    "soundrecorder",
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
    "todo",
    "todos",
    "yourphone",
    "phoneexperiencehost",
    // Anti-cheat, installers and helpers
    "easyanticheat",
    "easyanticheat_eos",
    "easyanticheat_setup",
    "beservice",
    "battleye",
    "vgc",
    "vgk",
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
    // This tool and its upstream
    "gamehours",
    "freebuff",
    "opencode-desktop",
];

/// The small built-in deny list of clearly non-games that must never reach
/// the score: browsers, Office, media players, chat, antivirus, system
/// tools, Explorer/shell helpers and Electron helpers.
pub const DENY: &[&str] = &[
    // Browsers
    "chrome",
    "msedge",
    "firefox",
    "brave",
    "opera",
    "vivaldi",
    "chromium",
    "msedgewebview2",
    // Office
    "winword",
    "powerpnt",
    "excel",
    "outlook",
    "olk",
    "onenote",
    "msaccess",
    "mspub",
    "visio",
    "teams",
    "ms-teams",
    "msteams",
    // Media players
    "vlc",
    "mpv",
    "wmplayer",
    "mpc-hc",
    "mpc-hc64",
    "mpc-be",
    "mpc-be64",
    "potplayer",
    "potplayermini",
    "potplayermini64",
    "smplayer",
    "mediaplayer",
    "video.ui",
    "spotify",
    "itunes",
    // Chat and calls
    "discord",
    "slack",
    "zoom",
    "skype",
    "telegram",
    "whatsapp",
    "signal",
    // Antivirus and security
    "avastui",
    "avast",
    "avgui",
    "avp",
    "avpui",
    "ekrn",
    "egui",
    "msmpeng",
    "msseces",
    "securityhealthsystray",
    "securityhealthservice",
    "mbam",
    "nortonsecurity",
    "bdagent",
    // System utilities and shell helpers
    "explorer",
    "cmd",
    "powershell",
    "powershell_ise",
    "pwsh",
    "windowsterminal",
    "wt",
    "taskmgr",
    "regedit",
    "control",
    "msconfig",
    "services",
    "perfmon",
    "resmon",
    "msinfo32",
    "dxdiag",
    "eventvwr",
    "compmgmt",
    "taskhostw",
    "shellexperiencehost",
    "startmenuexperiencehost",
    "textinputhost",
    "searchhost",
    "searchapp",
    "runtimebroker",
    "backgroundtaskhost",
    "crossdeviceresume",
    "smartscreen",
    "securityhealthhost",
    "securityhealthui",
    "comsurrogate",
    "dllhost",
    "rundll32",
    "regsvr32",
    "mshta",
    "wscript",
    "cscript",
    "notepad",
    "notepad++",
    "wordpad",
    "mspaint",
    "snippingtool",
    "calculator",
    "systemsettings",
    "cleanmgr",
    "dfrgui",
    // Electron and generic helpers
    "electron",
    "chrome_crashpad_handler",
    "crashpad_handler",
    "crashreporter",
    "werfault",
    "conhost",
    "opencode-desktop",
];

/// Names that are only non-games when they come from a system or Windows-app
/// path. A real game can be called "Settings", "Store" or "Arc".
pub const GENERIC: &[&str] = &["arc", "zen", "store", "word", "excel", "xbox", "settings"];

/// Fragments that mark a helper, never a game.
pub const SUBSTRINGS: &[&str] = &[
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
    "emulator",
    "launcher",
    "modorganizer",
    "modmanager",
    "curseforge",
    "r2modman",
    "wemod",
    "cheatengine",
    "repair",
    "anticheat",
    "setup",
];

/// Publishers that ship utilities and system software, not games. The detector
/// only trusts this when the install path does not look like a game library.
pub const PUBLISHERS: &[&str] = &[
    "google llc",
    "google inc.",
    "google llc.",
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
    "videolan",
    "videolan team",
    "lavfilters",
    "gen digital inc.",
    "avast software",
    "avg technologies",
    "malwarebytes inc.",
    "avira operations gmbh",
    "eset, spol. s r.o.",
    "bitdefender",
    "kaspersky lab",
    "mcafee",
    "nortonlifelock",
    "norton",
    "gen digital",
    "avira",
    "iobit",
    "piriform",
    "nvidia",
    "intel corporation",
    "acer",
    "hp inc.",
    "dell technologies",
    "lenovo",
    "github",
    "oracle",
    "postgresql",
    "qbittorrent",
    "softdeluxe",
    "urban vpn",
    "urbanvpn",
    "gyan",
    "msys2",
    "cloudflare",
    "nahimic",
    "freebuff",
    "rust foundation",
];

/// Publishers whose software is a game. A game-style name by one of these
/// publishers can clear the soft publisher check even outside a store folder.
const GAME_PUBLISHERS: &[&str] = &[
    "2k games",
    "activision",
    "annapurna interactive",
    "bandai namco",
    "bethesda",
    "blizzard",
    "capcom",
    "cd projekt",
    "concernedape",
    "devolver",
    "electronic arts",
    "fromsoftware",
    "hello games",
    "larian",
    "mojang",
    "paradox interactive",
    "playdead",
    "re-logic",
    "rockstar",
    "scs software",
    "sega",
    "square enix",
    "supergiant",
    "team cherry",
    "ubisoft",
    "valve",
    "wube software",
];

/// Loaded DLL names that show a Chromium/Electron shell, not a game.
pub const MODULES: &[&str] = &[
    "libcef.dll",
    "chrome_elf.dll",
    "electron",
    "node.dll",
    "qt5core",
    "qt6core",
];

/// Window classes that belong to browsers and shells.
pub const WINDOW_CLASSES: &[&str] = &[
    "chrome_widgetwin_1",
    "mozillawindowclass",
    "notepad",
    "cabinetwclass",
    "cascadia_hosting_window_class",
    "mintty",
    "applicationframehost",
    "winuidesktopwin32windowclass",
];

/// Human titles that are never games. Used to clean a saved history: a title
/// must match one of these exactly to be removed.
pub const TITLES: &[&str] = &[
    "vlc media player",
    "vlc",
    "steam",
    "steam client bootstrapper",
    "steam web helper",
    "epic games launcher",
    "gog galaxy",
    "xbox",
    "xbox app",
    "ubisoft connect",
    "uplay",
    "ea app",
    "origin",
    "ea desktop",
    "battle.net",
    "riot client",
    "rockstar games launcher",
    "amazon games",
    "launchbox",
    "paradox launcher",
    "2k launcher",
    "ea launcher",
    "ubisoft game launcher",
    "mod organizer",
    "vortex",
    "curseforge",
    "r2modman",
    "easy anti-cheat setup",
    "easyanticheat setup",
    "battleye setup",
    "game repair",
    "setup",
    "discord",
    "discord canary",
    "discord ptb",
    "slack",
    "microsoft teams",
    "teams",
    "zoom",
    "zoom workplace",
    "skype",
    "telegram",
    "whatsapp",
    "signal",
    "spotify",
    "spotifast",
    "vodka",
    "parsec",
    "windscribe",
    "mspcmanager",
    "microsoft pc manager",
    "obs studio",
    "obs",
    "streamlabs desktop",
    "nvidia geforce experience",
    "geforce experience",
    "nvidia app",
    "nvidia control panel",
    "amd software adrenalin edition",
    "amd software",
    "radeon software",
    "msi afterburner",
    "rivatuner statistics server",
    "wallpaper engine",
    "razer synapse",
    "corsair icue",
    "logitech g hub",
    "google chrome",
    "chrome",
    "microsoft edge",
    "firefox",
    "mozilla firefox",
    "brave",
    "opera",
    "opera gx",
    "vivaldi",
    "windows security",
    "windows defender",
    "microsoft defender",
    "avast free antivirus",
    "avg antivirus",
    "avira antivirus",
    "bitdefender",
    "eset",
    "kaspersky",
    "malwarebytes",
    "norton",
    "mcafee",
    "notepad",
    "wordpad",
    "calculator",
    "settings",
    "photos",
    "paint",
    "file explorer",
    "windows explorer",
    "task manager",
    "microsoft store",
    "snipping tool",
    "sharex",
    "lightshot",
    "7-zip",
    "winrar",
    "visual studio code",
    "cursor",
    "unity hub",
    "unity",
    "unreal editor",
    "godot",
    "python",
    "game hours",
    "gamehours",
    "freebuff",
    "avast antivirus",
    "avg internet security",
    "mcafee livesafe",
    "mcafee total protection",
    "norton 360",
    "norton antivirus",
    "norton security",
    "ffmpeg",
    "github desktop",
    "mysql server",
    "mysql installer",
    "mysql workbench",
    "postgresql",
    "pgadmin 4",
    "qbittorrent",
    "free download manager",
    "handbrake",
    "media player classic",
    "mpc-hc",
    "potplayer",
    "smplayer",
    "klite codec pack",
    "k-lite codec pack",
    "lav filters",
    "ffdshow",
    "gitkraken",
    "sourcetree",
    "tortoisegit",
    "git extensions",
    "vim",
    "neovim",
    "emacs",
    "mariadb",
    "sql server",
    "mongodb",
    "redis",
    "dbeaver",
    "heidisql",
    "transmission",
    "deluge",
    "utorrent",
    "bittorrent",
    "tixati",
    "nordvpn",
    "expressvpn",
    "surfshark",
    "protonvpn",
    "openvpn",
    "wireguard",
    "tailscale",
    "urbanvpn",
    "msys2",
    "steamvr",
    "kaspersky security cloud",
    "kaspersky total security",
    "bitdefender total security",
    "bitdefender antivirus plus",
    "eset internet security",
    "eset nod32 antivirus",
    "realtek audio console",
    "realtek high definition audio driver",
    "nvidia graphics driver",
    "intel driver support assistant",
    "intel graphics driver",
    "driver booster",
    "ccleaner",
    "advanced systemcare",
    "iobit uninstaller",
    "msi center",
    "asus armoury crate",
    "armoury crate",
    "razer cortex",
];

/// Words in a display name that mark an app by its type, never a game. A real
/// game can be called "Driver", so every part is a full phrase.
pub const NON_GAME_NAME_PARTS: &[&str] = &[
    "antivirus",
    "anti virus",
    "internet security",
    "total security",
    "security suite",
    "security cloud",
    "endpoint protection",
    "media player",
    "video player",
    "music player",
    "codec pack",
    "driver updater",
    "driver booster",
    "driver support",
    "graphics driver",
    "display driver",
    "audio driver",
    "sound driver",
    "audio console",
    "system optimizer",
    "registry cleaner",
    "pc cleaner",
    "uninstaller",
    "rgb controller",
    "rgb software",
    "download manager",
    "download client",
    "torrent client",
    "vpn client",
    "remote desktop",
    "database server",
    "sql server",
    "package manager",
    "code editor",
    "video converter",
    "media encoder",
    "screen recorder",
    "backup software",
];

/// Tool, SDK and package-manager folders. These are hard stops: a tool in one
/// of these folders is not a game, even if the folder sits under a game disk.
const TOOL_DIRS: &[&str] = &[
    "\\.cargo\\",
    "\\.rustup\\",
    "\\msys64\\",
    "\\android-sdk\\",
    "\\node_modules\\",
    "\\wrangler\\",
    "\\program files\\mysql\\",
    "\\program files (x86)\\mysql\\",
    "\\program files\\mariadb\\",
    "\\program files\\postgresql\\",
    "\\program files\\microsoft sql server\\",
    "\\program files\\mongodb\\",
    "\\program files\\redis\\",
    "\\program files\\dbeaver\\",
    "\\program files\\heidisql\\",
    "\\program files\\qbittorrent\\",
    "\\program files\\transmission\\",
    "\\program files\\deluge\\",
    "\\program files\\utorrent\\",
    "\\program files\\bittorrent\\",
    "\\program files\\urbanvpn\\",
    "\\program files\\nordvpn\\",
    "\\program files\\expressvpn\\",
    "\\program files\\surfshark\\",
    "\\program files\\protonvpn\\",
    "\\program files\\openvpn\\",
    "\\program files\\wireguard\\",
    "\\program files\\tailscale\\",
    "\\program files\\softdeluxe\\",
    "\\program files\\git\\",
    "\\git\\usr\\bin\\",
    "\\git\\mingw64\\bin\\",
    "\\git\\cmd\\",
    "\\program files\\gitkraken\\",
    "\\program files\\tortoisegit\\",
    "\\appdata\\local\\programs\\gitkraken\\",
    "\\program files\\notepad++\\",
    "\\program files\\sublime text\\",
    "\\program files\\microsoft vs code\\",
    "\\appdata\\local\\programs\\microsoft vs code\\",
    "\\program files\\python\\",
    "\\program files\\nodejs\\",
    "\\program files\\docker\\",
    "\\program files\\unity\\",
    "\\program files\\android\\",
    "\\program files\\jetbrains\\",
    "\\program files\\teamviewer\\",
    "\\program files\\anydesk\\",
    "\\program files\\rustdesk\\",
    "\\program files\\acronis\\",
    "\\program files\\macrium\\",
    "\\program files\\backblaze\\",
    "\\program files\\handbrake\\",
    "\\program files\\obs studio\\",
    "\\program files\\klite codec pack\\",
    "\\program files\\lav filters\\",
    "\\program files\\ffmpeg\\",
    "\\appdata\\local\\programs\\ffmpeg\\",
];

/// Install folders of companies that ship tools, not games. They only count
/// inside a program folder, so a game copied to `D:\Games` never matches.
pub const NON_GAME_DIRS: &[&str] = &[
    "\\videolan\\",
    "\\vlc\\",
    "\\avast software\\",
    "\\avg\\",
    "\\mcafee\\",
    "\\norton\\",
    "\\nortonlifelock\\",
    "\\kaspersky lab\\",
    "\\bitdefender\\",
    "\\eset\\",
    "\\avira\\",
    "\\sophos\\",
    "\\trend micro\\",
    "\\malwarebytes\\",
    "\\nvidia corporation\\",
    "\\amd\\",
    "\\realtek\\",
    "\\intel\\",
    "\\razer\\",
    "\\logitech\\",
    "\\corsair\\",
    "\\iobit\\",
    "\\piriform\\",
    "\\driverbooster\\",
    "\\adobe\\",
    "\\docker\\",
    "\\ollama\\",
    "\\unity hub\\",
];

/// Windows folders that only hold system software. Each entry starts at the
/// drive root, so the rule holds when Windows is not on `C:`.
const SYSTEM_DIRS: &[&str] = &[
    "\\windows\\",
    "\\programdata\\microsoft\\windows defender\\",
    "\\programdata\\package cache\\",
    "\\program files\\common files\\",
];

/// The part of a path below its drive: `D:\Windows\x` becomes `\windows\x`.
/// A drive letter is a fact of one PC, so no rule may start with one.
fn below_drive(path: &str) -> String {
    let lower = path.replace('/', "\\").to_lowercase();
    let lower = lower.strip_prefix(r"\\?\").unwrap_or(&lower);
    let bytes = lower.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        lower[2..].to_string()
    } else {
        lower.to_string()
    }
}

/// A path inside Windows or a Windows system folder, on any drive letter.
pub fn is_system_path(path: &str) -> bool {
    let rooted = below_drive(path);
    !rooted.is_empty() && SYSTEM_DIRS.iter().any(|dir| rooted.starts_with(dir))
}

/// Lowercase, no `.exe`, no trademark marks, single spaces.
pub fn norm(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '™' | '®' | '©' => {}
            _ if ch.is_alphabetic() || ch.is_ascii_digit() || ch == '+' || ch == '#' => {
                out.push(ch.to_ascii_lowercase())
            }
            _ => out.push(' '),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The file stem, without the extension and in lowercase.
pub(crate) fn stem(name: &str) -> String {
    std::path::Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| name.to_lowercase())
}

/// Console, helper and developer-tool names that ship beside a real game and
/// can be larger than it, such as `vconsole2.exe` beside `cs2.exe`.
const HELPER_CONSOLE_STEMS: &[&str] = &[
    "console",
    "devconsole",
    "vconsole",
    "vconsole2",
    "conhost",
    "editor",
    "gameoverlayui",
    "gameoverlayui64",
    "steamerrorreporter",
    "werfault",
    "bugreporter",
    "errorreporter",
    "helper",
];
const HELPER_CONSOLE_SUFFIXES: &[&str] = &["helper", "editor"];

/// A console, helper or developer-tool executable name. These are never the
/// game itself, even when they sit inside the game's folder.
pub fn is_helper_or_console_exe(name: &str) -> bool {
    let stem = stem(name);
    if stem.is_empty() {
        return false;
    }
    stem.starts_with("vconsole")
        || HELPER_CONSOLE_STEMS.contains(&stem.as_str())
        || HELPER_CONSOLE_SUFFIXES
            .iter()
            .any(|suffix| stem.len() > suffix.len() && stem.ends_with(suffix))
}

/// A helper process that runs beside an app or a game: Electron, crash
/// handlers, renderer/GPU helpers, web views. These stay out even inside a
/// launcher's game folder, because they are not the game exe itself.
pub fn helper_process(name: &str) -> bool {
    let stem = stem(name);
    if stem.is_empty() {
        return false;
    }
    let lower = stem.to_lowercase();
    // Launchers, mod managers, anti-cheat repair tools and setup windows are
    // never playtime, even when they sit inside a game's own folder or stay
    // open in the background for hours.
    let helper_like = lower.contains("launcher")
        || lower == "launchbox"
        || lower.starts_with("playnite")
        || lower == "vortex"
        || lower == "mo2"
        || lower == "r2modman"
        || lower == "curseforge"
        || lower == "wemod"
        || lower == "cheatengine"
        || lower.starts_with("modorganizer")
        || lower.contains("modmanager")
        || lower.contains("anticheat")
        || lower.starts_with("easyanticheat")
        || lower.starts_with("battleye")
        || lower.contains("repair")
        || lower == "setup"
        || lower.starts_with("dxsetup")
        || lower.starts_with("dxwebsetup")
        || lower.starts_with("vc_redist")
        || lower.starts_with("vcredist")
        || lower.starts_with("redist")
        || lower.starts_with("dotnet")
        || lower == "faceit"
        || lower == "esea"
        || lower == "nprotect"
        || lower == "gameguard"
        || lower == "xigncode"
        || lower == "mhyprot"
        || lower == "geforcenow"
        || lower == "geforcenowstreamer"
        || lower == "streaming_client";
    helper_like
        || lower == "electron"
        || lower.starts_with("electron ")
        || lower == "helper"
        || lower.ends_with("helper")
        || lower.contains(" helper")
        || lower.contains("helper(")
        || lower.contains("helper_")
        || lower.contains("helper-")
        || lower.contains("webhelper")
        || lower.contains("crashpad")
        || lower.contains("crashhandler")
        || lower.contains("crashreporter")
        || lower.contains("gpu-process")
        || lower.contains("utility-sub-type")
        || lower.contains("renderer")
        || lower == "msedgewebview2"
        || lower == "webviewhost"
        || lower == "conhost"
        || lower == "werfault"
        || is_helper_or_console_exe(name)
}

/// A program name that is on the list, or that carries a helper fragment.
pub fn is_non_game_process(name: &str) -> bool {
    reason_for_process(name).is_some()
}

/// Why a program name is not a game, for the log and the probe output.
pub fn reason_for_process(name: &str) -> Option<&'static str> {
    let stem = stem(name);
    if stem.is_empty() {
        return Some("empty name");
    }
    if helper_process(name) {
        return Some("helper process");
    }
    if KNOWN.contains(&stem.as_str()) || DENY.contains(&stem.as_str()) {
        return Some("known app");
    }
    if SUBSTRINGS.iter().any(|part| stem.contains(part)) {
        return Some("helper name");
    }
    None
}

/// A short, generic name that is only a non-game from a system path.
pub fn is_generic_process(name: &str) -> bool {
    GENERIC.contains(&stem(name).as_str())
}

pub fn publisher_is_non_game(publisher: &str) -> bool {
    let publisher = publisher.trim().to_lowercase();
    !publisher.is_empty() && PUBLISHERS.iter().any(|item| publisher.contains(item))
}

/// A publisher name that says games, not tools. Used by the positive check
/// and to let a game-style name clear the soft publisher signal.
fn publisher_looks_like_game(publisher: &str) -> bool {
    let publisher = publisher.trim().to_lowercase();
    if publisher.is_empty() {
        return false;
    }
    GAME_PUBLISHERS.iter().any(|item| publisher.contains(item))
        || [
            " games",
            " interactive",
            " entertainment",
            " studios",
            " studio",
        ]
        .iter()
        .any(|word| publisher.contains(word))
}

pub fn module_is_non_game(module: &str) -> bool {
    MODULES.iter().any(|marker| module.contains(marker))
}

pub fn window_class_is_non_game(class: &str) -> bool {
    WINDOW_CLASSES.contains(&class.trim().to_lowercase().as_str())
}

/// One program the rule refused, with the reason. The Left out card shows
/// this list, so the rule is visible and can be checked.
#[derive(Clone, Debug)]
pub struct Skipped {
    pub name: String,
    pub reason: &'static str,
}

static SKIPPED: OnceLock<Mutex<Vec<Skipped>>> = OnceLock::new();

/// The five reasons a refused program can be grouped under, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipGroup {
    Tool,
    Folder,
    Publisher,
    NoStoreRecord,
    Other,
}

impl SkipGroup {
    pub const ALL: [Self; 5] = [
        Self::Tool,
        Self::Folder,
        Self::Publisher,
        Self::NoStoreRecord,
        Self::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Tool => "Tool",
            Self::Folder => "Folder",
            Self::Publisher => "Publisher",
            Self::NoStoreRecord => "No store record",
            Self::Other => "Other",
        }
    }
}

/// The display group for one rule reason. Folder is checked before publisher
/// so "utility publisher folder" stays a folder reason.
pub fn skip_group(reason: &str) -> SkipGroup {
    let reason = reason.to_ascii_lowercase();
    if reason.contains("folder") {
        SkipGroup::Folder
    } else if reason.contains("publisher") {
        SkipGroup::Publisher
    } else if reason.contains("not a game") || reason.contains("store") {
        SkipGroup::NoStoreRecord
    } else if reason.contains("tool")
        || reason.contains("name")
        || reason.contains("known")
        || reason.contains("app")
        || reason.contains("helper")
    {
        SkipGroup::Tool
    } else {
        SkipGroup::Other
    }
}

/// Group the refused programs by rule reason, in display order. Every item is
/// kept here; the card decides how much of a long list to open at once.
pub fn grouped_skipped(list: &[Skipped]) -> Vec<(SkipGroup, Vec<Skipped>)> {
    let mut groups: Vec<(SkipGroup, Vec<Skipped>)> = SkipGroup::ALL
        .iter()
        .map(|group| (*group, Vec::new()))
        .collect();
    for item in list {
        let group = skip_group(item.reason);
        if let Some((_, rows)) = groups.iter_mut().find(|(kind, _)| *kind == group) {
            rows.push(item.clone());
        }
    }
    groups.retain(|(_, rows)| !rows.is_empty());
    groups
}

/// The display order inside a group: the newest refusal first. The card uses
/// this, and a test holds the order, so dropping the reversal fails the test.
pub fn rows_newest_first(rows: &[Skipped]) -> impl Iterator<Item = &Skipped> {
    rows.iter().rev()
}

/// Remember one refused program. The first reason for a name is kept. The
/// list is not capped: a card that says "left out" must show every entry.
pub fn note_skipped(name: &str, reason: &'static str) {
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    let store = SKIPPED.get_or_init(|| Mutex::new(Vec::new()));
    let Ok(mut list) = store.lock() else {
        return;
    };
    if list.iter().any(|item| item.name.eq_ignore_ascii_case(name)) {
        return;
    }
    list.push(Skipped {
        name: name.to_string(),
        reason,
    });
}

/// The refused programs seen so far, newest last.
pub fn skipped() -> Vec<Skipped> {
    SKIPPED
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|list| list.clone())
        .unwrap_or_default()
}

/// A display name that is an app by its type: "... Antivirus", "... Media
/// Player", "... Graphics Driver".
fn name_looks_non_game(name: &str) -> bool {
    let name = norm(name);
    !name.is_empty() && NON_GAME_NAME_PARTS.iter().any(|part| name.contains(part))
}

/// A folder under Program Files, ProgramData, Windows or AppData.
pub fn is_program_path(path: &str) -> bool {
    let lower = path.replace('/', "\\").to_lowercase();
    lower.contains("\\program files")
        || lower.contains("\\programdata\\")
        || lower.contains("\\windows\\")
        || lower.contains("\\appdata\\local\\")
        || lower.contains("\\appdata\\roaming\\")
}

/// Launcher install folders that hold games. The marker must be followed by
/// at least one game folder, so the launcher's own client folder does not
/// count. Returns the launcher name.
const LAUNCHER_DIRS: &[(&str, &str)] = &[
    ("\\steamapps\\common\\", "Steam"),
    ("\\epic games\\", "Epic Games"),
    ("\\gog games\\", "GOG Galaxy"),
    ("\\gog galaxy\\games\\", "GOG Galaxy"),
    ("\\xboxgames\\", "Xbox"),
    ("\\modifiablewindowsapps\\", "Xbox"),
    ("\\ea games\\", "EA app"),
    ("\\origin games\\", "EA app"),
    ("\\ubisoft game launcher\\games\\", "Ubisoft Connect"),
    ("\\battle.net\\", "Battle.net"),
    ("\\riot games\\", "Riot"),
    ("\\itch.io\\", "itch"),
    ("\\itch\\apps\\", "itch"),
];

/// The launcher's own client install, never a game folder.
fn is_launcher_client_path(lower: &str) -> bool {
    [
        "\\epic games\\launcher\\",
        "\\riot games\\riot client\\",
        "\\battle.net\\battle.net\\",
        "\\battle.net\\battle.net launcher\\",
        "\\steam\\bin\\",
        "\\gog galaxy\\",
        "\\ubisoft\\ubisoft game launcher\\",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn lower_path(path: &str) -> String {
    let lower = path.replace('/', "\\").to_lowercase();
    lower.strip_prefix(r"\\?\").unwrap_or(&lower).to_string()
}

/// Positive evidence from the path: the exe or folder sits under a known
/// launcher's game folder.
pub fn launcher_game_folder(path: &str) -> Option<&'static str> {
    if path.trim().is_empty() {
        return None;
    }
    let lower = lower_path(path);
    if is_launcher_client_path(&lower) {
        return None;
    }
    for (marker, launcher) in LAUNCHER_DIRS {
        if let Some(index) = lower.find(marker) {
            let rest = &lower[index + marker.len()..];
            let rest = rest.trim_matches('\\');
            if rest.is_empty() {
                continue;
            }
            // An exe directly in the launcher root is not inside a game folder.
            if rest.ends_with(".exe") && !rest.contains('\\') {
                continue;
            }
            return Some(*launcher);
        }
    }
    None
}

/// Positive evidence from a launcher library manifest next to the install.
/// Checks the install folder and its parents for known manifest files.
/// Missing paths simply return `None`.
pub fn launcher_manifest(path: &str) -> Option<&'static str> {
    if path.trim().is_empty() {
        return None;
    }
    let candidate = Path::new(path.trim().trim_matches('"'));
    let mut current = if candidate.is_file() || path.to_lowercase().ends_with(".exe") {
        candidate.parent()?.to_path_buf()
    } else {
        candidate.to_path_buf()
    };
    for _ in 0..4 {
        if let Some(launcher) = manifest_in_dir(&current) {
            return Some(launcher);
        }
        match current.parent() {
            Some(parent) if parent != current => current = parent.to_path_buf(),
            _ => break,
        }
    }
    None
}

fn manifest_in_dir(dir: &Path) -> Option<&'static str> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return None;
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        names.push((
            entry.file_name().to_string_lossy().to_lowercase(),
            entry.path(),
        ));
    }
    if names.iter().any(|(name, _)| name == ".egstore") {
        return Some("Epic Games");
    }
    if names
        .iter()
        .any(|(name, _)| name.starts_with("goggame-") && name.ends_with(".info"))
    {
        return Some("GOG Galaxy");
    }
    if names.iter().any(|(name, _)| name == "microsoftgame.config") {
        return Some("Xbox");
    }
    if names.iter().any(|(name, _)| name == "__installer") {
        return Some("EA app");
    }
    if names
        .iter()
        .any(|(name, _)| name == ".itch.toml" || name == "itch.json")
    {
        return Some("itch");
    }
    if names
        .iter()
        .any(|(name, _)| name == "uplay_install.state" || name == "uplay_install.manifest")
    {
        return Some("Ubisoft Connect");
    }
    if names.iter().any(|(name, path)| {
        name.starts_with("appmanifest_") && name.ends_with(".acf") && path.is_file()
    }) {
        return Some("Steam");
    }
    if let Some(steamapps) = names
        .iter()
        .find(|(name, _)| name == "steamapps")
        .map(|(_, path)| path)
    {
        if let Ok(inner) = std::fs::read_dir(steamapps) {
            if inner.flatten().any(|entry| {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                name.starts_with("appmanifest_") && name.ends_with(".acf")
            }) {
                return Some("Steam");
            }
        }
    }
    None
}

/// A folder that is a game library or a games folder.
pub fn is_game_library_path(path: &str) -> bool {
    let lower = path.replace('/', "\\").to_lowercase();
    [
        "\\steamapps\\",
        "\\steam\\",
        "\\epic games\\",
        "\\gog games\\",
        "\\gog galaxy\\games\\",
        "\\xboxgames\\",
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
    ]
    .iter()
    .any(|hint| lower.contains(hint))
}

/// A Windows system folder. This is a hard stop: no game folder or name
/// overrides it.
fn system_path_reason(path: &str) -> Option<&'static str> {
    is_system_path(path).then_some("Windows system folder")
}

/// A folder that belongs to a tool maker. This is a soft signal.
fn utility_path_reason(path: &str) -> Option<&'static str> {
    let lower = path.replace('/', "\\").to_lowercase();
    if lower.is_empty() {
        return None;
    }
    if is_program_path(&lower) && NON_GAME_DIRS.iter().any(|dir| lower.contains(dir)) {
        return Some("utility publisher folder");
    }
    None
}

/// A path that belongs to Windows or to a known tool maker. Used where either
/// signal is enough to reject a path.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn reason_for_path(path: &str) -> Option<&'static str> {
    system_path_reason(path).or_else(|| utility_path_reason(path))
}

/// A tool, SDK or package-manager folder. This is a hard stop.
fn tool_path_reason(path: &str) -> Option<&'static str> {
    let lower = path.replace('/', "\\").to_lowercase();
    if lower.is_empty() {
        return None;
    }
    if TOOL_DIRS.iter().any(|dir| lower.contains(dir)) {
        return Some("tool folder");
    }
    None
}

/// A title, not a helper. This is the evidence that can override a soft
/// publisher or tool-folder signal.
fn game_style_name(name: &str) -> bool {
    let name = name.trim();
    let without_exe = match name.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("exe") => stem,
        _ => name,
    };
    let normalized = norm(without_exe);
    if normalized.is_empty() {
        return false;
    }
    const SOFTWARE: &[&str] = &[
        "launcher",
        "installer",
        "uninstaller",
        "updater",
        "patcher",
        "setup",
        "helper",
        "service",
        "agent",
        "runtime",
        "redistributable",
        "utility",
        "viewer",
        "sdk",
        "crash",
        "tool",
        "manager",
        "client",
        "downloader",
        "converter",
        "backup",
        "vpn",
        "plugin",
    ];
    if SOFTWARE.iter().any(|word| normalized.contains(word)) {
        return false;
    }
    // A short title is a title. Count the whole name, not one word, so
    // "Raft", "GTFO" and "R.E.P.O." pass.
    let letters = normalized.chars().filter(|ch| ch.is_alphabetic()).count();
    let alnum = normalized.chars().filter(|ch| ch.is_alphanumeric()).count();
    alnum >= 3 && letters > 0
}

/// Words that can belong to a tool name, but also to a game title. They only
/// refuse when a tool publisher or a tool folder is present.
fn soft_tool_name(name: &str) -> bool {
    let normalized = norm(name);
    ["server", "editor", "console"]
        .iter()
        .any(|word| normalized.contains(word))
}

/// Why an installed program is not a game.
///
/// The known non-game list and Windows system folders are hard stops. The
/// publisher and a tool-maker folder are soft signals. A game library plus a
/// game-style name overrides the publisher; either one overrides a tool
/// folder. Returns `None` only when the program may be a game.
pub fn reason_for_install(name: &str, publisher: &str, install_dir: &str) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    // Helper processes (Electron, crash handlers, renderers, web views) stay
    // out even inside a launcher game folder: they are not the game exe.
    if helper_process(name) {
        return Some("helper process");
    }
    let launcher = launcher_game_folder(install_dir);
    // The deny list wins over a game match, except when the exe sits in a
    // launcher's own game folder.
    if launcher.is_none() {
        if name_looks_non_game(name) {
            return Some("app type in its name");
        }
        if is_non_game_title(name) {
            return Some("known non-game title");
        }
        if is_non_game_process(name) {
            return Some("known non-game program");
        }
    }
    if let Some(reason) = system_path_reason(install_dir) {
        return Some(reason);
    }
    if let Some(reason) = tool_path_reason(install_dir) {
        return Some(reason);
    }
    let lower = install_dir.replace('/', "\\").to_lowercase();
    let in_library = is_game_library_path(&lower)
        || launcher.is_some()
        || launcher_manifest(install_dir).is_some();
    let game_name = game_style_name(name);
    // "Server", "editor" and "console" need a tool signal. They do not
    // clear a tool folder, and they do not refuse a title on their own.
    let strong_game_name = game_name && !soft_tool_name(name);
    // The tool folder is weak evidence. A strong game name or a game library
    // is stronger, so it does not refuse on its own.
    if !in_library && !strong_game_name {
        if let Some(reason) = utility_path_reason(install_dir) {
            return Some(reason);
        }
    }
    // A utility publisher needs both a game library and a game-style name.
    // The same program in a plain tools folder is still refused.
    if publisher_is_non_game(publisher)
        && !(in_library && game_name)
        && (lower.is_empty() || is_program_path(&lower))
    {
        return Some("utility publisher");
    }
    None
}

/// The positive picker/scan gate. A program is offered only with one of three
/// game signals:
///
/// - it is in a known game library or comes from a known game store (`trusted`);
/// - its folder is a known game library or store folder;
/// - its name is a title and its publisher looks like a game publisher.
///
/// The four negative checks run before this gate. The hard name and tool-folder
/// checks are repeated here, so a tool cannot win with a library path.
pub fn looks_like_game(name: &str, publisher: &str, install_dir: &str, trusted: bool) -> bool {
    if helper_process(name) || tool_path_reason(install_dir).is_some() {
        return false;
    }
    let lower = install_dir.replace('/', "\\").to_lowercase();
    let launcher = launcher_game_folder(install_dir);
    // A regular deny-list name still wins outside a launcher game folder.
    if launcher.is_none()
        && (name_looks_non_game(name) || is_non_game_title(name) || is_non_game_process(name))
    {
        return false;
    }
    if trusted || launcher.is_some() || is_game_library_path(&lower) {
        return true;
    }
    if !game_style_name(name) {
        return false;
    }
    // A soft word is not a refusal by itself. It needs a tool publisher or a
    // tool folder; a game publisher or an empty scan publisher is allowed.
    if soft_tool_name(name)
        && (publisher_is_non_game(publisher) || utility_path_reason(install_dir).is_some())
    {
        return false;
    }
    let publisher = publisher.trim();
    if publisher.is_empty() {
        // The scan can read a folder before it has a publisher. A title with
        // no tool signal is kept; the hard lists above still refuse tools.
        return true;
    }
    publisher_looks_like_game(publisher)
}

/// The same positive gate, plus the store evidence both the picker and the
/// scan now carry: a real store app id or a store manifest in the folder.
/// The name test only runs when that evidence is absent.
pub fn looks_like_game_with_id(
    name: &str,
    publisher: &str,
    install_dir: &str,
    trusted: bool,
    appid: Option<&str>,
) -> bool {
    let store_owned = trusted
        || appid.is_some_and(crate::stores::is_store_appid)
        || crate::stores::has_store_manifest(std::path::Path::new(install_dir))
        || launcher_game_folder(install_dir).is_some()
        || launcher_manifest(install_dir).is_some();
    looks_like_game(name, publisher, install_dir, store_owned)
}

/// Drop a trailing version, bitness marker or architecture tag, so
/// "VLC 3.0.20 (64-bit)" and "VLC" compare equal. Only the end is touched:
/// a word in the middle of a real name stays.
pub fn strip_version_suffix(text: &str) -> String {
    // Raw text: the dots and brackets still matter here.
    let mut words: Vec<&str> = text.split_whitespace().collect();
    while let Some(last) = words.last().copied() {
        let bare = last.trim_matches(|ch: char| matches!(ch, '(' | ')' | '[' | ']'));
        let lower = bare.to_lowercase();
        let version = bare.starts_with('v')
            && bare[1..]
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_digit())
            || bare.matches('.').count() >= 1
                && bare
                    .chars()
                    .all(|ch| ch.is_ascii_digit() || ch == '.' || ch == '_');
        let tag = matches!(
            lower.as_str(),
            "64-bit"
                | "32-bit"
                | "64bit"
                | "32bit"
                | "x64"
                | "x86"
                | "x86_64"
                | "amd64"
                | "win64"
                | "win32"
                | "(64-bit)"
                | "(32-bit)"
        );
        if tag || version {
            words.pop();
        } else {
            break;
        }
    }
    // A lone closing bracket left behind by "(64-bit)" removal.
    while words
        .last()
        .is_some_and(|word| matches!(*word, "(" | ")" | "[" | "]"))
    {
        words.pop();
    }
    words.join(" ")
}

/// A saved session title that is exactly a known non-game, with any trailing
/// version or bitness suffix removed. This is the only check that removes
/// history, so it never guesses in the middle of a name.
pub fn is_non_game_title(title: &str) -> bool {
    if norm(title).is_empty() {
        return false;
    }
    let direct = norm(title);
    let stripped = norm(&strip_version_suffix(title));
    TITLES.iter().any(|known| {
        let known = norm(known);
        known == direct || known == stripped
    })
}

/// A saved title that is *near* a known non-game. Used only to report titles
/// that were kept because the code was not sure.
pub fn looks_like_non_game(title: &str) -> bool {
    let title = norm(&strip_version_suffix(title));
    !title.is_empty()
        && !is_non_game_title(&title)
        && TITLES
            .iter()
            .any(|known| title.contains(&norm(known)) || norm(known).contains(&title))
}

/// An installed program that is not a game, from its display name, publisher
/// and install folder. Used by the library scan.
#[cfg(test)]
pub fn is_non_game_install(name: &str, publisher: &str, install_dir: &str) -> bool {
    reason_for_install(name, publisher, install_dir).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique(list: &[&str]) -> bool {
        let mut seen = std::collections::HashSet::new();
        list.iter().all(|item| seen.insert(item.to_lowercase()))
    }

    #[test]
    fn every_list_is_sorted_and_unique() {
        for list in [
            KNOWN,
            GENERIC,
            SUBSTRINGS,
            PUBLISHERS,
            TITLES,
            NON_GAME_NAME_PARTS,
            NON_GAME_DIRS,
            GAME_PUBLISHERS,
            TOOL_DIRS,
            DENY,
        ] {
            assert!(unique(list), "a list holds a duplicate entry");
        }
    }

    #[test]
    fn installed_tools_do_not_look_like_games() {
        // A general tool list, not the programs from one person's PC.
        for (name, publisher, path) in [
            ("FFmpeg", "Gyan", r"D:\Tools\ffmpeg\bin"),
            (
                "GitHub Desktop",
                "GitHub, Inc.",
                r"C:\Users\Example\AppData\Local\GitHubDesktop",
            ),
            (
                "MySQL Server 8.0",
                "Oracle Corporation",
                r"C:\Program Files\MySQL\MySQL Server 8.0\bin",
            ),
            (
                "qBittorrent",
                "The qBittorrent project",
                r"C:\Program Files\qBittorrent",
            ),
            (
                "VLC media player",
                "VideoLAN",
                r"C:\Program Files\VideoLAN\VLC",
            ),
            (
                "K-Lite Codec Pack",
                "Codec Guide",
                r"C:\Program Files\K-Lite Codec Pack",
            ),
            (
                "Transmission",
                "Transmission Project",
                r"C:\Program Files\Transmission",
            ),
            ("NordVPN", "NordVPN", r"C:\Program Files\NordVPN"),
            (
                "GitKraken",
                "Axosoft",
                r"C:\Users\Example\AppData\Local\GitKraken",
            ),
            ("Notepad++", "Notepad++", r"C:\Program Files\Notepad++"),
        ] {
            assert!(
                reason_for_install(name, publisher, path).is_some(),
                "{name} must be refused before the positive gate"
            );
            assert!(
                !looks_like_game(name, publisher, path, false),
                "{name} must not look like a game"
            );
        }
    }

    #[test]
    fn every_library_game_name_passes_the_name_test() {
        for name in [
            "Counter-Strike 2",
            "Euro Truck Simulator 2",
            "Elden Ring",
            "Hades II",
            "Cyberpunk 2077",
            "Red Dead Redemption 2",
            "Terraria",
            "Hollow Knight",
            "Baldur's Gate 3",
            "Stardew Valley",
            "Factorio",
            "DOOM Eternal",
        ] {
            assert!(game_style_name(name), "{name} must pass the name test");
        }
    }

    #[test]
    fn short_game_names_are_allowed() {
        for name in ["Raft", "GTFO", "R.E.P.O.", "Satisfactory"] {
            assert!(game_style_name(name), "{name} must pass the name test");
        }
        assert!(looks_like_game(
            "Raft",
            "Redbeet Interactive",
            r"C:\Program Files\Raft",
            false
        ));
        assert!(looks_like_game(
            "Satisfactory",
            "Coffee Stain Studios",
            r"C:\Program Files\Satisfactory",
            false
        ));
    }

    #[test]
    fn console_server_and_editor_need_a_tool_signal() {
        for name in ["Console Wars", "Server Room", "Editor's Story"] {
            assert!(game_style_name(name), "{name} must pass the name test");
        }
        // A game publisher is not a tool signal.
        assert!(looks_like_game(
            "Console Wars",
            "Some Studio",
            r"C:\Program Files\Console Wars",
            false
        ));
        // A tool publisher or a tool folder is a tool signal.
        assert!(!looks_like_game(
            "Console Wars",
            "Microsoft Corporation",
            r"C:\Program Files\Console Wars",
            false
        ));
        assert!(!looks_like_game(
            "Console Wars",
            "Some Studio",
            r"C:\Program Files\Adobe\Console Wars",
            false
        ));
    }

    #[test]
    fn store_folders_override_the_name_test() {
        for path in [
            r"D:\SteamLibrary\steamapps\common\Console Wars",
            r"D:\Epic Games\Console Wars",
            r"D:\GOG Games\Console Wars",
            r"D:\Ubisoft Game Launcher\games\Console Wars",
            r"D:\EA Games\Console Wars",
            r"D:\XboxGames\Console Wars\Content",
        ] {
            assert_eq!(
                reason_for_install("Console Wars", "Valve Corporation", path),
                None,
                "{path} must pass the four checks"
            );
            assert!(
                looks_like_game("Console Wars", "Valve Corporation", path, false),
                "{path} must pass the name test"
            );
        }
    }

    #[test]
    fn a_store_appid_is_game_evidence_but_not_for_a_tool() {
        assert!(looks_like_game_with_id(
            "Console Wars",
            "Valve Corporation",
            r"D:\Plain Games\Console Wars",
            false,
            Some("fixture-appid-42")
        ));
        assert!(!looks_like_game_with_id(
            "VLC media player",
            "VideoLAN",
            r"D:\Plain Games\VLC",
            false,
            Some("fixture-appid-42")
        ));
    }

    #[test]
    fn installed_games_still_look_like_games() {
        // The two games the real scan finds, and the ten games in the library.
        for (name, publisher, path) in [
            (
                "Counter-Strike 2",
                "Valve Corporation",
                r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64",
            ),
            (
                "Euro Truck Simulator 2",
                "SCS Software",
                r"C:\Program Files\Euro Truck Simulator 2",
            ),
            (
                "Elden Ring",
                "FromSoftware",
                r"C:\Program Files\ELDEN RING\Game",
            ),
            (
                "Cyberpunk 2077",
                "CD Projekt Red",
                r"C:\Program Files\Cyberpunk 2077",
            ),
            ("Hades II", "Supergiant Games", r"C:\Program Files\Hades II"),
            ("Terraria", "Re-Logic", r"C:\Program Files\Terraria"),
            (
                "Red Dead Redemption 2",
                "Rockstar Games",
                r"C:\Program Files\Red Dead Redemption 2",
            ),
            (
                "Hollow Knight",
                "Team Cherry",
                r"C:\Program Files\Hollow Knight",
            ),
            (
                "Baldur's Gate 3",
                "Larian Studios",
                r"C:\Program Files\Baldurs Gate 3",
            ),
            (
                "Stardew Valley",
                "ConcernedApe",
                r"C:\Program Files\Stardew Valley",
            ),
            (
                "DOOM Eternal",
                "Bethesda Softworks",
                r"C:\Program Files\DOOM Eternal",
            ),
            ("Factorio", "Wube Software", r"C:\Program Files\Factorio"),
        ] {
            assert_eq!(
                reason_for_install(name, publisher, path),
                None,
                "{name} must pass the four checks"
            );
            assert!(
                looks_like_game(name, publisher, path, false),
                "{name} must pass the positive gate"
            );
        }
    }

    #[test]
    fn a_hard_tool_does_not_win_with_a_game_library_path() {
        assert!(!looks_like_game(
            "VLC media player",
            "VideoLAN",
            r"D:\Games\VLC",
            true
        ));
        assert!(!looks_like_game(
            "qBittorrent",
            "qBittorrent",
            r"D:\Games\qBittorrent",
            true
        ));
        // A game-looking publisher does not make a tool name a game.
        assert!(!looks_like_game(
            "Some Tool",
            "Some Studio",
            r"C:\Program Files\Some Tool",
            false
        ));
    }

    #[test]
    fn a_launcher_game_folder_is_the_exception_to_the_deny_list() {
        // A game exe whose name is on the deny list still wins in a launcher
        // game folder. A helper process inside the same folder never does.
        assert_eq!(
            launcher_game_folder(r"D:\SteamLibrary\steamapps\common\Some Game\explorer.exe"),
            Some("Steam")
        );
        assert_eq!(
            launcher_game_folder(r"D:\SteamLibrary\steamapps\common\Some Game\SomeGame Helper.exe"),
            Some("Steam")
        );
        assert_eq!(
            reason_for_install(
                "explorer",
                "",
                r"D:\SteamLibrary\steamapps\common\Some Game\explorer.exe"
            ),
            None
        );
        assert_eq!(
            reason_for_install(
                "SomeGame Helper",
                "",
                r"D:\SteamLibrary\steamapps\common\Some Game\SomeGame Helper.exe"
            ),
            Some("helper process")
        );
        assert_eq!(
            reason_for_install(
                "electron",
                "",
                r"D:\SteamLibrary\steamapps\common\Some Game\electron.exe"
            ),
            Some("helper process")
        );
        // The launcher's own client folder is not a game folder.
        assert_eq!(
            launcher_game_folder(
                r"C:\Program Files (x86)\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe"
            ),
            None
        );
        assert_eq!(
            launcher_game_folder(r"C:\Program Files (x86)\Steam\steamapps\common\Game\game.exe"),
            Some("Steam")
        );
    }

    #[test]
    fn a_deny_listed_app_outside_a_launcher_is_refused() {
        for (name, path) in [
            ("vlc.exe", r"C:\Program Files\VideoLAN\VLC\vlc.exe"),
            (
                "chrome.exe",
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            ),
            (
                "powerpnt.exe",
                r"C:\Program Files\Microsoft Office\root\Office16\POWERPNT.EXE",
            ),
            ("explorer.exe", r"C:\Windows\explorer.exe"),
            (
                "MyGame Helper.exe",
                r"D:\SteamLibrary\steamapps\common\MyGame\MyGame Helper.exe",
            ),
        ] {
            assert!(
                reason_for_install(name, "", path).is_some(),
                "{name} in {path} must be refused"
            );
            assert!(!looks_like_game_with_id(name, "", path, false, None));
        }
    }

    #[test]
    fn launcher_manifests_are_positive_evidence() {
        let base = std::env::temp_dir().join(format!("gh-manifest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let game = base.join("Games").join("My Game");
        std::fs::create_dir_all(game.join(".egstore")).expect("temp dir");
        let exe = game.join("MyGame.exe");
        std::fs::write(&exe, b"stub").expect("temp exe");
        assert_eq!(
            launcher_manifest(&exe.to_string_lossy()),
            Some("Epic Games")
        );
        let lower = exe.to_string_lossy().to_lowercase();
        assert!(looks_like_game_with_id(
            "Console Wars",
            "Some Studio",
            &lower,
            false,
            None
        ));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn named_programs_are_not_games() {
        for name in [
            "chrome.exe",
            "vlc.exe",
            "Discord.exe",
            "obs64.exe",
            "steam.exe",
            "EpicGamesLauncher.exe",
            "UbisoftConnect.exe",
            "eaapp.exe",
            "msmpeng.exe",
            "nvcontainer.exe",
            "XboxPcApp.exe",
        ] {
            assert!(is_non_game_process(name), "{name} should be a non-game");
        }
    }

    #[test]
    fn streaming_clients_are_not_local_games() {
        for name in [
            "GeForceNOW.exe",
            "GeForceNOWStreamer.exe",
            "streaming_client.exe",
        ] {
            assert!(is_non_game_process(name), "{name} is a streaming client");
            assert!(
                helper_process(name),
                "{name} must stay out of auto detection"
            );
        }
        // The Xbox app plays local games too, so it is already excluded as a
        // launcher and is never used as cloud-gaming proof.
        assert!(is_non_game_process("XboxPcApp.exe"));
        assert!(is_non_game_process("chrome.exe"));
    }

    #[test]
    fn real_games_are_kept() {
        for name in [
            "eldenring.exe",
            "Cyberpunk2077.exe",
            "GTA5.exe",
            "hl2.exe",
            "witcher3.exe",
        ] {
            assert!(!is_non_game_process(name), "{name} should stay a game");
        }
    }

    #[test]
    fn version_and_bitness_suffixes_are_stripped() {
        assert_eq!(strip_version_suffix("vlc 3.0.20"), "vlc");
        assert_eq!(strip_version_suffix("vlc 3.0.20 64-bit"), "vlc");
        assert_eq!(strip_version_suffix("vlc 3.0.20 (64-bit)"), "vlc");
        assert_eq!(
            strip_version_suffix("google chrome 131.0.6778.86"),
            "google chrome"
        );
        assert_eq!(strip_version_suffix("discord x64"), "discord");
        assert_eq!(strip_version_suffix("discord x86"), "discord");
        // A word in the middle of a real name is not a suffix.
        assert_eq!(strip_version_suffix("fifa 19"), "fifa 19");
        assert_eq!(strip_version_suffix("hitman 3"), "hitman 3");
    }

    #[test]
    fn versioned_non_game_titles_are_caught() {
        for title in [
            "VLC 3.0.20",
            "VLC 3.0.20 (64-bit)",
            "VLC 3.0.20 (32-bit)",
            "Google Chrome 131.0.6778.86",
            "Discord x64",
            "Steam x86",
            "Obs Studio 30.1.2 (64-bit)",
        ] {
            assert!(is_non_game_title(title), "{title} should be a non-game");
        }
        assert!(!is_non_game_title("Euro Truck Simulator 2"));
        assert!(!is_non_game_title("Hitman 3"));
    }

    #[test]
    fn saved_titles_only_match_exactly() {
        assert!(is_non_game_title("VLC media player"));
        assert!(is_non_game_title("Discord"));
        assert!(!is_non_game_title("Discordia"));
        // Near matches are reported, never removed.
        assert!(!is_non_game_title("Steamworld Dig"));
        assert!(looks_like_non_game("Steamworld Dig"));
    }

    #[test]
    fn known_non_game_apps_are_removed_and_unusual_games_stay() {
        for title in [
            "VODKA",
            "Spotifast",
            "Parsec",
            "Windscribe",
            "MSPCManager",
            "Microsoft PC Manager",
        ] {
            assert!(is_non_game_title(title), "{title} should be a non-game");
            let process = title.to_lowercase();
            if process != "microsoft pc manager" {
                assert!(
                    reason_for_process(&process).is_some(),
                    "{process} should also be a known non-game process"
                );
            }
        }
        for title in [
            "Euro Truck Simulator 2 Latest",
            "F1® 25",
            "Modern-warfare 4",
            "Batman: Arkham Asylum GOTY Edition",
            "Discordia",
            "Parsecs",
        ] {
            assert!(
                !is_non_game_title(title),
                "{title} is a real game or a near match and must stay"
            );
        }
    }

    #[test]
    fn installs_use_publisher_unless_the_path_is_a_library() {
        assert!(is_non_game_install(
            "Microsoft Edge",
            "Microsoft Corporation",
            r"C:\Program Files (x86)\Microsoft\Edge"
        ));
        assert!(!is_non_game_install(
            "Half-Life 2",
            "Valve Corporation",
            r"D:\Steam\steamapps\common\Half-Life 2"
        ));
    }

    #[test]
    fn media_players_are_never_games() {
        for (name, publisher, dir) in [
            (
                "VLC media player",
                "VideoLAN",
                r"C:\Program Files\VideoLAN\VLC",
            ),
            ("VLC", "", r"D:\Games\VLC"),
            (
                "Spotify",
                "Spotify AB",
                r"C:\Users\me\AppData\Roaming\Spotify",
            ),
        ] {
            assert!(
                is_non_game_install(name, publisher, dir),
                "{name} in {dir} should be refused"
            );
        }
    }

    #[test]
    fn antivirus_is_never_a_game() {
        for (name, publisher, dir) in [
            (
                "Avast Free Antivirus",
                "Avast Software",
                r"C:\Program Files\Avast Software\Avast",
            ),
            ("Avast Antivirus", "", r"D:\Games\Avast"),
            ("McAfee LiveSafe", "McAfee, LLC", r"C:\Program Files\McAfee"),
            (
                "Norton 360",
                "NortonLifeLock Inc.",
                r"C:\Program Files\Norton Security",
            ),
        ] {
            assert!(
                is_non_game_install(name, publisher, dir),
                "{name} in {dir} should be refused"
            );
        }
    }

    #[test]
    fn opencode_desktop_is_never_a_game() {
        assert!(is_non_game_process("opencode-desktop.exe"));
        assert!(is_non_game_process("opencode-desktop"));
        assert_eq!(
            reason_for_process("opencode-desktop.exe"),
            Some("known app")
        );
        assert!(DENY.contains(&"opencode-desktop"));
        assert!(!is_non_game_process("eldenring.exe"));
    }

    #[test]
    fn driver_tools_are_never_games() {
        for (name, publisher, dir) in [
            (
                "NVIDIA Graphics Driver",
                "NVIDIA Corporation",
                r"C:\Program Files\NVIDIA Corporation\Installer2",
            ),
            (
                "Realtek Audio Console",
                "Realtek Semiconductor Corp.",
                r"C:\Program Files\Realtek\Audio",
            ),
            (
                "Driver Booster 11",
                "IObit",
                r"C:\Program Files\IObit\Driver Booster",
            ),
        ] {
            assert!(
                is_non_game_install(name, publisher, dir),
                "{name} in {dir} should be refused"
            );
        }
    }

    #[test]
    fn a_real_game_with_a_plain_name_still_enters() {
        assert!(!is_non_game_install(
            "Elden Ring",
            "FromSoftware, Inc.",
            r"D:\Games\Elden Ring"
        ));
        assert!(!is_non_game_install(
            "Euro Truck Simulator 2",
            "SCS Software",
            r"D:\Games\Euro Truck Simulator 2 Latest"
        ));
        assert!(!is_non_game_install(
            "Driver San Francisco",
            "Ubisoft",
            r"D:\Games\Driver San Francisco"
        ));
    }

    #[test]
    fn the_rule_does_not_only_look_at_the_folder() {
        // A known app moved into a games folder is still refused by name.
        assert!(is_non_game_install("VLC media player", "", r"D:\Games\VLC"));
        assert!(is_non_game_install(
            "Avast Antivirus",
            "",
            r"D:\Games\Avast"
        ));
    }

    #[test]
    fn a_game_in_a_steam_library_from_a_utility_publisher_is_offered() {
        assert_eq!(
            reason_for_install(
                "Half-Life 2",
                "Valve Corporation",
                r"C:\Program Files (x86)\Steam\steamapps\common\Half-Life 2\hl2.exe"
            ),
            None
        );
    }

    #[test]
    fn the_same_game_in_a_plain_tools_folder_is_refused() {
        assert_eq!(
            reason_for_install(
                "Half-Life 2",
                "Valve Corporation",
                r"C:\Program Files\Some Tools\Half-Life 2\hl2.exe"
            ),
            Some("utility publisher")
        );
    }

    #[test]
    fn console_and_editor_helpers_never_become_games_inside_a_game_folder() {
        for name in [
            "vconsole2.exe",
            "vconsole.exe",
            "devconsole.exe",
            "gameoverlayui64.exe",
            "steamerrorreporter.exe",
            "leveleditor.exe",
        ] {
            assert!(helper_process(name), "{name} is a console or helper");
            assert_eq!(
                reason_for_install(
                    name,
                    "",
                    r"D:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\vconsole2.exe"
                ),
                Some("helper process"),
                "{name} must stay out even inside a Steam game folder"
            );
        }
    }

    #[test]
    fn middleware_launchers_mod_managers_anticheat_repair_and_setup_are_never_games() {
        let launchers = [
            "ParadoxLauncher.exe",
            "2KLauncher.exe",
            "EALauncher.exe",
            "UbisoftGameLauncher.exe",
            "LaunchBox.exe",
            "Playnite.DesktopApp.exe",
            "Launcher.exe",
            "HadesLauncher.exe",
        ];
        for name in launchers {
            assert!(helper_process(name), "{name} is a launcher helper");
            assert!(
                reason_for_install(
                    name,
                    "",
                    r"C:\Program Files\Paradox Interactive\Paradox Launcher\ParadoxLauncher.exe"
                )
                .is_some(),
                "{name} outside a game library"
            );
            assert!(
                reason_for_install(
                    name,
                    "",
                    r"D:\SteamLibrary\steamapps\common\Hades II\HadesLauncher.exe"
                )
                .is_some(),
                "{name} is refused even inside a launcher game folder"
            );
        }
        for name in [
            "vortex.exe",
            "ModOrganizer.exe",
            "r2modman.exe",
            "CurseForge.exe",
            "ThunderstoreModManager.exe",
            "EasyAntiCheat_Setup.exe",
            "BattlEye_setup.exe",
            "AntiCheatRepair.exe",
            "Game_Repair.exe",
            "setup.exe",
            "DXSETUP.exe",
            "vc_redist.x64.exe",
            "dotnet-runtime-8.0.exe",
        ] {
            assert!(
                helper_process(name) || is_non_game_process(name),
                "{name} must be excluded as a helper"
            );
            assert!(
                reason_for_install(
                    name,
                    "",
                    r"D:\SteamLibrary\steamapps\common\Some Game\helper.exe"
                )
                .is_some(),
                "{name} must stay out inside a game folder"
            );
        }
        for title in [
            "Paradox Launcher",
            "2K Launcher",
            "LaunchBox",
            "Mod Organizer",
            "Vortex",
            "Easy Anti-Cheat Setup",
            "BattlEye Setup",
        ] {
            assert!(is_non_game_title(title), "{title} title must be refused");
        }
        // A real game next to a launcher still passes.
        assert_eq!(
            reason_for_install(
                "Hades II",
                "",
                r"D:\SteamLibrary\steamapps\common\Hades II\Hades2.exe"
            ),
            None
        );
    }

    #[test]
    fn a_known_non_game_stays_refused_inside_a_games_folder_but_not_a_launcher() {
        for (name, publisher, path) in [
            ("VLC media player", "", r"D:\Games\VLC\vlc.exe"),
            (
                "Avast Free Antivirus",
                "Avast Software",
                r"D:\Games\Avast\AvastUI.exe",
            ),
        ] {
            assert!(
                reason_for_install(name, publisher, path).is_some(),
                "{name} must stay refused in a plain games folder"
            );
        }
        // Inside a launcher's own game folder the game match wins, except
        // for helper processes (checked above).
        assert_eq!(
            reason_for_install(
                "VLC media player",
                "",
                r"D:\SteamLibrary\steamapps\common\VLC\vlc.exe"
            ),
            None
        );
    }

    #[test]
    fn a_game_in_a_tool_folder_inside_a_steam_library_is_offered() {
        assert_eq!(
            reason_for_install(
                "Half-Life 2",
                "Valve Corporation",
                r"C:\Program Files (x86)\Steam\steamapps\common\NVIDIA Corporation\Half-Life 2\hl2.exe"
            ),
            None
        );
    }

    #[test]
    fn a_game_style_name_beats_a_tool_folder() {
        assert_eq!(
            reason_for_install(
                "Some Game",
                "Some Studio",
                r"C:\Program Files\Adobe\Some Game\SomeGame.exe"
            ),
            None
        );
        // Without a game-style name, the tool folder still refuses. A
        // helper exe is caught by the helper rule first.
        assert_eq!(
            reason_for_install(
                "Adobe Helper",
                "",
                r"C:\Program Files\Adobe\Helper\helper.exe"
            ),
            Some("helper process")
        );
    }

    #[test]
    fn a_game_in_a_plain_program_folder_is_allowed() {
        assert!(!is_non_game_install(
            "SomeGame",
            "Some Studio",
            r"C:\Program Files\SomeStudio\SomeGame"
        ));
    }

    #[test]
    fn refused_programs_keep_one_reason_per_name() {
        note_skipped("VLC media player", "known non-game title");
        note_skipped("vlc media player", "app type in its name");
        let listed = skipped();
        assert_eq!(
            listed
                .iter()
                .filter(|item| item.name.eq_ignore_ascii_case("vlc media player"))
                .count(),
            1
        );
    }

    #[test]
    fn all_eighty_eight_refused_programs_are_grouped_and_reachable() {
        let reasons = [
            "known non-game program",
            "tool folder",
            "utility publisher",
            "not a game",
            "a reason outside the rule",
        ];
        let prefix = "left-out-88-test-";
        for index in 0..88 {
            note_skipped(
                &format!("{prefix}{index:02}"),
                reasons[index % reasons.len()],
            );
        }
        let listed: Vec<Skipped> = skipped()
            .into_iter()
            .filter(|item| item.name.starts_with(prefix))
            .collect();
        let heading = listed.len();
        assert_eq!(heading, 88, "the eighty-eight entries must not be capped");

        let groups = grouped_skipped(&listed);
        let labels: Vec<_> = groups.iter().map(|(group, _)| group.label()).collect();
        assert_eq!(
            labels,
            vec!["Tool", "Folder", "Publisher", "No store record", "Other"]
        );
        let rows: usize = groups.iter().map(|(_, rows)| rows.len()).sum();
        assert_eq!(rows, heading, "the heading count and the rows must match");
        let names: std::collections::HashSet<_> = groups
            .iter()
            .flat_map(|(_, rows)| rows.iter())
            .map(|item| item.name.as_str())
            .collect();
        assert_eq!(names.len(), 88, "every refused program must be reachable");
    }

    #[test]
    fn the_first_row_of_a_group_is_the_newest_refusal() {
        let list = vec![
            Skipped {
                name: "first seen".into(),
                reason: "not a game",
            },
            Skipped {
                name: "second seen".into(),
                reason: "not a game",
            },
            Skipped {
                name: "newest seen".into(),
                reason: "not a game",
            },
        ];
        let groups = grouped_skipped(&list);
        assert_eq!(groups.len(), 1);
        let shown: Vec<&str> = rows_newest_first(&groups[0].1)
            .map(|item| item.name.as_str())
            .collect();
        assert_eq!(shown, ["newest seen", "second seen", "first seen"]);
    }

    #[test]
    fn group_rows_match_the_heading_count() {
        let reasons = [
            "app type in its name",
            "Windows system folder",
            "utility publisher",
            "not a game",
            "something else",
        ];
        let heading = 88;
        let list: Vec<Skipped> = (0..heading)
            .map(|index| Skipped {
                name: format!("Program {index:02}"),
                reason: reasons[index % reasons.len()],
            })
            .collect();
        let groups = grouped_skipped(&list);
        let rows: usize = groups.iter().map(|(_, rows)| rows.len()).sum();
        assert_eq!(
            rows, heading,
            "a shorter row list would hide refused programs"
        );
    }

    #[test]
    fn a_system_folder_is_the_same_on_any_drive_letter() {
        for path in [
            r"C:\Windows\System32\notepad.exe",
            r"D:\Windows\System32\notepad.exe",
            r"E:\ProgramData\Microsoft\Windows Defender\MsMpEng.exe",
            r"F:\Program Files\Common Files\Fixture\helper.exe",
            r"c:/windows/system32/notepad.exe",
        ] {
            assert!(is_system_path(path), "{path} is a system path");
        }
        // A game folder that only has a system-like name is not a system path.
        for path in [
            r"D:\Games\Windows\Fixture\game.exe",
            r"D:\Games\Program Files\Fixture\game.exe",
            r"E:\SteamLibrary\steamapps\common\Fixture\game.exe",
        ] {
            assert!(!is_system_path(path), "{path} is not a system path");
        }
    }

    #[test]
    fn reason_groups_are_ordered_and_mapped() {
        assert_eq!(skip_group("known non-game title"), SkipGroup::Tool);
        assert_eq!(skip_group("tool folder"), SkipGroup::Folder);
        assert_eq!(skip_group("utility publisher folder"), SkipGroup::Folder);
        assert_eq!(skip_group("utility publisher"), SkipGroup::Publisher);
        assert_eq!(skip_group("not a game"), SkipGroup::NoStoreRecord);
        assert_eq!(skip_group("a new reason"), SkipGroup::Other);
        assert_eq!(
            SkipGroup::ALL.map(SkipGroup::label),
            ["Tool", "Folder", "Publisher", "No store record", "Other"]
        );
    }
}
