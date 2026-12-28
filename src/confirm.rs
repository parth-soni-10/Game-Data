//! Known-game check and screening for auto-detected programs.
//!
//! A program is known when its window title matches the Discord detectable
//! games list, its executable is already in the app's games library, inside a
//! known Steam library, inside a configured game folder, or inside a known
//! store/library folder, or when the user already answered Yes for it.
//!
//! Any other active auto-detected program is still tracked in memory right
//! away. No dialog is shown while it runs. After it closes the tracker queues
//! an in-app question: Yes remembers the app rule, No marks it not a game.

use std::collections::BTreeMap;
use std::path::Path;

use crate::config::Config;
use crate::gamedetect::AutoGame;
use crate::steam::SteamGame;

#[derive(Default)]
pub struct ScreenPlan {
    /// Known games: start and save without asking.
    pub known: Vec<AutoGame>,
    /// Not known yet: track now in RAM and ask after the app closes.
    pub unknown: Vec<AutoGame>,
    /// Ignored, removed or blocked apps: never tracked.
    pub excluded: Vec<AutoGame>,
}

pub fn unknown_app_text(name: &str) -> String {
    format!("Game Hours tracked {name} while it ran. Was that right?")
}

pub fn install_dir(exe_path: &str) -> String {
    if exe_path.starts_with("<protected>") {
        return String::new();
    }
    let trimmed = exe_path.trim_end_matches(['/', '\\']);
    match trimmed.rfind(['/', '\\']) {
        Some(index) => trimmed[..index].to_string(),
        None => String::new(),
    }
}

fn path_is_inside(path: &str, folder: &str) -> bool {
    let path = crate::apprules::normalize_path(path);
    let folder = crate::apprules::normalize_path(folder);
    !folder.is_empty() && (path == folder || path.starts_with(&format!("{folder}\\")))
}

fn file_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

fn title_for_match(game: &AutoGame) -> &str {
    let window_title = game.window_title.trim();
    if window_title.is_empty() {
        game.name.as_str()
    } else {
        window_title
    }
}

/// True when the tracker should treat this program as a known game and never
/// ask about it.
pub fn is_known_game(
    config: &Config,
    game: &AutoGame,
    manual: &BTreeMap<String, String>,
    steam_games: &[SteamGame],
) -> bool {
    let dir = install_dir(&game.exe_path);
    if config.is_app_allowed(&game.name, &game.exe_path, &dir) {
        return true;
    }
    if config.is_user_game(&game.name, &game.exe_path) {
        return true;
    }
    let title = title_for_match(game);
    if !crate::nongames::is_non_game_title(title)
        && !crate::nongames::is_non_game_title(&game.name)
        && crate::known_games::canonical_for_title(title).is_some()
    {
        return true;
    }
    let name = file_name(&game.exe_path);
    if !name.is_empty() && manual.contains_key(&name) {
        return true;
    }
    if game.exe_path.starts_with("<protected>") {
        return false;
    }
    if steam_games
        .iter()
        .any(|known| path_is_inside(&game.exe_path, &known.install_dir.to_string_lossy()))
    {
        return true;
    }
    if crate::nongames::launcher_game_folder(&game.exe_path).is_some()
        || crate::nongames::launcher_manifest(&game.exe_path).is_some()
        || crate::nongames::is_game_library_path(&game.exe_path)
    {
        return true;
    }
    if !dir.is_empty() && crate::stores::has_store_manifest(Path::new(&dir)) {
        return true;
    }
    !game.store.is_empty() && !game.store.eq_ignore_ascii_case("Other")
}

/// A window title that clearly belongs to an app window, not a game. The
/// match is by whole word, so a game with a longer title still passes.
pub fn non_game_window_title_reason(title: &str) -> Option<&'static str> {
    let normalized = crate::nongames::norm(title);
    if normalized.is_empty() {
        return None;
    }
    for word in normalized.split_whitespace() {
        let reason = match word {
            "settings" | "preference" | "preferences" | "options" => "settings window",
            "update" | "updater" | "updating" | "update-available" => "update window",
            "installer" | "install" | "installing" | "setup" | "uninstall" | "uninstaller" => {
                "installer window"
            }
            "service" | "services" | "svc" | "daemon" | "agent" | "tray" | "background"
            | "watchdog" => "service window",
            "helper" | "crashpad" | "crashhandler" | "crashreporter" => "helper window",
            _ => continue,
        };
        return Some(reason);
    }
    None
}

