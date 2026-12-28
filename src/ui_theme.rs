use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Rect,
    RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::ui_icons::{icon as huge_icon, paint_icon};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub sidebar: Color32,
    pub panel: Color32,
    pub panel_soft: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub line: Color32,
    pub accent: Color32,
    pub accent_fill: Color32,
    pub on_accent: Color32,
    pub warn: Color32,
    pub bad: Color32,
    pub field: Color32,
    pub hover: Color32,
    pub good: Color32,
    pub hero_a: Color32,
    pub hero_b: Color32,
}

const DARK: Palette = Palette {
    // GitHub Primer dark greys, with the Game Hours amber accent.
    bg: Color32::from_rgb(13, 17, 23),
    sidebar: Color32::from_rgb(13, 17, 23),
    panel: Color32::from_rgb(22, 27, 34),
    panel_soft: Color32::from_rgb(31, 36, 44),
    text: Color32::from_rgb(230, 237, 243),
    muted: Color32::from_rgb(139, 148, 158),
    faint: Color32::from_rgb(177, 186, 196),
    line: Color32::from_rgb(48, 54, 61),
    accent: Color32::from_rgb(233, 178, 93),
    accent_fill: Color32::from_rgb(230, 237, 243),
    on_accent: Color32::from_rgb(13, 17, 23),
    warn: Color32::from_rgb(226, 165, 90),
    bad: Color32::from_rgb(232, 122, 104),
    field: Color32::from_rgb(13, 17, 23),
    hover: Color32::from_rgb(31, 36, 44),
    good: Color32::from_rgb(127, 211, 154),
    hero_a: Color32::from_rgb(31, 36, 44),
    hero_b: Color32::from_rgb(22, 27, 34),
};

const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(241, 241, 245),
    sidebar: Color32::from_rgb(245, 245, 248),
    panel: Color32::from_rgb(255, 255, 255),
    panel_soft: Color32::from_rgb(241, 241, 246),
    text: Color32::from_rgb(27, 29, 36),
    muted: Color32::from_rgb(98, 104, 120),
    faint: Color32::from_rgb(99, 105, 122),
    line: Color32::from_rgb(230, 231, 238),
    accent: Color32::from_rgb(76, 95, 230),
    accent_fill: Color32::from_rgb(28, 30, 38),
    on_accent: Color32::from_rgb(251, 251, 253),
    warn: Color32::from_rgb(154, 107, 31),
    bad: Color32::from_rgb(184, 74, 62),
    field: Color32::from_rgb(255, 255, 255),
    hover: Color32::from_rgb(238, 240, 246),
    good: Color32::from_rgb(47, 125, 91),
    hero_a: Color32::from_rgb(222, 214, 250),
    hero_b: Color32::from_rgb(252, 241, 232),
};

/// High-contrast dark palette: black surfaces, white text, yellow focus and
/// bright borders.
const HIGH_CONTRAST_DARK: Palette = Palette {
    bg: Color32::from_rgb(0, 0, 0),
    sidebar: Color32::from_rgb(0, 0, 0),
    panel: Color32::from_rgb(0, 0, 0),
    panel_soft: Color32::from_rgb(18, 18, 18),
    text: Color32::from_rgb(255, 255, 255),
    muted: Color32::from_rgb(235, 235, 235),
    faint: Color32::from_rgb(210, 210, 210),
    line: Color32::from_rgb(255, 255, 255),
    accent: Color32::from_rgb(255, 221, 51),
    accent_fill: Color32::from_rgb(255, 221, 51),
    on_accent: Color32::from_rgb(0, 0, 0),
    warn: Color32::from_rgb(255, 214, 102),
    bad: Color32::from_rgb(255, 153, 153),
    field: Color32::from_rgb(0, 0, 0),
    hover: Color32::from_rgb(36, 36, 36),
    good: Color32::from_rgb(130, 255, 180),
    hero_a: Color32::from_rgb(28, 28, 28),
    hero_b: Color32::from_rgb(0, 0, 0),
};

/// High-contrast light palette: white surfaces, black text and ink borders.
const HIGH_CONTRAST_LIGHT: Palette = Palette {
    bg: Color32::from_rgb(255, 255, 255),
    sidebar: Color32::from_rgb(255, 255, 255),
    panel: Color32::from_rgb(255, 255, 255),
    panel_soft: Color32::from_rgb(240, 240, 240),
    text: Color32::from_rgb(0, 0, 0),
    muted: Color32::from_rgb(20, 20, 20),
    faint: Color32::from_rgb(40, 40, 40),
    line: Color32::from_rgb(0, 0, 0),
    accent: Color32::from_rgb(0, 45, 160),
    accent_fill: Color32::from_rgb(0, 0, 0),
    on_accent: Color32::from_rgb(255, 255, 255),
    warn: Color32::from_rgb(120, 60, 0),
    bad: Color32::from_rgb(160, 0, 0),
    field: Color32::from_rgb(255, 255, 255),
    hover: Color32::from_rgb(224, 224, 224),
    good: Color32::from_rgb(0, 95, 45),
    hero_a: Color32::from_rgb(232, 232, 232),
    hero_b: Color32::from_rgb(255, 255, 255),
};

/// True high-contrast palette for the current light/dark mode.
pub fn high_contrast_palette(light: bool) -> Palette {
    if light {
        HIGH_CONTRAST_LIGHT
    } else {
        HIGH_CONTRAST_DARK
    }
}

/// December palette, dark base. Built from the winter reference colours:
/// The Gorge #1e3743, Mountains #346283, Frost #0e5b8b, Heaven #6ea1c0 and
/// Snowflake #f1f0ee.
const WINTER_DARK: Palette = Palette {
    bg: Color32::from_rgb(30, 55, 67),
    sidebar: Color32::from_rgb(30, 55, 67),
    panel: Color32::from_rgb(36, 65, 79),
    panel_soft: Color32::from_rgb(43, 75, 91),
    text: Color32::from_rgb(241, 240, 238),
    muted: Color32::from_rgb(196, 214, 223),
    faint: Color32::from_rgb(214, 226, 233),
    line: Color32::from_rgb(52, 98, 131),
    accent: Color32::from_rgb(241, 240, 238),
    accent_fill: Color32::from_rgb(241, 240, 238),
    on_accent: Color32::from_rgb(30, 55, 67),
    warn: Color32::from_rgb(232, 180, 112),
    bad: Color32::from_rgb(244, 152, 137),
    field: Color32::from_rgb(30, 55, 67),
    hover: Color32::from_rgb(43, 75, 91),
    good: Color32::from_rgb(143, 217, 176),
    hero_a: Color32::from_rgb(44, 84, 112),
    hero_b: Color32::from_rgb(36, 65, 79),
};

/// December palette, light base: Snowflake paper, The Gorge text and a Frost
/// accent.
const WINTER_LIGHT: Palette = Palette {
    bg: Color32::from_rgb(241, 240, 238),
    sidebar: Color32::from_rgb(247, 247, 245),
    panel: Color32::from_rgb(255, 255, 255),
    panel_soft: Color32::from_rgb(230, 236, 239),
    text: Color32::from_rgb(30, 55, 67),
    muted: Color32::from_rgb(64, 92, 110),
    faint: Color32::from_rgb(58, 84, 100),
    line: Color32::from_rgb(213, 222, 228),
    accent: Color32::from_rgb(14, 91, 139),
    accent_fill: Color32::from_rgb(30, 55, 67),
    on_accent: Color32::from_rgb(241, 240, 238),
    warn: Color32::from_rgb(134, 88, 24),
    bad: Color32::from_rgb(184, 74, 62),
    field: Color32::from_rgb(255, 255, 255),
    hover: Color32::from_rgb(230, 236, 239),
    good: Color32::from_rgb(40, 108, 79),
    hero_a: Color32::from_rgb(207, 224, 234),
    hero_b: Color32::from_rgb(241, 240, 238),
};

