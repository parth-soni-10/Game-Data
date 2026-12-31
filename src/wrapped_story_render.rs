//! The 10-slide wrapped story renderer. One deterministic CPU renderer draws
//! every slide (1080 x 1920, 9:16) and the 1080 x 1350 share card, using the
//! same Space Grotesk and IBM Plex Mono fonts and the same paper-and-ink
//! palette as the rest of Game Hours.
//!
//! The look is one printed paper page, continued: paper ground, ink type,
//! olive units, lime marker strokes. Every slide has the same story chrome
//! (segmented progress bar, brand line, slide counter) and its own layout.
//! All motion is a function of the slide's local time in seconds, so any
//! frame can be drawn on its own and the finished slide is the still frame.

use std::sync::OnceLock;

use fontdue::{Font, FontSettings};
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Rect,
    Stroke, Transform,
};

use crate::wrapped::short_duration;
use crate::wrapped_story::{
    average_label, date_range_label, hours_label, streak_range_label, time_range_label,
    total_hours_label, weekday_date_label, SlideKind, WrappedStory, LEADERBOARD_SIZE,
    MONTH_LETTERS, MONTH_NAMES,
};

pub const STORY_WIDTH: u32 = 1080;
pub const STORY_HEIGHT: u32 = 1920;
pub const CARD_WIDTH: u32 = 1080;
pub const CARD_HEIGHT: u32 = 1350;

const PAD: f32 = 88.0;
const CONTENT: f32 = STORY_WIDTH as f32 - PAD * 2.0;
const CARD_PAD: f32 = 84.0;
const CARD_CONTENT: f32 = CARD_WIDTH as f32 - CARD_PAD * 2.0;

const PAPER: [u8; 3] = [0xf4, 0xf1, 0xe8];
const INK: [u8; 3] = [0x1c, 0x22, 0x15];
const MUTED: [u8; 3] = [0x53, 0x5b, 0x46];
const OLIVE: [u8; 3] = [0x6f, 0x8f, 0x1f];
const LIME: [u8; 3] = [0xc6, 0xee, 0x4a];

const TRACK_TIGHT: f32 = -0.035;
const TRACK_TITLE: f32 = -0.03;
const TRACK_TEXT: f32 = -0.01;

struct Fonts {
    bold: Font,
    medium: Font,
    mono_medium: Font,
}

fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let load = |bytes: &'static [u8]| {
            Font::from_bytes(bytes, FontSettings::default()).expect("bundled font")
        };
        Fonts {
            bold: load(include_bytes!("../assets/fonts/SpaceGrotesk-Bold.ttf")),
            medium: load(include_bytes!("../assets/fonts/SpaceGrotesk-Medium.ttf")),
            mono_medium: load(include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf")),
        }
    })
}