/// Why an auto-detected app must not start a session at all: it has no
/// visible window, or its window title is clearly a settings, update,
/// installer, service or helper window.
pub fn background_or_tool_reason(game: &AutoGame) -> Option<&'static str> {
    if !game.has_visible_window {
        return Some("no visible window");
    }
    non_game_window_title_reason(&game.window_title)
}

/// Remove ignored and removed apps, then split the rest into known games and
/// unknown apps. Unknown apps stay in `auto_games` so the engine starts their
/// in-memory session immediately; there is no dialog before or during play.
pub fn screen_auto_games(
    config: &Config,
    auto_games: &mut Vec<AutoGame>,
    manual: &BTreeMap<String, String>,
    steam_games: &[SteamGame],
) -> ScreenPlan {
    let mut plan = ScreenPlan::default();
    let mut keep = Vec::with_capacity(auto_games.len());
    for game in auto_games.drain(..) {
        let dir = install_dir(&game.exe_path);
        // An active user rule is an explicit yes, so a background or tool
        // window reason does not drop it. Ignored and removed apps still win
        // just below.
        if !config.is_user_game(&game.name, &game.exe_path)
            && background_or_tool_reason(&game).is_some()
        {
            plan.excluded.push(game);
            continue;
        }
        if config.is_app_ignored(&game.name, &game.exe_path, &dir)
            || config.is_app_removed(&game.name, &game.exe_path, &dir)
        {
            plan.excluded.push(game);
            continue;
        }
        if is_known_game(config, &game, manual, steam_games) {
            plan.known.push(game.clone());
        } else {
            plan.unknown.push(game.clone());
        }
        keep.push(game);
    }
    *auto_games = keep;
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apprules::AppRule;
    use crate::detector::DetectionEngine;
    use crate::procs::Snapshot;

    fn unknown_app() -> AutoGame {
        AutoGame {
            key: "auto:8ae0d90527fd228d".into(),
            name: "Fixture App".into(),
            window_title: "Fixture App".into(),
            has_visible_window: true,
            exe_path: r"C:\Apps\FixtureApp\fixtureapp.exe".into(),
            score: 12,
            reasons: vec!["foreground app".into()],
            store: "Other".into(),
        }
    }

    fn tick_starts(auto: Vec<AutoGame>, snapshot: &Snapshot) -> usize {
        let path = std::env::temp_dir().join(format!(
            "gamehours-confirm-test-{}.json",
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::remove_file(&path);
        let mut engine = DetectionEngine::new(path.clone(), 60, false, 0);
        let result = engine.tick(
            snapshot,
            &BTreeMap::new(),
            &[],
            &auto,
            &std::collections::HashMap::new(),
            chrono::Utc::now(),
        );
        let _ = std::fs::remove_file(path);
        result.started.len()
    }

    #[test]
    fn windows_style_paths_find_the_exe_and_folder_on_every_platform() {
        assert_eq!(file_name(r"C:\Apps\Fixture\FIXTURE.EXE"), "fixture.exe");
        assert_eq!(
            install_dir(r"C:\Apps\Fixture\fixture.exe"),
            r"C:\Apps\Fixture"
        );
        assert_eq!(file_name("C:/Apps/Fixture/fixture.exe"), "fixture.exe");
        assert_eq!(
            install_dir("C:/Apps/Fixture/fixture.exe"),
            "C:/Apps/Fixture"
        );
    }

    #[test]
    fn unknown_app_text_names_the_program_after_close() {
        assert_eq!(
            unknown_app_text("Fixture App"),
            "Game Hours tracked Fixture App while it ran. Was that right?"
        );
    }

    #[test]
    fn unknown_app_keeps_tracking_without_an_early_prompt() {
        let config = Config::default();
        let game = unknown_app();
        let mut auto = vec![game.clone()];
        let plan = screen_auto_games(&config, &mut auto, &BTreeMap::new(), &[]);
        assert_eq!(plan.unknown.len(), 1);
        assert!(plan.known.is_empty());
        assert!(plan.excluded.is_empty());
        assert_eq!(auto.len(), 1, "the unknown app stays in the tick");
    }

    #[test]
    fn known_title_from_discord_list_is_tracked_without_asking() {
        let config = Config::default();
        let game = AutoGame {
            key: "auto:ets2".into(),
            name: "Euro Truck Simulator 2".into(),
            window_title: "Euro Truck Simulator 2 Latest Version".into(),
            has_visible_window: true,
            exe_path: r"C:\Apps\ETS2\eurotrucks2.exe".into(),
            score: 12,
            reasons: vec![],
            store: "Other".into(),
        };
        let mut auto = vec![game.clone()];
        let plan = screen_auto_games(&config, &mut auto, &BTreeMap::new(), &[]);
        assert_eq!(plan.known.len(), 1);
        assert!(plan.unknown.is_empty());
        assert_eq!(auto.len(), 1);
        let snapshot = Snapshot {
            paths: vec![game.exe_path.clone()],
            ..Snapshot::default()
        };
        assert_eq!(tick_starts(auto, &snapshot), 1);
    }

    #[test]
    fn partial_known_name_stays_unknown() {
        let config = Config::default();
        let game = AutoGame {
            key: "auto:partial".into(),
            name: "Euro Truck".into(),
            window_title: "Euro Truck".into(),
            has_visible_window: true,
            exe_path: r"C:\Apps\Partial\game.exe".into(),
            score: 12,
            reasons: vec![],
            store: "Other".into(),
        };
        assert!(!is_known_game(&config, &game, &BTreeMap::new(), &[]));
        let mut auto = vec![game];
        let plan = screen_auto_games(&config, &mut auto, &BTreeMap::new(), &[]);
        assert_eq!(plan.unknown.len(), 1);
        assert!(plan.known.is_empty());
    }

    #[test]
    fn non_game_titles_never_become_known_games() {
        let config = Config::default();
        for (name, title) in [
            ("Firefox", "Firefox"),
            ("VLC media player", "VLC media player"),
            ("avast", "avast"),
        ] {
            let game = AutoGame {
                key: format!("auto:{name}"),
                name: name.into(),
                window_title: title.into(),
                has_visible_window: true,
                exe_path: format!(r"C:\Apps\{name}\{name}.exe"),
                score: 12,
                reasons: vec![],
                store: "Other".into(),
            };
            assert!(
                !is_known_game(&config, &game, &BTreeMap::new(), &[]),
                "{name} must not be treated as a known game"
            );
        }
    }

    #[test]
    fn remembered_yes_and_ignored_apps_keep_working() {
        let mut config = Config::default();
        let game = unknown_app();
        config.set_app_allowed(AppRule::new(
            &game.name,
            &game.exe_path,
            &install_dir(&game.exe_path),
        ));
        let mut auto = vec![game.clone()];
        let plan = screen_auto_games(&config, &mut auto, &BTreeMap::new(), &[]);
        assert_eq!(plan.known.len(), 1);
        assert!(plan.unknown.is_empty());

        let mut config = Config::default();
        config.set_app_ignored(
            AppRule::new(&game.name, &game.exe_path, &install_dir(&game.exe_path)),
            true,
        );
        let mut auto = vec![game];
        let plan = screen_auto_games(&config, &mut auto, &BTreeMap::new(), &[]);
        assert_eq!(plan.excluded.len(), 1);
        assert!(auto.is_empty());
    }

    #[test]
    fn library_paths_are_known_without_a_prompt() {
        let paths = [
            r"D:\SteamLibrary\steamapps\common\Fixture Quest\FixtureQuest.exe",
            r"D:\Epic Games\Fixture Quest\Binaries\Win64\FixtureQuest.exe",
            r"D:\GOG Games\Fixture Quest\FixtureQuest.exe",
            r"D:\XboxGames\Fixture Quest\Content\Fixture.exe",
            r"C:\Users\Parth\Games\Fixture Quest\Fixture.exe",
        ];
        for path in paths {
            let config = Config::default();
            let game = AutoGame {
                key: format!("auto:{path}"),
                name: "Fixture Quest".into(),
                window_title: "Fixture Quest".into(),
                has_visible_window: true,
                exe_path: path.into(),
                score: 12,
                reasons: vec!["game folder".into()],
                store: if path.contains("Steam") {
                    "Steam".into()
                } else {
                    "Other".into()
                },
            };
            let mut auto = vec![game.clone()];
            let plan = screen_auto_games(&config, &mut auto, &BTreeMap::new(), &[]);
            assert!(plan.unknown.is_empty(), "{path} must not be unknown");
            assert_eq!(plan.known.len(), 1);
            assert_eq!(auto.len(), 1);
            let snapshot = Snapshot {
                paths: vec![game.exe_path.clone()],
                ..Snapshot::default()
            };
            assert_eq!(tick_starts(auto, &snapshot), 1, "{path} starts tracking");
        }

        // A program in the app's games library (games.json) is known too.
        let path = r"C:\Apps\Fixture\fixture.exe";
        let game = AutoGame {
            key: "auto:fixture".into(),
            name: "Fixture".into(),
            window_title: "Fixture".into(),
            has_visible_window: true,
            exe_path: path.into(),
            score: 12,
            reasons: vec![],
            store: "Other".into(),
        };
        let mut manual = BTreeMap::new();
        manual.insert("fixture.exe".into(), "Fixture".into());
        let mut auto = vec![game];
        let plan = screen_auto_games(&Config::default(), &mut auto, &manual, &[]);
        assert_eq!(plan.known.len(), 1);
        assert!(plan.unknown.is_empty());
        assert_eq!(auto.len(), 1);
    }

    #[test]
    fn tray_or_background_process_with_no_visible_window_is_never_tracked() {
        let config = Config::default();
        let tray_app = AutoGame {
            has_visible_window: false,
            ..unknown_app()
        };
        let mut auto = vec![tray_app];
        let plan = screen_auto_games(&config, &mut auto, &BTreeMap::new(), &[]);
        assert!(auto.is_empty(), "a tray app must not stay in the tick");
        assert!(plan.excluded.len() == 1);
        assert!(plan.known.is_empty() && plan.unknown.is_empty());
        assert_eq!(
            background_or_tool_reason(&AutoGame {
                has_visible_window: false,
                ..unknown_app()
            }),
            Some("no visible window")
        );
    }

    #[test]
    fn clearly_non_game_window_titles_are_never_tracked() {
        let config = Config::default();
        for (title, reason) in [
            ("BatteryHub Settings", "settings window"),
            ("BatteryHub Updater", "update window"),
            ("BatteryHub Setup", "installer window"),
            ("BatteryHub Service", "service window"),
            ("BatteryHub Helper", "helper window"),
            ("Updating BatteryHub", "update window"),
        ] {
            let game = AutoGame {
                window_title: title.into(),
                ..unknown_app()
            };
            assert_eq!(background_or_tool_reason(&game), Some(reason), "{title}");
            let mut auto = vec![game];
            let plan = screen_auto_games(&config, &mut auto, &BTreeMap::new(), &[]);
            assert!(auto.is_empty(), "{title} must not start a session");
            assert_eq!(plan.excluded.len(), 1);
        }
        // A real game title still passes the title rule.
        for title in [
            "ELDEN RING",
            "Euro Truck Simulator 2",
            "Hades II",
            "BatteryHub",
        ] {
            let game = AutoGame {
                window_title: title.into(),
                ..unknown_app()
            };
            assert_eq!(background_or_tool_reason(&game), None, "{title}");
        }
    }
}