/// The only gaps the app uses. Every screen reads these.
pub const GAP_XS: f32 = 4.0;
pub const GAP_SM: f32 = 8.0;
pub const GAP_MD: f32 = 12.0;
pub const GAP_LG: f32 = 16.0;
pub const GAP_XL: f32 = 24.0;
/// Every button, input and switch sits in a row this high.
pub const CONTROL_H: f32 = 34.0;
/// Width of the switch hit area and the room it takes in a row.
pub const SWITCH_W: f32 = 44.0;
/// One corner radius for small chips and painted rows.
pub const RADIUS: f32 = 12.0;
/// Rounded card corners, shared by every panel, dialog and screen.
pub const CARD_RADIUS: f32 = 24.0;
/// Pill radius for search fields, filters and action buttons.
pub const PILL: f32 = CONTROL_H / 2.0;

const FAMILY_DISPLAY: &str = "GameHours-Display";
const FAMILY_MONO_MEDIUM: &str = "GameHours-MonoMedium";
const FAMILY_MONO_SEMIBOLD: &str = "GameHours-MonoSemibold";

const SPACE_MEDIUM: &str = "space-grotesk-medium";
const SPACE_BOLD: &str = "space-grotesk-bold";
const PLEX_REGULAR: &str = "ibm-plex-mono-regular";
const PLEX_MEDIUM: &str = "ibm-plex-mono-medium";
const PLEX_SEMIBOLD: &str = "ibm-plex-mono-semibold";

static LIGHT_MODE: AtomicBool = AtomicBool::new(false);
static WINTER_MODE: AtomicBool = AtomicBool::new(false);
static FONTS_READY: AtomicBool = AtomicBool::new(false);
/// The user's graph colour as 0x0100_0000 | RGB. Zero means the theme accent.
static GRAPH_COLOR: AtomicU32 = AtomicU32::new(0);
static HIGH_CONTRAST: AtomicBool = AtomicBool::new(false);
static REDUCE_MOTION: AtomicBool = AtomicBool::new(false);
static COLORBLIND_CHARTS: AtomicBool = AtomicBool::new(false);

pub fn set_high_contrast(on: bool) {
    HIGH_CONTRAST.store(on, Ordering::Relaxed);
}

pub fn high_contrast() -> bool {
    HIGH_CONTRAST.load(Ordering::Relaxed)
}

pub fn set_reduce_motion(on: bool) {
    REDUCE_MOTION.store(on, Ordering::Relaxed);
}

pub fn reduce_motion() -> bool {
    REDUCE_MOTION.load(Ordering::Relaxed)
}

pub fn set_colorblind_charts(on: bool) {
    COLORBLIND_CHARTS.store(on, Ordering::Relaxed);
}

pub fn colorblind_charts() -> bool {
    COLORBLIND_CHARTS.load(Ordering::Relaxed)
}

/// Okabe-Ito colour-blind-safe palette for multi-series charts.
pub fn colorblind_palette() -> [Color32; 6] {
    [
        Color32::from_rgb(0, 114, 178),   // blue
        Color32::from_rgb(230, 159, 0),   // orange
        Color32::from_rgb(0, 158, 115),   // bluish green
        Color32::from_rgb(204, 121, 167), // reddish purple
        Color32::from_rgb(213, 94, 0),    // vermillion
        Color32::from_rgb(86, 180, 233),  // sky blue
    ]
}

/// Colour plus pattern name for chart series. Patterns repeat every three
/// indices, while the palette gives every series a distinct safe colour.
pub fn chart_series_style(index: usize) -> (Color32, &'static str) {
    let patterns = ["stripes", "dots", "lines"];
    let pattern = patterns[index % patterns.len()];
    let color = if colorblind_charts() {
        colorblind_palette()[index % 6]
    } else if index == 0 {
        graph_color()
    } else {
        let alpha = match index {
            1 => 170,
            2 => 130,
            3 => 95,
            _ => 65,
        };
        with_alpha(graph_color(), alpha)
    };
    (color, pattern)
}

/// Fill a chart shape with its colour and, when colour-blind-safe charts are
/// on, a contrasting stripe/dot/line pattern so series differ beyond colour.
pub fn paint_chart_fill(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    color: Color32,
    index: usize,
) {
    painter.rect_filled(rect, radius, color);
    if !colorblind_charts() || rect.width() < 4.0 || rect.height() < 4.0 {
        return;
    }
    let lum =
        (u32::from(color.r()) * 299 + u32::from(color.g()) * 587 + u32::from(color.b()) * 114)
            / 1000;
    let ink = if lum > 140 {
        Color32::from_black_alpha(120)
    } else {
        Color32::from_white_alpha(150)
    };
    let clipped = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    match index % 3 {
        0 => {
            let step = 6.0;
            let mut x = rect.left() - rect.height();
            while x < rect.right() {
                clipped.line_segment(
                    [
                        egui::pos2(x, rect.bottom()),
                        egui::pos2(x + rect.height(), rect.top()),
                    ],
                    Stroke::new(1.0_f32, ink),
                );
                x += step;
            }
        }
        1 => {
            let step = 5.0;
            let mut y = rect.top() + 2.5;
            while y < rect.bottom() {
                let mut x = rect.left() + 2.5;
                while x < rect.right() {
                    clipped.circle_filled(egui::pos2(x, y), 1.1, ink);
                    x += step;
                }
                y += step;
            }
        }
        _ => {
            let step = 5.0;
            let mut y = rect.top() + 2.5;
            while y < rect.bottom() {
                clipped.line_segment(
                    [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                    Stroke::new(1.0_f32, ink),
                );
                y += step;
            }
        }
    }
}

pub fn palette_for(light: bool, winter: bool) -> Palette {
    if high_contrast() {
        return high_contrast_palette(light);
    }
    match (light, winter) {
        (true, true) => WINTER_LIGHT,
        (false, true) => WINTER_DARK,
        (true, false) => LIGHT,
        (false, false) => DARK,
    }
}

pub fn colors() -> Palette {
    palette_for(
        LIGHT_MODE.load(Ordering::Relaxed),
        WINTER_MODE.load(Ordering::Relaxed),
    )
}

pub fn is_light() -> bool {
    LIGHT_MODE.load(Ordering::Relaxed)
}

pub fn is_winter() -> bool {
    WINTER_MODE.load(Ordering::Relaxed)
}

/// The winter palette runs in December only, so it leaves on New Year's Day
/// without an update.
pub fn in_winter_season(date: chrono::NaiveDate) -> bool {
    use chrono::Datelike;
    date.month() == 12
}

pub fn resolve_winter(enabled: bool, date: chrono::NaiveDate) -> bool {
    enabled && in_winter_season(date)
}

/// The winter setting for today, in the user's own time zone.
pub fn winter_now(enabled: bool) -> bool {
    resolve_winter(
        enabled,
        crate::timeutil::local_date(crate::timeutil::utcnow()),
    )
}

pub fn bg() -> Color32 {
    colors().bg
}

pub fn panel() -> Color32 {
    colors().panel
}

pub fn panel_soft() -> Color32 {
    colors().panel_soft
}

pub fn text_color() -> Color32 {
    colors().text
}

pub fn muted_color() -> Color32 {
    colors().muted
}

pub fn faint_color() -> Color32 {
    colors().faint
}

pub fn line() -> Color32 {
    colors().line
}

pub fn accent() -> Color32 {
    colors().accent
}

/// Parse a #RRGGBB or RRGGBB string. None when the text is not six hex digits.
pub fn parse_hex_color(text: &str) -> Option<Color32> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    Some(Color32::from_rgb(
        ((value >> 16) & 0xFF) as u8,
        ((value >> 8) & 0xFF) as u8,
        (value & 0xFF) as u8,
    ))
}

