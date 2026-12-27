//! Window size, position and maximized state saved between runs.
//!
//! The desktop window writes its last inner size, outer position and
//! maximized flag to `window.json` under the data folder. On the next launch
//! the saved values are clamped to a visible monitor before they are used. A missing, corrupt
//! or impossible value falls back to the default 1320x900 size, centered by
//! the window manager. A saved size below the minimum is raised to the
//! minimum and a saved size above the maximum is lowered to the maximum, so
//! an extreme value can never reach the window or the graphics driver.
//! Opening from the tray always maximizes the window while keeping the last
//! normal size and position for the Restore button and the size guard.

use std::fs;
use std::path::Path;

use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};

pub const DEFAULT_SIZE: Vec2 = Vec2::new(1320.0, 900.0);
pub const MIN_SIZE: Vec2 = Vec2::new(640.0, 600.0);
/// Largest window size the app allows, in egui points. It matches an 8K
/// display (7680x4320). Windows can resize a window to 32767 px or more, and
/// the OpenGL driver on the test PC crashed when the window reached such a
/// height. The limit is given to the window manager and applied to every
/// saved value, so an extreme size is refused before the window gets it.
pub const MAX_SIZE: Vec2 = Vec2::new(7680.0, 4320.0);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
    #[serde(default)]
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: DEFAULT_SIZE.x,
            height: DEFAULT_SIZE.y,
            x: None,
            y: None,
            maximized: false,
        }
    }
}

impl WindowState {
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.width, self.height)
    }

    pub fn position(&self) -> Option<Pos2> {
        match (self.x, self.y) {
            (Some(x), Some(y)) => Some(pos2(x, y)),
            _ => None,
        }
    }

    /// Keep only values that can describe a real window. A saved size below
    /// the minimum is raised to the minimum and one above the maximum is
    /// lowered to the maximum; a position needs both numbers and they must
    /// be finite, otherwise the window manager places the window as on a
    /// first run.
    pub fn sanitized(self) -> Option<Self> {
        if !self.width.is_finite()
            || !self.height.is_finite()
            || self.width <= 0.0
            || self.height <= 0.0
        {
            return None;
        }
        let width = self.width.clamp(MIN_SIZE.x, MAX_SIZE.x);
        let height = self.height.clamp(MIN_SIZE.y, MAX_SIZE.y);
        let (x, y) = match (self.x, self.y) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() => (Some(x), Some(y)),
            _ => (None, None),
        };
        Some(Self {
            width,
            height,
            x,
            y,
            maximized: self.maximized,
        })
    }
}

/// Read the saved window state. A missing file is a normal first run. A bad
/// file is logged and ignored, so the default window still opens.
pub fn load(path: &Path) -> WindowState {
    let Ok(text) = fs::read_to_string(path) else {
        return WindowState::default();
    };
    match serde_json::from_str::<WindowState>(&text)
        .ok()
        .and_then(WindowState::sanitized)
    {
        Some(state) => state,
        None => {
            log::warn!(
                "ignoring bad window state in {}; using the default window",
                path.display()
            );
            WindowState::default()
        }
    }
}

/// Write the state through a temporary file so a stop in the middle never
/// leaves a half-written `window.json`.
pub fn save(path: &Path, state: &WindowState) {
    let Some(state) = state.sanitized() else {
        return;
    };
    let Ok(text) = serde_json::to_string_pretty(&state) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    let write = || -> std::io::Result<()> {
        fs::write(&tmp, text + "\n")?;
        fs::rename(&tmp, path)
    };
    if let Err(err) = write() {
        let _ = fs::remove_file(&tmp);
        log::warn!("could not save window state: {err}");
    }
}

/// Combine the live window rect with the saved state. While the window is
/// maximized its rect covers the whole monitor, so the last normal size and
/// position are kept. The maximized flag always comes from the live window.
pub fn merge_live(live: WindowState, saved: WindowState) -> WindowState {
    if live.maximized {
        WindowState {
            maximized: true,
            ..saved.sanitized().unwrap_or_default()
        }
    } else {
        WindowState {
            maximized: false,
            ..live
        }
    }
}

