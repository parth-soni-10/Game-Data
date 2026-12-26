//! Local screenshot capture and per-game gallery storage.
//!
//! The capture path is deliberately narrow: a global hotkey asks for one shot,
//! Windows returns the current foreground window, and the shot is saved only
//! when that window's process is the tracked game that is active right now.
//! The window's own surface is captured with `PrintWindow`; this module never
//! reads the desktop or a screen region, so a private window in front cannot
//! leak into the image. Files stay under `<data root>/screenshots/<game>/`
//! and nothing here sends them to the network.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::Setting;
use crate::detector::LiveSession;
use crate::shared::Shared;

/// Newest thumbnails are listed first. A cap keeps a huge folder from making
/// the Sessions page read thousands of directory entries at once.
pub const GALLERY_LIMIT: usize = 200;

/// One screenshot file stored against a game and the session that was live
/// when the hotkey was pressed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screenshot {
    pub game: String,
    pub session_id: String,
    /// UTC milliseconds from the file name, used for ordering and the caption.
    pub captured_at_ms: i64,
    /// File name only. The folder is chosen from the game name.
    pub file_name: String,
}

impl Screenshot {
    pub fn path(&self, root: &Path) -> PathBuf {
        screenshot_dir(root, &self.game).join(&self.file_name)
    }
}

/// Why a hotkey request did or did not save a file.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureOutcome {
    Disabled,
    NoTrackedGame,
    NotTrackedWindow,
    #[cfg_attr(windows, allow(dead_code))]
    Unsupported,
    Failed(String),
    Saved(Screenshot),
}

impl CaptureOutcome {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn log_line(&self) -> String {
        match self {
            Self::Disabled => "screenshot hotkey ignored: capture is off".into(),
            Self::NoTrackedGame => "screenshot skipped: no tracked game is active".into(),
            Self::NotTrackedWindow => {
                "screenshot skipped: the foreground window is not the tracked game".into()
            }
            Self::Unsupported => "screenshot capture is not available on this platform".into(),
            Self::Failed(reason) => format!("screenshot failed: {reason}"),
            Self::Saved(shot) => format!("screenshot saved: {}", shot.file_name),
        }
    }
}

/// Stable folder name for a game. The slug is readable for people looking in
/// the data folder; the short hash keeps two titles with the same slug apart.
pub fn game_key(game: &str) -> String {
    let lower = game.trim().to_lowercase();
    let mut slug = String::new();
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 40 {
            break;
        }
    }
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "game" } else { slug };
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in lower.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{slug}-{:08x}", (hash >> 32) as u32)
}

/// Folder for one game inside the screenshots root.
pub fn screenshot_dir(root: &Path, game: &str) -> PathBuf {
    root.join("screenshots").join(game_key(game))
}

/// Session ids are generated as simple UUID strings, but old or imported data
/// can hold anything. Keep the file name to a safe, short alphabet.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn safe_session_id(id: &str) -> String {
    let mut out = String::new();
    for ch in id.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
        if out.len() >= 64 {
            break;
        }
    }
    if out.is_empty() {
        "session".into()
    } else {
        out
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn make_file_name(session_id: &str, captured_ms: i64) -> String {
    format!(
        "{}__{}.png",
        safe_session_id(session_id),
        captured_ms.max(0)
    )
}

/// File names are the metadata: `<session id>__<unix milliseconds>.png`.
/// A name that does not fit this shape is ignored, so stray files are never
/// shown or deleted as screenshots.
pub fn parse_file_name(file_name: &str) -> Option<(String, i64)> {
    let stem = file_name.strip_suffix(".png")?;
    if stem.contains('/') || stem.contains('\\') {
        return None;
    }
    let (session, millis) = stem.rsplit_once("__")?;
    if session.is_empty() || millis.is_empty() || !millis.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let captured_at_ms = millis.parse::<i64>().ok().filter(|value| *value > 0)?;
    Some((session.to_string(), captured_at_ms))
}

/// All valid screenshots for one game, newest first.
pub fn load_screenshots(root: &Path, game: &str) -> Vec<Screenshot> {
    let dir = screenshot_dir(root, game);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut shots = Vec::new();
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        // Ignore folders and links; capture only ever writes a regular file.
        if !kind.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let Some((session_id, captured_at_ms)) = parse_file_name(&file_name) else {
            continue;
        };
        shots.push(Screenshot {
            game: game.to_string(),
            session_id,
            captured_at_ms,
            file_name,
        });
    }
    shots.sort_by(|a, b| {
        b.captured_at_ms
            .cmp(&a.captured_at_ms)
            .then_with(|| b.file_name.cmp(&a.file_name))
    });
    shots.truncate(GALLERY_LIMIT);
    shots
}