/// Uppercase #RRGGBB text for a colour.
pub fn hex_color(color: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b())
}

/// HSV (hue 0..1, saturation 0..1, value 0..1) to RGB.
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color32 {
    let h = (h.rem_euclid(1.0)) * 6.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let i = h.floor() as i32;
    let f = h - h.floor();
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color32::from_rgb(
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
    )
}

/// RGB to HSV (hue 0..1, saturation 0..1, value 0..1).
pub fn rgb_to_hsv(color: Color32) -> (f32, f32, f32) {
    let r = color.r() as f32 / 255.0;
    let g = color.g() as f32 / 255.0;
    let b = color.b() as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let h = if delta <= f32::EPSILON {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0) / 6.0
    } else if max == g {
        (((b - r) / delta) + 2.0) / 6.0
    } else {
        (((r - g) / delta) + 4.0) / 6.0
    };
    let s = if max <= f32::EPSILON {
        0.0
    } else {
        delta / max
    };
    (h, s, max)
}

/// Store the saved graph colour text. Empty or invalid text falls back to the
/// theme accent.
pub fn set_graph_color_hex(text: &str) {
    let stored = match parse_hex_color(text) {
        Some(color) => {
            0x0100_0000 | ((color.r() as u32) << 16) | ((color.g() as u32) << 8) | color.b() as u32
        }
        None => 0,
    };
    GRAPH_COLOR.store(stored, Ordering::Relaxed);
}

/// The colour every graph in the app draws with: the chosen graph colour, or
/// the theme accent when none is chosen yet.
pub fn graph_color() -> Color32 {
    let stored = GRAPH_COLOR.load(Ordering::Relaxed);
    if stored == 0 {
        accent()
    } else {
        Color32::from_rgb(
            ((stored >> 16) & 0xFF) as u8,
            ((stored >> 8) & 0xFF) as u8,
            (stored & 0xFF) as u8,
        )
    }
}

pub fn accent_fill() -> Color32 {
    colors().accent_fill
}

pub fn on_accent() -> Color32 {
    colors().on_accent
}

pub fn bad() -> Color32 {
    colors().bad
}

pub fn field_bg() -> Color32 {
    colors().field
}

pub fn hover_bg() -> Color32 {
    colors().hover
}

/// The flake colour for the active theme: snow white on the dark palette, and
/// Heaven blue on the light paper, where white flakes would vanish.
pub fn snow_flake_color() -> Color32 {
    if is_light() {
        Color32::from_rgb(110, 161, 192)
    } else {
        Color32::from_rgb(241, 240, 238)
    }
}

/// Top of a settled snow pile: near white, a touch cooler on the light paper.
pub fn snow_cap_face() -> Color32 {
    if is_light() {
        Color32::from_rgb(245, 250, 253)
    } else {
        Color32::from_rgb(248, 248, 246)
    }
}

/// Bottom of a settled snow pile and the icy drips below it.
pub fn snow_cap_under() -> Color32 {
    if is_light() {
        Color32::from_rgb(220, 235, 246)
    } else {
        Color32::from_rgb(211, 225, 234)
    }
}

pub fn accent_soft() -> Color32 {
    with_alpha(accent(), if is_light() { 30 } else { 24 })
}

pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub fn display_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_DISPLAY.into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn mono_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_MONO_MEDIUM.into()))
}

pub fn mono_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_MONO_SEMIBOLD.into()))
}

pub fn install_fonts(ctx: &egui::Context) {
    if FONTS_READY.swap(true, Ordering::Relaxed) {
        return;
    }
    add_fonts(ctx);
}

/// Adds the bundled fonts to this context. Production installs them once into
/// the app context; layout tests call this for each fresh context so they
/// measure text with the real fonts.
pub(crate) fn add_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        SPACE_MEDIUM.into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/SpaceGrotesk-Medium.ttf"
        ))),
    );
    fonts.font_data.insert(
        SPACE_BOLD.into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/SpaceGrotesk-Bold.ttf"
        ))),
    );
    fonts.font_data.insert(
        PLEX_REGULAR.into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/IBMPlexMono-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        PLEX_MEDIUM.into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/IBMPlexMono-Medium.ttf"
        ))),
    );
    fonts.font_data.insert(
        PLEX_SEMIBOLD.into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/IBMPlexMono-SemiBold.ttf"
        ))),
    );

    let proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let monospace = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let mut ui_family = vec![SPACE_MEDIUM.to_string()];
    ui_family.extend(proportional.iter().cloned());

    let mut display_family = vec![SPACE_BOLD.to_string(), SPACE_MEDIUM.to_string()];
    display_family.extend(proportional.iter().cloned());

    let mut mono_family = vec![PLEX_REGULAR.to_string()];
    mono_family.extend(monospace.iter().cloned());

    let mut mono_medium_family = vec![PLEX_MEDIUM.to_string(), PLEX_REGULAR.to_string()];
    mono_medium_family.extend(monospace.iter().cloned());

    let mut mono_semibold_family = vec![
        PLEX_SEMIBOLD.to_string(),
        PLEX_MEDIUM.to_string(),
        PLEX_REGULAR.to_string(),
    ];
    mono_semibold_family.extend(monospace.iter().cloned());

    fonts.families.insert(FontFamily::Proportional, ui_family);
    fonts.families.insert(FontFamily::Monospace, mono_family);
    fonts
        .families
        .insert(FontFamily::Name(FAMILY_DISPLAY.into()), display_family);
    fonts.families.insert(
        FontFamily::Name(FAMILY_MONO_MEDIUM.into()),
        mono_medium_family,
    );
    fonts.families.insert(
        FontFamily::Name(FAMILY_MONO_SEMIBOLD.into()),
        mono_semibold_family,
    );
    ctx.set_fonts(fonts);
}

#[cfg(windows)]
static SYSTEM_LIGHT_CACHE: std::sync::Mutex<Option<(std::time::Instant, bool)>> =
    std::sync::Mutex::new(None);

#[cfg(windows)]
pub fn system_is_light() -> bool {
    use std::time::{Duration, Instant};

    if let Ok(guard) = SYSTEM_LIGHT_CACHE.lock() {
        if let Some((checked, value)) = *guard {
            if checked.elapsed() < Duration::from_secs(2) {
                return value;
            }
        }
    }
    let value = read_system_is_light();
    if let Ok(mut guard) = SYSTEM_LIGHT_CACHE.lock() {
        *guard = Some((Instant::now(), value));
    }
    value
}

#[cfg(windows)]
fn read_system_is_light() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|value| value != 0)
        .unwrap_or(false)
}

#[cfg(not(windows))]
pub fn system_is_light() -> bool {
    false
}

pub fn resolve_light(mode: &str) -> bool {
    match mode.trim().to_lowercase().as_str() {
        "light" => true,
        "dark" => false,
        _ => system_is_light(),
    }
}

pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

