//! Screenshot hotkey extras: configurable global hotkey, save folder, PNG or
//! JPEG format, and a per-game subfolder while a game is running.
//!
//! Capture is a real GDI screen grab on Windows. On other systems saving and
//! settings still work, but capture returns a plain unsupported message.

use std::fs;
use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::shared::Shared;

pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+S";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyKey {
    Letter(char),
    Digit(char),
    Function(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotkeySpec {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: HotkeyKey,
}

/// Parse a hotkey like "Ctrl+Alt+S", "Ctrl+Shift+F8" or "Alt+1". At least one
/// modifier is required for letters and digits; function keys may stand alone.
pub fn parse_hotkey(text: &str) -> Option<HotkeySpec> {
    let mut spec = HotkeySpec {
        ctrl: false,
        alt: false,
        shift: false,
        win: false,
        key: HotkeyKey::Letter('S'),
    };
    let mut key = None;
    for part in text
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => spec.ctrl = true,
            "alt" => spec.alt = true,
            "shift" => spec.shift = true,
            "win" | "super" | "meta" => spec.win = true,
            _ => {
                if key.is_some() {
                    return None;
                }
                let upper = part.to_ascii_uppercase();
                let chars: Vec<char> = upper.chars().collect();
                if chars.len() == 1 && chars[0].is_ascii_uppercase() {
                    key = Some(HotkeyKey::Letter(chars[0]));
                } else if chars.len() == 1 && chars[0].is_ascii_digit() {
                    key = Some(HotkeyKey::Digit(chars[0]));
                } else {
                    let rest = upper.strip_prefix('F')?;
                    let number: u8 = rest.parse().ok().filter(|n| (1..=12).contains(n))?;
                    key = Some(HotkeyKey::Function(number));
                }
            }
        }
    }
    let has_modifier = spec.ctrl || spec.alt || spec.shift || spec.win;
    let key = key?;
    if !has_modifier && !matches!(key, HotkeyKey::Function(_)) {
        return None;
    }
    spec.key = key;
    Some(spec)
}

/// Folder name for one game inside the screenshots folder. Unsafe filename
/// characters become underscores; an empty name becomes "Other".
pub fn sanitize_game_folder(name: &str) -> String {
    if !name.chars().any(|ch| ch.is_ascii_alphanumeric()) {
        return "Other".into();
    }
    let mut out = String::new();
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, ' ' | '-' | '_') {
            out.push(ch);
        } else {
            out.push('_');
        }
        if out.chars().count() >= 60 {
            break;
        }
    }
    let cleaned = out
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(['.', ' '])
        .to_string();
    if cleaned.is_empty() {
        "Other".into()
    } else {
        cleaned
    }
}

/// Root screenshots folder: the configured folder, or `<data>/screenshots`.
pub fn screenshot_folder(config: &Config, root: &Path) -> PathBuf {
    let configured = config.screenshot_folder.trim();
    if configured.is_empty() {
        root.join("screenshots")
    } else {
        PathBuf::from(configured)
    }
}

/// Chosen image format: "png" or "jpg".
pub fn screenshot_format(config: &Config) -> &'static str {
    match config
        .screenshot_format
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => "jpg",
        _ => "png",
    }
}

/// Encode and save one image under `<folder>/<game>/shot-<stamp>.<ext>`.
pub fn save_image(
    image: &image::RgbaImage,
    folder: &Path,
    game: &str,
    format: &str,
    stamp: &str,
) -> Result<PathBuf, String> {
    let dir = folder.join(sanitize_game_folder(game));
    fs::create_dir_all(&dir)
        .map_err(|err| format!("Could not create the screenshots folder: {err}"))?;
    let jpg = matches!(format.trim().to_ascii_lowercase().as_str(), "jpg" | "jpeg");
    let extension = if jpg { "jpg" } else { "png" };
    let path = dir.join(format!("shot-{stamp}.{extension}"));
    let mut bytes = Vec::new();
    if jpg {
        let rgb = image::DynamicImage::ImageRgba8(image.clone()).to_rgb8();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85);
        encoder
            .encode(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|err| format!("Could not encode the screenshot: {err}"))?;
    } else {
        use image::ImageEncoder;
        let encoder = image::codecs::png::PngEncoder::new(&mut bytes);
        encoder
            .write_image(
                image.as_raw(),
                image.width(),
                image.height(),
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|err| format!("Could not encode the screenshot: {err}"))?;
    }
    fs::write(&path, &bytes).map_err(|err| format!("Could not save the screenshot: {err}"))?;
    Ok(path)
}

pub fn stamp_now() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string()
}

