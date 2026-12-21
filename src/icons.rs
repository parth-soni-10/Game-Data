use std::path::{Path, PathBuf};

use base64::Engine;
use image::RgbaImage;

/// Cached game icon side in pixels. Small enough to keep the upload payload
/// tiny, large enough for the 28 px Recent games icon and a 2x web tile.
pub const ICON_SIZE: u32 = 64;

/// Small Steam capsule for a game icon. The web CSP already allows this CDN.
pub fn steam_icon_url(appid: &str) -> String {
    format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/capsule_231x87.jpg")
}

/// The real source chosen for a game icon, in priority order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IconSource {
    Exe(PathBuf),
    Steam(String),
    Initials,
}

/// Pick the simplest real icon source for a game: its own Windows executable
/// icon when the exe exists, then a numeric Steam app id, then initials.
pub fn pick_icon_source(exe: Option<&str>, appid: Option<&str>) -> IconSource {
    if let Some(path) = exe.map(str::trim).filter(|path| !path.is_empty()) {
        let path = Path::new(path);
        let is_exe = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);
        if is_exe && path.is_file() {
            return IconSource::Exe(path.to_path_buf());
        }
    }
    if let Some(id) = appid
        .map(str::trim)
        .filter(|id| crate::covers::is_appid(id))
    {
        return IconSource::Steam(id.to_string());
    }
    IconSource::Initials
}

/// One cached PNG per game title in the app data folder.
pub fn cache_path(root: &Path, game: &str) -> PathBuf {
    root.join("game-icons")
        .join(format!("{}.png", crate::covers::title_key(game)))
}

pub fn cached_icon_bytes(root: &Path, game: &str) -> Option<Vec<u8>> {
    let path = cache_path(root, game);
    let bytes = std::fs::read(path).ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

pub fn png_data_url(bytes: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

pub fn save_icon_png(path: &Path, image: &RgbaImage) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let mut bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut bytes);
    use image::ImageEncoder;
    encoder
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|err| err.to_string())?;
    let tmp = path.with_extension("png.tmp");
    std::fs::write(&tmp, &bytes).map_err(|err| err.to_string())?;
    std::fs::rename(&tmp, path).map_err(|err| err.to_string())
}

/// Fit any icon image inside a transparent 64x64 canvas without stretching.
pub fn fit_icon(image: RgbaImage) -> RgbaImage {
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return RgbaImage::new(ICON_SIZE, ICON_SIZE);
    }
    if width == ICON_SIZE && height == ICON_SIZE {
        return image;
    }
    let scale = (ICON_SIZE as f32 / width as f32).min(ICON_SIZE as f32 / height as f32);
    let new_width = ((width as f32 * scale).round() as u32).clamp(1, ICON_SIZE);
    let new_height = ((height as f32 * scale).round() as u32).clamp(1, ICON_SIZE);
    let resized = image::imageops::resize(
        &image,
        new_width,
        new_height,
        image::imageops::FilterType::Lanczos3,
    );
    let mut canvas = RgbaImage::new(ICON_SIZE, ICON_SIZE);
    let left = ((ICON_SIZE - new_width) / 2) as i64;
    let top = ((ICON_SIZE - new_height) / 2) as i64;
    image::imageops::overlay(&mut canvas, &resized, left, top);
    canvas
}

pub fn decode_icon_bytes(bytes: &[u8]) -> Result<RgbaImage, String> {
    let image = image::load_from_memory(bytes).map_err(|err| err.to_string())?;
    Ok(fit_icon(image.to_rgba8()))
}

/// One icon value for the upload's games array: a cached exe icon as a small
/// PNG data URL, else the Steam capsule URL, else nothing (web initials).
pub fn icon_url_for_upload(
    root: &Path,
    game: &str,
    exe: Option<&str>,
    appid: Option<&str>,
) -> Option<String> {
    if let Some(bytes) = cached_icon_bytes(root, game) {
        return Some(png_data_url(&bytes));
    }
    match pick_icon_source(exe, appid) {
        IconSource::Exe(path) => {
            let image = extract_exe_icon(&path).ok()?;
            let target = cache_path(root, game);
            if save_icon_png(&target, &image).is_ok() {
                return cached_icon_bytes(root, game).map(|bytes| png_data_url(&bytes));
            }
            steam_fallback(appid)
        }
        IconSource::Steam(id) => Some(steam_icon_url(&id)),
        IconSource::Initials => None,
    }
}

fn steam_fallback(appid: Option<&str>) -> Option<String> {
    appid
        .map(str::trim)
        .filter(|id| crate::covers::is_appid(id))
        .map(steam_icon_url)
}

/// Read the main icon from a Windows executable at 64 px.
#[cfg(windows)]
pub fn extract_exe_icon(path: &Path) -> Result<RgbaImage, String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, GetDC, ReleaseDC};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, PrivateExtractIconsW, HICON};

    let wide: Vec<u16> = OsStr::new(path).encode_wide().chain(Some(0)).collect();
    if wide.len() > 260 {
        return Err("executable path is too long for icon extraction".into());
    }
    let mut filename = [0u16; 260];
    filename[..wide.len()].copy_from_slice(&wide);
    let mut icons = [HICON::default()];
    let count = unsafe {
        PrivateExtractIconsW(
            &filename,
            0,
            ICON_SIZE as i32,
            ICON_SIZE as i32,
            Some(&mut icons),
            None,
            0,
        )
    };
    let hicon = icons[0];
    if count == 0 || hicon.0.is_null() {
        return Err("the executable has no readable icon".into());
    }

    let outcome = unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.0.is_null() {
            Err("could not open the screen device context".to_string())
        } else {
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            let result = if mem_dc.0.is_null() {
                Err("could not create a memory device context".to_string())
            } else {
                render_icon_to_rgba(mem_dc, hicon)
            };
            if !mem_dc.0.is_null() {
                let _ = DeleteDC(mem_dc);
            }
            ReleaseDC(None, screen_dc);
            result
        }
    };
    let _ = unsafe { DestroyIcon(hicon) };
    outcome
}