pub fn apply_theme(ctx: &egui::Context, mode: &str, winter: bool) {
    install_fonts(ctx);
    let light = resolve_light(mode);
    LIGHT_MODE.store(light, Ordering::Relaxed);
    WINTER_MODE.store(winter, Ordering::Relaxed);
    let palette = colors();
    let border_width = if high_contrast() { 2.0 } else { 1.0 };
    log::info!(
        "theme applied: {}{}",
        if light { "light" } else { "dark" },
        if winter { " winter" } else { "" }
    );

    let mut visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.panel_fill = palette.bg;
    visuals.window_fill = palette.panel;
    visuals.faint_bg_color = palette.panel_soft;
    visuals.extreme_bg_color = if light {
        Color32::from_rgb(255, 255, 252)
    } else {
        Color32::from_rgb(13, 17, 23)
    };
    visuals.override_text_color = Some(palette.text);
    visuals.hyperlink_color = palette.accent;
    visuals.warn_fg_color = palette.warn;
    visuals.error_fg_color = palette.bad;
    visuals.window_stroke = Stroke::new(border_width, palette.line);
    visuals.window_corner_radius = 14.0.into();
    visuals.widgets.noninteractive.bg_fill = palette.panel;
    visuals.widgets.noninteractive.weak_bg_fill = palette.panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(border_width, palette.line);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, palette.muted);
    visuals.widgets.inactive.bg_fill = palette.panel;
    visuals.widgets.inactive.weak_bg_fill = palette.panel;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, palette.text);
    visuals.widgets.inactive.bg_stroke = Stroke::new(border_width, palette.line);
    visuals.widgets.hovered.bg_fill = palette.hover;
    visuals.widgets.hovered.weak_bg_fill = visuals.widgets.hovered.bg_fill;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, palette.text);
    visuals.widgets.hovered.bg_stroke = Stroke::new(border_width, palette.accent);
    visuals.widgets.active.bg_fill = palette.accent_fill;
    visuals.widgets.active.weak_bg_fill = palette.accent_fill;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, palette.on_accent);
    visuals.widgets.active.bg_stroke = Stroke::new(border_width, palette.accent_fill);
    visuals.widgets.inactive.corner_radius = 10.0.into();
    visuals.widgets.hovered.corner_radius = 10.0.into();
    visuals.widgets.active.corner_radius = 10.0.into();
    visuals.selection.bg_fill = with_alpha(palette.accent, if light { 46 } else { 58 });
    visuals.selection.stroke = Stroke::new(1.0_f32, palette.accent);
    // 0.38 keeps one style per theme. Pin the theme we resolved from the config
    // and write both the visuals and the style into it, so the system theme can
    // not replace our palette.
    let theme = if light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    };
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, visuals);

    let mut style = (*ctx.style_of(theme)).clone();
    style.spacing.item_spacing = egui::vec2(GAP_SM, GAP_SM);
    style.spacing.button_padding = egui::vec2(GAP_MD, 6.0);
    style.spacing.window_margin = Margin::same(GAP_LG as i8);
    style.spacing.interact_size.y = CONTROL_H;
    // No widget animations: animating hover/press states repaints constantly
    // while the pointer moves and makes the window flicker ("hover glitch").
    style.animation_time = 0.0;
    style.text_styles.insert(
        egui::TextStyle::Heading,
        FontId::new(24.0, FontFamily::Name(FAMILY_DISPLAY.into())),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        FontId::new(12.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        FontId::new(12.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        FontId::new(10.5, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, mono(11.0));
    ctx.set_style_of(theme, style);
}

/// A card frame. It draws the frame and, in winter, the snow that settles on
/// the card's top edge. Call sites keep the usual `card_frame().show(ui, ..)`.
pub struct Card(Frame);

impl Card {
    /// Same as `Frame::show`, plus a snow pile on some cards in December.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<R> {
        let card_id = ui.next_auto_id().value();
        let inner = self.0.show(ui, add_contents);
        if !reduce_motion() {
            crate::snow::paint_cap(ui.painter(), inner.response.rect, card_id);
        }
        inner
    }

    /// Tinted card, used for the notice and tip cards.
    pub fn stroke(mut self, stroke: Stroke) -> Self {
        self.0 = self.0.stroke(stroke);
        self
    }
}

pub fn card_frame() -> Card {
    // A soft shadow lifts each card off the quiet canvas, like the reference
    // dashboards. Light uses a cool tinted shadow; dark keeps a deep soft one.
    let shadow_color = if is_light() {
        Color32::from_rgba_unmultiplied(28, 32, 60, 22)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 90)
    };
    Card(
        Frame::NONE
            .fill(panel())
            .stroke(Stroke::new(1.0_f32, line()))
            .corner_radius(CARD_RADIUS)
            .inner_margin(Margin::same(16))
            .shadow(egui::epaint::Shadow {
                offset: [0, 2],
                blur: 12,
                spread: 0,
                color: shadow_color,
            }),
    )
}

/// Settings cards use the same frame as every other card, so all corners and
/// gutters match across the app.
pub fn tight_card_frame() -> Card {
    card_frame()
}

pub fn soft_frame() -> Frame {
    Frame::NONE
        .fill(panel_soft())
        .stroke(Stroke::new(1.0_f32, line()))
        .corner_radius(16.0)
        .inner_margin(Margin::symmetric(14, 14))
}

/// A soft rounded glow: nested translucent rounded rects, so the outer edge
/// keeps the card's corner radius (no square gradient corners).
pub fn paint_glow(painter: &egui::Painter, rect: Rect, radius: f32, color: Color32, alpha: u8) {
    // Many thin layers keep the falloff smooth instead of reading as rings.
    let steps = 32;
    let reach = rect.width().min(rect.height()) * 0.42;
    for step in 0..steps {
        let t = (step + 1) as f32 / steps as f32;
        let inset = (1.0 - t) * reach;
        let r = (radius - inset * 0.5).max(1.0);
        let a = ((alpha as f32) / steps as f32 * 1.15).round() as u8;
        if a == 0 {
            continue;
        }
        painter.rect_filled(rect.shrink(inset), r, with_alpha(color, a));
    }
}

/// Fine diagonal hatch lines, clipped to `rect` by hand so it needs no
/// painter clip and never spills past the panel.
pub fn paint_hatch(painter: &egui::Painter, rect: Rect, color: Color32, pitch: f32) {
    let h = rect.height();
    let mut offset = -h;
    while offset < rect.width() {
        // Segment from (left + offset, bottom) to (left + offset + h, top).
        let (mut t0, mut t1) = (0.0_f32, 1.0_f32);
        let dx = h;
        let dy = -h;
        let x0 = rect.left() + offset;
        let y0 = rect.bottom();
        let checks = [
            (-dx, x0 - rect.left()),
            (dx, rect.right() - x0),
            (-dy, y0 - rect.top()),
            (dy, rect.bottom() - y0),
        ];
        let mut visible = true;
        for (p, q) in checks {
            if p.abs() < f32::EPSILON {
                if q < 0.0 {
                    visible = false;
                    break;
                }
            } else {
                let r = q / p;
                if p < 0.0 {
                    t0 = t0.max(r);
                } else {
                    t1 = t1.min(r);
                }
            }
        }
        if visible && t0 <= t1 {
            let a = egui::pos2(x0 + dx * t0, y0 + dy * t0);
            let b = egui::pos2(x0 + dx * t1, y0 + dy * t1);
            painter.line_segment([a, b], Stroke::new(1.0_f32, color));
        }
        offset += pitch;
    }
}

/// Slight warm tint for the sidebar so it reads as its own rail beside the
/// main canvas, like the reference dashboards.
pub fn rail_fill() -> Color32 {
    colors().sidebar
}

fn button_font() -> FontId {
    FontId::new(12.0, FontFamily::Proportional)
}

pub fn accent_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(text.into())
            .font(button_font())
            .color(on_accent()),
    )
    .fill(accent_fill())
    .stroke(Stroke::NONE)
    .corner_radius(PILL)
    .min_size(Vec2::new(0.0, CONTROL_H))
}

#[derive(Clone, Copy)]
enum PillKind {
    Primary,
    Secondary,
    Quiet,
    Danger,
}

/// Exact width of a pill button, so rows can reserve the room the button
/// really takes instead of a hand-tuned guess.
pub fn pill_button_width(ui: &Ui, icon_name: Option<&str>, text: &str) -> f32 {
    let font = button_font();
    let text_w = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, text_color())
        .size()
        .x;
    let icon_w = if icon_name.is_some() { 15.0 + 6.0 } else { 0.0 };
    (text_w + icon_w + 24.0).max(CONTROL_H)
}