fn clamp01(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

pub fn ease_out(value: f32) -> f32 {
    let t = clamp01(value);
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_in_out(value: f32) -> f32 {
    let t = clamp01(value);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

fn phase(time: f32, start: f32, duration: f32) -> f32 {
    if duration <= 0.0 {
        return if time >= start { 1.0 } else { 0.0 };
    }
    clamp01((time - start) / duration)
}

/// Entry: ease out from `start` over `duration`.
fn enter(time: f32, start: f32, duration: f32) -> f32 {
    ease_out(phase(time, start, duration))
}

/// Wipe or rule: ease in-out from `start` over `duration`.
fn wipe(time: f32, start: f32, duration: f32) -> f32 {
    ease_in_out(phase(time, start, duration))
}

fn rise(p: f32, pixels: f32) -> f32 {
    (1.0 - p) * pixels
}

struct Sheet {
    pixmap: Pixmap,
    s: f32,
    w: f32,
    h: f32,
}

impl Sheet {
    fn new(w: f32, h: f32, scale: f32) -> Self {
        let s = scale.clamp(0.05, 4.0);
        let pw = (w * s).round().max(1.0) as u32;
        let ph = (h * s).round().max(1.0) as u32;
        Self {
            pixmap: Pixmap::new(pw, ph).expect("pixmap"),
            s,
            w,
            h,
        }
    }

    fn fill(&mut self, color: [u8; 3], alpha: f32) {
        let a = (clamp01(alpha) * 255.0).round() as u8;
        self.pixmap
            .fill(Color::from_rgba8(color[0], color[1], color[2], a));
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [u8; 3], alpha: f32) {
        if alpha <= 0.0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let s = self.s;
        if let Some(rect) = Rect::from_xywh(x * s, y * s, w * s, h * s) {
            let paint = solid_paint(color, alpha);
            self.pixmap
                .fill_rect(rect, &paint, Transform::identity(), None);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn round_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        color: [u8; 3],
        alpha: f32,
    ) {
        if alpha <= 0.0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let s = self.s;
        let Some(path) = round_rect_path(x * s, y * s, w * s, h * s, radius * s) else {
            return;
        };
        let paint = solid_paint(color, alpha);
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_round_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        thickness: f32,
        color: [u8; 3],
        alpha: f32,
    ) {
        if alpha <= 0.0 || w <= 0.0 || h <= 0.0 || thickness <= 0.0 {
            return;
        }
        let s = self.s;
        let half = thickness / 2.0;
        let Some(path) = round_rect_path(
            (x + half) * s,
            (y + half) * s,
            (w - thickness).max(0.0) * s,
            (h - thickness).max(0.0) * s,
            (radius - half).max(0.0) * s,
        ) else {
            return;
        };
        let paint = solid_paint(color, alpha);
        let stroke = Stroke {
            width: thickness * s,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    /// A ring arc centred on (cx, cy), starting at the top and running
    /// clockwise for `sweep` (0..1) of the circle. `thickness` is the full
    /// stroke width.
    #[allow(clippy::too_many_arguments)]
    fn ring_arc(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        thickness: f32,
        color: [u8; 3],
        alpha: f32,
        sweep: f32,
    ) {
        let sweep = clamp01(sweep);
        if sweep <= 0.0 || alpha <= 0.0 {
            return;
        }
        let s = self.s;
        let pw = self.pixmap.width() as i32;
        let ph = self.pixmap.height() as i32;
        let cxp = cx * s;
        let cyp = cy * s;
        let r = radius * s;
        let half = thickness * s / 2.0;
        let outer = r + half + 1.5;
        let x0 = ((cxp - outer).floor() as i32).max(0);
        let x1 = ((cxp + outer).ceil() as i32).min(pw - 1);
        let y0 = ((cyp - outer).floor() as i32).max(0);
        let y1 = ((cyp + outer).ceil() as i32).min(ph - 1);
        let tau = std::f32::consts::TAU;
        let data = self.pixmap.data_mut();
        for py in y0..=y1 {
            for px in x0..=x1 {
                let dx = px as f32 + 0.5 - cxp;
                let dy = py as f32 + 0.5 - cyp;
                let dist = (dx * dx + dy * dy).sqrt();
                let radial = (half + 0.5 - (dist - r).abs()).clamp(0.0, 1.0);
                if radial <= 0.0 {
                    continue;
                }
                let mut ang = dx.atan2(-dy);
                if ang < 0.0 {
                    ang += tau;
                }
                let frac = ang / tau;
                let angular = if sweep >= 1.0 {
                    1.0
                } else {
                    let from_end = (sweep - frac) * tau * r;
                    (from_end + 0.5).clamp(0.0, 1.0)
                };
                let cov = radial * angular * alpha;
                if cov <= 0.0 {
                    continue;
                }
                let i = ((py * pw + px) * 4) as usize;
                for (channel, value) in color.iter().enumerate() {
                    let old = data[i + channel] as f32;
                    data[i + channel] = (old * (1.0 - cov) + *value as f32 * cov).round() as u8;
                }
                data[i + 3] = 255;
            }
        }
    }

    /// Paper grain: sparse light and dark specks, deterministic per seed.
    fn grain(&mut self, seed: u32, dots: usize) {
        let mut state = seed | 1;
        let mut next = move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            state as f32 / 4_294_967_296.0
        };
        let pw = self.pixmap.width() as i32;
        let ph = self.pixmap.height() as i32;
        let data = self.pixmap.data_mut();
        for _ in 0..dots {
            let x = (next() * self.w * self.s).floor() as i32;
            let y = (next() * self.h * self.s).floor() as i32;
            let white = next() >= 0.62;
            let (color, alpha) = if white {
                ([255u8, 255, 255], 0.38f32)
            } else {
                (INK, 0.045f32)
            };
            let size = if self.s >= 0.75 && next() < 0.25 {
                2
            } else {
                1
            };
            for dy in 0..size {
                for dx in 0..size {
                    let px = x + dx;
                    let py = y + dy;
                    if px < 0 || py < 0 || px >= pw || py >= ph {
                        continue;
                    }
                    let i = ((py * pw + px) * 4) as usize;
                    for (channel, value) in color.iter().enumerate() {
                        let old = data[i + channel] as f32;
                        data[i + channel] =
                            (old * (1.0 - alpha) + *value as f32 * alpha).round() as u8;
                    }
                    data[i + 3] = 255;
                }
            }
        }
    }
}

fn solid_paint(color: [u8; 3], alpha: f32) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    paint.set_color(Color::from_rgba8(
        color[0],
        color[1],
        color[2],
        (clamp01(alpha) * 255.0).round() as u8,
    ));
    paint
}

fn round_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<tiny_skia::Path> {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish()
}

// ---------- text ----------

fn text_width_tracked(font: &Font, text: &str, px: f32, tracking: f32) -> f32 {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return 0.0;
    }
    let mut width = 0.0;
    for (index, ch) in chars.iter().enumerate() {
        width += font.metrics(*ch, px).advance_width;
        if index + 1 < chars.len() {
            width += tracking * px;
        }
    }
    width
}

fn spaced_width(font: &Font, text: &str, px: f32, spacing: f32) -> f32 {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return 0.0;
    }
    let mut width = 0.0;
    for (index, ch) in chars.iter().enumerate() {
        width += font.metrics(*ch, px).advance_width;
        if index + 1 < chars.len() {
            width += spacing;
        }
    }
    width
}

fn digit_cell(font: &Font, px: f32) -> f32 {
    ('0'..='9')
        .map(|ch| font.metrics(ch, px).advance_width)
        .fold(0.0f32, f32::max)
}

fn number_width(font: &Font, text: &str, px: f32, tracking: f32) -> f32 {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return 0.0;
    }
    let cell = digit_cell(font, px);
    let mut width = 0.0;
    for ch in &chars {
        width += if ch.is_ascii_digit() {
            cell
        } else {
            font.metrics(*ch, px).advance_width
        };
    }
    width + tracking * px * (chars.len().saturating_sub(1)) as f32
}

/// Width of a run in logical pixels at `size` with `tracking` in em.
fn measure(font: &Font, text: &str, size: f32, tracking: f32) -> f32 {
    text_width_tracked(font, text, size, tracking)
}

/// Pick the largest size from `sizes` (largest first) that fits `max_width`.
fn fit_size(font: &Font, text: &str, max_width: f32, sizes: &[f32], tracking: f32) -> f32 {
    for size in sizes {
        if measure(font, text, *size, tracking) <= max_width {
            return *size;
        }
    }
    *sizes.last().unwrap_or(&28.0)
}

/// Fit a single line to `max_width`, shrinking through `sizes`, then cutting
/// at a character with an ellipsis if even the smallest size is too wide.
fn fit_line(
    font: &Font,
    text: &str,
    max_width: f32,
    sizes: &[f32],
    tracking: f32,
) -> (f32, String) {
    for size in sizes {
        if measure(font, text, *size, tracking) <= max_width {
            return (*size, text.to_string());
        }
    }
    let size = *sizes.last().unwrap_or(&24.0);
    let chars: Vec<char> = text.chars().collect();
    let mut cut = chars.len();
    while cut > 1 {
        cut -= 1;
        let mut probe: String = chars[..cut].iter().collect();
        probe.push('…');
        if measure(font, &probe, size, tracking) <= max_width {
            return (size, probe);
        }
    }
    (size, "…".into())
}

fn wrap_words(font: &Font, text: &str, size: f32, max_width: f32, tracking: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if measure(font, word, size, tracking) > max_width {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            let mut chunk = String::new();
            for ch in word.chars() {
                let mut probe = chunk.clone();
                probe.push(ch);
                if !chunk.is_empty() && measure(font, &probe, size, tracking) > max_width {
                    lines.push(std::mem::take(&mut chunk));
                }
                chunk.push(ch);
            }
            current = chunk;
            continue;
        }
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        if !current.is_empty() && measure(font, &candidate, size, tracking) > max_width {
            lines.push(std::mem::take(&mut current));
            current = word.to_string();
        } else {
            current = candidate;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Fit a wrapped block: the largest size from `sizes` whose wrapped lines fit
/// in `max_lines`.
fn fit_block(
    font: &Font,
    text: &str,
    max_width: f32,
    sizes: &[f32],
    tracking: f32,
    max_lines: usize,
) -> (f32, Vec<String>) {
    for size in sizes {
        let lines = wrap_words(font, text, *size, max_width, tracking);
        if lines.len() <= max_lines {
            return (*size, lines);
        }
    }
    let size = *sizes.last().unwrap_or(&36.0);
    (size, wrap_words(font, text, size, max_width, tracking))
}

#[allow(clippy::too_many_arguments)]
fn blit_glyph(
    sheet: &mut Sheet,
    metrics: &fontdue::Metrics,
    bitmap: &[u8],
    gx: i32,
    gy: i32,
    color: [u8; 3],
    alpha: f32,
) {
    let pw = sheet.pixmap.width() as i32;
    let ph = sheet.pixmap.height() as i32;
    let data = sheet.pixmap.data_mut();
    let w = metrics.width;
    let h = metrics.height;
    for row in 0..h {
        let py = gy + row as i32;
        if py < 0 || py >= ph {
            continue;
        }
        for col in 0..w {
            let px = gx + col as i32;
            if px < 0 || px >= pw {
                continue;
            }
            let coverage = bitmap[row * w + col];
            if coverage == 0 {
                continue;
            }
            let a = (coverage as f32 / 255.0) * alpha;
            if a <= 0.0 {
                continue;
            }
            let i = ((py * pw + px) * 4) as usize;
            for (channel, value) in color.iter().enumerate() {
                let old = data[i + channel] as f32;
                data[i + channel] = (old * (1.0 - a) + *value as f32 * a).round() as u8;
            }
            data[i + 3] = 255;
        }
    }
}

/// Draw a glyph run at a logical pen position and baseline. `tracking` is in
/// em. Returns the drawn width in logical pixels.
#[allow(clippy::too_many_arguments)]
fn draw_run(
    sheet: &mut Sheet,
    font: &Font,
    text: &str,
    pen_x: f32,
    baseline: f32,
    size: f32,
    color: [u8; 3],
    alpha: f32,
    tracking: f32,
) -> f32 {
    let s = sheet.s;
    let px = size * s;
    let width = text_width_tracked(font, text, px, tracking);
    if alpha > 0.0 {
        let mut x = pen_x * s;
        let base = baseline * s;
        for ch in text.chars() {
            let (metrics, bitmap) = font.rasterize(ch, px);
            if metrics.width > 0 && metrics.height > 0 {
                let gx = x.round() as i32 + metrics.xmin;
                let gy = base.round() as i32 - metrics.ymin - metrics.height as i32;
                blit_glyph(sheet, &metrics, &bitmap, gx, gy, color, alpha);
            }
            x += metrics.advance_width + tracking * px;
        }
    }
    width / s
}

/// Draw a digits-only run with fixed-width digit cells, so counted numbers
/// never jitter sideways. Returns the drawn width in logical pixels.
#[allow(clippy::too_many_arguments)]
fn draw_number_run(
    sheet: &mut Sheet,
    font: &Font,
    text: &str,
    pen_x: f32,
    baseline: f32,
    size: f32,
    color: [u8; 3],
    alpha: f32,
    tracking: f32,
) -> f32 {
    let s = sheet.s;
    let px = size * s;
    let cell = digit_cell(font, px);
    let width = number_width(font, text, px, tracking);
    if alpha > 0.0 {
        let mut x = pen_x * s;
        let base = baseline * s;
        for ch in text.chars() {
            let (metrics, bitmap) = font.rasterize(ch, px);
            let advance = if ch.is_ascii_digit() {
                cell
            } else {
                metrics.advance_width
            };
            if metrics.width > 0 && metrics.height > 0 {
                let offset = if ch.is_ascii_digit() {
                    (cell - metrics.advance_width) / 2.0
                } else {
                    0.0
                };
                let gx = (x + offset).round() as i32 + metrics.xmin;
                let gy = base.round() as i32 - metrics.ymin - metrics.height as i32;
                blit_glyph(sheet, &metrics, &bitmap, gx, gy, color, alpha);
            }
            x += advance + tracking * px;
        }
    }
    width / s
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
    Right,
}

/// Spaced mono label. `x` is the left edge, centre or right edge. Returns the
/// logical width.
#[allow(clippy::too_many_arguments)]
fn draw_spaced(
    sheet: &mut Sheet,
    font: &Font,
    text: &str,
    x: f32,
    baseline: f32,
    size: f32,
    spacing: f32,
    color: [u8; 3],
    alpha: f32,
    align: Align,
) -> f32 {
    let s = sheet.s;
    let px = size * s;
    let width = spaced_width(font, text, px, spacing * s);
    let mut cursor = match align {
        Align::Left => x * s,
        Align::Center => x * s - width / 2.0,
        Align::Right => x * s - width,
    };
    let base = baseline * s;
    if alpha > 0.0 {
        for ch in text.chars() {
            let (metrics, bitmap) = font.rasterize(ch, px);
            if metrics.width > 0 && metrics.height > 0 {
                let gx = cursor.round() as i32 + metrics.xmin;
                let gy = base.round() as i32 - metrics.ymin - metrics.height as i32;
                blit_glyph(sheet, &metrics, &bitmap, gx, gy, color, alpha);
            }
            cursor += metrics.advance_width + spacing * s;
        }
    }
    width / s
}

/// Logical width of a spaced run drawn at `size` with `spacing`.
fn spaced_measure(font: &Font, text: &str, size: f32, spacing: f32) -> f32 {
    spaced_width(font, text, size, spacing)
}

// ---------- story chrome ----------

/// Segmented progress bar, brand line, slide counter and a rule: the same
/// on every slide, like the story controls in the reference clip.
fn draw_chrome(sheet: &mut Sheet, fonts: &Fonts, index: usize, total: usize, progress: f32) {
    let n = total.max(1) as f32;
    let gap = 10.0;
    let seg_w = (CONTENT - gap * (n - 1.0)) / n;
    for i in 0..total {
        let x = PAD + i as f32 * (seg_w + gap);
        sheet.round_rect(x, 92.0, seg_w, 10.0, 5.0, INK, 0.16);
        if i < index {
            sheet.round_rect(x, 92.0, seg_w, 10.0, 5.0, INK, 1.0);
        } else if i == index {
            let w = seg_w * clamp01(progress);
            if w > 0.0 {
                sheet.round_rect(x, 92.0, w.max(10.0), 10.0, 5.0, INK, 1.0);
            }
        }
    }
    sheet.rect(PAD, 151.0, 16.0, 16.0, LIME, 1.0);
    sheet.stroke_round_rect(PAD, 151.0, 16.0, 16.0, 3.0, 2.0, INK, 1.0);
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        "GAME HOURS WRAPPED",
        PAD + 30.0,
        167.0,
        24.0,
        2.6,
        INK,
        1.0,
        Align::Left,
    );
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        &format!("{:02}/{:02}", index + 1, total),
        STORY_WIDTH as f32 - PAD,
        167.0,
        24.0,
        2.6,
        INK,
        1.0,
        Align::Right,
    );
    sheet.rect(PAD, 200.0, CONTENT, 3.0, INK, 1.0);
}

fn draw_label(sheet: &mut Sheet, fonts: &Fonts, text: &str, baseline: f32, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        text,
        PAD,
        baseline,
        26.0,
        3.0,
        OLIVE,
        alpha,
        Align::Left,
    );
}

fn draw_hint(sheet: &mut Sheet, fonts: &Fonts, text: &str) {
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        text,
        STORY_WIDTH as f32 / 2.0,
        1852.0,
        21.0,
        3.0,
        MUTED,
        0.9,
        Align::Center,
    );
}

fn draw_rule(sheet: &mut Sheet, x: f32, y: f32, width: f32, thickness: f32, alpha: f32) {
    sheet.rect(x, y, width, thickness, INK, alpha);
}