/// Remove one screenshot file from its game folder. The screenshot's own game
/// and file name decide the path, and the name must parse as a screenshot, so
/// a bad value cannot point outside the screenshots folder.
pub fn delete_screenshot(root: &Path, shot: &Screenshot) -> Result<(), String> {
    if parse_file_name(&shot.file_name).is_none() {
        return Err("invalid screenshot name".into());
    }
    let path = shot.path(root);
    let Ok(meta) = std::fs::symlink_metadata(&path) else {
        return Err("screenshot file is already gone".into());
    };
    if !meta.file_type().is_file() {
        return Err("screenshot path is not a regular file".into());
    }
    std::fs::remove_file(&path).map_err(|err| format!("could not delete screenshot: {err}"))
}

/// Route a hotkey request. The setting is checked before any window lookup,
/// so the off switch can never capture a window by accident.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn requested(shared: &Shared) -> CaptureOutcome {
    if !shared.config().enabled(Setting::ScreenshotCapture) {
        return CaptureOutcome::Disabled;
    }
    let live = shared.snapshot().live;
    if live.is_empty() {
        return CaptureOutcome::NoTrackedGame;
    }
    platform::capture(&shared.paths.root, &live)
}

/// The live session whose executable matches this foreground process path.
/// A manual session has no executable and never matches. Matching on the full
/// executable path is preferred; the exe file name is the fallback for games
/// whose saved path is not available.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn matching_live<'a>(
    live: &'a [LiveSession],
    foreground_path: &str,
) -> Option<&'a LiveSession> {
    let foreground = normalize_path(foreground_path);
    if foreground.is_empty() {
        return None;
    }
    let foreground_exe = foreground.rsplit('\\').next().unwrap_or(&foreground);
    live.iter().find(|session| {
        let expected_path = normalize_path(&session.exe_path);
        if !expected_path.is_empty() && expected_path == foreground {
            return true;
        }
        let expected_exe = normalize_path(&session.exe);
        if expected_exe.is_empty() || expected_exe.starts_with("steam:") {
            return false;
        }
        let expected_name = expected_exe.rsplit('\\').next().unwrap_or(&expected_exe);
        !expected_name.is_empty() && expected_name == foreground_exe
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
fn normalize_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch == '/' {
            out.push('\\');
        } else {
            out.extend(ch.to_lowercase());
        }
    }
    out
}

#[cfg_attr(not(windows), allow(dead_code))]
fn save_png(
    root: &Path,
    game: &str,
    session_id: &str,
    rgba: image::RgbaImage,
) -> Result<Screenshot, String> {
    let dir = screenshot_dir(root, game);
    std::fs::create_dir_all(&dir)
        .map_err(|err| format!("could not create screenshot folder: {err}"))?;
    let mut captured_at_ms = chrono::Utc::now().timestamp_millis().max(1);
    let mut file_name = make_file_name(session_id, captured_at_ms);
    while dir.join(&file_name).exists() {
        captured_at_ms += 1;
        file_name = make_file_name(session_id, captured_at_ms);
    }
    let final_path = dir.join(&file_name);
    let temp_path = dir.join(format!("{file_name}.tmp"));
    let saved = image::DynamicImage::ImageRgba8(rgba)
        .save_with_format(&temp_path, image::ImageFormat::Png)
        .map_err(|err| format!("could not write screenshot: {err}"));
    if let Err(err) = saved {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&temp_path, &final_path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(format!("could not finish screenshot: {err}"));
    }
    Ok(Screenshot {
        game: game.to_string(),
        session_id: safe_session_id(session_id),
        captured_at_ms,
        file_name,
    })
}

#[cfg(windows)]
mod platform {
    use super::*;

    use std::ffi::c_void;
    use std::mem::size_of;

    use windows_sys::Win32::Foundation::{CloseHandle, HWND, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
        ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HDC,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible, GA_ROOT,
    };

    // windows-sys 0.101 puts PrintWindow behind the XPS feature. Declaring the
    // one user32 call here avoids adding a feature for a single function.
    #[link(name = "user32")]
    extern "system" {
        fn PrintWindow(hwnd: HWND, hdcblt: HDC, nflags: u32) -> i32;
    }

    const PW_RENDERFULLCONTENT: u32 = 2;
    const MAX_CAPTURE_PIXELS: i64 = 80_000_000;

