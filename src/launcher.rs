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

/// Run a planned action. Spawned games are detached from Game Hours so closing
/// the launcher or the tracker never closes the game.
pub fn run(action: &LaunchAction) -> Result<(), String> {
    match action {
        LaunchAction::Exe { program, args, dir } => {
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
                .spawn()
                .map(|_| ())
                .map_err(|err| format!("Could not launch {}: {err}", program.display()))
        }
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
}