fn pill_button(ui: &mut Ui, icon_name: Option<&str>, text: &str, kind: PillKind) -> egui::Response {
    let width = pill_button_width(ui, icon_name, text);
    pill_button_sized(ui, icon_name, text, kind, width, CONTROL_H)
}

fn pill_button_sized(
    ui: &mut Ui,
    icon_name: Option<&str>,
    text: &str,
    kind: PillKind,
    width: f32,
    height: f32,
) -> egui::Response {
    let font = button_font();
    let icon_w = if icon_name.is_some() { 15.0 + 6.0 } else { 0.0 };
    let radius = height * 0.5;
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let keyboard = activated(ui, &response);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    let enabled = ui.is_enabled();
    let active = response.hovered() || response.has_focus();
    let (fill, border, ink) = if !enabled {
        (panel_soft(), line(), muted_color())
    } else {
        match kind {
            PillKind::Primary => {
                let fill = if active {
                    blend(accent_fill(), on_accent(), 0.12)
                } else {
                    accent_fill()
                };
                (fill, fill, on_accent())
            }
            PillKind::Secondary => (
                if active { hover_bg() } else { panel() },
                if active {
                    blend(line(), text_color(), 0.25)
                } else {
                    line()
                },
                text_color(),
            ),
            PillKind::Quiet => (
                if active {
                    panel_soft()
                } else {
                    Color32::TRANSPARENT
                },
                line(),
                if active { text_color() } else { muted_color() },
            ),
            PillKind::Danger => {
                let fill = if active {
                    if is_light() {
                        blend(bad(), Color32::BLACK, 0.14)
                    } else {
                        blend(bad(), Color32::WHITE, 0.08)
                    }
                } else {
                    bad()
                };
                let ink = if is_light() {
                    Color32::WHITE
                } else {
                    Color32::from_rgb(24, 9, 6)
                };
                (fill, fill, ink)
            }
        }
    };
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect(
            rect,
            radius,
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(1.5),
                radius + 1.5,
                Stroke::new(
                    1.4_f32,
                    if kind_is_primary(kind) {
                        text_color()
                    } else {
                        accent()
                    },
                ),
                StrokeKind::Outside,
            );
        }
        let mut x = rect.left() + 12.0;
        if let Some(name) = icon_name {
            let icon_rect =
                Rect::from_center_size(egui::pos2(x + 7.5, rect.center().y), Vec2::splat(15.0));
            paint_icon(ui, icon_rect, name, ink);
            x += icon_w;
        }
        painter.text(
            egui::pos2(x, rect.center().y),
            Align2::LEFT_CENTER,
            text,
            font,
            ink,
        );
    }
    if response.clicked() || keyboard {
        response.mark_changed();
    }
    response
}

fn kind_is_primary(kind: PillKind) -> bool {
    matches!(kind, PillKind::Primary | PillKind::Danger)
}

pub fn primary_icon_button(ui: &mut Ui, icon_name: &str, text: &str) -> egui::Response {
    pill_button(ui, Some(icon_name), text, PillKind::Primary)
}

/// Width of each button when `count` buttons share one row of `available` px.
pub fn equal_button_width(available: f32, count: usize) -> f32 {
    let count = count.max(1) as f32;
    ((available - GAP_SM * (count - 1.0)) / count)
        .floor()
        .max(72.0)
}

/// One row of equally wide icon buttons, so two actions read with the same
/// weight. Returns whether each button was clicked.
pub fn equal_icon_buttons(ui: &mut Ui, buttons: &[(&str, &str)], primary: bool) -> Vec<bool> {
    let width = equal_button_width(ui.available_width(), buttons.len());
    let mut clicked = Vec::with_capacity(buttons.len());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP_SM;
        for (icon, text) in buttons {
            let kind = if primary {
                PillKind::Primary
            } else {
                PillKind::Secondary
            };
            clicked.push(pill_button_sized(ui, Some(icon), text, kind, width, CONTROL_H).clicked());
        }
    });
    clicked
}

pub fn secondary_icon_button(ui: &mut Ui, icon_name: &str, text: &str) -> egui::Response {
    pill_button(ui, Some(icon_name), text, PillKind::Secondary)
}

pub fn quiet_icon_button(ui: &mut Ui, icon_name: &str, text: &str) -> egui::Response {
    pill_button(ui, Some(icon_name), text, PillKind::Quiet)
}

pub fn danger_icon_button(ui: &mut Ui, icon_name: &str, text: &str) -> egui::Response {
    pill_button(ui, Some(icon_name), text, PillKind::Danger)
}

pub fn primary_button(ui: &mut Ui, text: impl Into<String>) -> egui::Response {
    ui.add(accent_button(text))
}

pub fn secondary_button(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).font(button_font()).color(text_color()))
            .fill(panel())
            .stroke(Stroke::new(1.0_f32, line()))
            .corner_radius(PILL)
            .min_size(Vec2::new(0.0, CONTROL_H)),
    )
}

/// Low-emphasis action. It keeps the same height, border and radius as every
/// other button so rows of actions line up.
pub fn quiet_button(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).font(button_font()).color(muted_color()))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0_f32, line()))
            .corner_radius(PILL)
            .min_size(Vec2::new(0.0, CONTROL_H)),
    )
}

/// A quiet pill button at a caller-chosen height, for rows where every
/// control shares one height instead of the default control height.
pub fn quiet_button_sized(ui: &mut Ui, text: &str, height: f32) -> egui::Response {
    let width = pill_button_width(ui, None, text);
    pill_button_sized(ui, None, text, PillKind::Quiet, width, height)
}

/// A standard text field with the same border, fill and focus ring everywhere.
pub fn text_field(
    ui: &mut Ui,
    id_salt: &str,
    value: &mut String,
    hint: &str,
    width: f32,
    height: f32,
) -> egui::Response {
    let inner_w = (width - 22.0).max(24.0);
    // The frame adds 7 px padding and a 1 px stroke on both vertical sides.
    let inner_h = (height - 16.0).max(16.0);
    let id = ui.make_persistent_id(id_salt);
    let radius = height * 0.5;
    let output = Frame::NONE
        .fill(field_bg())
        .stroke(Stroke::new(1.0_f32, line()))
        .corner_radius(radius)
        .inner_margin(Margin::symmetric(11, 7))
        .show(ui, |ui| {
            // The theme floors interactive widgets at CONTROL_H; lower it for
            // the inner edit so the outer frame keeps the requested height.
            ui.spacing_mut().interact_size.y = inner_h;
            ui.add_sized(
                [inner_w, inner_h],
                egui::TextEdit::singleline(value)
                    .id(id)
                    .frame(Frame::NONE)
                    .hint_text(RichText::new(hint).color(faint_color()))
                    .font(FontId::proportional(12.0))
                    .text_color(text_color())
                    .margin(Margin::ZERO)
                    .align(Align2::LEFT_CENTER),
            )
        });
    if output.inner.has_focus() || output.inner.is_pointer_button_down_on() {
        ui.painter().rect_stroke(
            output.response.rect,
            radius,
            Stroke::new(1.4_f32, accent()),
            StrokeKind::Inside,
        );
    }
    output.inner.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::TextInput,
            ui.is_enabled(),
            field_accessible_name(hint),
        )
    });
    output.inner
}

/// Screen-reader name for a text field: its hint, or a plain fallback when a
/// caller has no visible hint.
pub fn field_accessible_name(hint: &str) -> &str {
    let trimmed = hint.trim();
    if trimmed.is_empty() {
        "Text field"
    } else {
        trimmed
    }
}

