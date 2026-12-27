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
    use std::time::{Duration, Instant};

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
        let (width, height, pixels) = match capture_window_wgc(hwnd) {
            Ok(capture) => capture,
            Err(err) => {
                log::debug!("Windows Graphics Capture fallback to PrintWindow: {err}");
                let Some((width, height)) = window_size(hwnd) else {
                    return CaptureOutcome::Failed("the game window has no drawable size".into());
                };
                if i64::from(width) * i64::from(height) > MAX_CAPTURE_PIXELS {
                    return CaptureOutcome::Failed(
                        "the game window is too large to capture safely".into(),
                    );
                }
                let pixels = match capture_window(hwnd, width, height) {
                    Ok(pixels) => pixels,
                    Err(reason) => return CaptureOutcome::Failed(reason),
                };
                (width as u32, height as u32, pixels)
            }
        };
        let Some(image) = image::RgbaImage::from_raw(width, height, pixels) else {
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

    /// Windows Graphics Capture of one window. It requests half-float HDR
    /// frames first (Windows 11) and tone maps them to SDR with ACES, so HDR
    /// games do not save washed out. On systems without float capture it uses
    /// the normal BGRA8 SDR capture. The caller falls back to PrintWindow when
    /// the capture API is unavailable for this window.
    fn capture_window_wgc(hwnd: HWND) -> Result<(u32, u32, Vec<u8>), String> {
        use windows::core::Interface;
        use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
        use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
        use windows::Graphics::DirectX::DirectXPixelFormat;
        use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
        use windows::Win32::Graphics::Direct3D11::{
            D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        };
        use windows::Win32::Graphics::Dxgi::IDXGIDevice;
        use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
        use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
        use windows::UI::WindowId;

        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        if !matches!(
            windows::Graphics::Capture::GraphicsCaptureSession::IsSupported(),
            Ok(true)
        ) {
            return Err("Windows Graphics Capture is not supported".into());
        }
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                7,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map_err(|err| format!("D3D11 device failed: {err}"))?;
        let device = device.ok_or_else(|| "D3D11 device missing".to_string())?;
        let context = context.ok_or_else(|| "D3D11 context missing".to_string())?;
        let dxgi: IDXGIDevice = device
            .cast()
            .map_err(|err| format!("DXGI device failed: {err}"))?;
        let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
            .map_err(|err| format!("WinRT device failed: {err}"))?;
        let direct: IDirect3DDevice = inspectable
            .cast()
            .map_err(|err| format!("WinRT device cast failed: {err}"))?;
        let item = GraphicsCaptureItem::TryCreateFromWindowId(WindowId {
            Value: hwnd as usize as u64,
        })
        .map_err(|err| format!("window capture item failed: {err}"))?;
        let size = item
            .Size()
            .map_err(|err| format!("capture size failed: {err}"))?;
        if size.Width <= 0 || size.Height <= 0 {
            return Err("capture size is empty".into());
        }
        if i64::from(size.Width) * i64::from(size.Height) > MAX_CAPTURE_PIXELS {
            return Err("window is too large".into());
        }
        let (pool, hdr) = match Direct3D11CaptureFramePool::CreateFreeThreaded(
            &direct,
            DirectXPixelFormat::R16G16B16A16Float,
            2,
            size,
        ) {
            Ok(pool) => (pool, true),
            Err(_) => (
                Direct3D11CaptureFramePool::CreateFreeThreaded(
                    &direct,
                    DirectXPixelFormat::B8G8R8A8UIntNormalized,
                    2,
                    size,
                )
                .map_err(|err| format!("frame pool failed: {err}"))?,
                false,
            ),
        };
        let session = pool
            .CreateCaptureSession(&item)
            .map_err(|err| format!("capture session failed: {err}"))?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        session
            .StartCapture()
            .map_err(|err| format!("start capture failed: {err}"))?;
        let deadline = Instant::now() + Duration::from_secs(3);
        let frame = loop {
            match pool.TryGetNextFrame() {
                Ok(frame) => break frame,
                Err(_) => {
                    if Instant::now() >= deadline {
                        let _ = session.Close();
                        let _ = pool.Close();
                        return Err("no capture frame arrived".into());
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        };
        let copied = copy_capture_frame(&device, &context, &frame, hdr);
        let _ = frame.Close();
        let _ = session.Close();
        let _ = pool.Close();
        copied
    }

    fn copy_capture_frame(
        device: &windows::Win32::Graphics::Direct3D11::ID3D11Device,
        context: &windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
        frame: &windows::Graphics::Capture::Direct3D11CaptureFrame,
        hdr: bool,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        use windows::core::Interface;
        use windows::Win32::Graphics::Direct3D11::{
            ID3D11Texture2D, D3D11_CPU_ACCESS_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
            D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
        };
        use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
        let surface = frame
            .Surface()
            .map_err(|err| format!("frame surface failed: {err}"))?;
        let access: IDirect3DDxgiInterfaceAccess = surface
            .cast()
            .map_err(|err| format!("frame interface failed: {err}"))?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }
            .map_err(|err| format!("frame texture failed: {err}"))?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut desc) };
        if desc.Width == 0 || desc.Height == 0 {
            return Err("captured texture is empty".into());
        }
        let mut staging_desc = desc;
        staging_desc.Usage = D3D11_USAGE_STAGING;
        staging_desc.BindFlags = 0;
        staging_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        staging_desc.MiscFlags = 0;
        staging_desc.ArraySize = 1;
        staging_desc.MipLevels = 1;
        staging_desc.SampleDesc.Count = 1;
        staging_desc.SampleDesc.Quality = 0;
        let mut staging: Option<ID3D11Texture2D> = None;
        unsafe { device.CreateTexture2D(&staging_desc, None, Some(&mut staging)) }
            .map_err(|err| format!("staging texture failed: {err}"))?;
        let staging = staging.ok_or_else(|| "staging texture missing".to_string())?;
        unsafe {
            context.CopyResource(&staging, &texture);
        }
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe { context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }
            .map_err(|err| format!("frame map failed: {err}"))?;
        let width = desc.Width;
        let height = desc.Height;
        let row_pitch = mapped.RowPitch as usize;
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        let result = if hdr {
            let mut ok = true;
            for row in 0..height as usize {
                let converted = unsafe {
                    let start = mapped.pData as *const u8;
                    let row_bytes =
                        std::slice::from_raw_parts(start.add(row * row_pitch), width as usize * 8);
                    hdr_half_float_to_rgba8(row_bytes)
                };
                if converted.len() != width as usize * 4 {
                    ok = false;
                    break;
                }
                pixels.extend_from_slice(&converted);
            }
            if ok {
                Ok((width, height, pixels))
            } else {
                Err("HDR frame conversion failed".to_string())
            }
        } else {
            let row_bytes = width as usize * 4;
            for row in 0..height as usize {
                let start = mapped.pData as *const u8;
                let slice =
                    unsafe { std::slice::from_raw_parts(start.add(row * row_pitch), row_bytes) };
                for texel in slice.as_chunks::<4>().0 {
                    pixels.extend_from_slice(&[texel[2], texel[1], texel[0], 255]);
                }
            }
            Ok((width, height, pixels))
        };
        unsafe {
            context.Unmap(&staging, 0);
        }
        result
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

// --------------------------------------------------------------- markup & HDR

/// One markup operation on a screenshot, in normalized 0..1 image coordinates
/// so it stays correct at any resolution.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Markup {
    Box {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [u8; 3],
    },
    Arrow {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: [u8; 3],
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        color: [u8; 3],
    },
}

impl Markup {
    pub fn color_rgb(color: [u8; 3]) -> image::Rgba<u8> {
        image::Rgba([color[0], color[1], color[2], 255])
    }
}

pub const MARKUP_YELLOW: [u8; 3] = [255, 210, 63];
pub const MARKUP_WHITE: [u8; 3] = [255, 255, 255];

fn clamp01(value: f32) -> f32 {
    if !value.is_finite() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

fn paint_rect(
    buffer: &mut image::RgbaImage,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: image::Rgba<u8>,
) {
    let (iw, ih) = (buffer.width() as i32, buffer.height() as i32);
    for py in y.max(0)..(y + h).min(ih) {
        for px in x.max(0)..(x + w).min(iw) {
            buffer.put_pixel(px as u32, py as u32, color);
        }
    }
}

fn draw_thick_line(
    buffer: &mut image::RgbaImage,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    thickness: i32,
    color: image::Rgba<u8>,
) {
    let steps = ((x2 - x1).abs().max((y2 - y1).abs()) * 1.5).ceil().max(1.0) as i32;
    let half = (thickness / 2).max(0);
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let x = (x1 + (x2 - x1) * t).round() as i32;
        let y = (y1 + (y2 - y1) * t).round() as i32;
        paint_rect(buffer, x - half, y - half, thickness, thickness, color);
    }
}

/// Tiny 5x7 pixel font for uppercase A-Z, digits and common punctuation. Only
/// what is needed for short screenshot labels; unknown characters draw '?'.
fn glyph_rows(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b00001, 0b00001, 0b11110,
        ],
        '6' => [
            0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        '!' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        '?' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b00000, 0b00100,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100,
        ],
        ':' => [
            0b00000, 0b00100, 0b00000, 0b00000, 0b00100, 0b00000, 0b00000,
        ],
        ' ' => [0; 7],
        _ => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b00000, 0b00100,
        ],
    }
}

