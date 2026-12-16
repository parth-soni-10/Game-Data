use super::*;

use crate::scan::{ScanKind, ScannedGame};

fn test_shared(root: std::path::PathBuf) -> Arc<Shared> {
    std::fs::create_dir_all(&root).expect("temp dir");
    Shared::new(
        AppPaths { root: root.clone() },
        Config::default(),
        GameList::load(root.join("games.json")),
        SessionStore::load(root.join("sessions.json")),
    )
}

fn scanned(kind: ScanKind, appid: Option<&str>) -> ScannedGame {
    ScannedGame {
        name: "Test Game".into(),
        store: "Steam".into(),
        source: "Steam",
        install_dir: r"C:\Games\Test Game".into(),
        exe_path: r"C:\Games\Test Game\test.exe".into(),
        appid: appid.map(str::to_string),
        kind,
        running: false,
    }
}

#[test]
fn a_chosen_game_folder_goes_into_game_folders() {
    let root = std::env::temp_dir().join(format!("gh-folder-add-{}", uuid::Uuid::new_v4()));
    let folder = root.join("Picked Game");
    std::fs::create_dir_all(&folder).expect("game folder");
    std::fs::write(folder.join("pickedgame.exe"), vec![0u8; 10]).expect("exe");
    std::fs::write(folder.join("steam_appid.txt"), "900001").expect("appid");
    let shared = test_shared(root.clone());

    let added = shared
        .add_game_folder(&folder.to_string_lossy())
        .expect("game folder");
    assert_eq!(added.name.as_deref(), Some("Picked Game"));
    assert!(shared
        .config()
        .game_folders
        .iter()
        .any(|path| path == &folder.to_string_lossy()));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_missing_game_folder_is_refused() {
    let root = std::env::temp_dir().join(format!("gh-folder-miss-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let missing = root.join("missing folder");

    let error = shared
        .add_game_folder(&missing.to_string_lossy())
        .expect_err("missing folder must fail");
    assert!(error.contains("does not exist"), "{error}");
    assert!(shared.config().game_folders.is_empty());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_folder_with_an_exe_but_no_game_record_is_added_with_the_name_note() {
    let root = std::env::temp_dir().join(format!("gh-folder-name-{}", uuid::Uuid::new_v4()));
    let folder = root.join("VLC");
    std::fs::create_dir_all(&folder).expect("empty folder");
    std::fs::write(folder.join("somegame.exe"), vec![0u8; 10]).expect("exe");
    std::fs::write(folder.join("readme.txt"), "no game record here").expect("readme");
    let shared = test_shared(root.clone());

    let added = shared
        .add_game_folder(&folder.to_string_lossy())
        .expect("folder-name fallback");
    assert!(added.name.is_none());
    assert_eq!(added.message(), NO_GAME_RECORD_NOTE);
    assert!(shared
        .config()
        .game_folders
        .iter()
        .any(|path| path == &folder.to_string_lossy()));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_typed_folder_path_is_trimmed_and_normalised() {
    let root = std::env::temp_dir().join(format!("gh-folder-trim-{}", uuid::Uuid::new_v4()));
    let folder = root.join("Trimmed Game");
    std::fs::create_dir_all(&folder).expect("game folder");
    std::fs::write(folder.join("somegame.exe"), vec![0u8; 10]).expect("exe");
    let shared = test_shared(root.clone());

    let typed = format!(
        "  \"{}{}\"  ",
        folder.to_string_lossy(),
        std::path::MAIN_SEPARATOR
    );
    let added = shared.add_game_folder(&typed).expect("game folder");
    assert_eq!(added.path, folder.to_string_lossy().to_string());
    assert!(shared
        .config()
        .game_folders
        .iter()
        .any(|path| path == &added.path));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_folder_without_an_exe_is_refused() {
    let root = std::env::temp_dir().join(format!("gh-folder-noexe-{}", uuid::Uuid::new_v4()));
    let folder = root.join("Empty Game");
    std::fs::create_dir_all(folder.join("data")).expect("game folder");
    std::fs::write(folder.join("data").join("level.pak"), b"data").expect("file");
    let shared = test_shared(root.clone());

    let error = shared
        .add_game_folder(&folder.to_string_lossy())
        .expect_err("a folder without an exe must fail");
    assert!(error.contains(".exe"), "{error}");
    assert!(shared.config().game_folders.is_empty());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_failed_config_save_is_reported_and_keeps_the_last_good_value() {
    let _ = take_save_error();
    let dir = std::env::temp_dir().join(format!("gh-save-error-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    // A folder in place of the file makes the write fail on every OS.
    let path = dir.join("config.json");
    std::fs::create_dir(&path).expect("blocking folder");
    let slot = Mutex::new(Config {
        theme_mode: "dark".into(),
        ..Config::default()
    });
    let next = Config {
        theme_mode: "light".into(),
        ..Config::default()
    };
    assert!(
        !commit_config(&slot, &path, next),
        "a save that failed must not count as saved"
    );
    assert_eq!(slot.lock().expect("config").theme_mode, "dark");
    let message = take_save_error().expect("a failed save must be shown in the window");
    assert!(message.contains("config.json"), "{message}");
    assert!(message.contains("was not saved"), "{message}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn toggles_steam_and_folder_tracking() {
    let root = std::env::temp_dir().join(format!("gh-shared-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());

    let steam = scanned(ScanKind::Steam, Some("730"));
    shared.set_game_tracking(&steam, false);
    assert!(shared.config().steam_ignored.contains(&"730".to_string()));
    shared.set_game_tracking(&steam, true);
    assert!(!shared.config().steam_ignored.contains(&"730".to_string()));

    let folder = scanned(ScanKind::Folder, None);
    shared.set_game_tracking(&folder, true);
    assert!(shared
        .config()
        .game_folders
        .iter()
        .any(|path| path == r"C:\Games\Test Game"));
    shared.set_game_tracking(&folder, false);
    assert!(shared.config().game_folders.is_empty());
    assert!(shared
        .config()
        .steam_ignored
        .iter()
        .any(|item| item == "dir:Test Game"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn steam_detection_toggle_marks_the_steam_cache_for_refresh() {
    let root = std::env::temp_dir().join(format!("gh-steam-toggle-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let ordering = std::sync::atomic::Ordering::SeqCst;
    shared.steam_dirty.store(false, ordering);
    shared.set_detect_steam(false);
    assert!(!shared.config().enabled(crate::config::Setting::DetectSteam));
    assert!(shared.steam_dirty.load(ordering));
    shared.steam_dirty.store(false, ordering);
    shared.set_detect_steam(true);
    assert!(shared.config().enabled(crate::config::Setting::DetectSteam));
    assert!(shared.steam_dirty.load(ordering));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn first_run_makes_one_key_shows_it_once_and_keeps_it_local() {
    let root = std::env::temp_dir().join(format!("gh-key-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    assert!(shared.upload.has_new_key());
    let key = shared.upload.take_new_key().expect("key on first run");
    assert!(!shared.upload.has_new_key());
    assert!(shared.upload.take_new_key().is_none());
    assert!(!shared.paths.root.join("config.json").exists());
    let first = std::fs::read_to_string(root.join("identity.json")).expect("identity file");
    assert!(first.contains(&key));

    let again = test_shared(root.clone());
    assert!(!again.upload.has_new_key());
    assert!(again.upload.take_new_key().is_none());
    let second = std::fs::read_to_string(root.join("identity.json")).expect("identity file");
    assert_eq!(first, second, "the key must not change on later runs");
    let _ = std::fs::remove_dir_all(root);
}