// ---------- slides ----------

fn draw_cover(sheet: &mut Sheet, fonts: &Fonts, story: &WrappedStory, t: f32) {
    let p = enter(t, 0.05, 0.45);
    draw_label(sheet, fonts, "GAME HOURS WRAPPED", 330.0 + rise(p, 12.0), p);

    let size = fit_size(
        &fonts.bold,
        "GAME HOURS",
        CONTENT,
        &[156.0, 142.0, 128.0, 112.0, 96.0],
        TRACK_TIGHT,
    );
    let line_h = (size * 1.02).round();
    let p1 = enter(t, 0.14, 0.55);
    draw_run(
        sheet,
        &fonts.bold,
        "GAME HOURS",
        PAD,
        520.0 + rise(p1, 26.0),
        size,
        INK,
        p1,
        TRACK_TIGHT,
    );
    let base2 = 520.0 + line_h;
    let wrapped_w = measure(&fonts.bold, "WRAPPED", size, TRACK_TIGHT);
    let mark = wipe(t, 0.56, 0.6);
    if mark > 0.0 {
        sheet.round_rect(
            PAD - 14.0,
            base2 - size * 0.80,
            (wrapped_w + 28.0) * mark,
            size * 1.02,
            12.0,
            LIME,
            1.0,
        );
    }
    let p2 = enter(t, 0.26, 0.55);
    draw_run(
        sheet,
        &fonts.bold,
        "WRAPPED",
        PAD,
        base2 + rise(p2, 26.0),
        size,
        INK,
        p2,
        TRACK_TIGHT,
    );
    let base3 = base2 + line_h;
    let p3 = enter(t, 0.40, 0.55);
    draw_run(
        sheet,
        &fonts.bold,
        &story.year.to_string(),
        PAD,
        base3 + rise(p3, 26.0),
        size,
        OLIVE,
        p3,
        TRACK_TIGHT,
    );

    let p4 = enter(t, 0.62, 0.5);
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        "PLAYER 1 / NOW LOADING",
        PAD,
        970.0 + rise(p4, 12.0),
        28.0,
        3.0,
        INK,
        p4,
        Align::Left,
    );

    let mut scans: Vec<String> = Vec::new();
    if story.sessions > 0 {
        scans.push(format!("SESSIONS {}", story.sessions));
    }
    if story.games_played > 0 {
        scans.push(format!("GAMES {}", story.games_played));
    }
    let (number, unit) = total_hours_label(story.total_seconds);
    if unit == "HRS" {
        scans.push(format!("HOURS {number}"));
    } else {
        scans.push(format!("MINUTES {number}"));
    }
    scans.push("READY. TAP TO START".into());
    for (i, line) in scans.iter().enumerate() {
        let p = enter(t, 0.78 + i as f32 * 0.11, 0.4);
        if p <= 0.0 {
            continue;
        }
        let y = 1066.0 + i as f32 * 56.0 + rise(p, 12.0);
        let prefix_w = draw_run(sheet, &fonts.mono_medium, "> ", PAD, y, 29.0, OLIVE, p, 0.0);
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            line,
            PAD + prefix_w,
            y,
            29.0,
            1.6,
            INK,
            p,
            Align::Left,
        );
    }

    let rule = wipe(t, 1.15, 0.6);
    draw_rule(sheet, PAD, 1360.0, CONTENT * rule, 3.0, 1.0);

    let p6 = enter(t, 1.28, 0.5);
    if p6 > 0.0 {
        let mut ticker: Vec<String> = Vec::new();
        if story.sessions > 0 {
            ticker.push(format!("{} SESSIONS", story.sessions));
        }
        if story.games_played > 0 {
            ticker.push(format!("{} GAMES", story.games_played));
        }
        ticker.push(format!("{number} {unit}"));
        ticker.push("YOUR YEAR IN GAME HOURS".into());
        let text = ticker.join(" · ");
        let size = fit_size(
            &fonts.mono_medium,
            &text,
            CONTENT,
            &[23.0, 21.0, 19.0, 17.0],
            2.2,
        );
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            &text,
            PAD,
            1412.0 + rise(p6, 10.0),
            size,
            2.2,
            MUTED,
            p6,
            Align::Left,
        );
    }

    let prompt = enter(t, 1.55, 0.5);
    if prompt > 0.0 {
        let lift = rise(prompt, 14.0);
        let box_w = 392.0;
        sheet.stroke_round_rect(PAD, 1516.0 + lift, box_w, 90.0, 12.0, 3.0, INK, prompt);
        sheet.rect(PAD + 28.0, 1552.0 + lift, 16.0, 16.0, LIME, prompt);
        sheet.stroke_round_rect(PAD + 28.0, 1552.0 + lift, 16.0, 16.0, 3.0, 2.0, INK, prompt);
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            "TAP TO START",
            PAD + 64.0,
            1573.0 + lift,
            28.0,
            3.0,
            INK,
            prompt,
            Align::Left,
        );
    }
    let p8 = enter(t, 1.7, 0.5);
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        "1 PLAYER · YOUR YEAR IN GAMES",
        PAD,
        1672.0 + rise(p8, 10.0),
        22.0,
        2.4,
        MUTED,
        p8,
        Align::Left,
    );
}

fn draw_you_played(sheet: &mut Sheet, fonts: &Fonts, story: &WrappedStory, t: f32) {
    let p = enter(t, 0.05, 0.45);
    let range = date_range_label(story.first_day, story.last_day, story.year)
        .unwrap_or_else(|| format!("YEAR IN PLAY · {}", story.year));
    draw_label(sheet, fonts, &range, 330.0 + rise(p, 12.0), p);

    let title_size = fit_size(
        &fonts.bold,
        "YOU PLAYED",
        CONTENT,
        &[136.0, 122.0, 108.0, 94.0],
        TRACK_TIGHT,
    );
    let p1 = enter(t, 0.15, 0.5);
    draw_run(
        sheet,
        &fonts.bold,
        "YOU PLAYED",
        PAD,
        566.0 + rise(p1, 24.0),
        title_size,
        INK,
        p1,
        TRACK_TIGHT,
    );

    // The total counts up with fixed digit cells; the last frame shows the
    // exact rounded real value, without a unit jump.
    let (final_number, unit) = total_hours_label(story.total_seconds);
    let count = ease_out(phase(t, 0.32, 0.95));
    let shown = (story.total_seconds as f32 * count).round() as i64;
    let live = if t >= 0.32 + 0.95 {
        final_number.clone()
    } else if unit == "HRS" {
        let tenths = ((shown as f64 / 360.0).round()) as i64;
        format!("{}.{}", tenths / 10, tenths % 10)
    } else {
        format!("{}", ((shown as f64 / 60.0).round() as i64).max(0))
    };
    let sizes = [280.0f32, 244.0, 210.0, 180.0, 150.0, 124.0, 100.0, 80.0];
    let unit_size = |size: f32| (size * 0.30).max(36.0);
    let total_width = |size: f32| -> f32 {
        number_width(&fonts.bold, &final_number, size, TRACK_TIGHT)
            + 16.0
            + measure(&fonts.bold, unit, unit_size(size), TRACK_TIGHT)
    };
    let mut size = *sizes.last().unwrap();
    for candidate in sizes {
        if total_width(candidate) <= CONTENT {
            size = candidate;
            break;
        }
    }
    let p2 = enter(t, 0.30, 0.5);
    if p2 > 0.0 {
        let base = 920.0 + rise(p2, 26.0);
        let number_w = draw_number_run(
            sheet,
            &fonts.bold,
            &live,
            PAD,
            base,
            size,
            INK,
            p2,
            TRACK_TIGHT,
        );
        draw_run(
            sheet,
            &fonts.bold,
            unit,
            PAD + number_w + 16.0,
            base,
            unit_size(size),
            OLIVE,
            p2,
            TRACK_TIGHT,
        );
    }

    let p3 = enter(t, 0.86, 0.5);
    if p3 > 0.0 {
        let lift = rise(p3, 12.0);
        let sessions_text = story.sessions.to_string();
        let sessions_w = draw_number_run(
            sheet,
            &fonts.bold,
            &sessions_text,
            PAD,
            1032.0 + lift,
            62.0,
            INK,
            p3,
            TRACK_TIGHT,
        );
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            "SESSIONS LOGGED",
            PAD + sessions_w + 22.0,
            1024.0 + lift,
            28.0,
            2.8,
            INK,
            p3,
            Align::Left,
        );
    }

    // Coverage bar and line: only real values.
    let coverage = story.coverage_percent();
    let mut parts: Vec<String> = Vec::new();
    if let Some(percent) = coverage {
        parts.push(format!("DATA COVERS {percent}% OF {}", story.year));
    }
    if story.games_played > 0 {
        parts.push(format!("{} GAMES", story.games_played));
    }
    if coverage.is_some() {
        let grow = wipe(t, 1.05, 0.75);
        sheet.round_rect(PAD, 1480.0, CONTENT, 12.0, 6.0, INK, 0.14);
        if grow > 0.0 {
            let frac = coverage.unwrap_or(0) as f32 / 100.0;
            let w = CONTENT * frac * grow;
            if w > 0.0 {
                sheet.round_rect(PAD, 1480.0, w.max(12.0), 12.0, 6.0, OLIVE, 1.0);
            }
        }
    }
    if !parts.is_empty() {
        let p4 = enter(t, 1.30, 0.5);
        let text = parts.join(" · ");
        let size = fit_size(
            &fonts.mono_medium,
            &text,
            CONTENT,
            &[26.0, 24.0, 22.0, 20.0],
            2.4,
        );
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            &text,
            PAD,
            1546.0 + rise(p4, 10.0),
            size,
            2.4,
            INK,
            p4,
            Align::Left,
        );
    }
}

