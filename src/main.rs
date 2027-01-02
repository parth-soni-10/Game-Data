#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod achievements;
mod aggregate;
mod alerts;
mod apprules;
mod autostart;
mod cleaner;
mod compat;
mod config;
mod confirm;
mod covers;
mod details;
mod detector;
mod detlog;
mod dialogs;
mod digest;
mod discoveries;
mod extras;
mod format;
mod fullbackup;
mod gamedetect;
mod heatmap;
mod hotkey;
mod icons;
mod imports;
mod known_games;
mod launcher;
mod leaderboard;
mod lengths;
mod localapi;
mod nongames;
mod notify;
mod overlay;
mod pairing;
mod perf;
mod picker;
mod playnite;
mod playorder;
mod posters;
mod power;
mod presence;
mod procs;
mod profiles;
mod qr;
mod recap;
mod reconcile;
mod roms;
mod save_playtime;
mod scan;
mod screenshots;
mod shared;
mod shortcut;
mod snow;
mod software;
mod steam;
mod store;
mod stores;
mod streaming;
mod suggest;
mod sync;
mod timeutil;
mod transparency;
mod tray;
mod trustlog;
mod ui;
mod ui_icons;
mod ui_theme;
mod unplayed;
mod updater;
mod upload;
mod user_scope;
mod userrules;
mod watchlist;
mod whats_new;
mod window_state;
mod wipe;
mod wrapped;
mod wrapped_notice;
mod wrapped_render;
mod wrapped_story;
mod wrapped_story_render;
mod wrapped_video;

use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use log::{info, LevelFilter};
use simplelog::{Config as LogConfig, WriteLogger};

