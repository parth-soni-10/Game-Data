#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod data;
mod detect;
mod net;
mod shared;
mod system;
mod tracker;
mod window;

// The feature folders keep the old module paths working for the rest of the
// crate, so the move did not change any call site.
pub(crate) use data::{aggregate, config, format, store, timeutil};
pub(crate) use detect::{
    covers, detector, gamedetect, nongames, picker, procs, scan, steam, stores,
};
pub(crate) use net::sync;
pub(crate) use system::{autostart, notify, shortcut, updater};
pub(crate) use window::{dialogs, tray, ui, ui_theme};

use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use log::{info, LevelFilter};
use simplelog::{Config as LogConfig, WriteLogger};

use crate::config::{AppPaths, Config, GameList};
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
        println!("Game Hours {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|arg| arg == "--check-update") {
        match updater::check() {
            Ok(Some(info)) => println!("Update {} available: {}", info.version, info.url),
            Ok(None) => println!("Game Hours {} is up to date", env!("CARGO_PKG_VERSION")),
            Err(err) => eprintln!("{err}"),
        }
        return;
    }
    let probe = args.iter().any(|arg| arg == "--probe");
    let paths = AppPaths::default();
    if let Err(err) = fs::create_dir_all(&paths.root) {
        eprintln!("could not create {}: {err}", paths.root.display());
        return;
    }
    if !probe && already_running(&paths.root) {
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
    // The update script leaves its result here. Say whether the file was
    // replaced, instead of assuming that the update worked.
    if let Some(result) = updater::take_install_result() {
        match result {
            Ok(()) => info!("update installed; running {}", env!("CARGO_PKG_VERSION")),
            Err(err) => {
                log::error!("update did not replace the file: {err}");
                shared::report_notice(format!("Update did not replace the file: {err}"));
            }
        }
    }
    let config = Config::load(&paths.config_file());
    if autostart::is_enabled() {
        let _ = autostart::ensure_current_exe();
    }
    shortcut::ensure_ready();
    backup_sessions(&paths);
    let games = GameList::load(paths.games_file());
    let sessions = SessionStore::load(paths.sessions_file());

    if probe {
        let report = shared::probe(&paths, &config, &games, &sessions);
        let _ = fs::write(paths.root.join("probe.txt"), report + "\n");
        return;
    }

    let shared = shared::Shared::new(paths, config, games, sessions);
    // One-time cleanup of utilities that older versions recorded as games.
    if let Some(report) = shared.run_non_game_purge() {
        if report.removed > 0 && shared.config().notifications {
            crate::notify::notify(
                "Game Hours",
                &format!(
                    "{} non-game session(s) removed — see non-games-removed.txt",
                    report.removed
                ),
            );
        }
    }
    shared.check_updates();
    let tracker = shared.spawn_tracker();
    let app_shared = shared.clone();
    let start_minimized = shared.config().start_minimized;
    info!("start_minimized={start_minimized}");
    // Debug-only screenshot hook: GAMEHOURS_SIZE=1280x720
    #[cfg(debug_assertions)]
    let size = std::env::var("GAMEHOURS_SIZE")
        .ok()
        .and_then(|text| {
            let (width, height) = text.split_once('x')?;
            Some([width.parse::<f32>().ok()?, height.parse::<f32>().ok()?])
        })
        .unwrap_or([1320.0, 900.0]);
    #[cfg(not(debug_assertions))]
    let size = [1320.0, 900.0];
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size([640.0, 600.0])
            .with_title("Game Hours")
            .with_visible(!start_minimized),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Game Hours",
        options,
        Box::new(move |cc| {
            let tray = tray::create(&app_shared, cc.egui_ctx.clone());
            if tray.is_some() {
                log::info!("tray icon created");
            } else {
                log::warn!("tray icon could not be created; dashboard still works");
            }
            if app_shared.config().start_minimized && tray.is_some() {
                crate::notify::notify(
                    "Game Hours",
                    "Running in the tray — double-click the icon to open the dashboard.",
                );
            }
            log::info!("window app created");
            Ok(Box::new(ui::GameHoursApp::new(
                cc,
                app_shared.clone(),
                tray,
            )))
        }),
    );
    shared.stop.store(true, Ordering::SeqCst);
    if !shared.sync.flush(Duration::from_secs(4)) {
        log::warn!("sync did not finish at exit");
    }
    let _ = tracker.join();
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
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    let title = "Game Hours\0".encode_utf16().collect::<Vec<_>>();
    // The running instance may still be creating its window; retry briefly.
    for _ in 0..15 {
        unsafe {
            let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
            if !hwnd.is_null() {
                ShowWindow(hwnd, SW_RESTORE);
                ShowWindow(hwnd, SW_SHOW);
                BringWindowToTop(hwnd);
                SetForegroundWindow(hwnd);
                return;
            }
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
    let stamp = chrono::Local::now().format("%Y-%m-%d").to_string();
    let target = dir.join(format!("sessions-{stamp}.json"));
    if !target.exists() {
        let _ = fs::copy(&source, &target);
    }
    // Keep the newest 30 daily backups.
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let mut backups = entries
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
        .collect::<Vec<_>>();
    backups.sort();
    let excess = backups.len().saturating_sub(30);
    for old in backups.into_iter().take(excess) {
        let _ = fs::remove_file(old);
    }
}