/// State used when the tray opens the dashboard. It always maximizes the
/// window, like the maximize button, even when the saved state was normal.
/// The saved normal size and position stay so the Restore button and the
/// saved-size guard still have the real window values.
pub fn tray_open(saved: WindowState) -> WindowState {
    let mut state = saved.sanitized().unwrap_or_default();
    state.maximized = true;
    state
}

/// Show and focus the existing Game Hours window. On Windows this restores a
/// minimized window, maximizes it above other programs and raises it to the
/// front. Linux uses wmctrl/xdotool on X11 or XWayland; a pure Wayland session
/// may refuse the request. macOS uses System Events, which needs the user's
/// Automation permission. Returns false when the window cannot be raised.
#[cfg(windows)]
pub fn reveal_existing_window() -> bool {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, FindWindowW, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
        SetForegroundWindow, SetWindowPos, ShowWindow, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE,
        SWP_NOSIZE, SWP_SHOWWINDOW, SW_MAXIMIZE, SW_RESTORE,
    };

    unsafe fn raise(hwnd: HWND) {
        let foreground = GetForegroundWindow();
        let foreground_thread = if foreground.is_null() {
            0
        } else {
            GetWindowThreadProcessId(foreground, std::ptr::null_mut())
        };
        let current_thread = GetCurrentThreadId();
        let attached = foreground_thread != 0
            && foreground_thread != current_thread
            && AttachThreadInput(current_thread, foreground_thread, 1) != 0;
        // A topmost/not-topmost pass lifts the window above other programs.
        // SetForegroundWindow alone is often refused by Windows.
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        SetWindowPos(
            hwnd,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        if attached {
            AttachThreadInput(current_thread, foreground_thread, 0);
        }
    }

    let title = "Game Hours\0".encode_utf16().collect::<Vec<_>>();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd.is_null() {
            return false;
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        ShowWindow(hwnd, SW_MAXIMIZE);
        raise(hwnd);
        true
    }
}

#[cfg(target_os = "linux")]
pub fn reveal_existing_window() -> bool {
    use std::process::Command;
    // wmctrl is the simplest X11/XWayland helper when installed.
    if let Ok(status) = Command::new("wmctrl").args(["-a", "Game Hours"]).status() {
        if status.success() {
            return true;
        }
    }
    let search = Command::new("xdotool")
        .args(["search", "--onlyvisible", "--name", "^Game Hours$"])
        .output();
    let Ok(search) = search else {
        return false;
    };
    if !search.status.success() {
        return false;
    }
    let Some(id) = String::from_utf8_lossy(&search.stdout)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
    else {
        return false;
    };
    Command::new("xdotool")
        .args(["windowactivate", "--sync", &id])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
pub fn reveal_existing_window() -> bool {
    use std::process::Command;
    // Find the first Game Hours process, not this second instance, then ask
    // System Events to bring it forward. Without permission this returns false.
    let own = std::process::id().to_string();
    let pids = Command::new("pgrep").args(["-x", "gamehours"]).output();
    let Ok(pids) = pids else {
        return false;
    };
    let Some(pid) = String::from_utf8_lossy(&pids.stdout)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && *line != own)
        .map(str::to_string)
    else {
        return false;
    };
    let script = format!(
        "tell application \"System Events\" to set frontmost of first process whose unix id is {pid} to true"
    );
    Command::new("osascript")
        .args(["-e", &script])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn reveal_existing_window() -> bool {
    false
}

/// Monitor rectangles in egui points, read from the native window. The
/// primary monitor comes first on Windows. Without a native window this is
/// empty and the saved position is dropped.
pub fn native_monitors(frame: &eframe::Frame) -> Vec<Rect> {
    let Some(window) = frame.winit_window() else {
        return Vec::new();
    };
    let scale = window.scale_factor() as f32;
    if !scale.is_finite() || scale <= 0.0 {
        return Vec::new();
    }
    window
        .available_monitors()
        .map(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            Rect::from_min_size(
                pos2(position.x as f32 / scale, position.y as f32 / scale),
                vec2(size.width as f32 / scale, size.height as f32 / scale),
            )
        })
        .collect()
}

