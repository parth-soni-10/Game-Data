use super::updates::AutoUpdateDecision;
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
fn failed_tracker_thread_start_shows_an_error_and_does_not_panic() {
    let _guard = SAVE_ERROR_TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    let _ = take_save_error();
    let root = std::env::temp_dir().join(format!("gh-tracker-fail-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let result = shared.start_tracker_with(|_job| Err(std::io::Error::other("no threads")));
    assert!(
        result.is_none(),
        "a failed tracker must not return a handle"
    );
    let message = take_save_error().expect("the person must be told the tracker did not start");
    assert!(
        message.to_lowercase().contains("tracker could not start"),
        "{message}"
    );
    assert!(message.contains("no threads"), "{message}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn web_dashboard_url_uses_the_same_login_link_as_the_qr_code() {
    let root = std::env::temp_dir().join(format!("gh-dashboard-url-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let key = shared.upload.key().to_string();
    assert_eq!(shared.web_dashboard_url(), Some(crate::qr::login_url(&key)));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn undo_after_delete_restores_review_fields_and_keeps_one_row() {
    let root = std::env::temp_dir().join(format!("gh-undo-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let mut extra = serde_json::Map::new();
    extra.insert("store".into(), serde_json::json!("Steam"));
    extra.insert("appid".into(), serde_json::json!("1145350"));
    extra.insert(
        "exePath".into(),
        serde_json::json!(r"D:\Steam\Hades II.exe"),
    );
    extra.insert("updated".into(), serde_json::json!(10));
    extra.insert("rating".into(), serde_json::json!(5));
    extra.insert("finished".into(), serde_json::json!(true));
    shared.sessions.add_session(Session {
        id: "undo-shared".into(),
        game: "Hades II".into(),
        start: "2026-12-15T10:00:00Z".into(),
        end: "2026-12-15T11:00:00Z".into(),
        duration: 3600,
        deleted: false,
        extra,
    });
    let visible = |shared: &Shared| {
        shared
            .included_sessions()
            .into_iter()
            .filter(|record| !record.deleted)
            .count()
    };
    assert_eq!(visible(&shared), 1);
    assert!(shared.delete_session("undo-shared"));
    let deleted = shared.take_deleted_session().expect("undo toast data");
    assert_eq!(deleted.id, "undo-shared");
    assert_eq!(deleted.game, "Hades II");
    assert!(deleted.deleted);
    assert_eq!(visible(&shared), 0, "deleted row is hidden");

    assert!(shared.undo_delete_session("undo-shared"));
    assert!(
        shared.take_deleted_session().is_none(),
        "the toast is cleared"
    );
    let records = shared.sessions.records();
    assert_eq!(records.len(), 1, "undo must not create a second row");
    let restored = &records[0];
    assert!(!restored.deleted);
    assert_eq!(restored.id, "undo-shared");
    assert_eq!(restored.extra.get("rating"), Some(&serde_json::json!(5)));
    assert_eq!(
        restored.extra.get("finished"),
        Some(&serde_json::json!(true))
    );
    assert_eq!(
        restored.extra.get("appid"),
        Some(&serde_json::json!("1145350"))
    );
    let deleted_updated = deleted
        .extra
        .get("updated")
        .and_then(serde_json::Value::as_i64)
        .expect("deleted updated");
    let restored_updated = restored
        .extra
        .get("updated")
        .and_then(serde_json::Value::as_i64)
        .expect("restored updated");
    assert!(restored_updated > deleted_updated);
    assert_eq!(visible(&shared), 1);
    assert!(!shared.undo_delete_session("missing"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn today_playtime_counts_only_the_local_day() {
    let root = std::env::temp_dir().join(format!("gh-today-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 18).expect("date");
    let start =
        crate::timeutil::local_midnight(today).expect("midnight") + chrono::Duration::hours(10);
    let end = start + chrono::Duration::minutes(30);
    let yesterday = start - chrono::Duration::days(1);
    shared.sessions.add_session(Session {
        id: "today1".into(),
        game: "Hades II".into(),
        start: format_iso(start),
        end: format_iso(end),
        duration: 1800,
        deleted: false,
        extra: serde_json::Map::new(),
    });
    shared.sessions.add_session(Session {
        id: "yesterday1".into(),
        game: "Hollow Knight".into(),
        start: format_iso(yesterday),
        end: format_iso(yesterday + chrono::Duration::hours(2)),
        duration: 7200,
        deleted: false,
        extra: serde_json::Map::new(),
    });
    assert_eq!(shared.today_playtime_seconds(today), 1800);
    assert_eq!(
        shared.today_playtime_seconds(today - chrono::Duration::days(1)),
        7200
    );
    assert_eq!(
        shared.today_playtime_seconds(today + chrono::Duration::days(2)),
        0
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn failed_scan_thread_clears_scanning_and_shows_the_error() {
    let root = std::env::temp_dir().join(format!("gh-scan-fail-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    shared.start_scan_with(|_job| Err(std::io::Error::other("no threads")));
    let state = shared.scan_snapshot();
    assert!(!state.scanning, "a failed scan must not stay scanning");
    assert!(
        state.status.to_lowercase().contains("could not start"),
        "{}",
        state.status
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn rename_game_everywhere_validates_and_marks_changed_sessions_for_sync() {
    let root = std::env::temp_dir().join(format!("gh-rename-shared-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let make = |id: &str, game: &str| crate::store::Session {
        id: id.into(),
        game: game.into(),
        start: "2026-01-01T00:00:00Z".into(),
        end: "2026-01-01T01:00:00Z".into(),
        duration: 3600,
        deleted: false,
        extra: {
            let mut extra = serde_json::Map::new();
            extra.insert("updated".into(), serde_json::json!(10));
            extra
        },
    };
    shared.sessions.add_session(make("a", "Hades II"));
    shared.sessions.add_session(make("b", "hades ii"));
    shared.sessions.add_session(make("c", "Celeste"));

    assert!(shared.rename_game_everywhere("  ", "Hades", false).is_err());
    assert!(shared
        .rename_game_everywhere("Hades II", "  ", false)
        .is_err());
    assert!(shared
        .rename_game_everywhere("Hades II", "Hades II", false)
        .is_err());
    assert_eq!(
        shared
            .rename_game_everywhere("Missing", "Hades", false)
            .expect("no match is not an error"),
        0
    );

    let revision = shared.revision();
    let changed = shared
        .rename_game_everywhere("hades ii", "Hades II: Reborn", true)
        .expect("rename works");
    assert_eq!(changed, 2);
    assert_eq!(
        shared.revision(),
        revision + 1,
        "sync change count rises once"
    );
    let records = shared.sessions.records();
    for id in ["a", "b"] {
        let record = records.iter().find(|r| r.id == id).expect(id);
        assert_eq!(record.game, "Hades II: Reborn");
        assert!(
            record.extra.get("updated").and_then(|v| v.as_i64()) > Some(10),
            "changed row gets a newer updated time"
        );
    }
    assert_eq!(
        records.iter().find(|r| r.id == "c").expect("c").game,
        "Celeste"
    );
    shared.shutdown(Duration::from_millis(20));
    drop(shared);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn rename_library_game_saves_the_name_renames_sessions_and_clears_suggestions() {
    let root = std::env::temp_dir().join(format!("gh-rename-library-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    std::fs::create_dir_all(root.join("covers")).expect("covers dir");
    std::fs::write(
        crate::covers::name_cache_path(&root, "Euro Truck Simulator 2"),
        b"cover",
    )
    .expect("seed stripped cover");
    let game = crate::scan::ScannedGame {
        name: "Euro Truck Simulator 2 Latest".into(),
        store: "Steam".into(),
        source: "Disk folder",
        install_dir: r"C:\Games\Euro Truck Simulator 2".into(),
        exe_path: r"C:\Games\Euro Truck Simulator 2\bin\eurotrucks2.exe".into(),
        appid: None,
        kind: crate::scan::ScanKind::Folder,
        running: false,
    };
    if let Ok(mut state) = shared.scan.lock() {
        state.results.push(game.clone());
    }
    shared.sessions.add_session(crate::store::Session {
        id: "ets2".into(),
        game: game.name.clone(),
        start: "2026-01-01T00:00:00Z".into(),
        end: "2026-01-01T01:00:00Z".into(),
        duration: 3600,
        deleted: false,
        extra: serde_json::Map::new(),
    });
    if let Ok(mut map) = shared.cover_suggestions.lock() {
        map.insert(
            "euro truck simulator 2".into(),
            ("Euro Truck Simulator 2".into(), "227300".into()),
        );
    }
    assert_eq!(
        shared.cover_suggestion(&game.name),
        Some(("Euro Truck Simulator 2".into(), "227300".into()))
    );
    assert!(shared.rename_library_game(&game, "  ").is_err());
    assert!(shared
        .rename_library_game(&game, "Euro Truck Simulator 2 Latest")
        .is_err());

    let changed = shared
        .rename_library_game(&game, "Euro Truck Simulator 2")
        .expect("rename works");
    assert_eq!(changed, 1);
    assert_eq!(shared.cover_suggestion(&game.name), None);
    assert_eq!(
        shared.config().renamed_title(&game.name).as_deref(),
        Some("Euro Truck Simulator 2")
    );
    let loaded = crate::config::Config::load(&shared.paths.config_file());
    assert_eq!(loaded.display_title(&game.name), "Euro Truck Simulator 2");
    let results = shared.scan_snapshot().results;
    assert_eq!(results[0].name, "Euro Truck Simulator 2");
    assert_eq!(shared.sessions.records()[0].game, "Euro Truck Simulator 2");

    // A second edit follows the chain to the newest name.
    std::fs::write(crate::covers::name_cache_path(&root, "ETS2"), b"cover").expect("seed");
    let renamed_game = results[0].clone();
    assert_eq!(
        shared
            .rename_library_game(&renamed_game, "ETS2")
            .expect("second rename works"),
        1
    );
    assert_eq!(shared.config().display_title(&game.name), "ETS2");
    assert_eq!(shared.sessions.records()[0].game, "ETS2");
    shared.shutdown(Duration::from_millis(20));
    drop(shared);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn manual_session_saves_reloads_and_recovers_with_last_known_end() {
    use crate::timeutil::parse_iso;

    let root = std::env::temp_dir().join(format!("gh-manual-recover-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    shared
        .start_manual("Hades II")
        .expect("start manual session");
    let path = root.join("active_manual.json");
    let first: ManualSession =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("saved manual file"))
            .expect("manual json");
    assert_eq!(first.game, "Hades II");
    assert!(!first.id.is_empty());
    assert_eq!(first.start, first.last_seen);

    let started = parse_iso(&first.start).expect("start time");
    let last_seen = started + chrono::Duration::minutes(30);
    shared.touch_manual_at(last_seen);
    let touched: ManualSession =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("touched manual file"))
            .expect("manual json");
    assert_eq!(parse_iso(&touched.last_seen), Some(last_seen));

    // A crash leaves the file on disk. The next launch loads it as a
    // recovered session, not as a running session.
    shared.stop.store(true, Ordering::SeqCst);
    drop(shared);
    let restarted = test_shared(root.clone());
    assert!(restarted.manual_active().is_none());
    assert_eq!(restarted.manual_recovered(), Some(touched.clone()));

    let saved = restarted
        .save_recovered_manual()
        .expect("save recovered session");
    assert_eq!(saved.id, touched.id);
    assert_eq!(saved.game, "Hades II");
    assert_eq!(parse_iso(&saved.end), Some(last_seen));
    assert_eq!(saved.duration, 30 * 60);
    assert_eq!(saved.extra.get("manual"), Some(&serde_json::json!(true)));
    assert_eq!(saved.extra.get("store"), Some(&serde_json::json!("Manual")));
    assert!(!path.exists(), "the recovery file is removed after save");
    assert!(restarted.manual_recovered().is_none());
    assert!(restarted
        .sessions
        .records()
        .iter()
        .any(|record| record.id == touched.id));
    restarted.shutdown(Duration::from_millis(20));
    drop(restarted);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn manual_recovery_loads_from_disk_and_can_be_discarded() {
    use crate::timeutil::parse_iso;

    let root = std::env::temp_dir().join(format!("gh-manual-discard-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).expect("temp dir");
    let start = parse_iso("2026-12-19T09:00:00Z").expect("start");
    let last_seen = parse_iso("2026-12-19T09:42:00Z").expect("last seen");
    let manual = ManualSession {
        id: "recover-discard".into(),
        game: "Celeste".into(),
        start: format_iso(start),
        last_seen: format_iso(last_seen),
    };
    let path = root.join("active_manual.json");
    std::fs::write(&path, serde_json::to_string_pretty(&manual).unwrap()).expect("manual file");

    let shared = test_shared(root.clone());
    assert_eq!(shared.manual_recovered(), Some(manual));
    assert!(shared.discard_recovered_manual());
    assert!(shared.manual_recovered().is_none());
    assert!(!path.exists(), "the recovery file is removed after discard");
    assert!(shared.sessions.records().is_empty(), "nothing is saved");
    assert!(
        !shared.discard_recovered_manual(),
        "a second discard is a no-op"
    );
    assert!(
        shared.start_manual("Hades II").is_ok(),
        "start works after discard"
    );
    shared.shutdown(Duration::from_millis(20));
    drop(shared);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn stopping_manual_session_uses_real_end_time_and_removes_active_file() {
    use crate::timeutil::parse_iso;

    let root = std::env::temp_dir().join(format!("gh-manual-stop-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    shared
        .start_manual("Hades II")
        .expect("start manual session");
    let path = root.join("active_manual.json");
    assert!(path.exists());
    let saved = shared.stop_manual().expect("stop saves session");
    assert!(!path.exists(), "the active file is removed on Stop");
    let start = parse_iso(&saved.start).expect("start");
    let end = parse_iso(&saved.end).expect("end");
    assert!(end >= start);
    assert_eq!(saved.duration, (end - start).num_seconds());
    assert!(shared.manual_active().is_none());
    assert_eq!(shared.manual_recovered(), None);
    assert!(shared
        .sessions
        .records()
        .iter()
        .any(|record| record.id == saved.id));
    shared.shutdown(Duration::from_millis(20));
    drop(shared);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn stopping_manual_session_clears_its_live_snapshot_immediately() {
    let root = std::env::temp_dir().join(format!("gh-manual-live-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    shared
        .start_manual("Hades II")
        .expect("start manual session");
    // Mirror the tracker thread: the snapshot carries the active manual row.
    {
        let manual = shared.manual_active().expect("active manual");
        let mut snapshot = shared.snapshot.lock().expect("snapshot");
        snapshot.live = vec![LiveSession {
            game: manual.game.clone(),
            start: manual.start.clone(),
        }];
    }
    assert_eq!(shared.snapshot().live.len(), 1);
    let saved = shared.stop_manual().expect("stop saves session");
    assert!(shared.manual_active().is_none());
    assert!(
        shared.snapshot().live.is_empty(),
        "the stopped manual row must not remain as an automatic live session"
    );
    assert_eq!(saved.game, "Hades II");
    shared.shutdown(Duration::from_millis(20));
    drop(shared);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn failed_update_check_thread_shows_the_error() {
    let root = std::env::temp_dir().join(format!("gh-update-fail-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    shared.check_updates_with(|_job| Err(std::io::Error::other("no threads")));
    assert!(shared
        .update_check_failed
        .load(std::sync::atomic::Ordering::SeqCst));
    let status = shared.update_status();
    assert!(
        status.to_lowercase().contains("could not start"),
        "{status}"
    );
    assert!(
        !status.to_lowercase().contains("checking for updates"),
        "{status}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn update_notice_persists_first_seen_and_waits_for_idle_after_three_days() {
    use crate::timeutil::{format_iso, parse_iso};
    use chrono::Duration as ChronoDuration;

    let root = std::env::temp_dir().join(format!("gh-update-notice-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let info = UpdateInfo {
        version: "9.9.9-build.2".into(),
        url: "https://example.test/gamehours-windows-x64.exe".into(),
        sha_url: Some("https://example.test/gamehours-windows-x64.sha256".into()),
        release_url: "https://example.test/releases/tag/v9.9.9-build.2".into(),
    };
    let first = parse_iso("2026-12-18T12:00:00Z").expect("first seen");
    shared.remember_update_available(&info, first);
    let state = shared.update_state();
    assert_eq!(state.version, "9.9.9-build.2");
    assert_eq!(parse_iso(&state.first_seen), Some(first));
    let note = shared.update_auto_note(&info, first);
    assert!(note.contains("installs itself on"), "{note}");
    assert_eq!(
        shared.auto_update_decision_at(first, shared.tracking_idle()),
        AutoUpdateDecision::NotDue
    );
    drop(shared);

    // A new process loads the same first-seen time from disk.
    let restarted = test_shared(root.clone());
    let saved = restarted.update_state();
    assert_eq!(saved.version, "9.9.9-build.2");
    assert_eq!(parse_iso(&saved.first_seen), Some(first));
    // The startup check sees the release again; the original time stays.
    restarted.remember_update_available(&info, first + ChronoDuration::days(1));
    assert_eq!(parse_iso(&restarted.update_state().first_seen), Some(first));
    // The tracker has not scanned yet, so the app is not idle.
    assert!(!restarted.tracking_idle());
    {
        let mut snapshot = restarted.snapshot.lock().expect("snapshot");
        snapshot.tracking_ready = true;
    }
    assert!(restarted.tracking_idle());

    let before_due = first + ChronoDuration::days(3) - ChronoDuration::seconds(1);
    assert_eq!(
        restarted.auto_update_decision_at(before_due, restarted.tracking_idle()),
        AutoUpdateDecision::NotDue,
        "before three days the update must not install even when idle"
    );
    let due = first + ChronoDuration::days(3) + ChronoDuration::seconds(1);

    // An active automatic session blocks the install.
    {
        let mut snapshot = restarted.snapshot.lock().expect("snapshot");
        snapshot.live.push(crate::detector::LiveSession {
            game: "Hades II".into(),
            start: format_iso(first),
        });
    }
    assert!(!restarted.tracking_idle());
    assert_eq!(
        restarted.auto_update_decision_at(due, restarted.tracking_idle()),
        AutoUpdateDecision::Busy
    );

    // A tracked game process running in its grace window also blocks it.
    {
        let mut snapshot = restarted.snapshot.lock().expect("snapshot");
        snapshot.live.clear();
        snapshot.game_running = true;
    }
    assert!(!restarted.tracking_idle());
    assert_eq!(
        restarted.auto_update_decision_at(due, restarted.tracking_idle()),
        AutoUpdateDecision::Busy
    );

    // An active manual session blocks the install too.
    {
        let mut snapshot = restarted.snapshot.lock().expect("snapshot");
        snapshot.game_running = false;
        let mut manual = restarted.manual.lock().expect("manual");
        *manual = Some(ManualSession {
            id: "manual-1".into(),
            game: "Hades II".into(),
            start: format_iso(first),
            last_seen: format_iso(first),
        });
    }
    assert!(!restarted.tracking_idle());
    assert_eq!(
        restarted.auto_update_decision_at(due, restarted.tracking_idle()),
        AutoUpdateDecision::Busy
    );

    // Manual Update now refuses to interrupt a game and never starts a download.
    let err = restarted
        .install_update()
        .expect_err("manual update must refuse while a game is tracked");
    assert!(err.to_lowercase().contains("game"), "{err}");
    assert!(!restarted.update_installing.load(Ordering::SeqCst));

    // Once tracking is idle, the same clock allows the install.
    restarted.manual.lock().expect("manual").take();
    assert!(restarted.tracking_idle());
    assert_eq!(
        restarted.auto_update_decision_at(due, restarted.tracking_idle()),
        AutoUpdateDecision::Install
    );
    assert_eq!(
        restarted.auto_update_decision_at(before_due, restarted.tracking_idle()),
        AutoUpdateDecision::NotDue
    );

    // A different version gets a new first-seen time.
    let newer = UpdateInfo {
        version: "9.9.9-build.3".into(),
        ..info
    };
    restarted.remember_update_available(&newer, due + ChronoDuration::hours(1));
    assert_eq!(
        restarted.auto_update_decision_at(due + ChronoDuration::hours(2), true),
        AutoUpdateDecision::NotDue
    );

    // The restart note is shown once after the new version starts.
    restarted.update_state.lock().expect("state").updated_to = Some("9.9.9-build.3".into());
    let note = restarted.take_update_restart_note().expect("restart note");
    assert_eq!(note, "Game Hours updated to 9.9.9-build.3 and restarted.");
    assert!(restarted.take_update_restart_note().is_none());

    restarted.shutdown(Duration::from_millis(50));
    drop(restarted);
    let _ = std::fs::remove_dir_all(root);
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
    let _guard = SAVE_ERROR_TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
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
fn marking_not_a_game_hides_sessions_survives_restart_and_undo_restores() {
    let root = std::env::temp_dir().join(format!("gh-app-rule-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    // Not on the built-in non-game list: only the app rule hides it.
    let mut chat = Session {
        id: "chat1".into(),
        game: "Some Chat App".into(),
        start: "2026-12-15T10:00:00Z".into(),
        end: "2026-12-15T11:00:00Z".into(),
        duration: 3600,
        deleted: false,
        extra: serde_json::Map::new(),
    };
    chat.extra.insert(
        "exePath".into(),
        serde_json::json!(r"C:\Apps\SomeChat\somechat.exe"),
    );
    shared.sessions.add_session(chat);
    shared.sessions.add_session(Session {
        id: "game1".into(),
        game: "Elden Ring".into(),
        start: "2026-12-15T12:00:00Z".into(),
        end: "2026-12-15T13:00:00Z".into(),
        duration: 3600,
        deleted: false,
        extra: serde_json::Map::new(),
    });
    assert_eq!(shared.included_sessions().len(), 2);

    shared.mark_not_a_game(
        "Some Chat App",
        r"C:\Apps\SomeChat\somechat.exe",
        r"C:\Apps\SomeChat",
    );
    let hidden = shared.included_sessions();
    assert_eq!(hidden.len(), 1);
    assert_eq!(hidden[0].game, "Elden Ring");
    let saved = Config::load(&root.join("config.json"));
    assert_eq!(saved.active_ignored_apps().len(), 1);

    // Restart: the rule comes from config.json and still hides the app.
    let restarted = Shared::new(
        AppPaths { root: root.clone() },
        saved,
        GameList::load(root.join("games.json")),
        SessionStore::load(root.join("sessions.json")),
    );
    assert_eq!(restarted.included_sessions().len(), 1);
    let rule = restarted.config().active_ignored_apps()[0].clone();
    restarted.undo_app_rule(&rule);
    assert_eq!(restarted.included_sessions().len(), 2);
    assert!(Config::load(&root.join("config.json"))
        .active_ignored_apps()
        .is_empty());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn delete_from_library_removes_sessions_for_good_and_marks_the_app_removed() {
    let root = std::env::temp_dir().join(format!("gh-delete-app-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    shared.sessions.add_session(Session {
        id: "drop1".into(),
        game: "Some Chat App".into(),
        start: "2026-12-15T10:00:00Z".into(),
        end: "2026-12-15T11:00:00Z".into(),
        duration: 3600,
        deleted: false,
        extra: serde_json::Map::new(),
    });
    shared.sessions.add_session(Session {
        id: "keep1".into(),
        game: "Hollow Knight".into(),
        start: "2026-12-15T12:00:00Z".into(),
        end: "2026-12-15T13:00:00Z".into(),
        duration: 3600,
        deleted: false,
        extra: serde_json::Map::new(),
    });
    let removed = shared.delete_app(
        "Some Chat App",
        r"C:\Apps\SomeChat\somechat.exe",
        r"C:\Apps\SomeChat",
    );
    assert_eq!(removed, 1);
    let records = shared.sessions.records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].id, "keep1");
    let reloaded = SessionStore::load(root.join("sessions.json"));
    assert_eq!(reloaded.records().len(), 1);
    let saved = Config::load(&root.join("config.json"));
    assert!(saved.is_app_removed(
        "Some Chat App",
        r"D:\Apps\SomeChat\somechat.exe",
        r"D:\Apps\SomeChat"
    ));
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

#[test]
fn successful_key_reset_keeps_the_device_and_saves_the_new_key() {
    use serde::Deserialize;
    use std::io::{Read, Write};

    #[derive(Deserialize)]
    struct SavedIdentity {
        key: String,
        device_id: String,
        device_name: String,
    }

    let root = std::env::temp_dir().join(format!("gh-key-reset-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let old_key = shared.upload.key();
    let old_device = shared.upload.device_name();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        // Tell the test the server thread is running before waiting for the
        // client, so a slow thread start cannot look like a refused connection.
        let _ = ready_tx.send(());
        let (mut stream, _) = listener.accept().expect("accept");
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .expect("timeout");
        // Read the whole request (headers and body) before replying. Closing
        // a Windows socket with unread request bytes sends RST and makes the
        // client look like it could not reach the server.
        let mut data = Vec::new();
        let mut buf = [0u8; 4096];
        let mut header_end = None;
        let mut content_len = 0usize;
        loop {
            let read = stream.read(&mut buf).unwrap_or(0);
            if read == 0 {
                break;
            }
            data.extend_from_slice(&buf[..read]);
            if header_end.is_none() {
                if let Some(pos) = data.windows(4).position(|window| window == b"\r\n\r\n") {
                    header_end = Some(pos + 4);
                    let headers = String::from_utf8_lossy(&data[..pos]).to_lowercase();
                    for line in headers.lines() {
                        if let Some(value) = line.strip_prefix("content-length:") {
                            content_len = value.trim().parse().unwrap_or(0);
                        }
                    }
                }
            }
            if let Some(end) = header_end {
                if data.len() >= end + content_len {
                    break;
                }
            }
        }
        let body = r#"{"ok":true,"rotated":true}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
    });
    ready_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("server ready");
    let message = shared
        .perform_key_reset_at(&format!("http://{addr}/api/account"))
        .expect("key reset");
    server.join().expect("server");
    assert!(message.contains("New key active"), "{message}");
    let new_key = shared.upload.key();
    assert_ne!(new_key, old_key);
    assert_eq!(shared.upload.device_name(), old_device);
    let saved: SavedIdentity = serde_json::from_str(
        &std::fs::read_to_string(root.join("identity.json")).expect("identity file"),
    )
    .expect("saved identity");
    assert_eq!(saved.key, new_key);
    assert_eq!(saved.device_name, old_device);
    assert_eq!(
        saved.device_id,
        shared.upload.identity_snapshot().unwrap().device_id
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn failed_key_reset_keeps_the_old_key_and_puts_the_identity_file_back() {
    use std::net::TcpListener;

    let root = std::env::temp_dir().join(format!("gh-key-reset-fail-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let old_key = shared.upload.key();
    let old_file = std::fs::read_to_string(root.join("identity.json")).expect("identity file");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    drop(listener);
    let err = shared
        .perform_key_reset_at(&format!("http://{addr}/api/account"))
        .expect_err("unreachable reset must fail");
    assert!(err.contains("old key is still in use"), "{err}");
    assert_eq!(shared.upload.key(), old_key);
    let now_file = std::fs::read_to_string(root.join("identity.json")).expect("identity file");
    assert_eq!(now_file, old_file, "the old identity file is restored");
    let _ = std::fs::remove_dir_all(root);
}

fn unknown_session(id: &str, name: &str, exe_path: &str) -> Session {
    let mut extra = serde_json::Map::new();
    extra.insert("exe".into(), serde_json::json!(format!("auto:{id}")));
    extra.insert("exePath".into(), serde_json::json!(exe_path));
    extra.insert(
        "installDir".into(),
        serde_json::json!(crate::confirm::install_dir(exe_path)),
    );
    extra.insert("store".into(), serde_json::json!("Other"));
    Session {
        id: id.into(),
        game: name.into(),
        start: "2026-12-20T10:00:00Z".into(),
        end: "2026-12-20T11:00:00Z".into(),
        duration: 3600,
        deleted: false,
        extra,
    }
}

#[test]
fn unknown_app_session_waits_in_memory_and_yes_saves_it_with_a_remembered_rule() {
    let root = std::env::temp_dir().join(format!("gh-unknown-yes-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    shared.update_config(|config| config.set_enabled(Setting::Notifications, false));
    let exe = r"C:\Apps\OpenCode\opencode.exe";
    let session = unknown_session("unknown-yes", "OpenCode", exe);
    let key = session_exe_key(&session);
    super::tracker::finish_or_ask(&shared, &HashSet::from([key.clone()]), session);
    assert!(
        shared.sessions.records().is_empty(),
        "an unanswered unknown session must not reach the ledger"
    );
    let question = shared.take_unknown_app().expect("queued question");
    assert_eq!(question.name, "OpenCode");
    assert_eq!(question.session.duration, 3600);
    assert!(shared.take_unknown_app().is_none());
    shared.answer_unknown_app(question.clone(), true);
    assert_eq!(shared.sessions.records().len(), 1);
    assert_eq!(shared.sessions.records()[0].game, "OpenCode");
    let dir = crate::confirm::install_dir(exe);
    assert!(shared.config().is_app_allowed("OpenCode", exe, &dir));
    assert!(!shared.config().is_app_ignored("OpenCode", exe, &dir));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn unknown_app_no_marks_it_not_a_game_and_saves_nothing() {
    let root = std::env::temp_dir().join(format!("gh-unknown-no-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let exe = r"C:\Apps\NotAGame\app.exe";
    let session = unknown_session("unknown-no", "Not A Game", exe);
    let key = session_exe_key(&session);
    let other = unknown_session("unknown-no-2", "Not A Game", exe);
    shared.queue_unknown_app(session);
    shared.queue_unknown_app(other);
    let question = shared.take_unknown_app().expect("queued question");
    assert!(shared.take_unknown_app().is_some());
    shared.answer_unknown_app(question, false);
    assert!(shared.sessions.records().is_empty());
    let dir = crate::confirm::install_dir(exe);
    assert!(shared.config().is_app_ignored("Not A Game", exe, &dir));
    assert!(
        shared.take_unknown_app().is_none(),
        "same-app questions are dropped"
    );
    assert_eq!(key, "auto:unknown-no");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn known_game_session_skips_the_question_and_saves_at_once() {
    let root = std::env::temp_dir().join(format!("gh-unknown-known-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    shared.update_config(|config| config.set_enabled(Setting::Notifications, false));
    let session = unknown_session(
        "known",
        "Euro Truck Simulator 2",
        r"C:\Apps\ETS2\eurotrucks2.exe",
    );
    super::tracker::finish_or_ask(&shared, &HashSet::new(), session);
    assert_eq!(shared.sessions.records().len(), 1);
    assert!(shared.take_unknown_app().is_none());
    let _ = std::fs::remove_dir_all(root);
}

fn app_session(id: &str, name: &str, exe_path: &str, duration: i64) -> Session {
    let mut extra = serde_json::Map::new();
    extra.insert("exe".into(), serde_json::json!(format!("auto:{id}")));
    extra.insert("exePath".into(), serde_json::json!(exe_path));
    extra.insert(
        "installDir".into(),
        serde_json::json!(crate::confirm::install_dir(exe_path)),
    );
    extra.insert("store".into(), serde_json::json!("Other"));
    let start = crate::timeutil::parse_iso("2026-12-20T10:00:00Z").expect("start");
    let end = start + chrono::Duration::seconds(duration);
    Session {
        id: id.into(),
        game: name.into(),
        start: crate::timeutil::format_iso(start),
        end: crate::timeutil::format_iso(end),
        duration,
        deleted: false,
        extra,
    }
}

#[test]
fn tracked_apps_groups_counts_totals_and_removes_only_from_the_list() {
    let root = std::env::temp_dir().join(format!("gh-tracked-list-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    shared.sessions.add_session(app_session(
        "bh1",
        "BatteryHub",
        r"C:\Apps\BatteryHub\BatteryHub.exe",
        3600,
    ));
    shared.sessions.add_session(app_session(
        "bh2",
        "BatteryHub",
        r"C:\Apps\BatteryHub\BatteryHub.exe",
        1800,
    ));
    // Same title, a different exe path: a separate row, never merged.
    shared.sessions.add_session(app_session(
        "bhcopy",
        "BatteryHub",
        r"D:\Copy\BatteryHub.exe",
        7200,
    ));
    shared.sessions.add_session(app_session(
        "elden",
        "Elden Ring",
        r"D:\Games\Elden Ring\eldenring.exe",
        3600,
    ));

    let rows = shared.tracked_apps();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].exe_path, r"D:\Copy\BatteryHub.exe");
    assert_eq!(rows[0].sessions, 1);
    assert_eq!(rows[0].total_seconds, 7200);
    let original = rows
        .iter()
        .find(|row| row.exe_path == r"C:\Apps\BatteryHub\BatteryHub.exe")
        .expect("BatteryHub row");
    assert_eq!(original.sessions, 2);
    assert_eq!(original.total_seconds, 5400);
    assert!(!original.ignored);
    assert_eq!(shared.included_sessions().len(), 4);

    // Marking not a game keeps the row (with a clear tag) but hides playtime.
    shared.mark_not_a_game(
        "BatteryHub",
        r"C:\Apps\BatteryHub\BatteryHub.exe",
        r"C:\Apps\BatteryHub",
    );
    let rows = shared.tracked_apps();
    assert_eq!(rows.len(), 3, "an ignored app still appears in the list");
    let ignored_row = rows
        .iter()
        .find(|row| row.exe_path == r"C:\Apps\BatteryHub\BatteryHub.exe")
        .expect("ignored row");
    assert!(ignored_row.ignored);
    assert_eq!(ignored_row.sessions, 2);
    assert_eq!(shared.included_sessions().len(), 2);

    // Remove from list hides only that row. Nothing is ignored, removed or
    // deleted.
    let copy_key =
        super::apps::tracked_app_key("BatteryHub", r"D:\Copy\BatteryHub.exe", "auto:bhcopy");
    shared.hide_tracked_app_from_list(&copy_key);
    let rows = shared.tracked_apps();
    assert_eq!(rows.len(), 2);
    assert!(!rows.iter().any(|row| row.key == copy_key));
    assert!(!shared
        .config()
        .is_app_removed("BatteryHub", r"D:\Copy\BatteryHub.exe", r"D:\Copy"));
    assert_eq!(shared.sessions.records().len(), 4);
    assert!(shared.included_sessions().iter().any(|s| s.id == "bhcopy"));
    assert!(Config::load(&root.join("config.json")).is_tracked_app_hidden(&copy_key));

    // A new session for that app shows its row again.
    shared.sessions.add_session(app_session(
        "bhcopy2",
        "BatteryHub",
        r"D:\Copy\BatteryHub.exe",
        600,
    ));
    shared.note_tracked_app_visible(&app_session(
        "bhcopy2",
        "BatteryHub",
        r"D:\Copy\BatteryHub.exe",
        600,
    ));
    let rows = shared.tracked_apps();
    let copy_row = rows
        .iter()
        .find(|row| row.key == copy_key)
        .expect("row is back");
    assert_eq!(copy_row.sessions, 2);
    assert_eq!(copy_row.total_seconds, 7800);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn delete_all_sessions_never_touches_another_app_and_undo_restores_them() {
    let root = std::env::temp_dir().join(format!("gh-delete-sessions-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    for (id, name, path, seconds) in [
        (
            "a1",
            "BatteryHub",
            r"C:\Apps\BatteryHub\BatteryHub.exe",
            3600,
        ),
        (
            "a2",
            "BatteryHub",
            r"C:\Apps\BatteryHub\BatteryHub.exe",
            1800,
        ),
        ("b1", "BatteryHub", r"D:\Copy\BatteryHub.exe", 7200),
        (
            "e1",
            "Elden Ring",
            r"D:\Games\Elden Ring\eldenring.exe",
            3600,
        ),
    ] {
        shared
            .sessions
            .add_session(app_session(id, name, path, seconds));
    }
    let removed = shared.delete_app_sessions(
        "BatteryHub",
        r"C:\Apps\BatteryHub\BatteryHub.exe",
        "auto:a1",
    );
    let mut removed_sorted = removed.clone();
    removed_sorted.sort();
    assert_eq!(removed_sorted, vec!["a1".to_string(), "a2".to_string()]);
    // The copy in another folder and the other game are untouched.
    assert_eq!(
        shared.count_app_sessions("BatteryHub", r"D:\Copy\BatteryHub.exe", "auto:b1"),
        1
    );
    let live: Vec<String> = shared
        .included_sessions()
        .into_iter()
        .map(|record| record.id)
        .collect();
    assert!(live.contains(&"b1".to_string()));
    assert!(live.contains(&"e1".to_string()));
    assert!(!live.contains(&"a1".to_string()));
    assert!(!live.contains(&"a2".to_string()));
    assert_eq!(
        shared.count_app_sessions(
            "BatteryHub",
            r"C:\Apps\BatteryHub\BatteryHub.exe",
            "auto:a1"
        ),
        0
    );

    // The row is gone from the list, but the other BatteryHub row stays.
    let rows = shared.tracked_apps();
    assert_eq!(rows.len(), 2);
    assert!(!rows
        .iter()
        .any(|row| row.exe_path == r"C:\Apps\BatteryHub\BatteryHub.exe"));

    // Undo brings the exact sessions back.
    match shared.take_app_undo().expect("undo entry") {
        AppUndo::DeletedSessions { ids, name } => {
            assert_eq!(name, "BatteryHub");
            assert_eq!(ids.len(), 2);
            assert_eq!(shared.restore_app_sessions(&ids), 2);
        }
        other => panic!("unexpected undo: {other:?}"),
    }
    assert_eq!(shared.included_sessions().len(), 4);
    assert_eq!(shared.sessions.records().len(), 4);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn restoring_a_game_does_not_bring_back_sessions_deleted_by_hand() {
    let root = std::env::temp_dir().join(format!("gh-restore-copy-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let path = r"C:\Apps\SomeChat\somechat.exe";
    shared
        .sessions
        .add_session(app_session("c1", "Some Chat App", path, 3600));
    shared
        .sessions
        .add_session(app_session("c2", "Some Chat App", path, 1800));
    shared.mark_not_a_game("Some Chat App", path, r"C:\Apps\SomeChat");
    assert!(shared.included_sessions().is_empty());
    let rule = match shared.take_app_undo().expect("mark undo") {
        AppUndo::NotAGame { rule, .. } => rule,
        other => panic!("unexpected undo: {other:?}"),
    };
    assert_eq!(
        shared.count_app_sessions("Some Chat App", path, "auto:c1"),
        2
    );
    let removed = shared.delete_app_sessions("Some Chat App", path, "auto:c1");
    assert_eq!(removed.len(), 2);
    // One-click restore from Ignored apps: the app becomes a game again, but
    // the sessions deleted by hand stay deleted.
    shared.undo_app_rule(&rule);
    assert!(shared.config().active_ignored_apps().is_empty());
    assert!(shared.included_sessions().is_empty());
    // Only the delete-all Undo brings those sessions back.
    assert_eq!(shared.restore_app_sessions(&removed), 2);
    assert_eq!(shared.included_sessions().len(), 2);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn marking_not_a_game_offers_sibling_helpers_once_and_accepts_them() {
    let root = std::env::temp_dir().join(format!("gh-sibling-flow-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let apps = root.join("BatteryHub");
    std::fs::create_dir_all(&apps).expect("app dir");
    for file in [
        "BatteryHub.exe",
        "BatteryHubUpdater.exe",
        "BatteryHubService.exe",
        "readme.txt",
    ] {
        std::fs::write(apps.join(file), b"fixture").expect("fixture");
    }
    let exe = apps.join("BatteryHub.exe").to_string_lossy().to_string();
    shared.mark_not_a_game("BatteryHub", &exe, &apps.to_string_lossy());
    let suggestion = shared
        .take_sibling_suggestion()
        .expect("sibling suggestion");
    assert_eq!(suggestion.app, "BatteryHub");
    let exes: Vec<String> = suggestion
        .siblings
        .iter()
        .map(|rule| rule.exe.clone())
        .collect();
    assert_eq!(
        exes,
        vec![
            "batteryhubservice.exe".to_string(),
            "batteryhubupdater.exe".to_string()
        ]
    );
    assert_eq!(shared.ignore_sibling_apps(&suggestion.siblings), 2);
    let active = shared.config().active_ignored_apps();
    assert_eq!(active.len(), 3);
    assert!(active
        .iter()
        .any(|rule| rule.exe == "batteryhubservice.exe"));
    assert!(active
        .iter()
        .any(|rule| rule.exe == "batteryhubupdater.exe"));
    // Accepting again adds nothing twice.
    assert_eq!(shared.ignore_sibling_apps(&suggestion.siblings), 0);
    assert_eq!(shared.config().active_ignored_apps().len(), 3);
    // A folder with no helper files leaves no suggestion behind.
    let plain = root.join("Plain");
    std::fs::create_dir_all(&plain).expect("plain dir");
    std::fs::write(plain.join("Plain.exe"), b"fixture").expect("fixture");
    shared.mark_not_a_game(
        "Plain",
        &plain.join("Plain.exe").to_string_lossy(),
        &plain.to_string_lossy(),
    );
    assert!(shared.take_sibling_suggestion().is_none());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn short_unknown_tracks_are_dropped_with_no_prompt() {
    let root = std::env::temp_dir().join(format!("gh-short-unknown-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    let exe = r"C:\Apps\BatteryHub\BatteryHub.exe";
    for (id, seconds) in [("short1", 1), ("short2", 119)] {
        let session = app_session(id, "BatteryHub", exe, seconds);
        let key = session_exe_key(&session);
        super::tracker::finish_or_ask(&shared, &HashSet::from([key]), session);
    }
    assert!(shared.take_unknown_app().is_none());
    assert!(shared.sessions.records().is_empty());
    assert!(shared.included_sessions().is_empty());
    // Exactly two minutes is kept and asks once.
    let kept = app_session("keep", "BatteryHub", exe, 120);
    let key = session_exe_key(&kept);
    super::tracker::finish_or_ask(&shared, &HashSet::from([key]), kept);
    let question = shared.take_unknown_app().expect("two-minute track asks");
    assert_eq!(question.session.duration, 120);
    assert!(shared.sessions.records().is_empty());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn pending_unknown_session_stays_unconfirmed_until_answered_and_is_asked_once() {
    let root = std::env::temp_dir().join(format!("gh-pending-unknown-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    shared.update_config(|config| config.set_enabled(Setting::Notifications, false));
    let exe = r"C:\Apps\OpenCode\opencode.exe";
    let session = app_session("pending-yes", "OpenCode", exe, 3600);
    let key = session_exe_key(&session);
    super::tracker::finish_or_ask(&shared, &HashSet::from([key]), session);
    // Unconfirmed: out of the ledger, totals, charts and streaks.
    assert!(shared.sessions.records().is_empty());
    assert!(shared.included_sessions().is_empty());
    assert_eq!(shared.tracked_apps().len(), 0);
    let question = shared.take_unknown_app().expect("question");
    // Skip keeps it unconfirmed and does not reopen the dialog at once.
    shared.snooze_unknown_app(question.clone());
    assert!(shared.take_unknown_app().is_none());
    assert!(shared.sessions.records().is_empty());
    assert!(shared.included_sessions().is_empty());
    assert_eq!(shared.tracked_apps().len(), 0);
    // Answer Yes: the session is saved, no second review prompt is queued.
    shared.answer_unknown_app(question, true);
    assert_eq!(shared.sessions.records().len(), 1);
    assert_eq!(shared.included_sessions().len(), 1);
    assert!(
        shared.take_pending_review().is_none(),
        "the unknown-app question and review are one dialog"
    );
    assert!(shared.take_unknown_app().is_none());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn answering_not_a_game_drops_the_unconfirmed_entry_and_records_undo() {
    let root = std::env::temp_dir().join(format!("gh-pending-no-{}", uuid::Uuid::new_v4()));
    let shared = test_shared(root.clone());
    shared.update_config(|config| config.set_enabled(Setting::Notifications, false));
    let exe = r"C:\Apps\BatteryHub\BatteryHub.exe";
    let session = app_session("pending-no", "BatteryHub", exe, 600);
    let key = session_exe_key(&session);
    super::tracker::finish_or_ask(&shared, &HashSet::from([key]), session);
    let question = shared.take_unknown_app().expect("question");
    shared.answer_unknown_app(question, false);
    assert!(shared.sessions.records().is_empty());
    assert!(shared.included_sessions().is_empty());
    assert!(shared
        .config()
        .is_app_ignored("BatteryHub", exe, r"C:\Apps\BatteryHub"));
    assert!(shared.take_pending_review().is_none());
    match shared.take_app_undo().expect("not a game undo") {
        AppUndo::NotAGame { rule, name } => {
            assert_eq!(name, "BatteryHub");
            shared.undo_app_rule(&rule);
        }
        other => panic!("unexpected undo: {other:?}"),
    }
    assert!(shared.config().active_ignored_apps().is_empty());
    let _ = std::fs::remove_dir_all(root);
}