use crate::config::{AppPaths, Config, GameList, Setting};
use crate::store::SessionStore;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cli_mode = args.iter().any(|arg| {
        matches!(
            arg.as_str(),
            "--version" | "-V" | "--check-update" | "--probe"
        )
    });
    if cli_mode {
        attach_parent_console();
    }
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!("Game Hours {}", updater::app_version());
        return;
    }
    if args.iter().any(|arg| arg == "--check-update") {
        if updater::updates_managed_by_store() {
            println!("{}", updater::STORE_UPDATE_NOTE);
            return;
        }
        match updater::check() {
            Ok(Some(info)) => println!("Update {} available: {}", info.version, info.url),
            Ok(None) => println!("Game Hours {} is up to date", updater::app_version()),
            Err(err) => eprintln!("{err}"),
        }
        return;
    }
    let probe = args.iter().any(|arg| arg == "--probe");
    // Internal benchmark hook used by scripts/benchmark-idle.ps1. It lets the
    // real release binary run beside an installed copy with an isolated home,
    // and avoids autostart, shortcut, update and scan side effects while the
    // idle CPU and memory sample is taken.
    let benchmark = std::env::var_os("GAMEHOURS_BENCHMARK").is_some();
    let paths = AppPaths::default();
    if let Err(err) = fs::create_dir_all(&paths.root) {
        eprintln!("could not create {}: {err}", paths.root.display());
        return;
    }
    // Debug-only hook: GAMEHOURS_MULTI=1 lets an isolated test copy run
    // beside the installed app. Release builds keep single-instance.
    let multi = cfg!(debug_assertions) && std::env::var_os("GAMEHOURS_MULTI").is_some();
    if !probe && !multi && !benchmark && already_running(&paths.root) {
        // Ask the running instance to open its dashboard and re-read local data.
        let _ = fs::write(paths.root.join("show.request"), b"1");
        focus_running_instance();
        return;
    }
    let _ = fs::remove_file(paths.root.join("show.request"));
    setup_logging(&paths);
    info!(
        "GameHours {} starting (root={})",
        env!("CARGO_PKG_VERSION"),
        paths.root.display()
    );
    let cleaned_temp = detector::cleanup_active_temp_files(&paths.root);
    if cleaned_temp > 0 {
        info!("removed {cleaned_temp} leftover active session temp file(s)");
    }
    let config = Config::load(&paths.config_file());
    if !benchmark && autostart::is_enabled() {
        let _ = autostart::ensure_current_exe();
    }
    if !benchmark {
        shortcut::ensure_ready();
    }
    backup_sessions(&paths);
    let games = GameList::load(paths.games_file());
    let (sessions, data_health) = SessionStore::load_checked(paths.sessions_file());

    if probe {
        let report = shared::probe(&paths, &config, &games, &sessions);
        let _ = fs::write(paths.root.join("probe.txt"), report + "\n");
        return;
    }

    // Optional Cleaner: off by default. It uses the normal Windows Recycle
    // Bin API and writes one cleaner-log.txt line for every run or skip.
    if !benchmark {
        cleaner::run_startup(config.enabled(Setting::AutoCleanRecycleBin), &paths.root);
    }

    // Remove updater temp files a short time after launch. The delay lets the
    // restart batch finish before this process touches the shared temp folder.
    // A locked file is retried on the next start and never fails the update.
    {
        let root = paths.root.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            let report = updater::cleanup_update_leftovers(&root);
            if report.removed_files > 0 || report.removed_dirs > 0 || report.failed > 0 {
                info!(
                    "update cleanup: removed {} file(s), {} folder(s), {} still in use",
                    report.removed_files, report.removed_dirs, report.failed
                );
            }
        });
    }

    let saved_window = crate::window_state::load(&paths.window_file());
    let shared = shared::Shared::new(paths, config, games, sessions);
    shared.set_startup_health(data_health);
    // Optional read-only local API. Off unless launched with --local-api.
    let _local_api = match localapi::start_from_args(&args, shared.clone(), localapi::PORT) {
        Ok(Some(server)) => {
            info!("local API listening on http://{}/", server.address());
            Some(server)
        }
        Ok(None) => None,
        Err(err) => {
            log::error!("local API did not start: {err}");
            None
        }
    };
    // On the first run the window opens so the new key is seen once, even
    // when the app normally starts in the tray. Local-only mode has no web
    // sign-in, so it does not show a key.
    let show_key = if shared.config().local_only {
        let _ = shared.upload.take_new_key();
        false
    } else {
        shared.upload.has_new_key()
    };
    // One-time cleanup of utilities that older versions recorded as games.
    if let Some(report) = shared.run_non_game_purge() {
        if report.removed > 0 && shared.config().enabled(Setting::Notifications) {
            let removed = if report.removed == 1 {
                "1 non-game session removed".to_string()
            } else {
                format!("{} non-game sessions removed", report.removed)
            };
            crate::notify::notify(
                "Game Hours",
                &format!("{removed} — see non-games-removed.txt"),
            );
        }
    }
    if !benchmark {
        shared.check_updates();
        let _ = shared.spawn_update_watcher();
        shared.refresh_leaderboard();
        // Scan this PC at startup so the sidebar Library count and the Library
        // page show the same number from the first frame.
        shared.start_scan();
    }
    let tracker = shared.spawn_tracker();
    hotkey::start(shared.clone());
    presence::start(shared.clone());
    power::start(shared.clone());
    alerts::start(shared.clone());
    let app_shared = shared.clone();
    // Only the autostart entry passes --minimized. A manual launch, a shortcut
    // or an update restart opens the dashboard window.
    let start_minimized = autostart::starts_minimized(
        &args,
        shared.config().enabled(Setting::StartMinimized) || shared.config().low_memory_tray,
        show_key,
    );
    info!("start_minimized={start_minimized}");
    // Debug-only screenshot hook: GAMEHOURS_SIZE=1280x720
    #[cfg(debug_assertions)]
    let size = std::env::var("GAMEHOURS_SIZE")
        .ok()
        .and_then(|text| {
            let (width, height) = text.split_once('x')?;
            Some(eframe::egui::Vec2::new(
                width.parse::<f32>().ok()?,
                height.parse::<f32>().ok()?,
            ))
        })
        .unwrap_or_else(|| saved_window.size());
    #[cfg(not(debug_assertions))]
    let size = saved_window.size();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size(size)
        .with_min_inner_size(crate::window_state::MIN_SIZE)
        .with_max_inner_size(crate::window_state::MAX_SIZE)
        .with_title("Game Hours")
        .with_maximized(saved_window.maximized)
        .with_visible(!start_minimized);
    if let Some(position) = saved_window.position() {
        viewport = viewport.with_position(position);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let result = eframe::run_native(
        "Game Hours",
        options,
        Box::new(move |cc| {
            crate::window_state::install_size_guard();
            crate::ui::disable_builtin_quit_shortcut(&cc.egui_ctx);
            let tray = tray::create(&app_shared, cc.egui_ctx.clone());
            if tray.is_some() {
                log::info!("tray icon created");
            } else {
                log::warn!("tray icon could not be created; dashboard still works");
            }
            if start_minimized && tray.is_some() && !benchmark {
                crate::notify::notify(
                    "Game Hours",
                    "Running in the tray — click the icon to open the dashboard.",
                );
            }
            log::info!("window app created");
            Ok(Box::new(ui::GameHoursApp::new(
                cc,
                app_shared.clone(),
                tray,
                start_minimized,
            )))
        }),
    );
    // Record the real end time of a manual session on a normal quit. After a
    // crash, the last tracker heartbeat stays on disk instead.
    shared.touch_manual();
    shared.stop.store(true, Ordering::SeqCst);
    let _ = shared.sync.flush(Duration::from_secs(4));
    let _ = shared.upload.flush(Duration::from_secs(2));
    if let Some(tracker) = tracker {
        let _ = tracker.join();
    }
    if let Err(err) = result {
        log::error!("eframe failed: {err}");
        eprintln!("Game Hours window failed: {err}");
    }
}