fn draw_text(
    buffer: &mut image::RgbaImage,
    x: i32,
    y: i32,
    text: &str,
    scale: i32,
    color: image::Rgba<u8>,
) {
    let scale = scale.max(1);
    let outline = image::Rgba([0, 0, 0, 255]);
    let mut pen_x = x;
    let line_h = 7 * scale;
    let width = text.chars().count() as i32 * 6 * scale;
    // Dark backing strip keeps short labels readable on bright scenes.
    paint_rect(
        buffer,
        x - 2 * scale,
        y - 2 * scale,
        width + 4 * scale,
        line_h + 4 * scale,
        image::Rgba([16, 18, 14, 255]),
    );
    for ch in text.chars() {
        if ch == '\n' {
            pen_x = x;
            continue;
        }
        let rows = glyph_rows(ch);
        for (row, bits) in rows.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    // Outline first then fill for legibility.
                    paint_rect(
                        buffer,
                        pen_x + col * scale - 1,
                        y + row as i32 * scale - 1,
                        scale + 2,
                        scale + 2,
                        outline,
                    );
                }
            }
        }
        for (row, bits) in rows.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    paint_rect(
                        buffer,
                        pen_x + col * scale,
                        y + row as i32 * scale,
                        scale,
                        scale,
                        color,
                    );
                }
            }
        }
        pen_x += 6 * scale;
    }
}