#[cfg(windows)]
unsafe fn render_icon_to_rgba(
    mem_dc: windows::Win32::Graphics::Gdi::HDC,
    hicon: windows::Win32::UI::WindowsAndMessaging::HICON,
) -> Result<RgbaImage, String> {
    use windows::Win32::Graphics::Gdi::{
        CreateDIBSection, DeleteObject, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DrawIconEx, DI_NORMAL};

    let size = ICON_SIZE as i32;
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = size;
    // Negative height means a top-down bitmap, matching image row order.
    bmi.bmiHeader.biHeight = -size;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;

    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let bitmap = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
        .map_err(|err| err.to_string())?;
    if bits.is_null() {
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        return Err("could not allocate the icon bitmap".into());
    }
    let byte_len = (ICON_SIZE * ICON_SIZE * 4) as usize;
    std::ptr::write_bytes(bits as *mut u8, 0, byte_len);
    let old = SelectObject(mem_dc, HGDIOBJ(bitmap.0));
    let drawn = DrawIconEx(mem_dc, 0, 0, hicon, size, size, 0, None, DI_NORMAL);
    let raw = if drawn.is_ok() {
        std::slice::from_raw_parts(bits as *const u8, byte_len).to_vec()
    } else {
        Vec::new()
    };
    SelectObject(mem_dc, old);
    let _ = DeleteObject(HGDIOBJ(bitmap.0));
    drawn.map_err(|err| err.to_string())?;
    if raw.len() != byte_len {
        return Err("could not read the icon bitmap".into());
    }
    let mut rgba = Vec::with_capacity(byte_len);
    for pixel in raw.as_chunks::<4>().0 {
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
    }
    // Some older icons draw with no alpha channel; keep their shape visible.
    if rgba.iter().skip(3).step_by(4).all(|alpha| *alpha == 0) {
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel[3] = if pixel[0] | pixel[1] | pixel[2] == 0 {
                0
            } else {
                255
            };
        }
    }
    RgbaImage::from_raw(ICON_SIZE, ICON_SIZE, rgba)
        .ok_or_else(|| "could not assemble the icon image".into())
}

#[cfg(not(windows))]
pub fn extract_exe_icon(_path: &Path) -> Result<RgbaImage, String> {
    Err("Windows executable icons are only read on Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gh-icons-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn picker_prefers_a_real_exe_then_a_steam_app_id_then_initials() {
        let dir = temp_dir();
        let exe = dir.join("Counter-Strike 2.exe");
        std::fs::write(&exe, b"MZ").expect("write exe");
        let exe_text = exe.to_string_lossy().to_string();

        assert_eq!(
            pick_icon_source(Some(&exe_text), Some("730")),
            IconSource::Exe(exe.clone())
        );
        assert_eq!(
            pick_icon_source(
                Some(&dir.join("missing.exe").to_string_lossy()),
                Some("730")
            ),
            IconSource::Steam("730".into())
        );
        assert_eq!(
            pick_icon_source(Some(&exe_text), Some("not-an-app")),
            IconSource::Exe(exe)
        );
        assert_eq!(
            pick_icon_source(None, Some("227300")),
            IconSource::Steam("227300".into())
        );
        assert_eq!(pick_icon_source(None, Some("abc")), IconSource::Initials);
        assert_eq!(pick_icon_source(Some("  "), None), IconSource::Initials);
        assert_eq!(pick_icon_source(None, None), IconSource::Initials);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cache_round_trip_feeds_the_upload_icon_url_and_steam_fallback() {
        let dir = temp_dir();
        let image = RgbaImage::from_pixel(ICON_SIZE, ICON_SIZE, image::Rgba([10, 20, 30, 255]));
        let target = cache_path(&dir, "Counter-Strike 2");
        save_icon_png(&target, &image).expect("save icon");
        let cached = cached_icon_bytes(&dir, "Counter-Strike 2").expect("cached bytes");
        let url = icon_url_for_upload(&dir, "Counter-Strike 2", None, Some("730"))
            .expect("cached icon url");
        assert_eq!(url, png_data_url(&cached));
        assert!(url.starts_with("data:image/png;base64,"));

        let steam =
            icon_url_for_upload(&dir, "Euro Truck Simulator 2 Latest", None, Some("227300"))
                .expect("steam icon");
        assert_eq!(
            steam,
            "https://cdn.cloudflare.steamstatic.com/steam/apps/227300/capsule_231x87.jpg"
        );
        assert!(icon_url_for_upload(&dir, "Mystery Game", None, None).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn fit_icon_pads_a_wide_capsule_without_stretching() {
        let wide = RgbaImage::from_pixel(231, 87, image::Rgba([200, 50, 20, 255]));
        let fitted = fit_icon(wide);
        assert_eq!(fitted.dimensions(), (ICON_SIZE, ICON_SIZE));
        let top_alpha = fitted.get_pixel(ICON_SIZE / 2, 0)[3];
        let middle_alpha = fitted.get_pixel(ICON_SIZE / 2, ICON_SIZE / 2)[3];
        assert_eq!(top_alpha, 0, "letterbox stays transparent");
        assert_eq!(middle_alpha, 255, "capsule stays visible");
    }
}