fn draw_leaderboard(sheet: &mut Sheet, fonts: &Fonts, story: &WrappedStory, t: f32) {
    let p = enter(t, 0.05, 0.45);
    draw_label(
        sheet,
        fonts,
        "TOP 5 · MOST PLAYED",
        330.0 + rise(p, 12.0),
        p,
    );
    let title_size = fit_size(
        &fonts.bold,
        "LEADERBOARD",
        CONTENT,
        &[136.0, 120.0, 104.0, 90.0],
        TRACK_TIGHT,
    );
    let p1 = enter(t, 0.15, 0.5);
    draw_run(
        sheet,
        &fonts.bold,
        "LEADERBOARD",
        PAD,
        524.0 + rise(p1, 22.0),
        title_size,
        INK,
        p1,
        TRACK_TIGHT,
    );

    let top_seconds = story
        .games
        .first()
        .map(|(_, seconds)| (*seconds).max(1))
        .unwrap_or(1);
    for (i, (name, seconds)) in story.games.iter().take(LEADERBOARD_SIZE).enumerate() {
        let row_top = 628.0 + i as f32 * 158.0;
        let row_in = enter(t, 0.34 + i as f32 * 0.11, 0.45);
        let lift = rise(row_in, 14.0);
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            &format!("{:02}", i + 1),
            PAD,
            row_top + 46.0 + lift,
            26.0,
            2.0,
            OLIVE,
            row_in,
            Align::Left,
        );
        let name_max = CONTENT - 76.0 - 170.0;
        let (name_size, name_text) = fit_line(
            &fonts.bold,
            name,
            name_max,
            &[54.0, 46.0, 40.0, 34.0, 30.0],
            -0.02,
        );
        draw_run(
            sheet,
            &fonts.bold,
            &name_text,
            PAD + 76.0,
            row_top + 50.0 + lift,
            name_size,
            INK,
            row_in,
            -0.02,
        );
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            &hours_label(*seconds),
            STORY_WIDTH as f32 - PAD,
            row_top + 46.0 + lift,
            28.0,
            1.0,
            MUTED,
            row_in,
            Align::Right,
        );
        draw_rule(
            sheet,
            PAD,
            row_top + 132.0,
            CONTENT * wipe(t, 0.40 + i as f32 * 0.11, 0.5),
            2.0,
            0.22,
        );

        let bar_x = PAD + 76.0;
        let bar_w = CONTENT - 76.0;
        sheet.round_rect(bar_x, row_top + 86.0, bar_w, 12.0, 6.0, INK, 0.14);
        let grow = wipe(t, 0.50 + i as f32 * 0.11, 0.6);
        let frac = (*seconds as f32 / top_seconds as f32).clamp(0.0, 1.0);
        let fill = (bar_w * frac * grow).max(if grow > 0.0 { 12.0 } else { 0.0 });
        if fill > 0.0 {
            if i == 0 {
                // Rank one is marked with a lime stroke behind the ink bar.
                sheet.round_rect(
                    bar_x - 8.0,
                    row_top + 79.0,
                    (fill + 16.0).min(bar_w + 16.0),
                    26.0,
                    9.0,
                    LIME,
                    1.0,
                );
            }
            sheet.round_rect(
                bar_x,
                row_top + 86.0,
                fill.min(bar_w),
                12.0,
                6.0,
                if i == 0 { INK } else { OLIVE },
                1.0,
            );
        }
    }

    let more = story.games_behind_top_five();
    let footer = if more > 0 {
        format!("{more} MORE GAMES BEHIND THESE · HOURS ROUNDED TO 0.1")
    } else {
        format!(
            "{} GAMES IN TOTAL · HOURS ROUNDED TO 0.1",
            story.games_played
        )
    };
    draw_rule(sheet, PAD, 1500.0, CONTENT * wipe(t, 1.15, 0.55), 3.0, 1.0);
    let p3 = enter(t, 1.28, 0.5);
    let size = fit_size(
        &fonts.mono_medium,
        &footer,
        CONTENT,
        &[24.0, 22.0, 20.0, 18.0],
        2.2,
    );
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        &footer,
        PAD,
        1558.0 + rise(p3, 10.0),
        size,
        2.2,
        MUTED,
        p3,
        Align::Left,
    );
}

fn draw_top_game(sheet: &mut Sheet, fonts: &Fonts, story: &WrappedStory, t: f32) {
    let Some((name, seconds)) = story.top_game() else {
        return;
    };
    let p = enter(t, 0.05, 0.45);
    draw_label(sheet, fonts, "YOUR #1", 330.0 + rise(p, 12.0), p);

    let (name_size, lines) = fit_block(
        &fonts.bold,
        name,
        CONTENT,
        &[124.0, 108.0, 92.0, 78.0, 66.0, 56.0, 48.0],
        TRACK_TITLE,
        3,
    );
    let lh = (name_size * 1.04).round();
    let name_top = 496.0;
    for (i, line) in lines.iter().enumerate() {
        let lp = enter(t, 0.15 + i as f32 * 0.09, 0.5);
        draw_run(
            sheet,
            &fonts.bold,
            line,
            PAD,
            name_top + i as f32 * lh + rise(lp, 22.0),
            name_size,
            INK,
            lp,
            TRACK_TITLE,
        );
    }
    let block_bottom = name_top + (lines.len().saturating_sub(1)) as f32 * lh;

    let (number, unit) = total_hours_label(*seconds);
    let sizes = [220.0f32, 190.0, 160.0, 130.0, 104.0, 84.0];
    let unit_size = |size: f32| (size * 0.32).clamp(34.0, 78.0);
    let mut value_size = *sizes.last().unwrap();
    for candidate in sizes {
        let w = number_width(&fonts.bold, &number, candidate, TRACK_TIGHT)
            + 14.0
            + measure(&fonts.bold, unit, unit_size(candidate), TRACK_TIGHT);
        if w <= CONTENT {
            value_size = candidate;
            break;
        }
    }
    let base = block_bottom + value_size * 0.9 + 150.0;
    let p2 = enter(t, 0.44, 0.5);
    let number_w = draw_number_run(
        sheet,
        &fonts.bold,
        &number,
        PAD,
        base + rise(p2, 24.0),
        value_size,
        INK,
        p2,
        TRACK_TIGHT,
    );
    draw_run(
        sheet,
        &fonts.bold,
        unit,
        PAD + number_w + 14.0,
        base + rise(p2, 24.0),
        unit_size(value_size),
        OLIVE,
        p2,
        TRACK_TIGHT,
    );
    // Marker stroke under the hours, drawn once the number lands.
    let mark = wipe(t, 0.90, 0.6);
    if mark > 0.0 {
        sheet.round_rect(
            PAD - 10.0,
            base + 20.0,
            (number_w + 20.0) * mark,
            16.0,
            8.0,
            LIME,
            1.0,
        );
    }

    let mut cursor_y = base + 92.0;
    if let Some(share) = top_game_share_text(story) {
        let p3 = enter(t, 0.80, 0.5);
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            &share,
            PAD,
            cursor_y + rise(p3, 12.0),
            30.0,
            3.0,
            INK,
            p3,
            Align::Left,
        );
        cursor_y += 92.0;
    }
    if let Some(longest) = &story.longest_session {
        draw_rule(
            sheet,
            PAD,
            cursor_y,
            CONTENT * wipe(t, 1.05, 0.55),
            3.0,
            1.0,
        );
        let p4 = enter(t, 1.18, 0.5);
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            "LONGEST SINGLE RUN",
            PAD,
            cursor_y + 62.0 + rise(p4, 12.0),
            26.0,
            2.4,
            MUTED,
            p4,
            Align::Left,
        );
        let text = short_duration(longest.seconds);
        let size = fit_size(
            &fonts.bold,
            &text,
            CONTENT * 0.55,
            &[58.0, 50.0, 44.0, 38.0, 32.0],
            TRACK_TIGHT,
        );
        draw_run(
            sheet,
            &fonts.bold,
            &text,
            STORY_WIDTH as f32 - PAD - measure(&fonts.bold, &text, size, TRACK_TIGHT),
            cursor_y + 66.0 + rise(p4, 12.0),
            size,
            INK,
            p4,
            TRACK_TIGHT,
        );
    }
}

fn top_game_share_text(story: &WrappedStory) -> Option<String> {
    story
        .top_game_share()
        .map(|share| format!("{share}% OF YOUR {}", story.year))
}