/// Pill search field with the Hugeicons search glyph inside, matching the
/// search box in the reference dashboard.
pub fn search_field(
    ui: &mut Ui,
    id_salt: &str,
    value: &mut String,
    hint: &str,
    width: f32,
    height: f32,
) -> egui::Response {
    let inner_w = (width - 47.0).max(24.0);
    // Match text_field: padding and stroke take 16 px of the set height.
    let inner_h = (height - 16.0).max(16.0);
    let radius = height * 0.5;
    let id = ui.make_persistent_id(id_salt);
    let output = Frame::NONE
        .fill(field_bg())
        .stroke(Stroke::new(1.0_f32, line()))
        .corner_radius(radius)
        .inner_margin(Margin::symmetric(12, 7))
        .show(ui, |ui| {
            // Lower the interactive height floor to the inner slot so the
            // search field matches the 34 px button beside it.
            ui.spacing_mut().interact_size.y = inner_h;
            ui.allocate_ui_with_layout(
                Vec2::new((inner_w + 15.0 + 6.0).max(24.0), inner_h),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    huge_icon(ui, "search-01", 15.0, muted_color());
                    ui.add_sized(
                        [inner_w, inner_h],
                        egui::TextEdit::singleline(value)
                            .id(id)
                            .frame(Frame::NONE)
                            .hint_text(RichText::new(hint).color(faint_color()))
                            .font(FontId::proportional(12.0))
                            .text_color(text_color())
                            .margin(Margin::ZERO)
                            .align(Align2::LEFT_CENTER),
                    )
                },
            )
            .inner
        });
    if output.inner.has_focus() || output.inner.is_pointer_button_down_on() {
        ui.painter().rect_stroke(
            output.response.rect,
            radius,
            Stroke::new(1.4_f32, accent()),
            StrokeKind::Inside,
        );
    }
    output.inner.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::TextInput,
            ui.is_enabled(),
            field_accessible_name(hint),
        )
    });
    output.inner
}

/// One selectable row in a dialog list: title, optional secondary line, and a
/// clear selected state.
pub fn choice_row(
    ui: &mut Ui,
    selected: bool,
    title: &str,
    subtitle: &str,
    height: f32,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let keyboard = activated(ui, &response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, title)
    });
    if response.clicked() || keyboard {
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let hovered = response.hovered();
        let fill = if selected {
            accent_soft()
        } else if hovered {
            panel_soft()
        } else {
            Color32::TRANSPARENT
        };
        let border = if selected { accent() } else { line() };
        painter.rect(
            rect,
            RADIUS,
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(1.5),
                RADIUS + 1.5,
                Stroke::new(1.4_f32, accent()),
                StrokeKind::Outside,
            );
        }
        let pad = 10.0;
        let mut right = rect.right() - pad;
        if selected {
            let dot = egui::pos2(right - 3.0, rect.center().y);
            painter.circle_filled(dot, 4.0, accent());
            painter.circle_filled(dot, 1.6, on_accent());
            right -= 16.0;
        }
        let title_font = FontId::new(12.0, FontFamily::Proportional);
        let sub_font = mono(9.0);
        let text_w = (right - rect.left() - pad).max(40.0);
        let title_y = if subtitle.is_empty() {
            rect.center().y
        } else {
            rect.center().y - 7.0
        };
        let title_text = fit_label(ui, title, &title_font, text_w);
        painter.text(
            egui::pos2(rect.left() + pad, title_y),
            Align2::LEFT_CENTER,
            title_text,
            title_font,
            text_color(),
        );
        if !subtitle.is_empty() {
            let sub_text = fit_label(ui, subtitle, &sub_font, text_w);
            painter.text(
                egui::pos2(rect.left() + pad, rect.center().y + 8.0),
                Align2::LEFT_CENTER,
                sub_text,
                sub_font,
                muted_color(),
            );
        }
    }
    response
}

pub(crate) fn fit_label(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    let painter = ui.painter();
    if painter
        .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x
        <= max_width
    {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut next = out.clone();
        next.push(ch);
        let width = painter
            .layout_no_wrap(format!("{next}…"), font.clone(), Color32::WHITE)
            .size()
            .x;
        if width > max_width {
            break;
        }
        out = next;
    }
    format!("{}…", out.trim_end())
}

/// True when a custom widget is clicked, or has keyboard focus and gets Enter
/// or Space. Plain egui buttons already do this; hand-painted controls need it.
pub fn activated(ui: &Ui, response: &egui::Response) -> bool {
    response.has_focus()
        && ui.input(|input| {
            input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space)
        })
}

pub fn switch(ui: &mut Ui, label: &str, on: &mut bool) -> egui::Response {
    switch_with_metrics(ui, label, on, Vec2::new(SWITCH_W, 28.0), 22.0)
}

/// A switch whose hit area and track use `height`, so it can share one height
/// and centre line with fixed-height buttons in the same row.
pub fn switch_sized(ui: &mut Ui, label: &str, on: &mut bool, height: f32) -> egui::Response {
    switch_with_metrics(ui, label, on, Vec2::new(SWITCH_W, height), height)
}

fn switch_with_metrics(
    ui: &mut Ui,
    label: &str,
    on: &mut bool,
    hit_size: Vec2,
    track_h: f32,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let (hit, mut response) = ui.allocate_exact_size(hit_size, Sense::click());
    let keyboard = enabled && activated(ui, &response);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *on, label));
    if enabled && (response.clicked() || keyboard) {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool(response.id, *on);
    let radius = track_h * 0.5;
    let rect = Rect::from_center_size(hit.center(), Vec2::new(38.0, track_h));
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        radius,
        if !enabled {
            with_alpha(if *on { accent_fill() } else { panel_soft() }, 110)
        } else if *on {
            accent_fill()
        } else {
            panel_soft()
        },
    );
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, if *on { accent_fill() } else { line() }),
        StrokeKind::Inside,
    );
    let knob_r = ((track_h - 8.0) * 0.5).max(1.0);
    let knob_x = rect.left() + radius + (rect.width() - radius * 2.0) * t;
    painter.circle_filled(
        egui::pos2(knob_x, rect.center().y),
        knob_r,
        if !enabled {
            with_alpha(muted_color(), 130)
        } else if *on {
            on_accent()
        } else {
            muted_color()
        },
    );
    if enabled && response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            radius + 2.0,
            Stroke::new(1.4_f32, accent()),
            StrokeKind::Outside,
        );
    }
    response
}

/// Height painted by `badge` and `status_chip`; callers size their container
/// to this so the rounded background is never clipped.
pub const BADGE_HEIGHT: f32 = 22.0;

pub fn badge(ui: &mut Ui, text: &str) -> egui::Response {
    status_chip_with(ui, text, muted_color())
}

/// Compact status chip with a small coloured dot, like the reference
/// dashboard's "Ready" / "Review" pills.
pub fn status_chip(ui: &mut Ui, text: &str, dot: Color32) -> egui::Response {
    status_chip_with(ui, text, dot)
}

fn status_chip_with(ui: &mut Ui, text: &str, dot: Color32) -> egui::Response {
    let label = text.to_uppercase();
    let font = FontId::new(10.5, FontFamily::Proportional);
    let text_width = ui
        .painter()
        .layout_no_wrap(label.clone(), font.clone(), muted_color())
        .size()
        .x;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new((text_width + 30.0).max(40.0), BADGE_HEIGHT),
        egui::Sense::hover(),
    );
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, 11.0, panel_soft());
        painter.circle_filled(egui::pos2(rect.left() + 10.0, rect.center().y), 2.6, dot);
        painter.text(
            egui::pos2(rect.left() + 17.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            if is_light() {
                text_color()
            } else {
                muted_color()
            },
        );
    }
    response
}