fn overlap_area(a: Rect, b: Rect) -> f32 {
    let width = (a.max.x.min(b.max.x) - a.min.x.max(b.min.x)).max(0.0);
    let height = (a.max.y.min(b.max.y) - a.min.y.max(b.min.y)).max(0.0);
    width * height
}

/// Clamp the saved window to a visible monitor. Monitors are in egui points,
/// with the primary monitor first. A window that touches a monitor stays on
/// that monitor (the one with the largest overlap). A window that touches no
/// monitor moves to the primary monitor. With no saved position the size is
/// capped to the largest monitor and the window manager places it.
pub fn clamp_to_monitors(state: WindowState, monitors: &[Rect]) -> WindowState {
    let Some(mut state) = state.sanitized() else {
        return WindowState::default();
    };
    if monitors.is_empty() {
        state.x = None;
        state.y = None;
        return state;
    }
    if let (Some(x), Some(y)) = (state.x, state.y) {
        let window = Rect::from_min_size(pos2(x, y), vec2(state.width, state.height));
        let best = monitors
            .iter()
            .max_by(|a, b| {
                overlap_area(**a, window)
                    .partial_cmp(&overlap_area(**b, window))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .filter(|monitor| overlap_area(**monitor, window) > 0.0)
            .unwrap_or(&monitors[0]);
        state.width = state.width.min(best.width().max(MIN_SIZE.x));
        state.height = state.height.min(best.height().max(MIN_SIZE.y));
        let max_x = (best.right() - state.width).max(best.left());
        let max_y = (best.bottom() - state.height).max(best.top());
        state.x = Some(x.clamp(best.left(), max_x));
        state.y = Some(y.clamp(best.top(), max_y));
    } else {
        let max_width = monitors
            .iter()
            .map(Rect::width)
            .fold(0.0_f32, f32::max)
            .max(MIN_SIZE.x);
        let max_height = monitors
            .iter()
            .map(Rect::height)
            .fold(0.0_f32, f32::max)
            .max(MIN_SIZE.y);
        state.width = state.width.min(max_width);
        state.height = state.height.min(max_height);
    }
    state
}

/// Size to request when a live window is larger than the largest monitor in
/// one or both directions. A window that already fits returns `None`.
///
/// Windows can resize a window past the monitor size, for example with a
/// direct `SetWindowPos` or `MoveWindow` call. Drawing such a frame is what
/// crashed the OpenGL driver, so the window is pulled back to the monitor.
pub fn limit_live_size(current: Vec2, ceiling: Vec2) -> Option<Vec2> {
    if !current.x.is_finite()
        || !current.y.is_finite()
        || !ceiling.x.is_finite()
        || !ceiling.y.is_finite()
        || ceiling.x <= 0.0
        || ceiling.y <= 0.0
    {
        return None;
    }
    if current.x > ceiling.x + 1.0 || current.y > ceiling.y + 1.0 {
        Some(vec2(current.x.min(ceiling.x), current.y.min(ceiling.y)))
    } else {
        None
    }
}

/// Stop Windows before it applies a window size above `MAX_SIZE`.
///
/// `ViewportBuilder::with_max_inner_size` sets the maximum track size, but a
/// direct `SetWindowPos` or `MoveWindow` call from another program can still
/// make the window 32767 px tall. The OpenGL driver on the test PC crashed on
/// such a window. This subclass hook lowers the proposed size in
/// `WM_WINDOWPOSCHANGING`, so the window never becomes that large.
#[cfg(windows)]
pub fn install_size_guard() {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SWP_NOSIZE, WINDOWPOS, WM_WINDOWPOSCHANGING,
    };

    const SUBCLASS_ID: usize = 0x4748_5753;

    unsafe extern "system" fn clamp_window_pos(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        if msg == WM_WINDOWPOSCHANGING && lparam != 0 {
            let pos = lparam as *mut WINDOWPOS;
            if ((*pos).flags & SWP_NOSIZE) == 0 {
                let (max_width, max_height) = max_outer_size(hwnd);
                if (*pos).cx > max_width {
                    (*pos).cx = max_width;
                }
                if (*pos).cy > max_height {
                    (*pos).cy = max_height;
                }
            }
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    unsafe fn max_outer_size(hwnd: HWND) -> (i32, i32) {
        use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            AdjustWindowRectEx, GetWindowLongPtrW, GWL_EXSTYLE, GWL_STYLE,
        };
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: (MAX_SIZE.x * scale).round() as i32,
            bottom: (MAX_SIZE.y * scale).round() as i32,
        };
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        AdjustWindowRectEx(&mut rect, style, 0, ex_style);
        (
            (rect.right - rect.left).max(1),
            (rect.bottom - rect.top).max(1),
        )
    }

    let title = "Game Hours\0".encode_utf16().collect::<Vec<_>>();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !hwnd.is_null() {
            SetWindowSubclass(hwnd, Some(clamp_window_pos), SUBCLASS_ID, 0);
        }
    }
}