fn draw_marathon(sheet: &mut Sheet, fonts: &Fonts, story: &WrappedStory, t: f32) {
    let Some(longest) = &story.longest_session else {
        return;
    };
    let p = enter(t, 0.05, 0.45);
    draw_label(sheet, fonts, "MARATHON", 330.0 + rise(p, 12.0), p);
    let title_size = fit_size(
        &fonts.bold,
        "THE LONGEST RUN",
        CONTENT,
        &[112.0, 98.0, 86.0, 74.0, 62.0],
        TRACK_TIGHT,
    );
    let p1 = enter(t, 0.15, 0.5);
    draw_run(
        sheet,
        &fonts.bold,
        "THE LONGEST RUN",
        PAD,
        536.0 + rise(p1, 22.0),
        title_size,
        INK,
        p1,
        TRACK_TIGHT,
    );

    let duration = short_duration(longest.seconds);
    let duration_size = fit_size(
        &fonts.bold,
        &duration,
        CONTENT,
        &[244.0, 212.0, 180.0, 150.0, 120.0, 96.0],
        TRACK_TIGHT,
    );
    let p2 = enter(t, 0.30, 0.5);
    draw_run(
        sheet,
        &fonts.bold,
        &duration,
        PAD,
        900.0 + rise(p2, 26.0),
        duration_size,
        INK,
        p2,
        TRACK_TIGHT,
    );

    let (game_size, game_lines) = fit_block(
        &fonts.medium,
        &longest.game,
        CONTENT,
        &[64.0, 56.0, 48.0, 42.0, 36.0],
        TRACK_TEXT,
        2,
    );
    let glh = (game_size * 1.12).round();
    let game_top = 1024.0;
    for (i, line) in game_lines.iter().enumerate() {
        let lp = enter(t, 0.52 + i as f32 * 0.07, 0.45);
        draw_run(
            sheet,
            &fonts.medium,
            line,
            PAD,
            game_top + i as f32 * glh + rise(lp, 14.0),
            game_size,
            INK,
            lp,
            TRACK_TEXT,
        );
    }
    let mut y = game_top + (game_lines.len().saturating_sub(1)) as f32 * glh + 78.0;

    let p3 = enter(t, 0.70, 0.5);
    let when = weekday_date_label(longest.start);
    let size = fit_size(
        &fonts.mono_medium,
        &when,
        CONTENT,
        &[28.0, 26.0, 24.0, 22.0],
        2.6,
    );
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        &when,
        PAD,
        y + rise(p3, 12.0),
        size,
        2.6,
        INK,
        p3,
        Align::Left,
    );
    y += 82.0;

    let p4 = enter(t, 0.84, 0.5);
    let times = time_range_label(longest.start, longest.end);
    let time_size = fit_size(
        &fonts.bold,
        &times,
        CONTENT,
        &[58.0, 50.0, 44.0, 38.0, 32.0],
        TRACK_TIGHT,
    );
    draw_run(
        sheet,
        &fonts.bold,
        &times,
        PAD,
        y + rise(p4, 14.0),
        time_size,
        INK,
        p4,
        TRACK_TIGHT,
    );
    y += 82.0;

    if longest.crossed_midnight {
        let p5 = enter(t, 1.00, 0.5);
        let text = "CROSSED MIDNIGHT";
        let w = spaced_measure(&fonts.mono_medium, text, 27.0, 2.6);
        let mark = wipe(t, 1.02, 0.5);
        if mark > 0.0 {
            sheet.round_rect(
                PAD - 12.0,
                y - 30.0,
                (w + 24.0) * mark,
                44.0,
                8.0,
                LIME,
                1.0,
            );
        }
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            text,
            PAD,
            y + rise(p5, 10.0),
            27.0,
            2.6,
            INK,
            p5,
            Align::Left,
        );
    }

    // Bottom: the longest run against the real average session.
    draw_rule(sheet, PAD, 1490.0, CONTENT * wipe(t, 1.15, 0.55), 3.0, 1.0);
    let p6 = enter(t, 1.26, 0.5);
    if p6 > 0.0 {
        let lift = rise(p6, 12.0);
        let avg = average_label(story.average_seconds);
        match story.longest_vs_average() {
            Some(times) if times >= 2 => {
                let ratio = format!("×{times}");
                let ratio_w = draw_run(
                    sheet,
                    &fonts.bold,
                    &ratio,
                    PAD,
                    1560.0 + lift,
                    82.0,
                    OLIVE,
                    p6,
                    TRACK_TIGHT,
                );
                let rest = format!("your {avg} average session");
                let size = fit_size(
                    &fonts.medium,
                    &rest,
                    CONTENT - ratio_w - 20.0,
                    &[42.0, 38.0, 34.0, 30.0, 26.0],
                    TRACK_TEXT,
                );
                draw_run(
                    sheet,
                    &fonts.medium,
                    &rest,
                    PAD + ratio_w + 20.0,
                    1558.0 + lift,
                    size,
                    INK,
                    p6,
                    TRACK_TEXT,
                );
            }
            _ => {
                let rest = format!("your {avg} average session");
                let size = fit_size(
                    &fonts.medium,
                    &rest,
                    CONTENT,
                    &[42.0, 38.0, 34.0, 30.0],
                    TRACK_TEXT,
                );
                draw_run(
                    sheet,
                    &fonts.medium,
                    &rest,
                    PAD,
                    1558.0 + lift,
                    size,
                    INK,
                    p6,
                    TRACK_TEXT,
                );
            }
        }
    }
}

fn draw_months(sheet: &mut Sheet, fonts: &Fonts, story: &WrappedStory, t: f32) {
    let p = enter(t, 0.05, 0.45);
    draw_label(sheet, fonts, "MONTH BY MONTH", 330.0 + rise(p, 12.0), p);
    let (title_size, title_lines) = fit_block(
        &fonts.bold,
        "YOUR YEAR, MONTH BY MONTH",
        CONTENT,
        &[116.0, 104.0, 92.0, 80.0, 70.0],
        TRACK_TITLE,
        2,
    );
    let tlh = (title_size * 1.04).round();
    for (i, line) in title_lines.iter().enumerate() {
        let lp = enter(t, 0.15 + i as f32 * 0.10, 0.5);
        draw_run(
            sheet,
            &fonts.bold,
            line,
            PAD,
            524.0 + i as f32 * tlh + rise(lp, 20.0),
            title_size,
            INK,
            lp,
            TRACK_TITLE,
        );
    }

    let Some((peak_index, peak_seconds)) = story.peak_month else {
        return;
    };
    let base_y = 1400.0;
    let max_h = 600.0;
    draw_rule(sheet, PAD, base_y, CONTENT * wipe(t, 0.35, 0.6), 3.0, 1.0);
    let slot = CONTENT / 12.0;
    let bar_w = 48.0;
    let peak = peak_seconds.max(1) as f32;
    for (i, seconds) in story.months.iter().enumerate() {
        let grow = wipe(t, 0.42 + i as f32 * 0.04, 0.55);
        let bar_h = (max_h * (*seconds as f32 / peak)).clamp(0.0, max_h) * grow;
        let x = PAD + i as f32 * slot + (slot - bar_w) / 2.0;
        if bar_h > 0.0 && *seconds > 0 {
            if i == peak_index {
                sheet.round_rect(x, base_y - bar_h, bar_w, bar_h, 6.0, LIME, 1.0);
                sheet.stroke_round_rect(x, base_y - bar_h, bar_w, bar_h, 6.0, 3.0, INK, 1.0);
            } else {
                sheet.round_rect(x, base_y - bar_h, bar_w, bar_h, 6.0, OLIVE, 1.0);
            }
        }
        let lp = enter(t, 0.70 + i as f32 * 0.02, 0.35);
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            MONTH_LETTERS[i],
            x + bar_w / 2.0,
            base_y + 48.0 + rise(lp, 8.0),
            24.0,
            0.0,
            if i == peak_index { INK } else { MUTED },
            lp,
            Align::Center,
        );
    }

    let (Some((low_index, low_seconds)), Some((peak_index, peak_seconds))) =
        (story.lowest_month, story.peak_month)
    else {
        return;
    };
    let low = format!(
        "LOWEST · {} · {}",
        MONTH_NAMES[low_index],
        hours_label(low_seconds)
    );
    let high = format!(
        "PEAK · {} · {}",
        MONTH_NAMES[peak_index],
        hours_label(peak_seconds)
    );
    let p3 = enter(t, 1.15, 0.5);
    let lift = rise(p3, 10.0);
    let low_size = fit_size(
        &fonts.mono_medium,
        &low,
        CONTENT / 2.0 - 16.0,
        &[25.0, 23.0, 21.0, 19.0],
        2.2,
    );
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        &low,
        PAD,
        1564.0 + lift,
        low_size,
        2.2,
        MUTED,
        p3,
        Align::Left,
    );
    let high_size = fit_size(
        &fonts.mono_medium,
        &high,
        CONTENT / 2.0 - 16.0,
        &[25.0, 23.0, 21.0, 19.0],
        2.2,
    );
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        &high,
        STORY_WIDTH as f32 - PAD,
        1564.0 + lift,
        high_size,
        2.2,
        INK,
        p3,
        Align::Right,
    );
}

fn draw_combo(sheet: &mut Sheet, fonts: &Fonts, story: &WrappedStory, t: f32) {
    let Some(streak) = &story.streak else {
        return;
    };
    let p = enter(t, 0.05, 0.45);
    draw_label(sheet, fonts, "COMBO", 330.0 + rise(p, 12.0), p);
    let (title_size, title_lines) = fit_block(
        &fonts.bold,
        "THE LONGEST STREAK",
        CONTENT,
        &[112.0, 98.0, 86.0, 74.0, 64.0],
        TRACK_TITLE,
        2,
    );
    let tlh = (title_size * 1.04).round();
    for (i, line) in title_lines.iter().enumerate() {
        let lp = enter(t, 0.15 + i as f32 * 0.08, 0.5);
        draw_run(
            sheet,
            &fonts.bold,
            line,
            PAD,
            506.0 + i as f32 * tlh + rise(lp, 20.0),
            title_size,
            INK,
            lp,
            TRACK_TITLE,
        );
    }
    let title_bottom = 506.0 + (title_lines.len().saturating_sub(1)) as f32 * tlh;

    let days_text = streak.days.to_string();
    let sizes = [280.0f32, 240.0, 200.0, 170.0, 140.0, 112.0];
    let unit_size = |size: f32| (size * 0.28).max(36.0);
    let mut size = *sizes.last().unwrap();
    for candidate in sizes {
        let w = number_width(&fonts.bold, &days_text, candidate, TRACK_TIGHT)
            + 18.0
            + measure(&fonts.bold, "DAYS", unit_size(candidate), TRACK_TIGHT);
        if w <= CONTENT {
            size = candidate;
            break;
        }
    }
    let base = title_bottom + 250.0;
    let p2 = enter(t, 0.30, 0.5);
    let days_w = draw_number_run(
        sheet,
        &fonts.bold,
        &days_text,
        PAD,
        base + rise(p2, 26.0),
        size,
        INK,
        p2,
        TRACK_TIGHT,
    );
    draw_run(
        sheet,
        &fonts.bold,
        "DAYS",
        PAD + days_w + 18.0,
        base + rise(p2, 26.0),
        unit_size(size),
        OLIVE,
        p2,
        TRACK_TIGHT,
    );
    let p3 = enter(t, 0.55, 0.5);
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        "IN A ROW",
        PAD,
        base + 70.0 + rise(p3, 10.0),
        30.0,
        4.0,
        INK,
        p3,
        Align::Left,
    );

    // One lime square per day of the streak. The grid is seven squares wide
    // (one week per row) and adds columns only when the streak is long, so
    // every day fits.
    let n = streak.days.max(1);
    let mut cols = 7.min(n);
    while n.div_ceil(cols) > 10 {
        cols += 7;
    }
    let rows = n.div_ceil(cols);
    let area_top = base + 130.0;
    let area_bottom = 1436.0;
    let gap = if cols <= 14 { 12.0 } else { 5.0 };
    let square = ((CONTENT - gap * (cols.saturating_sub(1)) as f32) / cols as f32).min(76.0);
    let grid_w = cols as f32 * square + (cols.saturating_sub(1)) as f32 * gap;
    let grid_h = rows as f32 * square + (rows.saturating_sub(1)) as f32 * gap;
    let start_x = PAD + (CONTENT - grid_w) / 2.0;
    let start_y = area_top + ((area_bottom - area_top - grid_h) / 2.0).max(0.0);
    for i in 0..n {
        let col = i % cols;
        let row = i / cols;
        let pop = enter(t, 0.56 + i as f32 * 0.018, 0.35);
        if pop <= 0.0 {
            continue;
        }
        let grow = 0.55 + 0.45 * pop;
        let side = square * grow;
        let cx = start_x + col as f32 * (square + gap) + square / 2.0;
        let cy = start_y + row as f32 * (square + gap) + square / 2.0;
        let x = cx - side / 2.0;
        let y = cy - side / 2.0;
        sheet.round_rect(x, y, side, side, (side * 0.18).min(12.0), LIME, pop);
        if side >= 18.0 {
            sheet.stroke_round_rect(
                x,
                y,
                side,
                side,
                (side * 0.18).min(12.0),
                (side * 0.045).clamp(2.0, 3.5),
                INK,
                pop,
            );
        }
    }

    let p4 = enter(t, 1.0, 0.5);
    if let Some(range) = streak_range_label(streak.start, streak.end) {
        let size = fit_size(
            &fonts.mono_medium,
            &range,
            CONTENT,
            &[30.0, 28.0, 26.0, 24.0],
            3.0,
        );
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            &range,
            PAD,
            1520.0 + rise(p4, 10.0),
            size,
            3.0,
            INK,
            p4,
            Align::Left,
        );
    }
    let p5 = enter(t, 1.14, 0.5);
    let caption = format!(
        "{} {} with at least one session",
        streak.days,
        if streak.days == 1 { "day" } else { "days" }
    );
    let size = fit_size(
        &fonts.medium,
        &caption,
        CONTENT,
        &[40.0, 36.0, 32.0, 28.0],
        TRACK_TEXT,
    );
    draw_run(
        sheet,
        &fonts.medium,
        &caption,
        PAD,
        1590.0 + rise(p5, 10.0),
        size,
        INK,
        p5,
        TRACK_TEXT,
    );
}

