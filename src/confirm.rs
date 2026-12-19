//! Confirmation for an unknown program before the tracker starts a session.
//!
//! A program is known when its executable is already in the app's games
//! library, inside a known Steam library, inside a configured game folder, or
//! inside a known store/library folder. Any other active auto-detected
//! program needs a Yes/No answer first. Yes is remembered in `config.json`;
//! No is saved through the existing ignored-apps rule list.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use crate::config::Config;
use crate::gamedetect::AutoGame;
use crate::procs::Snapshot;
use crate::steam::SteamGame;

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum DialogAnswer {
    Yes,
    No,
    Failed(String),
    /// The question is open or waits behind another open question. The game
    /// is not tracked yet, and the tracking loop keeps running.
    Pending,
}

#[derive(Default)]
pub struct ScreenPlan {
    pub allowed: Vec<AutoGame>,
    pub excluded: Vec<AutoGame>,
    pub failed: Vec<(AutoGame, String)>,
    pub pending: Vec<AutoGame>,
}

pub struct ScreenContext<'a> {
    pub manual: &'a BTreeMap<String, String>,
    pub steam_games: &'a [SteamGame],
    pub snapshot: &'a Snapshot,
    pub focus_only: bool,
    pub idle_pause: i64,
    pub failed_keys: &'a HashSet<String>,
}

pub fn dialog_text(name: &str) -> String {
    format!("Game Hours detected {name}. Track it as a game?")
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

/// True when the tracker should start this program without asking.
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

fn would_start_now(
    game: &AutoGame,
    snapshot: &Snapshot,
    focus_only: bool,
    idle_pause: i64,
) -> bool {
    if idle_pause > 0 && snapshot.idle_seconds >= idle_pause as u64 {
        return false;
    }
    let protected = game.exe_path.starts_with("<protected>");
    let name = file_name(&game.exe_path);
    let running = if protected {
        snapshot.by_name.contains_key(&name)
    } else {
        !game.exe_path.is_empty()
            && snapshot
                .paths
                .iter()
                .any(|path| path.eq_ignore_ascii_case(&game.exe_path))
    };
    if !running {
        return false;
    }
    if !focus_only {
        return true;
    }
    let Some(foreground) = snapshot.foreground.as_ref() else {
        return false;
    };
    if protected {
        foreground.name.eq_ignore_ascii_case(&name)
    } else {
        !foreground.exe.is_empty() && game.exe_path.eq_ignore_ascii_case(&foreground.exe)
    }
}

/// Remove ignored apps and ask about active unknown programs before
/// `DetectionEngine::tick` can start their sessions.
pub fn screen_auto_games(
    config: &Config,
    auto_games: &mut Vec<AutoGame>,
    ctx: ScreenContext<'_>,
    mut ask: impl FnMut(&AutoGame) -> DialogAnswer,
) -> ScreenPlan {
    let mut plan = ScreenPlan::default();
    let mut keep = Vec::with_capacity(auto_games.len());
    for game in auto_games.drain(..) {
        let dir = install_dir(&game.exe_path);
        if ctx.failed_keys.contains(&game.key)
            || config.is_app_ignored(&game.name, &game.exe_path, &dir)
            || config.is_app_removed(&game.name, &game.exe_path, &dir)
        {
            continue;
        }
        if is_known_game(config, &game, ctx.manual, ctx.steam_games)
            || !would_start_now(&game, ctx.snapshot, ctx.focus_only, ctx.idle_pause)
        {
            keep.push(game);
            continue;
        }
        match ask(&game) {
            DialogAnswer::Yes => {
                plan.allowed.push(game.clone());
                keep.push(game);
            }
            DialogAnswer::No => plan.excluded.push(game),
            DialogAnswer::Failed(reason) => plan.failed.push((game, reason)),
            DialogAnswer::Pending => plan.pending.push(game),
        }
    }
    *auto_games = keep;
    plan
}

pub fn show_unknown_app_dialog(name: &str) -> DialogAnswer {
    platform::confirm(&dialog_text(name))
}

/// Unknown-app questions that never block the tracking thread. Each question
/// opens on its own worker thread; the tracker polls the answers and keeps
/// ticking every tracked game while a question is open. Only one question is
/// shown at a time, so several unknown apps do not stack dialogs.
pub struct UnknownAppPrompts {
    pending: std::collections::HashMap<String, AutoGame>,
    tx: std::sync::mpsc::Sender<(String, DialogAnswer)>,
    rx: std::sync::mpsc::Receiver<(String, DialogAnswer)>,
}

impl Default for UnknownAppPrompts {
    fn default() -> Self {
        Self::new()
    }
}

impl UnknownAppPrompts {
    pub fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self {
            pending: std::collections::HashMap::new(),
            tx,
            rx,
        }
    }

    #[cfg(test)]
    pub fn is_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Ask about one game without waiting for the answer. Returns immediately
    /// with `Pending`; when a question is already open, the new game waits its
    /// turn and is asked again on a later tracker tick.
    pub fn ask(&mut self, game: &AutoGame) -> DialogAnswer {
        self.ask_with(game, show_unknown_app_dialog)
    }

    fn ask_with(
        &mut self,
        game: &AutoGame,
        open: impl FnOnce(&str) -> DialogAnswer + Send + 'static,
    ) -> DialogAnswer {
        let key = game.key.clone();
        if self.pending.contains_key(&key) || !self.pending.is_empty() {
            return DialogAnswer::Pending;
        }
        self.pending.insert(key.clone(), game.clone());
        let tx = self.tx.clone();
        let name = game.name.clone();
        let spawned = std::thread::Builder::new()
            .name("unknown-app-dialog".into())
            .spawn(move || {
                let answer = open(&name);
                let _ = tx.send((key, answer));
            });
        if spawned.is_err() {
            self.pending.remove(&game.key);
            return DialogAnswer::Failed("could not start the unknown-app prompt".into());
        }
        DialogAnswer::Pending
    }

    /// Answers that are ready now. Never waits.
    pub fn poll(&mut self) -> Vec<(AutoGame, DialogAnswer)> {
        let mut done = Vec::new();
        while let Ok((key, answer)) = self.rx.try_recv() {
            if let Some(game) = self.pending.remove(&key) {
                done.push((game, answer));
            }
        }
        done
    }
}

