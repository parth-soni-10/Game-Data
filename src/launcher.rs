//! Launching installed games and choosing a real launch target.
//!
//! Only a real installed executable from the Library scan or a real Steam app
//! id is used. If neither exists, the launcher returns an honest error and
//! never runs a guessed command.

use std::path::{Path, PathBuf};

use crate::scan::ScannedGame;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchAction {
    Exe {
        program: PathBuf,
        args: Vec<String>,
        dir: Option<PathBuf>,
    },
    Uri(String),
}

/// Pick what to launch for one scanned game. Missing files are an error, not
/// a fallback to a same-named process somewhere else.
pub fn plan_launch(game: &ScannedGame) -> Result<LaunchAction, String> {
    let name = game.name.trim();
    if name.is_empty() {
        return Err("This game has no name.".into());
    }
    let exe = game.exe_path.trim();
    if !exe.is_empty() {
        let program = PathBuf::from(exe);
        if program.is_file() {
            let dir = {
                let raw = game.install_dir.trim();
                let candidate = if raw.is_empty() {
                    program.parent().map(Path::to_path_buf)
                } else {
                    Some(PathBuf::from(raw))
                };
                candidate.filter(|path| path.is_dir())
            };
            return Ok(LaunchAction::Exe {
                program,
                args: Vec::new(),
                dir,
            });
        }
        return Err(format!(
            "The game executable is no longer at {exe}. Rescan the Library."
        ));
    }
    if let Some(appid) = game
        .appid
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.chars().all(|ch| ch.is_ascii_digit()))
    {
        return Ok(LaunchAction::Uri(format!("steam://rungameid/{appid}")));
    }
    Err("No executable or Steam app id was found for this game. Rescan the Library first.".into())
}

/// Build the detached command for one executable. Kept separate from `run`
/// so a test can inspect the program, arguments and working folder without
/// starting a process.
fn build_command(program: &Path, args: &[String], dir: Option<&Path>) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command.args(args);
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    command
}

/// Run a planned action. Spawned games are detached from Game Hours so closing
/// the launcher or the tracker never closes the game.
pub fn run(action: &LaunchAction) -> Result<(), String> {
    match action {
        LaunchAction::Exe { program, args, dir } => build_command(program, args, dir.as_deref())
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("Could not launch {}: {err}", program.display())),
        LaunchAction::Uri(uri) => open::that(uri)
            .map(|_| ())
            .map_err(|err| format!("Could not open {uri}: {err}")),
    }
}

/// Plan and launch through an injected runner, so tests can prove what would
/// be executed without starting a real process.
pub fn launch_with<F>(game: &ScannedGame, runner: F) -> Result<String, String>
where
    F: FnOnce(&LaunchAction) -> Result<(), String>,
{
    let action = plan_launch(game)?;
    runner(&action)?;
    Ok(format!("Launching {}.", game.name.trim()))
}