fn draw_player_type(sheet: &mut Sheet, fonts: &Fonts, story: &WrappedStory, t: f32) {
    let Some(player) = &story.player_type else {
        return;
    };
    let p = enter(t, 0.05, 0.45);
    draw_label(sheet, fonts, "PLAYER TYPE", 330.0 + rise(p, 12.0), p);

    let tag = player.tag.name();
    let tag_size = fit_size(
        &fonts.bold,
        tag,
        CONTENT,
        &[156.0, 138.0, 120.0, 104.0, 88.0, 74.0],
        TRACK_TIGHT,
    );
    let tag_w = measure(&fonts.bold, tag, tag_size, TRACK_TIGHT);
    let mark = wipe(t, 0.54, 0.6);
    if mark > 0.0 {
        sheet.round_rect(
            PAD - 14.0,
            560.0 - tag_size * 0.80,
            (tag_w + 28.0) * mark,
            tag_size * 1.02,
            12.0,
            LIME,
            1.0,
        );
    }
    let p1 = enter(t, 0.15, 0.5);
    draw_run(
        sheet,
        &fonts.bold,
        tag,
        PAD,
        560.0 + rise(p1, 24.0),
        tag_size,
        INK,
        p1,
        TRACK_TIGHT,
    );

    // Ring: the share of timed hours that meets the rule.
    let cx = STORY_WIDTH as f32 / 2.0;
    let cy = 1082.0;
    let radius = 178.0;
    let thickness = 36.0;
    sheet.ring_arc(cx, cy, radius, thickness, INK, 0.12, 1.0);
    let sweep = player.share_tenths as f32 / 1000.0;
    let drawn = sweep * wipe(t, 0.45, 0.9);
    sheet.ring_arc(cx, cy, radius, thickness, OLIVE, 1.0, drawn);
    // A small lime marker at the start of the ring, like a tab.
    if drawn > 0.0 {
        sheet.round_rect(
            cx - 9.0,
            cy - radius - thickness / 2.0 - 5.0,
            18.0,
            52.0,
            9.0,
            LIME,
            1.0,
        );
        sheet.stroke_round_rect(
            cx - 9.0,
            cy - radius - thickness / 2.0 - 5.0,
            18.0,
            52.0,
            9.0,
            2.5,
            INK,
            1.0,
        );
    }
    let p2 = enter(t, 0.55, 0.5);
    let share = player.share_label();
    let share_size = fit_size(
        &fonts.bold,
        &share,
        radius * 1.5,
        &[104.0, 88.0, 72.0, 60.0, 50.0, 42.0],
        TRACK_TIGHT,
    );
    let share_w = measure(&fonts.bold, &share, share_size, TRACK_TIGHT);
    draw_run(
        sheet,
        &fonts.bold,
        &share,
        cx - share_w / 2.0,
        cy + share_size * 0.34 + rise(p2, 12.0),
        share_size,
        INK,
        p2,
        TRACK_TIGHT,
    );
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        "OF YOUR HOURS",
        cx,
        cy + 64.0 + rise(p2, 10.0),
        22.0,
        2.4,
        MUTED,
        p2,
        Align::Center,
    );

    // Late and early hours, both counted from real session start times.
    let columns: [(&str, i64); 2] = [
        ("LATE HOURS", player.late_seconds),
        ("EARLY HOURS", player.early_seconds),
    ];
    for (i, (label, seconds)) in columns.iter().enumerate() {
        let cp = enter(t, 0.95 + i as f32 * 0.10, 0.45);
        let lift = rise(cp, 12.0);
        let x = PAD + i as f32 * (CONTENT / 2.0);
        draw_spaced(
            sheet,
            &fonts.mono_medium,
            label,
            x,
            1370.0 + lift,
            24.0,
            2.4,
            MUTED,
            cp,
            Align::Left,
        );
        let (number, unit) = total_hours_label(*seconds);
        let value = if unit == "HRS" {
            hours_label(*seconds)
        } else {
            format!("{number} MIN")
        };
        let size = fit_size(
            &fonts.bold,
            &value,
            CONTENT / 2.0 - 24.0,
            &[58.0, 50.0, 44.0, 38.0, 32.0],
            TRACK_TIGHT,
        );
        draw_run(
            sheet,
            &fonts.bold,
            &value,
            x,
            1432.0 + lift,
            size,
            INK,
            cp,
            TRACK_TIGHT,
        );
    }

    draw_rule(sheet, PAD, 1520.0, CONTENT * wipe(t, 1.12, 0.55), 3.0, 1.0);
    let p3 = enter(t, 1.24, 0.5);
    let rule_text = player.tag.rule();
    let size = fit_size(
        &fonts.medium,
        rule_text,
        CONTENT,
        &[36.0, 33.0, 30.0, 27.0, 24.0],
        TRACK_TEXT,
    );
    let lines = wrap_words(&fonts.medium, rule_text, size, CONTENT, TRACK_TEXT);
    let lh = (size * 1.24).round();
    for (i, line) in lines.iter().take(2).enumerate() {
        draw_run(
            sheet,
            &fonts.medium,
            line,
            PAD,
            1586.0 + i as f32 * lh + rise(p3, 10.0),
            size,
            INK,
            p3,
            TRACK_TEXT,
        );
    }
}

fn draw_achievements(sheet: &mut Sheet, fonts: &Fonts, story: &WrappedStory, t: f32) {
    let badges = story.badges();
    if badges.is_empty() {
        return;
    }
    let p = enter(t, 0.05, 0.45);
    draw_label(sheet, fonts, "ACHIEVEMENTS", 330.0 + rise(p, 12.0), p);
    let title_size = fit_size(
        &fonts.bold,
        "BADGES EARNED",
        CONTENT,
        &[120.0, 106.0, 92.0, 80.0],
        TRACK_TIGHT,
    );
    let p1 = enter(t, 0.15, 0.5);
    draw_run(
        sheet,
        &fonts.bold,
        "BADGES EARNED",
        PAD,
        536.0 + rise(p1, 22.0),
        title_size,
        INK,
        p1,
        TRACK_TIGHT,
    );

    let row_h = 186.0;
    let n = badges.len();
    let start_y = 640.0 + (4usize.saturating_sub(n)) as f32 * 45.0;
    for (i, badge) in badges.iter().enumerate() {
        let y = start_y + i as f32 * row_h;
        let rp = enter(t, 0.34 + i as f32 * 0.12, 0.45);
        let lift = rise(rp, 14.0);
        // Stamp tile with the real count.
        let tile = 136.0;
        sheet.round_rect(PAD, y + lift, tile, tile, 18.0, LIME, rp);
        sheet.stroke_round_rect(PAD, y + lift, tile, tile, 18.0, 3.0, INK, rp);
        let count_size = fit_size(
            &fonts.bold,
            &badge.count,
            tile - 30.0,
            &[56.0, 48.0, 40.0, 32.0, 26.0, 22.0],
            TRACK_TIGHT,
        );
        let count_w = number_width(&fonts.bold, &badge.count, count_size, TRACK_TIGHT);
        draw_number_run(
            sheet,
            &fonts.bold,
            &badge.count,
            PAD + (tile - count_w) / 2.0,
            y + lift + tile / 2.0 + count_size * 0.34,
            count_size,
            INK,
            rp,
            TRACK_TIGHT,
        );
        // Name and plain caption.
        let text_x = PAD + tile + 36.0;
        let text_max = CONTENT - tile - 36.0;
        let name_size = fit_size(
            &fonts.bold,
            badge.name,
            text_max,
            &[58.0, 50.0, 44.0, 38.0, 32.0],
            TRACK_TITLE,
        );
        draw_run(
            sheet,
            &fonts.bold,
            badge.name,
            text_x,
            y + 62.0 + lift,
            name_size,
            INK,
            rp,
            TRACK_TITLE,
        );
        let caption_size = fit_size(
            &fonts.medium,
            &badge.caption,
            text_max,
            &[34.0, 30.0, 27.0, 24.0],
            TRACK_TEXT,
        );
        draw_run(
            sheet,
            &fonts.medium,
            &badge.caption,
            text_x,
            y + 114.0 + lift,
            caption_size,
            MUTED,
            rp,
            TRACK_TEXT,
        );
        draw_rule(
            sheet,
            PAD,
            y + row_h - 22.0,
            CONTENT * wipe(t, 0.40 + i as f32 * 0.12, 0.5),
            2.0,
            0.22,
        );
    }

    draw_rule(sheet, PAD, 1540.0, CONTENT * wipe(t, 1.05, 0.5), 3.0, 1.0);
    let p3 = enter(t, 1.18, 0.5);
    let note = "COUNTED FROM YOUR LOGGED SESSIONS ONLY";
    let size = fit_size(
        &fonts.mono_medium,
        note,
        CONTENT,
        &[24.0, 22.0, 20.0, 18.0],
        2.4,
    );
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        note,
        PAD,
        1598.0 + rise(p3, 10.0),
        size,
        2.4,
        MUTED,
        p3,
        Align::Left,
    );
}