#[cfg(not(windows))]
pub fn install_size_guard() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }

    #[test]
    fn default_window_is_the_documented_size_and_centered() {
        let state = WindowState::default();
        assert_eq!(state.size(), vec2(1320.0, 900.0));
        assert_eq!(state.position(), None);
        assert_eq!(state.sanitized(), Some(state));
    }

    #[test]
    fn bad_values_fall_back_and_small_sizes_are_raised() {
        assert_eq!(
            WindowState {
                width: 0.0,
                height: 800.0,
                x: None,
                y: None,
                maximized: false,
            }
            .sanitized(),
            None
        );
        assert_eq!(
            WindowState {
                width: -5.0,
                height: 800.0,
                x: None,
                y: None,
                maximized: false,
            }
            .sanitized(),
            None
        );
        assert_eq!(
            WindowState {
                width: f32::NAN,
                height: 800.0,
                x: None,
                y: None,
                maximized: false,
            }
            .sanitized(),
            None
        );
        let small = WindowState {
            width: 200.0,
            height: 100.0,
            x: Some(10.0),
            y: Some(20.0),
            maximized: false,
        }
        .sanitized()
        .expect("small but valid size");
        assert_eq!(small.width, MIN_SIZE.x);
        assert_eq!(small.height, MIN_SIZE.y);
        assert_eq!(small.x, Some(10.0));
        let half_pos = WindowState {
            width: 900.0,
            height: 700.0,
            x: Some(50.0),
            y: None,
            maximized: false,
        }
        .sanitized()
        .expect("size is fine");
        assert_eq!(half_pos.position(), None, "a single coordinate is ignored");
        let bad_pos = WindowState {
            width: 900.0,
            height: 700.0,
            x: Some(f32::INFINITY),
            y: Some(0.0),
            maximized: false,
        }
        .sanitized()
        .expect("size is fine");
        assert_eq!(bad_pos.position(), None);
    }

    #[test]
    fn extreme_sizes_are_capped_to_the_maximum() {
        let tall = WindowState {
            width: 640.0,
            height: 65496.0,
            x: Some(100.0),
            y: Some(60.0),
            maximized: false,
        }
        .sanitized()
        .expect("finite size");
        assert_eq!(tall.width, 640.0);
        assert_eq!(tall.height, MAX_SIZE.y);
        assert_eq!(tall.x, Some(100.0));
        assert_eq!(tall.y, Some(60.0));

        let both = WindowState {
            width: 32767.0,
            height: 32767.0,
            x: None,
            y: None,
            maximized: false,
        }
        .sanitized()
        .expect("finite size");
        assert_eq!(both.width, MAX_SIZE.x);
        assert_eq!(both.height, MAX_SIZE.y);

        // A file saved by a crash at an extreme size loads as the capped size.
        let dir = std::env::temp_dir().join(format!("gh-window-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("window.json");
        fs::write(
            &path,
            r#"{"width":640.0,"height":65496.0,"x":100.0,"y":60.0}"#,
        )
        .expect("extreme file");
        let loaded = load(&path);
        assert_eq!(loaded.width, 640.0);
        assert_eq!(loaded.height, MAX_SIZE.y);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn oversized_live_window_is_pulled_back_to_the_monitor() {
        let monitor = Vec2::new(1920.0, 1080.0);
        assert_eq!(
            limit_live_size(Vec2::new(640.0, 4320.0), monitor),
            Some(Vec2::new(640.0, 1080.0))
        );
        assert_eq!(
            limit_live_size(Vec2::new(7680.0, 4320.0), monitor),
            Some(monitor)
        );
        assert_eq!(limit_live_size(Vec2::new(640.0, 600.0), monitor), None);
        assert_eq!(limit_live_size(monitor, monitor), None);
        assert_eq!(limit_live_size(Vec2::new(f32::NAN, 600.0), monitor), None);
    }

    #[test]
    fn missing_or_bad_file_uses_the_default() {
        let dir = std::env::temp_dir().join(format!("gh-window-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("window.json");
        assert_eq!(load(&path), WindowState::default());
        fs::write(&path, "{not json").expect("bad file");
        assert_eq!(load(&path), WindowState::default());
        fs::write(&path, r#"{"width":0,"height":0,"x":10,"y":20}"#).expect("zero file");
        assert_eq!(load(&path), WindowState::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn maximized_state_round_trips_and_old_files_default_to_normal() {
        let dir = std::env::temp_dir().join(format!("gh-window-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("window.json");
        let state = WindowState {
            width: 1100.0,
            height: 720.0,
            x: Some(120.0),
            y: Some(80.0),
            maximized: true,
        };
        save(&path, &state);
        assert_eq!(load(&path), state);
        fs::write(&path, r#"{"width":900.0,"height":700.0,"x":10.0,"y":20.0}"#)
            .expect("old file without maximized");
        let old = load(&path);
        assert!(!old.maximized);
        assert_eq!(old.width, 900.0);
        assert_eq!(old.height, 700.0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn tray_open_always_maximizes_and_keeps_the_saved_normal_size() {
        let saved = WindowState {
            width: 900.0,
            height: 700.0,
            x: Some(120.0),
            y: Some(80.0),
            maximized: false,
        };
        let opened = tray_open(saved);
        assert!(opened.maximized, "tray open must always maximize");
        assert_eq!(opened.width, 900.0);
        assert_eq!(opened.height, 700.0);
        assert_eq!(opened.position(), saved.position());

        let fresh = tray_open(WindowState::default());
        assert!(fresh.maximized);
        assert_eq!(fresh.size(), DEFAULT_SIZE);

        let already = tray_open(WindowState {
            maximized: true,
            ..saved
        });
        assert!(already.maximized);
        assert_eq!(already.size(), saved.size());

        let extreme = tray_open(WindowState {
            width: 640.0,
            height: 65496.0,
            x: Some(10.0),
            y: Some(20.0),
            maximized: false,
        });
        assert!(extreme.maximized);
        assert_eq!(extreme.width, 640.0);
        assert_eq!(extreme.height, MAX_SIZE.y);

        let tiny = tray_open(WindowState {
            width: 200.0,
            height: 100.0,
            x: None,
            y: None,
            maximized: false,
        });
        assert!(tiny.maximized);
        assert_eq!(tiny.size(), MIN_SIZE);

        let dir = std::env::temp_dir().join(format!("gh-window-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("window.json");
        save(&path, &opened);
        let loaded = load(&path);
        assert!(loaded.maximized);
        assert_eq!(loaded.size(), saved.size());
        assert_eq!(loaded.position(), saved.position());
        let clamped = clamp_to_monitors(loaded, &[monitor(0.0, 0.0, 1920.0, 1080.0)]);
        assert!(clamped.maximized);
        assert_eq!(clamped.size(), saved.size());
        assert_eq!(clamped.position(), saved.position());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn maximized_live_rect_keeps_the_last_normal_size_and_position() {
        let saved = WindowState {
            width: 1100.0,
            height: 720.0,
            x: Some(120.0),
            y: Some(80.0),
            maximized: false,
        };
        let live_max = WindowState {
            width: 1920.0,
            height: 1040.0,
            x: Some(0.0),
            y: Some(0.0),
            maximized: true,
        };
        let merged = merge_live(live_max, saved);
        assert!(merged.maximized);
        assert_eq!(merged.width, 1100.0);
        assert_eq!(merged.height, 720.0);
        assert_eq!(merged.position(), saved.position());
        let live_normal = WindowState {
            width: 1000.0,
            height: 700.0,
            x: Some(50.0),
            y: Some(60.0),
            maximized: false,
        };
        let merged = merge_live(live_normal, merged);
        assert!(!merged.maximized);
        assert_eq!(merged.width, 1000.0);
        assert_eq!(merged.position(), live_normal.position());
    }

    #[test]
    fn saved_state_round_trips() {
        let dir = std::env::temp_dir().join(format!("gh-window-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("window.json");
        let state = WindowState {
            width: 1100.0,
            height: 720.0,
            x: Some(120.0),
            y: Some(80.0),
            maximized: false,
        };
        save(&path, &state);
        assert_eq!(load(&path), state);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn offscreen_window_is_moved_onto_the_primary_monitor() {
        let monitors = [monitor(0.0, 0.0, 1920.0, 1080.0)];
        let state = WindowState {
            width: 1100.0,
            height: 700.0,
            x: Some(5000.0),
            y: Some(-400.0),
            maximized: false,
        };
        let clamped = clamp_to_monitors(state, &monitors);
        assert_eq!(clamped.x, Some(820.0), "right edge sits on the monitor");
        assert_eq!(clamped.y, Some(0.0), "top edge sits on the monitor");
        assert_eq!(clamped.width, 1100.0);
    }

    #[test]
    fn a_window_on_a_second_monitor_keeps_its_negative_position() {
        let monitors = [
            monitor(0.0, 0.0, 1920.0, 1080.0),
            monitor(-1920.0, 0.0, 1920.0, 1080.0),
        ];
        let state = WindowState {
            width: 1000.0,
            height: 700.0,
            x: Some(-1500.0),
            y: Some(100.0),
            maximized: false,
        };
        let clamped = clamp_to_monitors(state, &monitors);
        assert_eq!(clamped.x, Some(-1500.0));
        assert_eq!(clamped.y, Some(100.0));
    }

    #[test]
    fn size_is_capped_to_the_monitor_and_the_minimum_is_kept() {
        let monitors = [monitor(0.0, 0.0, 1366.0, 768.0)];
        let huge = clamp_to_monitors(
            WindowState {
                width: 4000.0,
                height: 3000.0,
                x: Some(100.0),
                y: Some(100.0),
                maximized: false,
            },
            &monitors,
        );
        assert_eq!(huge.width, 1366.0);
        assert_eq!(huge.height, 768.0);
        assert_eq!(huge.x, Some(0.0));
        assert_eq!(huge.y, Some(0.0));

        let tiny = [monitor(0.0, 0.0, 500.0, 400.0)];
        let kept = clamp_to_monitors(
            WindowState {
                width: 800.0,
                height: 700.0,
                x: Some(40.0),
                y: Some(40.0),
                maximized: false,
            },
            &tiny,
        );
        assert_eq!(kept.width, MIN_SIZE.x);
        assert_eq!(kept.height, MIN_SIZE.y);
        assert_eq!(kept.x, Some(0.0));
        assert_eq!(kept.y, Some(0.0));
    }

    #[test]
    fn no_saved_position_stays_centered_and_unknown_monitors_drop_position() {
        let monitors = [monitor(0.0, 0.0, 1920.0, 1080.0)];
        let centered = clamp_to_monitors(
            WindowState {
                width: 3000.0,
                height: 800.0,
                x: None,
                y: None,
                maximized: false,
            },
            &monitors,
        );
        assert_eq!(centered.position(), None);
        assert_eq!(centered.width, 1920.0);
        assert_eq!(centered.height, 800.0);

        let unknown = clamp_to_monitors(
            WindowState {
                width: 1000.0,
                height: 700.0,
                x: Some(100.0),
                y: Some(100.0),
                maximized: false,
            },
            &[],
        );
        assert_eq!(unknown.position(), None);
        assert_eq!(unknown.width, 1000.0);
    }
}