#[cfg(windows)]
fn attach_parent_console() {
    use windows_sys::Win32::System::Console::AttachConsole;
    unsafe {
        // ATTACH_PARENT_PROCESS: makes println!/eprintln! reach the terminal
        // that launched this GUI-subsystem executable.
        let _ = AttachConsole(u32::MAX);
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

#[cfg(windows)]
fn already_running(_root: &Path) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name = OsStr::new("Local\\GameHoursSingleton")
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if handle.is_null() {
            return false;
        }
        // Keep the handle open for the whole process. Windows releases it when
        // the app exits, so the next launch starts normally.
        GetLastError() == ERROR_ALREADY_EXISTS
    }
}

#[cfg(unix)]
fn already_running(root: &Path) -> bool {
    use std::io::Write;
    let lock = root.join("gamehours.lock");
    let own = std::process::id().to_string();
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock)
    {
        Ok(mut file) => {
            let _ = file.write_all(own.as_bytes());
            false
        }
        Err(_) => {
            let holder = fs::read_to_string(&lock)
                .ok()
                .and_then(|text| text.trim().parse::<u32>().ok());
            let alive = holder
                .filter(|pid| *pid != std::process::id())
                .map(|pid| {
                    std::process::Command::new("kill")
                        .args(["-0", pid.to_string().as_str()])
                        .output()
                        .map(|output| output.status.success())
                        .unwrap_or(false)
                })
                .unwrap_or(false);
            if alive {
                return true;
            }
            let _ = fs::remove_file(&lock);
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock)
            {
                Ok(mut file) => {
                    let _ = file.write_all(own.as_bytes());
                    false
                }
                Err(_) => true,
            }
        }
    }
}

#[cfg(not(any(windows, unix)))]
fn already_running(_root: &Path) -> bool {
    false
}