/// A large rounded, tinted hero panel with a soft glow and hatch texture.
/// Returns the rect for the caller to paint its content on top.
pub fn hero_panel(ui: &mut Ui, size: Vec2) -> egui::Response {
    let card_id = ui.next_auto_id().value();
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let palette = colors();
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        CARD_RADIUS,
        blend(palette.hero_b, palette.hero_a, 0.35),
    );
    // A gentle top-left warm wash built from translucent rounded layers.
    paint_glow(
        &painter,
        Rect::from_min_size(
            rect.min,
            Vec2::new(rect.width() * 0.72, rect.height() * 1.15),
        ),
        CARD_RADIUS,
        palette.hero_a,
        if is_light() { 130 } else { 190 },
    );
    paint_glow(
        &painter,
        Rect::from_center_size(
            egui::pos2(
                rect.right() - rect.width() * 0.16,
                rect.top() + rect.height() * 0.28,
            ),
            Vec2::splat(rect.height() * 1.35),
        ),
        rect.height() * 0.68,
        palette.accent,
        if is_light() { 34 } else { 54 },
    );
    // Fine diagonal hatch on the right side, like the dark reference hero.
    let hatch_rect = Rect::from_min_max(
        egui::pos2(rect.left() + rect.width() * 0.55, rect.top() + 2.0),
        egui::pos2(rect.right() - 2.0, rect.bottom() - 2.0),
    );
    paint_hatch(
        &painter,
        hatch_rect,
        with_alpha(palette.text, if is_light() { 10 } else { 14 }),
        6.0,
    );
    painter.rect_stroke(
        rect,
        CARD_RADIUS,
        Stroke::new(1.0_f32, with_alpha(palette.line, 200)),
        StrokeKind::Inside,
    );
    crate::snow::paint_cap(ui.painter(), rect, card_id);
    response
}

pub fn store_chip(ui: &mut Ui, text: &str, included: bool) -> egui::Response {
    let label = text.to_uppercase();
    let font = FontId::new(11.0, FontFamily::Proportional);
    let text_width = ui
        .painter()
        .layout_no_wrap(label.clone(), font.clone(), muted_color())
        .size()
        .x;
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(text_width + 34.0, 28.0), egui::Sense::click());
    let keyboard = activated(ui, &response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), included, text)
    });
    if response.clicked() || keyboard {
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let (fill, border, ink) = if included {
            (
                with_alpha(accent(), if is_light() { 32 } else { 22 }),
                if hovered { accent() } else { line() },
                text_color(),
            )
        } else {
            (
                Color32::TRANSPARENT,
                if hovered { accent() } else { line() },
                if hovered { text_color() } else { muted_color() },
            )
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 14.0, fill);
        painter.rect_stroke(rect, 14.0, Stroke::new(1.0_f32, border), StrokeKind::Inside);
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(1.5),
                15.5,
                Stroke::new(1.4_f32, accent()),
                StrokeKind::Outside,
            );
        }
        painter.circle_filled(
            egui::pos2(rect.left() + 12.0, rect.center().y),
            3.0,
            if included { accent() } else { line() },
        );
        painter.text(
            egui::pos2(rect.left() + 22.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            ink,
        );
    }
    response
}

pub fn live_dot(ui: &mut Ui, active: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    // Static dot: a time-based pulse changes colour on every repaint and
    // flickers while the pointer (and therefore repaints) moves.
    let painter = ui.painter();
    let center = rect.center();
    if active {
        painter.circle_filled(center, 6.0, with_alpha(accent(), 48));
        painter.circle_filled(center, 3.4, accent());
    } else {
        painter.circle_stroke(center, 3.4, Stroke::new(1.0_f32, muted_color()));
    }
}

pub fn segmented(ui: &mut Ui, current: &str, options: &[(&str, &str)]) -> Option<String> {
    let mut clicked = None;
    let font = FontId::new(11.5, FontFamily::Proportional);
    Frame::NONE
        .fill(panel_soft())
        .stroke(Stroke::new(1.0_f32, with_alpha(line(), 190)))
        .corner_radius(PILL)
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (value, label) in options {
                    let selected = *value == current;
                    let response = ui.add(
                        egui::Button::new(RichText::new(*label).font(font.clone()).color(
                            if selected {
                                text_color()
                            } else {
                                muted_color()
                            },
                        ))
                        .fill(if selected {
                            panel()
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(if selected {
                            Stroke::new(1.0_f32, with_alpha(line(), 220))
                        } else {
                            Stroke::NONE
                        })
                        .corner_radius((CONTROL_H - 6.0) * 0.5)
                        .min_size(Vec2::new(62.0, CONTROL_H - 6.0)),
                    );
                    if response.clicked() {
                        clicked = Some((*value).to_string());
                    }
                }
            });
        });
    clicked
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(colors().muted).size(11.0)
}

pub fn section(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(mono_medium(10.0))
            .color(colors().muted),
    );
}

/// Section label with a small Hugeicons glyph on its left.
pub fn section_icon(ui: &mut Ui, icon_name: &str, text: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        huge_icon(ui, icon_name, 15.0, muted_color());
        ui.label(
            RichText::new(text.to_uppercase())
                .font(mono_medium(10.0))
                .color(colors().muted),
        );
    });
}

pub fn mono_label(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text.into())
        .font(mono_medium(size))
        .color(colors().muted)
}