/// Grab the primary screen into an RGBA image (Windows GDI).
#[cfg(windows)]
pub fn capture_screen() -> Result<image::RgbaImage, String> {
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, SRCCOPY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe {
        let width = GetSystemMetrics(SM_CXSCREEN);
        let height = GetSystemMetrics(SM_CYSCREEN);
        if width <= 0 || height <= 0 {
            return Err("The screen size could not be read.".into());
        }
        let screen_dc = GetDC(std::ptr::null_mut());
        if screen_dc.is_null() {
            return Err("The screen could not be read.".into());
        }
        let memory_dc = CreateCompatibleDC(screen_dc);
        let bitmap = CreateCompatibleBitmap(screen_dc, width, height);
        if memory_dc.is_null() || bitmap.is_null() {
            let _ = ReleaseDC(std::ptr::null_mut(), screen_dc);
            return Err("A screenshot buffer could not be created.".into());
        }
        let old = SelectObject(memory_dc, bitmap);
        let copied = BitBlt(memory_dc, 0, 0, width, height, screen_dc, 0, 0, SRCCOPY);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
        let lines = GetDIBits(
            memory_dc,
            bitmap,
            0,
            height as u32,
            pixels.as_mut_ptr() as *mut std::ffi::c_void,
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(memory_dc, old);
        DeleteObject(bitmap);
        DeleteDC(memory_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);
        if copied == 0 || lines == 0 {
            return Err("The screen could not be captured.".into());
        }
        for chunk in pixels.as_chunks_mut::<4>().0 {
            chunk.swap(0, 2);
            chunk[3] = 255;
        }
        image::RgbaImage::from_raw(width as u32, height as u32, pixels)
            .ok_or_else(|| "The captured image was unreadable.".to_string())
    }
}

#[cfg(not(windows))]
pub fn capture_screen() -> Result<image::RgbaImage, String> {
    Err("Screen capture is only available in the Windows build.".into())
}

/// Capture the screen, choose the game subfolder from the real live session
/// (or "Other" while no game runs) and save with the configured format.
pub fn capture_and_save(shared: &Shared) -> Result<String, String> {
    let game = shared
        .snapshot()
        .live
        .first()
        .map(|session| session.game.clone())
        .unwrap_or_else(|| "Other".into());
    let config = shared.config();
    let folder = screenshot_folder(&config, &shared.paths.root);
    let format = screenshot_format(&config);
    let image = capture_screen()?;
    let path = save_image(&image, &folder, &game, format, &stamp_now())?;
    Ok(format!("Screenshot saved to {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_parser_accepts_modifier_combinations_and_rejects_bad_ones() {
        let spec = parse_hotkey("Ctrl+Alt+S").expect("default hotkey");
        assert!(spec.ctrl && spec.alt && !spec.shift && !spec.win);
        assert_eq!(spec.key, HotkeyKey::Letter('S'));
        let function = parse_hotkey("Shift+F8").expect("function key");
        assert!(function.shift);
        assert_eq!(function.key, HotkeyKey::Function(8));
        assert_eq!(parse_hotkey("F12").unwrap().key, HotkeyKey::Function(12));
        assert_eq!(parse_hotkey("Win+1").unwrap().key, HotkeyKey::Digit('1'));
        assert!(parse_hotkey("S").is_none());
        assert!(parse_hotkey("Ctrl+Alt").is_none());
        assert!(parse_hotkey("Ctrl+Alt+SS").is_none());
        assert!(parse_hotkey("Ctrl+F13").is_none());
        assert!(parse_hotkey("Ctrl+Alt+£").is_none());
        assert!(parse_hotkey("").is_none());
    }

    #[test]
    fn folder_names_are_safe_and_empty_names_use_other() {
        assert_eq!(sanitize_game_folder("Hades II"), "Hades II");
        assert_eq!(sanitize_game_folder("A/B:C*D?E"), "A_B_C_D_E");
        assert_eq!(sanitize_game_folder("  ..  "), "Other");
        assert_eq!(sanitize_game_folder(""), "Other");
        let long = "x".repeat(200);
        assert!(sanitize_game_folder(&long).chars().count() <= 60);
    }

    #[test]
    fn config_folder_and_format_are_used() {
        let mut config = Config::default();
        let root = Path::new(r"C:\Data");
        assert_eq!(screenshot_folder(&config, root), root.join("screenshots"));
        assert_eq!(screenshot_format(&config), "png");
        config.screenshot_folder = r"D:\Shots".into();
        config.screenshot_format = "JPEG".into();
        assert_eq!(screenshot_folder(&config, root), PathBuf::from(r"D:\Shots"));
        assert_eq!(screenshot_format(&config), "jpg");
    }

    #[test]
    fn saving_writes_real_png_and_jpeg_files_per_game() {
        let root = std::env::temp_dir().join(format!("gh-shots-{}", uuid::Uuid::new_v4()));
        let image = image::RgbaImage::from_pixel(4, 4, image::Rgba([220, 40, 60, 255]));
        let png = save_image(&image, &root, "Hades II", "png", "20261227-120000-001").expect("png");
        assert!(png.exists());
        assert_eq!(
            png.file_name().unwrap().to_string_lossy(),
            "shot-20261227-120000-001.png"
        );
        assert!(png.parent().unwrap().ends_with("Hades II"));
        let bytes = std::fs::read(&png).unwrap();
        assert_eq!(&bytes[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        let jpg = save_image(&image, &root, "A/B", "jpg", "20261227-120001-002").expect("jpg");
        assert!(jpg.exists());
        assert!(jpg.parent().unwrap().ends_with("A_B"));
        let jpg_bytes = std::fs::read(&jpg).unwrap();
        assert_eq!(&jpg_bytes[..2], &[0xFF, 0xD8]);
        let _ = fs::remove_dir_all(root);
    }
}