fn draw_share_slide(sheet: &mut Sheet, fonts: &Fonts, story: &WrappedStory, t: f32) {
    let p = enter(t, 0.05, 0.45);
    draw_label(sheet, fonts, "SHARE CARD", 330.0 + rise(p, 12.0), p);

    let card_x = PAD;
    let card_y = 420.0;
    let card_w = CONTENT;
    let card_h = card_w * CARD_HEIGHT as f32 / CARD_WIDTH as f32;
    let card_in = enter(t, 0.22, 0.65);
    let lift = rise(card_in, 26.0);
    let s = sheet.s;
    // Hard printed shadow behind the card.
    sheet.round_rect(
        card_x + 10.0,
        card_y + 12.0 + lift,
        card_w,
        card_h,
        26.0,
        INK,
        0.12 * card_in,
    );
    let card_scale = card_w * s / CARD_WIDTH as f32;
    let card = render_share_card_at(story, card_scale, (t - 0.20).max(0.0));
    let dx = (card_x * s).round() as i32;
    let dy = ((card_y + lift) * s).round() as i32;
    let paint = PixmapPaint {
        blend_mode: BlendMode::SourceOver,
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    sheet
        .pixmap
        .draw_pixmap(dx, dy, card.as_ref(), &paint, Transform::identity(), None);

    let p2 = enter(t, 1.05, 0.5);
    let info = "1080 × 1350 PNG · READY FOR STORIES";
    let size = fit_size(&fonts.mono_medium, info, CONTENT, &[24.0, 22.0, 20.0], 2.4);
    draw_spaced(
        sheet,
        &fonts.mono_medium,
        info,
        STORY_WIDTH as f32 / 2.0,
        1630.0 + rise(p2, 10.0),
        size,
        2.4,
        MUTED,
        p2,
        Align::Center,
    );
}

/// Render one story slide at a local time (seconds) on a 1080 x 1920 canvas at
/// the given scale. `progress` fills the current segment of the top bar.
pub fn render_slide(
    story: &WrappedStory,
    slides: &[SlideKind],
    index: usize,
    time: f32,
    progress: f32,
    scale: f32,
) -> Pixmap {
    let fonts = fonts();
    let mut sheet = Sheet::new(STORY_WIDTH as f32, STORY_HEIGHT as f32, scale);
    sheet.fill(PAPER, 1.0);
    let dots = (3600.0 * scale * scale).round().max(600.0) as usize;
    sheet.grain(20261231, dots);

    if slides.is_empty() {
        return sheet.pixmap;
    }
    let index = index.min(slides.len() - 1);
    let kind = slides[index];
    let duration = kind.duration();
    let t = time.clamp(0.0, duration);

    draw_chrome(
        &mut sheet,
        fonts,
        index,
        slides.len(),
        progress.clamp(0.0, 1.0),
    );
    match kind {
        SlideKind::Cover => draw_cover(&mut sheet, fonts, story, t),
        SlideKind::YouPlayed => draw_you_played(&mut sheet, fonts, story, t),
        SlideKind::Leaderboard => draw_leaderboard(&mut sheet, fonts, story, t),
        SlideKind::TopGame => draw_top_game(&mut sheet, fonts, story, t),
        SlideKind::Marathon => draw_marathon(&mut sheet, fonts, story, t),
        SlideKind::Months => draw_months(&mut sheet, fonts, story, t),
        SlideKind::Combo => draw_combo(&mut sheet, fonts, story, t),
        SlideKind::PlayerType => draw_player_type(&mut sheet, fonts, story, t),
        SlideKind::Achievements => draw_achievements(&mut sheet, fonts, story, t),
        SlideKind::ShareCard => draw_share_slide(&mut sheet, fonts, story, t),
    }
    draw_hint(&mut sheet, fonts, "TAP TO MOVE ON · HOLD TO PAUSE");
    sheet.pixmap
}

// ---------- share card (1080 x 1350) ----------

/// The share card at local time `t`: the saved PNG uses a time past every
/// animation so it is the finished card.
fn render_share_card_at(story: &WrappedStory, scale: f32, t: f32) -> Pixmap {
    let fonts = fonts();
    let mut sheet = Sheet::new(CARD_WIDTH as f32, CARD_HEIGHT as f32, scale);
    sheet.fill(PAPER, 1.0);
    let dots = (2600.0 * scale * scale).round().max(500.0) as usize;
    sheet.grain(20261231, dots);

    let w = CARD_WIDTH as f32;
    let h = CARD_HEIGHT as f32;
    // Printed frame.
    sheet.stroke_round_rect(26.0, 26.0, w - 52.0, h - 52.0, 30.0, 4.0, INK, 1.0);

    let p0 = enter(t, 0.05, 0.4);
    draw_spaced(
        &mut sheet,
        &fonts.mono_medium,
        "GAME HOURS",
        CARD_PAD,
        112.0,
        26.0,
        3.0,
        INK,
        p0,
        Align::Left,
    );
    draw_spaced(
        &mut sheet,
        &fonts.mono_medium,
        &format!("WRAPPED {}", story.year),
        w - CARD_PAD,
        112.0,
        26.0,
        3.0,
        OLIVE,
        p0,
        Align::Right,
    );

    let (number, unit) = total_hours_label(story.total_seconds);
    let sizes = [200.0f32, 180.0, 160.0, 140.0, 120.0, 100.0, 84.0];
    let unit_size = |size: f32| (size * 0.32).clamp(34.0, 70.0);
    let mut size = *sizes.last().unwrap();
    for candidate in sizes {
        let total = number_width(&fonts.bold, &number, candidate, TRACK_TIGHT)
            + 14.0
            + measure(&fonts.bold, unit, unit_size(candidate), TRACK_TIGHT);
        if total <= CARD_CONTENT {
            size = candidate;
            break;
        }
    }
    let p1 = enter(t, 0.10, 0.5);
    let base = 334.0;
    let number_w = draw_number_run(
        &mut sheet,
        &fonts.bold,
        &number,
        CARD_PAD,
        base + rise(p1, 18.0),
        size,
        INK,
        p1,
        TRACK_TIGHT,
    );
    draw_run(
        &mut sheet,
        &fonts.bold,
        unit,
        CARD_PAD + number_w + 14.0,
        base + rise(p1, 18.0),
        unit_size(size),
        OLIVE,
        p1,
        TRACK_TIGHT,
    );
    let mark = wipe(t, 0.42, 0.55);
    if mark > 0.0 {
        sheet.round_rect(
            CARD_PAD - 10.0,
            base + 20.0,
            (number_w + 20.0) * mark,
            16.0,
            8.0,
            LIME,
            1.0,
        );
    }

    let mut rows: Vec<(&str, String)> = Vec::new();
    if let Some((name, seconds)) = story.top_game() {
        rows.push(("TOP GAME", format!("{name} · {}", hours_label(*seconds))));
    }
    if let Some(player) = &story.player_type {
        rows.push(("PLAYER TYPE", player.tag.name().to_string()));
    }
    rows.push(("SESSIONS", story.sessions.to_string()));
    if let Some(streak) = &story.streak {
        rows.push((
            "BEST STREAK",
            format!(
                "{} {}",
                streak.days,
                if streak.days == 1 { "DAY" } else { "DAYS" }
            ),
        ));
    }
    if let Some((peak, seconds)) = story.peak_month {
        rows.push((
            "PEAK MONTH",
            format!("{} · {}", MONTH_NAMES[peak], hours_label(seconds)),
        ));
    }

    let row_h = 112.0;
    let mut y = 452.0;
    for (i, (label, value)) in rows.iter().enumerate() {
        let rt = 0.35 + i as f32 * 0.10;
        let rp = enter(t, rt, 0.4);
        if rp > 0.0 {
            let lift = rise(rp, 8.0);
            let rule = wipe(t, rt, 0.45);
            draw_rule(&mut sheet, CARD_PAD, y, CARD_CONTENT * rule, 3.0, 1.0);
            draw_spaced(
                &mut sheet,
                &fonts.mono_medium,
                label,
                CARD_PAD,
                y + 64.0 + lift,
                24.0,
                2.4,
                MUTED,
                rp,
                Align::Left,
            );
            let label_w = spaced_measure(&fonts.mono_medium, label, 24.0, 2.4);
            let value_max = CARD_CONTENT - label_w - 40.0;
            let (value_size, value_text) = fit_line(
                &fonts.medium,
                value,
                value_max,
                &[40.0, 36.0, 32.0, 28.0, 24.0],
                TRACK_TEXT,
            );
            let vw = measure(&fonts.medium, &value_text, value_size, TRACK_TEXT);
            draw_run(
                &mut sheet,
                &fonts.medium,
                &value_text,
                w - CARD_PAD - vw,
                y + 68.0 + lift,
                value_size,
                INK,
                rp,
                TRACK_TEXT,
            );
        }
        y += row_h;
    }
    draw_rule(
        &mut sheet,
        CARD_PAD,
        y,
        CARD_CONTENT * wipe(t, 0.35 + rows.len() as f32 * 0.10, 0.45),
        3.0,
        1.0,
    );

    let p2 = enter(t, 0.85, 0.5);
    draw_spaced(
        &mut sheet,
        &fonts.mono_medium,
        "PRINTED FROM YOUR REAL SESSIONS",
        CARD_PAD,
        1184.0 + rise(p2, 8.0),
        21.0,
        2.4,
        MUTED,
        p2,
        Align::Left,
    );
    draw_spaced(
        &mut sheet,
        &fonts.mono_medium,
        "gamehours.pages.dev",
        CARD_PAD,
        1268.0 + rise(p2, 8.0),
        24.0,
        1.4,
        OLIVE,
        p2,
        Align::Left,
    );
    draw_spaced(
        &mut sheet,
        &fonts.mono_medium,
        &format!("GAME HOURS · {}", story.year),
        w - CARD_PAD,
        1268.0 + rise(p2, 8.0),
        22.0,
        2.2,
        MUTED,
        p2,
        Align::Right,
    );
    sheet.pixmap
}

/// The finished share card (1080 x 1350) at any scale.
pub fn render_share_card(story: &WrappedStory, scale: f32) -> Pixmap {
    render_share_card_at(story, scale, 10.0)
}

/// The finished share card as straight RGBA bytes at 1080 x 1350.
pub fn share_card_rgba(story: &WrappedStory) -> Vec<u8> {
    let pixmap = render_share_card(story, 1.0);
    let mut rgba = pixmap.data().to_vec();
    rgba.as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|pixel| pixel[3] = 255);
    rgba
}