#[cfg(windows)]
mod platform {
    use super::DialogAnswer;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONQUESTION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
    };

    const IDYES: i32 = 6;
    const IDNO: i32 = 7;

    pub fn confirm(text: &str) -> DialogAnswer {
        let text_wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let title_wide: Vec<u16> = "Game Hours"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let result = unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text_wide.as_ptr(),
                title_wide.as_ptr(),
                MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND | MB_TOPMOST,
            )
        };
        match result {
            IDYES => DialogAnswer::Yes,
            IDNO => DialogAnswer::No,
            other => {
                let error = std::io::Error::last_os_error();
                DialogAnswer::Failed(format!("MessageBoxW returned {other} ({error})"))
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::DialogAnswer;

    pub fn confirm(_text: &str) -> DialogAnswer {
        DialogAnswer::Failed("a Windows dialog is not available on this platform".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apprules::AppRule;
    use crate::detector::DetectionEngine;
    use crate::procs::Foreground;

    macro_rules! ctx {
        ($snapshot:expr, $manual:expr, $steam:expr, $failed:expr) => {
            ScreenContext {
                manual: $manual,
                steam_games: $steam,
                snapshot: $snapshot,
                focus_only: false,
                idle_pause: 0,
                failed_keys: $failed,
            }
        };
    }

    fn opencode() -> AutoGame {
        AutoGame {
            key: "auto:8ae0d90527fd228d".into(),
            name: "OpenCode".into(),
            exe_path:
                r"C:\Users\Parth\AppData\Local\Programs\@opencode-aidesktop\opencode-desktop.exe"
                    .into(),
            score: 12,
            reasons: vec!["foreground app".into()],
            store: "Other".into(),
        }
    }

    fn snapshot_for(exe_path: &str) -> Snapshot {
        let name = file_name(exe_path);
        Snapshot {
            paths: vec![exe_path.into()],
            by_name: std::collections::HashMap::from([(name.clone(), HashSet::from([1]))]),
            foreground: Some(Foreground {
                name,
                exe: exe_path.into(),
            }),
            idle_seconds: 0,
            entries: Vec::new(),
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
    fn unknown_app_dialog_text_names_the_program() {
        assert_eq!(
            dialog_text("OpenCode"),
            "Game Hours detected OpenCode. Track it as a game?"
        );
    }

    #[test]
    fn yes_starts_tracking_and_remembers_the_answer() {
        let root =
            std::env::temp_dir().join(format!("gamehours-confirm-yes-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let mut config = Config::default();
        let game = opencode();
        let snapshot = snapshot_for(&game.exe_path);
        let mut auto = vec![game.clone()];
        let mut prompts = 0;
        let plan = screen_auto_games(
            &config,
            &mut auto,
            ctx!(&snapshot, &BTreeMap::new(), &[], &HashSet::new()),
            |_| {
                prompts += 1;
                DialogAnswer::Yes
            },
        );
        assert_eq!(prompts, 1);
        assert_eq!(plan.allowed.len(), 1);
        assert!(plan.excluded.is_empty());
        assert_eq!(auto.len(), 1);
        config.set_app_allowed(AppRule::new(
            &game.name,
            &game.exe_path,
            &install_dir(&game.exe_path),
        ));
        assert!(config.is_app_allowed(&game.name, &game.exe_path, &install_dir(&game.exe_path)));
        let config_path = root.join("config.json");
        config.save(&config_path).expect("save config");
        let reloaded = Config::load(&config_path);
        assert!(reloaded.is_app_allowed(&game.name, &game.exe_path, &install_dir(&game.exe_path)));
        assert_eq!(tick_starts(auto, &snapshot), 1, "Yes starts the session");

        let mut auto_again = vec![game.clone()];
        let mut prompts_again = 0;
        let plan_again = screen_auto_games(
            &reloaded,
            &mut auto_again,
            ctx!(&snapshot, &BTreeMap::new(), &[], &HashSet::new()),
            |_| {
                prompts_again += 1;
                DialogAnswer::No
            },
        );
        assert_eq!(prompts_again, 0, "a remembered Yes must not ask again");
        assert!(plan_again.allowed.is_empty());
        assert_eq!(auto_again.len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn no_adds_the_ignored_app_rule_and_does_not_track() {
        let root =
            std::env::temp_dir().join(format!("gamehours-confirm-no-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let mut config = Config::default();
        let game = opencode();
        let snapshot = snapshot_for(&game.exe_path);
        let mut auto = vec![game.clone()];
        let mut prompts = 0;
        let plan = screen_auto_games(
            &config,
            &mut auto,
            ctx!(&snapshot, &BTreeMap::new(), &[], &HashSet::new()),
            |_| {
                prompts += 1;
                DialogAnswer::No
            },
        );
        assert_eq!(prompts, 1);
        assert_eq!(plan.excluded.len(), 1);
        assert_eq!(plan.allowed.len(), 0);
        assert!(auto.is_empty(), "No removes the candidate before the tick");
        config.set_app_ignored(
            AppRule::new(&game.name, &game.exe_path, &install_dir(&game.exe_path)),
            true,
        );
        assert_eq!(config.active_ignored_apps().len(), 1);
        let config_path = root.join("config.json");
        config.save(&config_path).expect("save config");
        let reloaded = Config::load(&config_path);
        assert_eq!(reloaded.active_ignored_apps().len(), 1);
        assert_eq!(
            tick_starts(auto, &snapshot),
            0,
            "No does not start a session"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn library_paths_start_without_a_prompt() {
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
                exe_path: path.into(),
                score: 12,
                reasons: vec!["game folder".into()],
                store: if path.contains("Steam") {
                    "Steam".into()
                } else {
                    "Other".into()
                },
            };
            let snapshot = snapshot_for(path);
            let mut auto = vec![game];
            let mut prompts = 0;
            let plan = screen_auto_games(
                &config,
                &mut auto,
                ctx!(&snapshot, &BTreeMap::new(), &[], &HashSet::new()),
                |_| {
                    prompts += 1;
                    DialogAnswer::No
                },
            );
            assert_eq!(prompts, 0, "{path} must not prompt");
            assert!(plan.allowed.is_empty());
            assert!(plan.excluded.is_empty());
            assert_eq!(auto.len(), 1);
            assert_eq!(tick_starts(auto, &snapshot), 1, "{path} starts tracking");
        }

        // A program in the app's games library (games.json) does not prompt.
        let path = r"C:\Apps\Fixture\fixture.exe";
        let game = AutoGame {
            key: "auto:fixture".into(),
            name: "Fixture".into(),
            exe_path: path.into(),
            score: 12,
            reasons: vec![],
            store: "Other".into(),
        };
        let mut manual = BTreeMap::new();
        manual.insert("fixture.exe".into(), "Fixture".into());
        let snapshot = snapshot_for(path);
        let mut auto = vec![game];
        let mut prompts = 0;
        screen_auto_games(
            &Config::default(),
            &mut auto,
            ctx!(&snapshot, &manual, &[], &HashSet::new()),
            |_| {
                prompts += 1;
                DialogAnswer::No
            },
        );
        assert_eq!(prompts, 0, "a library game must not prompt");
        assert_eq!(auto.len(), 1);
    }

    #[test]
    fn excluded_app_does_not_prompt_next_time() {
        let mut config = Config::default();
        let game = opencode();
        config.set_app_ignored(
            AppRule::new(&game.name, &game.exe_path, &install_dir(&game.exe_path)),
            true,
        );
        let snapshot = snapshot_for(&game.exe_path);
        let mut auto = vec![game];
        let mut prompts = 0;
        let plan = screen_auto_games(
            &config,
            &mut auto,
            ctx!(&snapshot, &BTreeMap::new(), &[], &HashSet::new()),
            |_| {
                prompts += 1;
                DialogAnswer::Yes
            },
        );
        assert_eq!(prompts, 0, "an excluded app must not prompt");
        assert!(plan.allowed.is_empty());
        assert!(plan.excluded.is_empty());
        assert!(auto.is_empty(), "an excluded app is not tracked");
    }

    #[test]
    fn failed_dialog_does_not_track_or_ask_again_in_this_run() {
        let config = Config::default();
        let game = opencode();
        let snapshot = snapshot_for(&game.exe_path);
        let mut auto = vec![game.clone()];
        let plan = screen_auto_games(
            &config,
            &mut auto,
            ctx!(&snapshot, &BTreeMap::new(), &[], &HashSet::new()),
            |_| DialogAnswer::Failed("access denied".into()),
        );
        assert!(auto.is_empty(), "a failed dialog must not track");
        assert_eq!(plan.failed.len(), 1);
        assert!(plan.failed[0].1.contains("access denied"));
        let mut failed_keys = HashSet::new();
        failed_keys.insert(game.key.clone());
        let mut auto_again = vec![game];
        let mut prompts = 0;
        screen_auto_games(
            &config,
            &mut auto_again,
            ctx!(&snapshot, &BTreeMap::new(), &[], &failed_keys),
            |_| {
                prompts += 1;
                DialogAnswer::Yes
            },
        );
        assert_eq!(prompts, 0);
        assert!(auto_again.is_empty());
    }

    #[test]
    fn pending_prompt_does_not_block_and_known_games_keep_tracking() {
        let config = Config::default();
        let game = opencode();
        let snapshot = snapshot_for(&game.exe_path);
        let mut auto = vec![game.clone()];
        let plan = screen_auto_games(
            &config,
            &mut auto,
            ctx!(&snapshot, &BTreeMap::new(), &[], &HashSet::new()),
            |_| DialogAnswer::Pending,
        );
        assert_eq!(plan.pending.len(), 1);
        assert!(plan.allowed.is_empty());
        assert!(plan.excluded.is_empty());
        assert!(auto.is_empty(), "a pending app is not tracked yet");

        // A known game passes the same screening tick while a prompt is open.
        let known = AutoGame {
            key: "auto:known".into(),
            name: "Known".into(),
            exe_path: r"C:\Apps\Known\Known.exe".into(),
            score: 12,
            reasons: vec![],
            store: "Steam".into(),
        };
        let known_snapshot = snapshot_for(&known.exe_path);
        let mut autos = vec![known];
        let plan = screen_auto_games(
            &config,
            &mut autos,
            ctx!(&known_snapshot, &BTreeMap::new(), &[], &HashSet::new()),
            |_| DialogAnswer::Pending,
        );
        assert!(plan.pending.is_empty());
        assert_eq!(autos.len(), 1);
        assert_eq!(
            tick_starts(autos, &known_snapshot),
            1,
            "a known game starts while a prompt is open"
        );
    }

    #[test]
    fn unknown_app_prompt_returns_at_once_and_delivers_the_answer_later() {
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let mut prompts = UnknownAppPrompts::new();
        let game = opencode();
        let started = std::time::Instant::now();
        let answer = prompts.ask_with(&game, move |_| {
            let _ = release_rx.recv();
            DialogAnswer::No
        });
        assert_eq!(answer, DialogAnswer::Pending);
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        assert!(prompts.is_pending());

        // A second unknown app waits behind the open question.
        let mut other = opencode();
        other.key = "auto:other".into();
        other.name = "Other".into();
        other.exe_path = r"C:\Apps\Other\Other.exe".into();
        assert_eq!(
            prompts.ask_with(&other, |_| DialogAnswer::Yes),
            DialogAnswer::Pending
        );
        assert!(
            prompts.poll().is_empty(),
            "no answer while the dialog is open"
        );

        drop(release_tx);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let done = loop {
            let done = prompts.poll();
            if !done.is_empty() {
                break done;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "dialog answer never arrived"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].0.key, game.key);
        assert!(matches!(done[0].1, DialogAnswer::No));
        assert!(!prompts.is_pending());
    }
}
