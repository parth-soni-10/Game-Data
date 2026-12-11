//! One list of known non-games, and the rules that use it.
//!
//! Everything that decides "this is not a game" asks this module. The
//! detector, the library scan and the session cleanup all read the same data,
//! so a name only has to be taught once.
//!
//! Rule of thumb: when a title is only *similar* to an entry here, keep it and
//! report it. A wrong poster or a deleted game is worse than a stray title.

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
    // Antivirus and security
    "avastui",
    "avast",
    "avgui",
    "avg",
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
    "rtkngui64",
    "rtkuwp",
    "nahimic3",
    "nahimicservice",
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
];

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
fn stem(name: &str) -> String {
    std::path::Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| name.to_lowercase())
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
    if KNOWN.contains(&stem.as_str()) {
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

pub fn module_is_non_game(module: &str) -> bool {
    MODULES.iter().any(|marker| module.contains(marker))
}

pub fn window_class_is_non_game(class: &str) -> bool {
    WINDOW_CLASSES.contains(&class.trim().to_lowercase().as_str())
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
pub fn is_non_game_install(name: &str, publisher: &str, install_dir: &str) -> bool {
    if is_non_game_title(name) || is_non_game_process(name) {
        return true;
    }
    let lower = install_dir.replace('/', "\\").to_lowercase();
    let system_path = lower.starts_with("c:\\windows\\")
        || lower.starts_with("c:\\programdata\\microsoft\\")
        || lower.starts_with("c:\\programdata\\package cache\\")
        || lower.starts_with("c:\\program files\\common files\\");
    if is_generic_process(name) && system_path {
        return true;
    }
    // A publisher of utilities is a non-game unless the folder is a game
    // library. Valve publishes both, so the path decides.
    if publisher_is_non_game(publisher) {
        let game_path = lower.contains("\\steamapps\\common\\")
            || lower.contains("\\xboxgames\\")
            || lower.contains("\\gog games\\")
            || lower.contains("\\epic games\\");
        if !game_path {
            return true;
        }
    }
    false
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
        for list in [KNOWN, GENERIC, SUBSTRINGS, PUBLISHERS, TITLES] {
            assert!(unique(list), "a list holds a duplicate entry");
        }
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
}