#[cfg(windows)]
fn focus_running_instance() {
    // The running instance may still be creating its window; retry briefly.
    for _ in 0..15 {
        if crate::window_state::reveal_existing_window() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[cfg(not(windows))]
fn focus_running_instance() {}

fn setup_logging(paths: &AppPaths) {
    let log_path = paths.log_file();
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    rotate_log(&log_path);
    if let Ok(file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        let _ = WriteLogger::init(LevelFilter::Info, LogConfig::default(), file);
    }
    std::panic::set_hook(Box::new(|info| {
        let message = format!("panic: {info}");
        log::error!("{message}");
        eprintln!("{message}");
    }));
}

fn rotate_log(path: &Path) {
    const LIMIT: u64 = 2 * 1024 * 1024;
    let size = fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
    if size < LIMIT {
        return;
    }
    let _ = fs::remove_file(path.with_extension("log.3"));
    for index in (1..=2).rev() {
        let from = path.with_extension(format!("log.{index}"));
        let to = path.with_extension(format!("log.{}", index + 1));
        let _ = fs::rename(from, to);
    }
    let _ = fs::rename(path, path.with_extension("log.1"));
}

fn backup_sessions(paths: &AppPaths) {
    let source = paths.sessions_file();
    if !source.exists() {
        return;
    }
    let dir = paths.root.join("backups");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let valid = fs::read_to_string(&source)
        .map(|text| shared::valid_snapshot_json(&text))
        .unwrap_or(false);
    let stamp = chrono::Local::now().format("%Y-%m-%d").to_string();
    let target = dir.join(format!("sessions-{stamp}.json"));
    if valid && !target.exists() {
        let _ = fs::copy(&source, &target);
    } else if !valid {
        log::warn!("skipping daily backup: sessions.json is not a valid session snapshot");
    }
    // Keep the newest 30 daily backups.
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let mut backups: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .map(|name| {
                    let name = name.to_string_lossy();
                    name.starts_with("sessions-") && name.ends_with(".json")
                })
                .unwrap_or(false)
        })
        .collect();
    prune_daily_backups(&mut backups, 30);
}

/// Sort daily backups by name and remove everything older than the newest
/// `keep` files. Split out so the rotation is testable without a real launch.
fn prune_daily_backups(backups: &mut Vec<std::path::PathBuf>, keep: usize) {
    backups.sort();
    let excess = backups.len().saturating_sub(keep);
    for old in backups.drain(..excess) {
        let _ = fs::remove_file(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_backup_rotation_keeps_the_newest_files() {
        let dir = std::env::temp_dir().join(format!("gh-backup-rotate-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let mut files = Vec::new();
        for day in 1..=34 {
            let path = dir.join(format!("sessions-2026-01-{day:02}.json"));
            fs::write(&path, "[]").expect("write backup");
            files.push(path);
        }
        let unrelated = dir.join("pre-restore-keep.json");
        fs::write(&unrelated, "[]").expect("write unrelated");
        prune_daily_backups(&mut files, 30);
        assert_eq!(files.len(), 30);
        assert!(files[0].ends_with("sessions-2026-01-05.json"));
        assert!(files.last().unwrap().ends_with("sessions-2026-01-34.json"));
        let remaining = fs::read_dir(&dir).unwrap().flatten().count();
        assert_eq!(remaining, 31, "30 daily backups plus the unrelated file");
        assert!(unrelated.exists(), "non-daily files are never removed");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn daily_backup_skips_a_damaged_snapshot_instead_of_copying_it() {
        let dir = std::env::temp_dir().join(format!("gh-backup-damaged-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let paths = AppPaths { root: dir.clone() };
        fs::write(paths.sessions_file(), "{not valid json").expect("damage snapshot");
        backup_sessions(&paths);
        let backups = dir.join("backups");
        let copied = fs::read_dir(&backups)
            .map(|entries| entries.flatten().count())
            .unwrap_or(0);
        assert_eq!(
            copied, 0,
            "a damaged snapshot is never saved as a daily backup"
        );
        fs::write(
            paths.sessions_file(),
            r#"[{"id":"good","game":"Good Game","start":"2026-01-01T00:00:00Z","end":"2026-01-01T01:00:00Z","duration":3600}]"#,
        )
        .expect("write good snapshot");
        backup_sessions(&paths);
        let copied = fs::read_dir(&backups)
            .expect("backup dir")
            .flatten()
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                name.starts_with("sessions-") && name.ends_with(".json")
            })
            .count();
        assert_eq!(copied, 1, "a valid snapshot is copied once");
        let _ = fs::remove_dir_all(dir);
    }
}