/// Plan and launch for real.
pub fn launch(game: &ScannedGame) -> Result<String, String> {
    launch_with(game, run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::ScanKind;

    fn scanned(name: &str, exe: &str, dir: &str, appid: Option<&str>) -> ScannedGame {
        ScannedGame {
            name: name.into(),
            store: if appid.is_some() {
                "Steam".into()
            } else {
                "Folder".into()
            },
            source: "test",
            install_dir: dir.into(),
            exe_path: exe.into(),
            appid: appid.map(str::to_string),
            kind: ScanKind::Steam,
            running: false,
        }
    }

    #[test]
    fn a_real_installed_executable_becomes_the_launch_action() {
        let dir = std::env::temp_dir().join(format!("gh-launch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("game.exe");
        std::fs::write(&exe, b"stub").unwrap();
        let game = scanned(
            "Test Game",
            &exe.to_string_lossy(),
            &dir.to_string_lossy(),
            None,
        );
        let mut seen = None;
        let message = launch_with(&game, |action| {
            seen = Some(action.clone());
            Ok(())
        })
        .expect("planned");
        assert_eq!(message, "Launching Test Game.");
        match seen.expect("runner called") {
            LaunchAction::Exe {
                program,
                args,
                dir: work,
            } => {
                assert_eq!(program, exe);
                assert!(args.is_empty());
                assert_eq!(work.as_deref(), Some(dir.as_path()));
            }
            other => panic!("unexpected action: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn steam_app_id_is_used_only_when_no_executable_is_present() {
        let game = scanned("Portal 2", "", "", Some("620"));
        let action = plan_launch(&game).expect("steam uri");
        assert_eq!(action, LaunchAction::Uri("steam://rungameid/620".into()));
    }

    #[test]
    fn missing_executable_and_missing_app_id_are_honest_errors() {
        let missing = scanned(
            "Removed Game",
            r"C:\Definitely\Not\Here\game.exe",
            r"C:\Definitely\Not\Here",
            Some("999"),
        );
        let err = plan_launch(&missing).expect_err("missing exe must not fall back to uri");
        assert!(err.contains("no longer at"), "{err}");
        let nothing = scanned("Mystery", "", "relative/folder", None);
        let err = plan_launch(&nothing).expect_err("no target");
        assert!(err.contains("No executable or Steam app id"), "{err}");
        // The runner is never called for an error plan.
        let called = std::cell::Cell::new(false);
        assert!(launch_with(&nothing, |_| {
            called.set(true);
            Ok(())
        })
        .is_err());
        assert!(!called.get());
    }

    #[test]
    fn a_directory_is_not_accepted_as_the_executable() {
        let dir = std::env::temp_dir().join(format!("gh-launch-dir-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("game.exe")).unwrap();
        let game = scanned(
            "Folder Game",
            &dir.join("game.exe").to_string_lossy(),
            &dir.to_string_lossy(),
            Some("999"),
        );
        let err = plan_launch(&game).expect_err("a folder is not an executable");
        assert!(err.contains("no longer at"), "{err}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_path_with_spaces_and_non_ascii_characters_keeps_the_real_program_and_folder() {
        let root = std::env::temp_dir().join(format!("gh-launch-unicode-{}", uuid::Uuid::new_v4()));
        let dir = root.join("Café Games").join("Játék Quest");
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Játék.exe");
        std::fs::write(&exe, b"stub").unwrap();
        let game = scanned(
            "Játék Quest",
            &exe.to_string_lossy(),
            &dir.to_string_lossy(),
            None,
        );
        let action = plan_launch(&game).expect("unicode path plan");
        match &action {
            LaunchAction::Exe {
                program,
                args,
                dir: work,
            } => {
                assert_eq!(program, &exe);
                assert!(args.is_empty());
                assert_eq!(work.as_deref(), Some(dir.as_path()));
            }
            other => panic!("unexpected action: {other:?}"),
        }
        let command = match &action {
            LaunchAction::Exe { program, args, dir } => {
                build_command(program, args, dir.as_deref())
            }
            other => panic!("unexpected action: {other:?}"),
        };
        assert_eq!(command.get_program(), exe.as_os_str());
        assert_eq!(
            command.get_args().count(),
            0,
            "the launcher adds no arguments"
        );
        assert_eq!(command.get_current_dir(), Some(dir.as_path()));
        let message = launch_with(&game, |_| Ok(())).expect("launch message");
        assert_eq!(message, "Launching Játék Quest.");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_missing_working_folder_is_omitted_and_an_empty_folder_uses_the_exe_parent() {
        let dir = std::env::temp_dir().join(format!("gh-launch-workdir-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("game.exe");
        std::fs::write(&exe, b"stub").unwrap();
        let dead = dir.join("gone");
        let game_with_dead = scanned(
            "Dead Folder",
            &exe.to_string_lossy(),
            &dead.to_string_lossy(),
            None,
        );
        let action = plan_launch(&game_with_dead).expect("dead folder plan");
        match &action {
            LaunchAction::Exe {
                program,
                args,
                dir: work,
            } => {
                assert_eq!(program, &exe);
                assert!(args.is_empty(), "empty argument list stays valid");
                assert!(work.is_none(), "a missing working folder is not passed");
                let command = build_command(program, args, work.as_deref());
                assert_eq!(command.get_args().count(), 0);
                assert_eq!(command.get_current_dir(), None);
            }
            other => panic!("unexpected action: {other:?}"),
        }
        let game_with_blank = scanned("Blank Folder", &exe.to_string_lossy(), "  ", None);
        let action = plan_launch(&game_with_blank).expect("blank folder plan");
        match action {
            LaunchAction::Exe {
                program,
                args,
                dir: work,
            } => {
                assert_eq!(program, exe);
                assert!(args.is_empty());
                assert_eq!(work.as_deref(), Some(dir.as_path()));
            }
            other => panic!("unexpected action: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_launch_returns_the_error_and_never_claims_success() {
        let dir = std::env::temp_dir().join(format!("gh-launch-fail-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("game.exe");
        std::fs::write(&exe, b"stub").unwrap();
        let game = scanned(
            "Test Game",
            &exe.to_string_lossy(),
            &dir.to_string_lossy(),
            None,
        );
        let calls = std::cell::Cell::new(0);
        let err = launch_with(&game, |_| {
            calls.set(calls.get() + 1);
            Err("simulated launch failure".into())
        })
        .expect_err("runner error must be returned");
        assert_eq!(err, "simulated launch failure");
        assert_eq!(calls.get(), 1);

        // A missing program makes `spawn` fail without starting any process.
        let missing = dir.join("missing-game.exe");
        let err = run(&LaunchAction::Exe {
            program: missing.clone(),
            args: Vec::new(),
            dir: Some(dir.clone()),
        })
        .expect_err("spawn must fail for a missing program");
        assert!(err.starts_with("Could not launch "), "{err}");
        assert!(
            err.contains(&missing.to_string_lossy().to_string()),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_steam_app_id_uses_the_injected_runner_without_opening_a_link() {
        let game = scanned("Portal 2", "", "", Some(" 620 "));
        let mut seen = None;
        let message = launch_with(&game, |action| {
            seen = Some(action.clone());
            Ok(())
        })
        .expect("steam plan");
        assert_eq!(message, "Launching Portal 2.");
        assert_eq!(
            seen,
            Some(LaunchAction::Uri("steam://rungameid/620".into()))
        );
        let bad = scanned("Bad App Id", "", "", Some("620abc"));
        let err = plan_launch(&bad).expect_err("non-numeric app id is rejected");
        assert!(err.contains("No executable or Steam app id"), "{err}");
    }

    #[test]
    fn a_game_already_running_still_plans_one_action_without_blocking() {
        let dir = std::env::temp_dir().join(format!("gh-launch-running-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("game.exe");
        std::fs::write(&exe, b"stub").unwrap();
        let idle = scanned(
            "Running Game",
            &exe.to_string_lossy(),
            &dir.to_string_lossy(),
            None,
        );
        let mut running = idle.clone();
        running.running = true;
        assert_eq!(
            plan_launch(&running).expect("running plan"),
            plan_launch(&idle).expect("idle plan")
        );
        let calls = std::cell::Cell::new(0);
        let message = launch_with(&running, |_| {
            calls.set(calls.get() + 1);
            Ok(())
        })
        .expect("running launch");
        assert_eq!(calls.get(), 1);
        assert_eq!(message, "Launching Running Game.");
        let mut running_steam = scanned("Portal 2", "", "", Some("620"));
        running_steam.running = true;
        assert_eq!(
            plan_launch(&running_steam).expect("running steam plan"),
            LaunchAction::Uri("steam://rungameid/620".into())
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