    pub(super) fn capture(root: &Path, live: &[LiveSession]) -> CaptureOutcome {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return CaptureOutcome::NotTrackedWindow;
        }
        let root_hwnd = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let hwnd = if root_hwnd.is_null() { hwnd } else { root_hwnd };
        if unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
            return CaptureOutcome::NotTrackedWindow;
        }
        let mut pid = 0_u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == 0 || pid == std::process::id() {
            return CaptureOutcome::NotTrackedWindow;
        }
        let Some(path) = process_path(pid) else {
            return CaptureOutcome::NotTrackedWindow;
        };
        let Some(session) = matching_live(live, &path) else {
            return CaptureOutcome::NotTrackedWindow;
        };
        let Some((width, height)) = window_size(hwnd) else {
            return CaptureOutcome::Failed("the game window has no drawable size".into());
        };
        if i64::from(width) * i64::from(height) > MAX_CAPTURE_PIXELS {
            return CaptureOutcome::Failed("the game window is too large to capture safely".into());
        }
        let pixels = match capture_window(hwnd, width, height) {
            Ok(pixels) => pixels,
            Err(reason) => return CaptureOutcome::Failed(reason),
        };
        let Some(image) = image::RgbaImage::from_raw(width as u32, height as u32, pixels) else {
            return CaptureOutcome::Failed("the screenshot pixels were unreadable".into());
        };
        match save_png(root, &session.game, &session.session_id, image) {
            Ok(shot) => CaptureOutcome::Saved(shot),
            Err(reason) => CaptureOutcome::Failed(reason),
        }
    }

    fn process_path(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut buffer = vec![0_u16; 1024];
            let mut len = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len);
            CloseHandle(handle);
            if ok == 0 || len == 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&buffer[..len as usize]))
        }
    }

    fn window_size(hwnd: HWND) -> Option<(i32, i32)> {
        // PrintWindow draws the window's own rectangle, frame included. Use
        // that same rectangle for the bitmap so nothing is cut off at the DPI-
        // scaled edges. Fall back to the DWM frame bounds if the window rect
        // is unavailable or has no area.
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        let got_rect = unsafe { GetWindowRect(hwnd, &mut rect) } != 0
            && rect.right > rect.left
            && rect.bottom > rect.top;
        if !got_rect {
            let got_dwm = unsafe {
                DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                    (&mut rect as *mut RECT).cast::<c_void>(),
                    size_of::<RECT>() as u32,
                )
            } >= 0;
            if !got_dwm {
                return None;
            }
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        (width > 0 && height > 0).then_some((width, height))
    }

    /// Draw the window's own surface into an off-screen bitmap. No screen or
    /// desktop DC is read, only a compatible bitmap for the window.
    fn capture_window(hwnd: HWND, width: i32, height: i32) -> Result<Vec<u8>, String> {
        unsafe {
            let screen_dc = GetDC(std::ptr::null_mut());
            if screen_dc.is_null() {
                return Err("could not open a drawing context".into());
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            let bitmap = CreateCompatibleBitmap(screen_dc, width, height);
            if mem_dc.is_null() || bitmap.is_null() {
                if !mem_dc.is_null() {
                    DeleteDC(mem_dc);
                }
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return Err("could not make a bitmap for the game window".into());
            }
            let old = SelectObject(mem_dc, bitmap);
            let printed = PrintWindow(hwnd, mem_dc, PW_RENDERFULLCONTENT);
            let mut pixels = Vec::new();
            let mut error = None;
            if printed == 0 {
                error = Some("Windows did not return the game window".to_string());
            } else {
                let mut info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: width,
                        biHeight: -height,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: 0,
                        ..BITMAPINFOHEADER::default()
                    },
                    ..Default::default()
                };
                pixels.resize(width as usize * height as usize * 4, 0);
                let lines = GetDIBits(
                    mem_dc,
                    bitmap,
                    0,
                    height as u32,
                    pixels.as_mut_ptr().cast::<c_void>(),
                    &mut info,
                    DIB_RGB_COLORS,
                );
                if lines == 0 {
                    error = Some("the game window pixels could not be read".to_string());
                }
            }
            SelectObject(mem_dc, old);
            DeleteObject(bitmap);
            DeleteDC(mem_dc);
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            if let Some(reason) = error {
                return Err(reason);
            }
            // GDI returns B,G,R,A bytes. Force opaque alpha so an unused alpha
            // channel in the window surface cannot make the PNG transparent.
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
                pixel[3] = 255;
            }
            Ok(pixels)
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;

    #[cfg_attr(not(windows), allow(dead_code))]
    pub(super) fn capture(_root: &Path, _live: &[LiveSession]) -> CaptureOutcome {
        CaptureOutcome::Unsupported
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(game: &str, session_id: &str, exe: &str, exe_path: &str) -> LiveSession {
        LiveSession {
            game: game.into(),
            start: "2026-12-25T12:00:00Z".into(),
            session_id: session_id.into(),
            exe: exe.into(),
            exe_path: exe_path.into(),
        }
    }

    fn temp_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!("gh-shots-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp root");
        root
    }

    fn seed_png(root: &Path, game: &str, session: &str, millis: i64) {
        let dir = screenshot_dir(root, game);
        std::fs::create_dir_all(&dir).expect("shot dir");
        let bytes = [137_u8, 80, 78, 71, 13, 10, 26, 10];
        std::fs::write(dir.join(make_file_name(session, millis)), bytes).expect("seed file");
    }

    #[test]
    fn game_keys_are_safe_and_keep_similar_names_apart() {
        let a = game_key("ELDEN RING");
        assert_eq!(a, game_key("elden ring"));
        assert!(a.starts_with("elden-ring-"), "{a}");
        assert!(a.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        assert_ne!(game_key("A/B"), game_key("A:B"));
        let odd = game_key("../../private");
        assert!(!odd.contains(".."));
        assert!(!odd.contains('/'));
        assert!(!odd.contains('\\'));
        let empty = game_key("   ");
        assert!(empty.starts_with("game-"), "{empty}");
    }

    #[test]
    fn screenshot_names_round_trip_and_reject_strays() {
        let name = make_file_name("abc-123", 1766664000123);
        assert_eq!(name, "abc-123__1766664000123.png");
        assert_eq!(
            parse_file_name(&name),
            Some(("abc-123".to_string(), 1766664000123))
        );
        assert_eq!(make_file_name("", 5), "session__5.png");
        assert_eq!(parse_file_name("notes.png"), None);
        assert_eq!(parse_file_name("abc__x.png"), None);
        assert_eq!(parse_file_name("../abc__5.png"), None);
        assert_eq!(parse_file_name("abc__0.png"), None);
    }

    #[test]
    fn load_lists_valid_shots_newest_first_and_delete_removes_only_one() {
        let root = temp_root();
        seed_png(&root, "Hades II", "s1", 1_000);
        seed_png(&root, "Hades II", "s2", 3_000);
        seed_png(&root, "Hades II", "s3", 2_000);
        std::fs::write(screenshot_dir(&root, "Hades II").join("readme.txt"), "x").unwrap();
        let shots = load_screenshots(&root, "Hades II");
        assert_eq!(shots.len(), 3);
        assert_eq!(shots[0].session_id, "s2");
        assert_eq!(shots[1].session_id, "s3");
        assert_eq!(shots[2].session_id, "s1");
        delete_screenshot(&root, &shots[0]).expect("delete newest");
        let left = load_screenshots(&root, "Hades II");
        assert_eq!(left.len(), 2);
        assert!(left.iter().all(|shot| shot.session_id != "s2"));
        assert!(delete_screenshot(&root, &shots[0]).is_err());
        let stray = Screenshot {
            game: "Hades II".into(),
            session_id: "x".into(),
            captured_at_ms: 1,
            file_name: "../config.json".into(),
        };
        assert!(delete_screenshot(&root, &stray).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn foreground_matching_requires_the_live_tracked_executable() {
        let sessions = vec![
            live(
                "Elden Ring",
                "s-elden",
                "eldenring.exe",
                r"C:\Games\Elden Ring\Game\eldenring.exe",
            ),
            live("Manual Game", "s-manual", "", ""),
        ];
        let matched = matching_live(&sessions, r"c:\games\elden ring\game\ELDENRING.EXE")
            .expect("same exe path on another case");
        assert_eq!(matched.session_id, "s-elden");
        assert!(matching_live(&sessions, r"C:\Windows\System32\notepad.exe").is_none());
        assert!(matching_live(&sessions, "").is_none());
        // The exe name fallback works when the saved path is missing.
        let fallback = vec![live("Game", "s-fallback", "game.exe", "")];
        assert!(matching_live(&fallback, r"D:\Elsewhere\GAME.EXE").is_some());
        // A manual session has no executable, so it can never match a window.
        assert!(matching_live(&sessions[1..], r"C:\Games\game.exe").is_none());
    }

    #[test]
    fn a_disabled_setting_or_no_live_game_never_captures() {
        let root = temp_root();
        let shared = Shared::new(
            crate::config::AppPaths { root: root.clone() },
            crate::config::Config::default(),
            crate::config::GameList::load(root.join("games.json")),
            crate::store::SessionStore::load(root.join("sessions.json")),
        );
        assert_eq!(requested(&shared), CaptureOutcome::Disabled);
        shared.update_config(|config| config.set_enabled(Setting::ScreenshotCapture, true));
        assert_eq!(requested(&shared), CaptureOutcome::NoTrackedGame);
        let _ = std::fs::remove_dir_all(root);
    }
}