/// Burn markup operations onto a copy of the screenshot pixels.
pub fn apply_markup(source: &image::RgbaImage, items: &[Markup]) -> image::RgbaImage {
    let mut out = source.clone();
    let width = out.width() as f32;
    let height = out.height() as f32;
    let thickness = ((out.width().min(out.height()) as f32 / 260.0).round() as i32).clamp(2, 12);
    for item in items {
        match item {
            Markup::Box { x, y, w, h, color } => {
                let color = Markup::color_rgb(*color);
                let x0 = (clamp01(*x) * width).round() as i32;
                let y0 = (clamp01(*y) * height).round() as i32;
                let x1 = (clamp01(*x + *w) * width).round() as i32;
                let y1 = (clamp01(*y + *h) * height).round() as i32;
                let (x0, x1) = (x0.min(x1), x0.max(x1));
                let (y0, y1) = (y0.min(y1), y0.max(y1));
                paint_rect(&mut out, x0, y0, x1 - x0, thickness, color);
                paint_rect(&mut out, x0, y1 - thickness, x1 - x0, thickness, color);
                paint_rect(&mut out, x0, y0, thickness, y1 - y0, color);
                paint_rect(&mut out, x1 - thickness, y0, thickness, y1 - y0, color);
            }
            Markup::Arrow {
                x1,
                y1,
                x2,
                y2,
                color,
            } => {
                let color = Markup::color_rgb(*color);
                let ax = clamp01(*x1) * width;
                let ay = clamp01(*y1) * height;
                let bx = clamp01(*x2) * width;
                let by = clamp01(*y2) * height;
                draw_thick_line(&mut out, ax, ay, bx, by, thickness, color);
                let angle = (by - ay).atan2(bx - ax);
                let head = (thickness as f32 * 4.0).max(12.0);
                for delta in [2.55_f32, -2.55_f32] {
                    let hx = bx + (angle + delta).cos() * head;
                    let hy = by + (angle + delta).sin() * head;
                    draw_thick_line(&mut out, bx, by, hx, hy, thickness, color);
                }
            }
            Markup::Text { x, y, text, color } => {
                let clean: String = text
                    .chars()
                    .filter(|ch| !ch.is_control() || *ch == '\n')
                    .take(120)
                    .collect();
                if clean.trim().is_empty() {
                    continue;
                }
                let scale =
                    ((out.width().min(out.height()) as f32 / 240.0).round() as i32).clamp(2, 8);
                draw_text(
                    &mut out,
                    (clamp01(*x) * width).round() as i32,
                    (clamp01(*y) * height).round() as i32,
                    &clean,
                    scale,
                    Markup::color_rgb(*color),
                );
            }
        }
    }
    out
}