/// Save the 1080 x 1350 share card PNG.
pub fn save_share_card(story: &WrappedStory, path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("Could not create the folder: {err}"))?;
    }
    let rgba = share_card_rgba(story);
    image::save_buffer(
        path,
        &rgba,
        CARD_WIDTH,
        CARD_HEIGHT,
        image::ColorType::Rgba8,
    )
    .map_err(|err| format!("Could not save the share card: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Session;
    use crate::timeutil::{format_iso, local_midnight};
    use crate::wrapped_story::build_story;
    use chrono::NaiveDate;
    use serde_json::{json, Map};

    fn record(game: &str, start: chrono::DateTime<chrono::Utc>, hours: f64) -> Session {
        let end = start + chrono::Duration::seconds((hours * 3600.0).round() as i64);
        Session {
            id: uuid::Uuid::new_v4().simple().to_string(),
            game: game.into(),
            start: format_iso(start),
            end: format_iso(end),
            duration: (end - start).num_seconds(),
            deleted: false,
            extra: Map::new(),
        }
    }

    fn day(year: i32, month: u32, d: u32, hour: u32) -> chrono::DateTime<chrono::Utc> {
        let date = NaiveDate::from_ymd_opt(year, month, d).expect("date");
        local_minight(date) + chrono::Duration::hours(hour as i64)
    }

    fn local_minight(date: NaiveDate) -> chrono::DateTime<chrono::Utc> {
        local_midnight(date).expect("midnight")
    }

    /// A full story with every slide: five finished games, a night session,
    /// a marathon that crosses midnight and a long streak.
    fn full_story() -> WrappedStory {
        let mut records = Vec::new();
        for (index, hours) in [10.0f64, 8.0, 6.0, 4.0, 2.0].iter().enumerate() {
            let mut session = record(
                &format!("Game {index}"),
                day(2026, 3, 1 + index as u32, 22) + chrono::Duration::minutes(30),
                *hours,
            );
            session.extra.insert("finished".into(), json!(true));
            records.push(session);
        }
        records.push(record("Night Game", day(2026, 6, 1, 1), 1.0));
        build_story(&records, 2026).expect("full story")
    }

    /// A long-name stress story.
    fn stress_story() -> WrappedStory {
        let long = "Supercalifragilistic Adventure of the Very Long Game Name That Keeps Going"
            .to_string();
        let mut records = vec![
            record(&long, day(2026, 1, 1, 23), 30.0),
            record("Small", day(2026, 12, 31, 12), 0.4),
            record("Night", day(2026, 6, 1, 2), 1.5),
        ];
        // 366-day streak? A session every day of 2026, 20 minutes each.
        for month in 1..=12u32 {
            let days = match month {
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            for d in 1..=days {
                records.push(record("Streak", day(2026, month, d, 9), 0.5));
            }
        }
        build_story(&records, 2026).expect("stress story")
    }

    fn sample_pixels(pixmap: &Pixmap) -> Vec<[u8; 4]> {
        pixmap
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| [p[0], p[1], p[2], p[3]])
            .collect()
    }

    fn dark_pixels(pixmap: &Pixmap) -> usize {
        sample_pixels(pixmap)
            .into_iter()
            .filter(|p| p[0] < 150 && p[1] < 150 && p[2] < 150)
            .count()
    }

    fn non_paper_pixels(pixmap: &Pixmap) -> usize {
        sample_pixels(pixmap)
            .into_iter()
            .filter(|p| {
                let d = (p[0] as i32 - PAPER[0] as i32).abs()
                    + (p[1] as i32 - PAPER[1] as i32).abs()
                    + (p[2] as i32 - PAPER[2] as i32).abs();
                d > 24
            })
            .count()
    }

    #[test]
    fn every_supported_slide_draws_ink_on_paper_at_first_and_last_frame() {
        let story = full_story();
        let slides = story.slides();
        assert_eq!(slides.len(), 10);
        for (index, kind) in slides.iter().enumerate() {
            let duration = kind.duration();
            for (time, progress) in [(0.01 * duration, 0.01), (duration, 1.0)] {
                let pixmap = render_slide(&story, &slides, index, time, progress, 0.25);
                assert_eq!(pixmap.width(), 270);
                assert_eq!(pixmap.height(), 480);
                let paper = PAPER;
                // The corner is paper (with grain), and real ink is drawn.
                let corner = &pixmap.data()[0..4];
                assert!((corner[0] as i32 - paper[0] as i32).abs() <= 8);
                assert!(non_paper_pixels(&pixmap) > 300, "{kind:?} at {time}");
                assert_eq!(pixmap.data()[3], 255);
            }
            // The entry animation is real: first and last frames differ.
            let first = render_slide(&story, &slides, index, 0.0, 0.0, 0.25);
            let last = render_slide(&story, &slides, index, duration, 1.0, 0.25);
            assert_ne!(sample_pixels(&first), sample_pixels(&last), "{kind:?}");
        }
    }

    #[test]
    fn story_chrome_shows_segments_and_counter_for_the_real_slide_count() {
        let story = full_story();
        let slides = story.slides();
        // A seven-slide story (minimal data) still draws at the same size.
        let minimal = build_story(&[record("Only", day(2026, 6, 1, 14), 1.0)], 2026).unwrap();
        let minimal_slides = minimal.slides();
        assert!(minimal_slides.len() < 10);
        for (index, kind) in minimal_slides.iter().enumerate() {
            let pixmap = render_slide(&minimal, &minimal_slides, index, kind.duration(), 1.0, 0.25);
            assert!(non_paper_pixels(&pixmap) > 300, "{kind:?}");
        }
        // Out-of-range index clamps instead of panicking.
        let pixmap = render_slide(&story, &slides, 99, 5.0, 1.0, 0.25);
        assert_eq!(pixmap.width(), 270);
        // Empty slide list renders a plain paper page with no ink at all.
        let pixmap = render_slide(&story, &[], 0, 0.0, 0.0, 0.25);
        assert_eq!(dark_pixels(&pixmap), 0);
        assert!(non_paper_pixels(&pixmap) > 0, "paper grain stays");
    }

    #[test]
    fn share_card_is_1080_by_1350_and_saves_as_png() {
        let story = full_story();
        let card = render_share_card(&story, 1.0);
        assert_eq!(card.width(), CARD_WIDTH);
        assert_eq!(card.height(), CARD_HEIGHT);
        assert!(non_paper_pixels(&card) > 5_000);
        // The interior is paper and the frame is ink.
        let data = card.data();
        let at = |x: u32, y: u32| {
            let i = ((y * CARD_WIDTH + x) * 4) as usize;
            [data[i], data[i + 1], data[i + 2]]
        };
        let corner = at(8, 8);
        assert!((corner[0] as i32 - PAPER[0] as i32).abs() <= 8);
        let frame = at(28, 675);
        assert!(frame[0] < 90 && frame[1] < 90 && frame[2] < 90, "{frame:?}");
        assert_eq!(card.data()[3], 255);

        // Saving writes a real 1080 x 1350 PNG.
        let dir = std::env::temp_dir().join(format!("gh-story-card-{}", std::process::id()));
        let path = dir.join("card.png");
        save_share_card(&story, &path).expect("save share card");
        let saved = image::open(&path).expect("saved PNG opens");
        assert_eq!((saved.width(), saved.height()), (CARD_WIDTH, CARD_HEIGHT));
        let _ = std::fs::remove_dir_all(&dir);

        // The preview card at slide scale matches the card aspect (4:5).
        let preview = render_share_card(&story, 0.25);
        assert_eq!((preview.width(), preview.height()), (270, 338));
    }

    #[test]
    fn minimal_story_omits_rows_that_have_no_real_value() {
        // One daytime session in one game: no tag, no streak badge, no
        // leaderboard, no finished game. The card keeps only real rows.
        let story = build_story(&[record("Only", day(2026, 6, 1, 14), 1.0)], 2026).unwrap();
        let slides = story.slides();
        for (index, kind) in slides.iter().enumerate() {
            let pixmap = render_slide(&story, &slides, index, kind.duration(), 1.0, 0.3);
            assert!(non_paper_pixels(&pixmap) > 300, "{kind:?}");
        }
        let card = render_share_card(&story, 0.5);
        assert_eq!((card.width(), card.height()), (540, 675));
        assert!(non_paper_pixels(&card) > 1_500);
        // No top game name means no "NIGHT OWL" row, no invented text.
        let mut nameless = vec![record(" ", day(2026, 6, 2, 14), 2.0)];
        nameless.push(record(" ", day(2026, 6, 3, 15), 1.0));
        let story = build_story(&nameless, 2026).unwrap();
        assert_eq!(story.top_game(), None);
        assert!(!story.slides().contains(&SlideKind::TopGame));
        let slides = story.slides();
        for (index, kind) in slides.iter().enumerate() {
            let pixmap = render_slide(&story, &slides, index, kind.duration(), 1.0, 0.25);
            assert!(non_paper_pixels(&pixmap) > 300, "{kind:?}");
        }
    }

    #[test]
    fn stress_story_with_long_names_and_full_year_renders_every_slide() {
        let story = stress_story();
        // A full-year streak of 365 or 366 days.
        assert!(story.streak.as_ref().map(|s| s.days).unwrap_or(0) >= 365);
        let slides = story.slides();
        // Four games in this data: no leaderboard, and no tag rule is met.
        assert!(!slides.contains(&SlideKind::Leaderboard));
        assert!(slides.len() >= 8);
        for (index, kind) in slides.iter().enumerate() {
            let pixmap = render_slide(&story, &slides, index, kind.duration(), 1.0, 0.25);
            assert_eq!(pixmap.width(), 270);
            assert_eq!(pixmap.height(), 480);
            assert!(non_paper_pixels(&pixmap) > 300, "{kind:?}");
        }
        let card = render_share_card(&story, 0.25);
        assert_eq!((card.width(), card.height()), (270, 338));
        assert!(non_paper_pixels(&card) > 300);
    }
}