pub fn truncate(text: &str, max: usize) -> String {
    let mut chars = text.chars();
    let shortened = chars.by_ref().take(max).collect::<String>();
    if chars.next().is_some() {
        format!("{shortened}…")
    } else {
        shortened
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_colour_hex_and_hsv_round_trip() {
        assert_eq!(
            parse_hex_color("#E9B25D"),
            Some(Color32::from_rgb(233, 178, 93))
        );
        assert_eq!(
            parse_hex_color("4c5fe6"),
            Some(Color32::from_rgb(76, 95, 230))
        );
        assert_eq!(hex_color(Color32::from_rgb(76, 95, 230)), "#4C5FE6");
        assert!(parse_hex_color("").is_none());
        assert!(parse_hex_color("#12").is_none());
        assert!(parse_hex_color("#GGGGGG").is_none());
        for color in [
            Color32::from_rgb(233, 178, 93),
            Color32::from_rgb(76, 95, 230),
            Color32::from_rgb(0, 0, 0),
            Color32::from_rgb(255, 255, 255),
            Color32::from_rgb(20, 200, 90),
        ] {
            let (h, s, v) = rgb_to_hsv(color);
            assert_eq!(hsv_to_rgb(h, s, v), color);
            let hex = hex_color(color);
            assert_eq!(parse_hex_color(&hex), Some(color));
        }
    }

    #[test]
    fn graph_colour_setting_overrides_the_accent_and_falls_back_to_it() {
        set_graph_color_hex("");
        LIGHT_MODE.store(false, Ordering::Relaxed);
        assert_eq!(graph_color(), DARK.accent);
        set_graph_color_hex("#4C5FE6");
        assert_eq!(graph_color(), Color32::from_rgb(76, 95, 230));
        set_graph_color_hex("not a colour");
        assert_eq!(graph_color(), DARK.accent);
        set_graph_color_hex("");
    }

    #[test]
    fn theme_mode_resolution() {
        assert!(resolve_light("light"));
        assert!(resolve_light(" LIGHT "));
        assert!(!resolve_light("dark"));
        assert_eq!(resolve_light("system"), system_is_light());
    }

    #[test]
    fn winter_runs_in_december_only() {
        let december = chrono::NaiveDate::from_ymd_opt(2026, 12, 24).expect("date");
        let january = chrono::NaiveDate::from_ymd_opt(2027, 1, 1).expect("date");
        assert!(resolve_winter(true, december));
        assert!(!resolve_winter(false, december));
        assert!(!resolve_winter(true, january));
        assert!(!resolve_winter(
            true,
            chrono::NaiveDate::from_ymd_opt(2026, 7, 1).expect("date")
        ));
    }

    #[test]
    fn winter_palettes_meet_wcag_aa_on_their_real_surfaces() {
        for (name, palette) in [("winter dark", WINTER_DARK), ("winter light", WINTER_LIGHT)] {
            let hero = blend(palette.hero_b, palette.hero_a, 0.35);
            let accent_soft = blend(palette.panel, palette.accent, 24.0 / 255.0);
            let surfaces = [
                palette.bg,
                palette.sidebar,
                palette.panel,
                palette.panel_soft,
                palette.field,
                palette.hover,
                palette.hero_a,
                palette.hero_b,
                hero,
                accent_soft,
            ];
            for (label, fg) in [
                ("text", palette.text),
                ("muted", palette.muted),
                ("faint", palette.faint),
            ] {
                for bg in surfaces {
                    let ratio = contrast(fg, bg);
                    assert!(ratio >= 4.5, "{name} {label} on {bg:?}: {ratio:.2}");
                }
            }
            for bg in surfaces {
                let ratio = contrast(palette.accent, bg);
                assert!(ratio >= 3.0, "{name} accent on {bg:?}: {ratio:.2}");
            }
            for (label, fg, bg) in [
                ("on_accent", palette.on_accent, palette.accent_fill),
                ("good", palette.good, palette.panel),
                ("good", palette.good, palette.bg),
                ("bad", palette.bad, palette.panel),
                ("bad", palette.bad, palette.bg),
                ("warn", palette.warn, palette.panel),
                ("warn", palette.warn, palette.panel_soft),
                ("warn", palette.warn, palette.bg),
            ] {
                let ratio = contrast(fg, bg);
                assert!(ratio >= 4.5, "{name} {label} on {bg:?}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn palette_text_is_distinct_from_backgrounds() {
        for palette in [DARK, LIGHT, WINTER_DARK, WINTER_LIGHT] {
            assert_ne!(palette.bg, palette.text);
            assert_ne!(palette.sidebar, palette.text);
            assert_ne!(palette.panel, palette.text);
            assert_ne!(palette.panel_soft, palette.text);
            assert_ne!(palette.accent, palette.bg);
        }
    }

    #[test]
    fn palettes_match_the_reference_design() {
        // Light: cool soft surfaces with indigo accent and a lavender/peach hero.
        assert_eq!(LIGHT.bg, Color32::from_rgb(241, 241, 245));
        assert_eq!(LIGHT.panel, Color32::from_rgb(255, 255, 255));
        assert_eq!(LIGHT.accent, Color32::from_rgb(76, 95, 230));
        assert_ne!(LIGHT.hero_a, LIGHT.hero_b);
        // Dark: GitHub Primer greys with the amber accent from the dark reference.
        assert_eq!(DARK.bg, Color32::from_rgb(13, 17, 23));
        assert_eq!(DARK.panel, Color32::from_rgb(22, 27, 34));
        assert_eq!(DARK.panel_soft, Color32::from_rgb(31, 36, 44));
        assert_eq!(DARK.hover, Color32::from_rgb(31, 36, 44));
        assert_eq!(DARK.line, Color32::from_rgb(48, 54, 61));
        assert_eq!(DARK.text, Color32::from_rgb(230, 237, 243));
        assert_eq!(DARK.muted, Color32::from_rgb(139, 148, 158));
        assert_eq!(DARK.faint, Color32::from_rgb(177, 186, 196));
        assert_eq!(DARK.accent, Color32::from_rgb(233, 178, 93));
        assert_eq!(
            LIGHT.hero_b,
            Color32::from_rgb(252, 241, 232),
            "light hero keeps the soft peach tint"
        );
    }

    fn channel_luminance(value: u8) -> f32 {
        let c = value as f32 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let la = 0.2126 * channel_luminance(a.r())
            + 0.7152 * channel_luminance(a.g())
            + 0.0722 * channel_luminance(a.b());
        let lb = 0.2126 * channel_luminance(b.r())
            + 0.7152 * channel_luminance(b.g())
            + 0.0722 * channel_luminance(b.b());
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn dark_palette_text_meets_wcag_aa_on_its_real_surfaces() {
        let hero = blend(DARK.hero_b, DARK.hero_a, 0.35);
        let accent_soft = blend(DARK.panel, DARK.accent, 24.0 / 255.0);
        let surfaces = [
            DARK.bg,
            DARK.sidebar,
            DARK.panel,
            DARK.panel_soft,
            DARK.field,
            DARK.hover,
            DARK.hero_a,
            DARK.hero_b,
            hero,
            accent_soft,
        ];
        for (name, fg) in [
            ("text", DARK.text),
            ("muted", DARK.muted),
            ("faint", DARK.faint),
        ] {
            for bg in surfaces {
                let ratio = contrast(fg, bg);
                assert!(ratio >= 4.5, "dark {name} on {:?}: {ratio:.2}", bg);
            }
        }
        // Amber is used for large accent text and focused highlights.
        for bg in surfaces {
            let ratio = contrast(DARK.accent, bg);
            assert!(ratio >= 3.0, "dark accent on {:?}: {ratio:.2}", bg);
        }
        for (name, fg, bg) in [
            ("on_accent", DARK.on_accent, DARK.accent_fill),
            ("good", DARK.good, DARK.panel),
            ("good", DARK.good, DARK.bg),
            ("bad", DARK.bad, DARK.panel),
            ("bad", DARK.bad, DARK.bg),
            ("warn", DARK.warn, DARK.panel),
            ("warn", DARK.warn, DARK.panel_soft),
            ("warn", DARK.warn, DARK.bg),
        ] {
            let ratio = contrast(fg, bg);
            assert!(ratio >= 4.5, "dark {name} on {:?}: {ratio:.2}", bg);
        }
    }
}

#[cfg(test)]
mod accessibility_tests {
    use super::*;

    fn luminance(color: Color32) -> f32 {
        let channel = |value: u8| {
            let v = value as f32 / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn high_contrast_palettes_keep_text_and_borders_readable() {
        for palette in [high_contrast_palette(false), high_contrast_palette(true)] {
            for background in [
                palette.bg,
                palette.panel,
                palette.panel_soft,
                palette.field,
                palette.hover,
            ] {
                assert!(
                    contrast(palette.text, background) >= 7.0,
                    "text on background needs AAA contrast"
                );
                assert!(
                    contrast(palette.muted, background) >= 4.5,
                    "muted text needs AA contrast"
                );
                assert!(
                    contrast(palette.faint, background) >= 4.5,
                    "faint text needs AA contrast"
                );
            }
            assert!(contrast(palette.accent, palette.bg) >= 4.5);
            assert!(contrast(palette.on_accent, palette.accent_fill) >= 4.5);
            assert!(contrast(palette.line, palette.panel) >= 4.5);
        }
        assert_ne!(high_contrast_palette(false).bg, DARK.bg);
        assert_ne!(high_contrast_palette(true).bg, LIGHT.bg);
    }

    #[test]
    fn text_fields_have_a_screen_reader_name_even_without_a_hint() {
        assert_eq!(
            field_accessible_name("Search settings."),
            "Search settings."
        );
        assert_eq!(field_accessible_name("   "), "Text field");
        let source = include_str!("ui_theme.rs");
        assert!(source.contains("egui::Role::TextInput"));
        assert!(source.contains("field_accessible_name(hint)"));
        let snow = include_str!("snow.rs");
        assert!(snow.contains("crate::ui_theme::reduce_motion()"));
    }

    #[test]
    fn colour_blind_chart_styles_use_distinct_patterns_and_a_safe_palette() {
        let (first, p0) = chart_series_style(0);
        let (second, p1) = chart_series_style(1);
        assert_eq!(p0, "stripes");
        assert_eq!(p1, "dots");
        assert_eq!(chart_series_style(2).1, "lines");
        assert_eq!(chart_series_style(3).1, "stripes");
        assert_ne!(first, second);
        let palette = colorblind_palette();
        for (i, a) in palette.iter().enumerate() {
            for b in palette.iter().skip(i + 1) {
                assert_ne!(a, b);
            }
        }
    }
}