/// Save a marked copy next to the original. The original file is untouched.
pub fn save_marked_copy(
    root: &Path,
    shot: &Screenshot,
    items: &[Markup],
) -> Result<Screenshot, String> {
    if items.is_empty() {
        return Err("Add a box, arrow or text first.".into());
    }
    let path = shot.path(root);
    let bytes = std::fs::read(&path).map_err(|err| format!("could not read screenshot: {err}"))?;
    let decoded = image::load_from_memory(&bytes)
        .map_err(|err| format!("could not decode screenshot: {err}"))?
        .to_rgba8();
    let marked = apply_markup(&decoded, items);
    save_png(root, &shot.game, &shot.session_id, marked)
}

// ---------------------------------------------------------- HDR tone mapping

/// Convert an IEEE 754 binary16 half float (stored as two little-endian bytes)
/// to f32. Used for Windows Graphics Capture's R16G16B16A16Float HDR frames.
pub fn half_to_f32(bits: u16) -> f32 {
    let sign = ((bits >> 15) & 1) as u32;
    let exponent = ((bits >> 10) & 0x1f) as u32;
    let mantissa = (bits & 0x3ff) as u32;
    let value = if exponent == 0 {
        if mantissa == 0 {
            0.0
        } else {
            (mantissa as f32 / 1024.0) * 2.0_f32.powi(-14)
        }
    } else if exponent == 0x1f {
        if mantissa == 0 {
            f32::INFINITY
        } else {
            f32::NAN
        }
    } else {
        (1.0 + mantissa as f32 / 1024.0) * 2.0_f32.powi(exponent as i32 - 15)
    };
    if sign == 1 {
        -value
    } else {
        value
    }
}

/// sRGB transfer for a linear 0..1 channel.
pub fn linear_to_srgb(value: f32) -> f32 {
    let v = clamp01(value);
    if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// ACES filmic tone map for linear HDR values, then sRGB encode to 8-bit.
/// Keeps highlights from clipping to flat white and avoids the washed-out
/// result of writing linear scene values straight into an sRGB PNG.
pub fn tonemap_hdr_channel(value: f32) -> u8 {
    let x = if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    };
    let mapped = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
    let srgb = linear_to_srgb(mapped.clamp(0.0, 1.0));
    (srgb * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Convert a WGC R16G16B16A16Float frame into opaque RGBA8 using ACES tone
/// mapping. `pixels` is tightly packed 8-byte half-float RGBA texels.
pub fn hdr_half_float_to_rgba8(pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity((pixels.len() / 8) * 4);
    for texel in pixels.as_chunks::<8>().0 {
        let r = half_to_f32(u16::from_le_bytes([texel[0], texel[1]]));
        let g = half_to_f32(u16::from_le_bytes([texel[2], texel[3]]));
        let b = half_to_f32(u16::from_le_bytes([texel[4], texel[5]]));
        out.extend_from_slice(&[
            tonemap_hdr_channel(r),
            tonemap_hdr_channel(g),
            tonemap_hdr_channel(b),
            255,
        ]);
    }
    out
}

#[cfg(test)]
mod markup_tests {
    use super::*;

    fn solid(width: u32, height: u32) -> image::RgbaImage {
        image::RgbaImage::from_pixel(width, height, image::Rgba([30, 30, 30, 255]))
    }

    #[test]
    fn markup_burns_box_arrow_and_text_and_leaves_the_original_alone() {
        let original = solid(200, 120);
        let before = original.clone();
        let items = vec![
            Markup::Box {
                x: 0.1,
                y: 0.1,
                w: 0.3,
                h: 0.3,
                color: MARKUP_YELLOW,
            },
            Markup::Arrow {
                x1: 0.2,
                y1: 0.8,
                x2: 0.8,
                y2: 0.8,
                color: MARKUP_YELLOW,
            },
            Markup::Text {
                x: 0.1,
                y: 0.5,
                text: "GOAL!".into(),
                color: MARKUP_WHITE,
            },
            Markup::Box {
                x: -2.0,
                y: 3.0,
                w: 9.0,
                h: 9.0,
                color: MARKUP_YELLOW,
            },
        ];
        let marked = apply_markup(&original, &items);
        assert_eq!(original, before, "source pixels are not changed");
        assert_ne!(marked, original);
        // Box border at x=0.1*200=20, y=0.1*120=12; interior stays untouched.
        assert!(marked.get_pixel(21, 12).0[0] > 200, "box border is yellow");
        assert_eq!(
            marked.get_pixel(35, 22).0,
            [30, 30, 30, 255],
            "box interior stays clear"
        );
        // Arrow shaft around the midpoint (100, 96) and text pixels changed.
        assert!(marked.get_pixel(100, 96).0[0] > 180, "arrow shaft drawn");
        let head_changed = (98..106).any(|y| (146..158).any(|x| marked.get_pixel(x, y).0[0] > 180));
        assert!(head_changed, "arrow head drawn");
        let text_changed = (60..78).any(|y| (20..42).any(|x| marked.get_pixel(x, y).0[0] > 180));
        assert!(text_changed, "text draws visible pixels");
        assert_eq!(marked.dimensions(), original.dimensions());
    }

    #[test]
    fn save_marked_copy_writes_a_new_png_and_keeps_the_original() {
        let root = std::env::temp_dir().join(format!("gh-markup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let game = "Hades II";
        let dir = screenshot_dir(&root, game);
        std::fs::create_dir_all(&dir).unwrap();
        let shot = Screenshot {
            game: game.into(),
            session_id: "s1".into(),
            captured_at_ms: 1_700_000_000_000,
            file_name: make_file_name("s1", 1_700_000_000_000),
        };
        let original = solid(160, 90);
        original.save(shot.path(&root)).unwrap();
        let before = std::fs::read(shot.path(&root)).unwrap();
        assert!(
            save_marked_copy(&root, &shot, &[]).is_err(),
            "empty markup is refused"
        );
        let saved = save_marked_copy(
            &root,
            &shot,
            &[Markup::Box {
                x: 0.2,
                y: 0.2,
                w: 0.4,
                h: 0.4,
                color: MARKUP_YELLOW,
            }],
        )
        .expect("marked copy saved");
        assert_ne!(saved.file_name, shot.file_name);
        assert_eq!(
            std::fs::read(shot.path(&root)).unwrap(),
            before,
            "original untouched"
        );
        let decoded = image::open(saved.path(&root)).expect("new png decodes");
        assert_eq!((decoded.width(), decoded.height()), (160, 90));
        assert!(load_screenshots(&root, game).len() >= 2);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn half_float_hdr_frames_are_tone_mapped_instead_of_washed_out() {
        assert_eq!(half_to_f32(0x0000), 0.0);
        assert_eq!(half_to_f32(0x3c00), 1.0);
        assert_eq!(half_to_f32(0x4000), 2.0);
        assert_eq!(half_to_f32(0xbc00), -1.0);
        assert!(half_to_f32(0x7c00).is_infinite());
        assert!((linear_to_srgb(0.5) - 0.7354).abs() < 0.002);
        // One texel: linear R=1.0, G=2.0 (HDR highlight), B=0.18, A=1.0.
        let mut bytes = Vec::new();
        for half in [0x3c00_u16, 0x4000, 0x3200, 0x3c00] {
            bytes.extend_from_slice(&half.to_le_bytes());
        }
        let rgba = hdr_half_float_to_rgba8(&bytes);
        assert_eq!(rgba.len(), 4);
        assert_eq!(rgba[3], 255, "opaque output");
        // Mid tones are lifted by sRGB encoding and highlights keep detail.
        assert!(rgba[0] > 200 && rgba[0] < 255, "R={}", rgba[0]);
        assert!(rgba[1] > rgba[0], "brighter HDR highlight stays brighter");
        assert!(rgba[2] > 80 && rgba[2] < 200, "B={}", rgba[2]);
        assert_ne!(
            (rgba[0], rgba[1], rgba[2]),
            (255, 255, 255),
            "not clipped flat white"
        );
        let black = hdr_half_float_to_rgba8(&[0u8; 8]);
        assert_eq!(&black[..3], &[0, 0, 0]);
        // Out-of-range values never panic.
        assert_eq!(tonemap_hdr_channel(f32::NAN), 0);
        assert_eq!(tonemap_hdr_channel(-5.0), 0);
    }
}
