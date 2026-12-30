//! The in-app wrapped film renderer: one deterministic 1080 x 1920 canvas
//! composition, drawn on the CPU with the same Space Grotesk and IBM Plex
//! Mono fonts as the rest of the app. The in-app player, the saved PNG still
//! and the frame stream for the saved video all use this one renderer, so
//! what the user watches is exactly what they save.
//!
//! The film keeps its light paper look in both app themes, like the website
//! film. All motion is driven by the time value in seconds, so any frame can
//! be drawn on its own.

use std::sync::OnceLock;

use fontdue::{Font, FontSettings};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

use crate::wrapped::{
    sentence_parts, total_parts, wrapped_stats, SentencePart, WrappedData, WRAPPED_DURATION,
};

pub const STAGE_WIDTH: u32 = 1080;
pub const STAGE_HEIGHT: u32 = 1920;

const W: f32 = STAGE_WIDTH as f32;
const H: f32 = STAGE_HEIGHT as f32;
const PAD: f32 = 88.0;
const CONTENT: f32 = W - PAD * 2.0;

// The film keeps the light paper look in every theme.
const PAPER: [u8; 3] = [0xf4, 0xf1, 0xe8];
const INK: [u8; 3] = [0x1c, 0x22, 0x15];
const MUTED: [u8; 3] = [0x53, 0x5b, 0x46];
const UNIT: [u8; 3] = [0x6f, 0x8f, 0x1f];
const HIGHLIGHT: [u8; 3] = [0xc6, 0xee, 0x4a];

// Timeline in seconds. All motion settles by about 18 seconds, then the
// finished poster holds so it can be read, saved and shared.
pub const T_TOP: f32 = 0.0;
pub const T_EYEBROW: f32 = 1.0;
pub const T_COUNT: f32 = 2.0;
pub const D_COUNT: f32 = 7.4;
pub const T_SENTENCE: f32 = 10.0;
pub const STEP_WORD: f32 = 0.13;
pub const D_WORD: f32 = 0.45;

struct Fonts {
    bold: Font,
    medium: Font,
    mono: Font,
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
            mono: load(include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf")),
            mono_medium: load(include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf")),
        }
    })
}

fn clamp01(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

/// Ease out: starts with movement and settles softly.
pub fn ease_out(value: f32) -> f32 {
    let t = clamp01(value);
    1.0 - (1.0 - t).powi(3)
}

fn phase(time: f32, start: f32, duration: f32) -> f32 {
    if duration <= 0.0 {
        return if time >= start { 1.0 } else { 0.0 };
    }
    clamp01((time - start) / duration)
}

fn ease_phase(time: f32, start: f32, duration: f32) -> f32 {
    ease_out(phase(time, start, duration))
}

struct Canvas {
    pixmap: Pixmap,
    s: f32,
}

impl Canvas {
    fn new(scale: f32) -> Self {
        let s = scale.clamp(0.05, 4.0);
        let w = (W * s).round().max(1.0) as u32;
        let h = (H * s).round().max(1.0) as u32;
        Self {
            pixmap: Pixmap::new(w, h).expect("pixmap"),
            s,
        }
    }

    fn fill(&mut self, color: [u8; 3], alpha: f32) {
        let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.pixmap
            .fill(Color::from_rgba8(color[0], color[1], color[2], a));
    }

    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [u8; 3], alpha: f32) {
        if alpha <= 0.0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let s = self.s;
        let rect = Rect::from_xywh(x * s, y * s, w * s, h * s);
        if let Some(rect) = rect {
            let paint = solid_paint(color, alpha);
            self.pixmap
                .fill_rect(rect, &paint, Transform::identity(), None);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_round_rect(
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
        width: f32,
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
        let stroke = Stroke {
            width: width * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    /// Blend one pixel straight into the opaque pixmap (used for grain).
    fn blend_pixel(&mut self, x: i32, y: i32, size: i32, color: [u8; 3], alpha: f32) {
        let pw = self.pixmap.width() as i32;
        let ph = self.pixmap.height() as i32;
        let data = self.pixmap.data_mut();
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
                    data[i + channel] = (old * (1.0 - alpha) + *value as f32 * alpha).round() as u8;
                }
                data[i + 3] = 255;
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
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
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

fn text_width(font: &Font, text: &str, px: f32) -> f32 {
    text.chars()
        .map(|ch| font.metrics(ch, px).advance_width)
        .sum()
}

fn spaced_width(font: &Font, text: &str, px: f32, spacing: f32) -> f32 {
    let chars: Vec<char> = text.chars().collect();
    let mut width = 0.0;
    for (index, ch) in chars.iter().enumerate() {
        width += font.metrics(*ch, px).advance_width;
        if index + 1 < chars.len() {
            width += spacing;
        }
    }
    width
}

/// Draw a glyph run at a logical pen position and baseline.
#[allow(clippy::too_many_arguments)]
fn draw_glyph_run(
    canvas: &mut Canvas,
    font: &Font,
    text: &str,
    pen_x: f32,
    baseline: f32,
    size: f32,
    color: [u8; 3],
    alpha: f32,
) {
    if alpha <= 0.0 {
        return;
    }
    let s = canvas.s;
    let px = size * s;
    let mut x = pen_x * s;
    let base = baseline * s;
    for ch in text.chars() {
        let (metrics, bitmap) = font.rasterize(ch, px);
        if metrics.width > 0 && metrics.height > 0 {
            let gx = x.round() as i32 + metrics.xmin;
            let gy = base.round() as i32 - metrics.ymin - metrics.height as i32;
            blit_glyph(canvas, &metrics, &bitmap, gx, gy, color, alpha);
        }
        x += metrics.advance_width;
    }
}

fn blit_glyph(
    canvas: &mut Canvas,
    metrics: &fontdue::Metrics,
    bitmap: &[u8],
    gx: i32,
    gy: i32,
    color: [u8; 3],
    alpha: f32,
) {
    let pw = canvas.pixmap.width() as i32;
    let ph = canvas.pixmap.height() as i32;
    let data = canvas.pixmap.data_mut();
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

/// Spaced mono label. Returns the width in logical pixels.
#[allow(clippy::too_many_arguments)]
fn draw_spaced(
    canvas: &mut Canvas,
    font: &Font,
    text: &str,
    x: f32,
    baseline: f32,
    size: f32,
    spacing: f32,
    color: [u8; 3],
    alpha: f32,
    align_right: bool,
) -> f32 {
    let s = canvas.s;
    let px = size * s;
    let width = spaced_width(font, text, px, spacing * s);
    let mut cursor = if align_right { x * s - width } else { x * s };
    let base = baseline * s;
    if alpha > 0.0 {
        for ch in text.chars() {
            let (metrics, bitmap) = font.rasterize(ch, px);
            if metrics.width > 0 && metrics.height > 0 {
                let gx = cursor.round() as i32 + metrics.xmin;
                let gy = base.round() as i32 - metrics.ymin - metrics.height as i32;
                blit_glyph(canvas, &metrics, &bitmap, gx, gy, color, alpha);
            }
            cursor += metrics.advance_width + spacing * s;
        }
    }
    width / s
}

// ---------- sentence layout ----------

#[derive(Clone, Debug)]
struct Token {
    word: String,
    highlight: bool,
    space_before: bool,
}

#[derive(Clone, Debug)]
struct LaidToken {
    word: String,
    highlight: bool,
    x: f32,
    width: f32,
}

fn sentence_tokens(parts: &[SentencePart]) -> Vec<Token> {
    let mut full = String::new();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for part in parts {
        let start = full.len();
        full.push_str(&part.text);
        if part.highlight {
            ranges.push((start, full.len()));
        }
    }
    let bytes = full.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < full.len() {
        // Skip whitespace between words.
        while i < full.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= full.len() {
            break;
        }
        let start = i;
        while i < full.len() && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let end = i;
        let range = ranges.iter().find(|(a, b)| start < *b && end > *a);
        match range {
            None => tokens.push(Token {
                word: full[start..end].to_string(),
                highlight: false,
                space_before: true,
            }),
            Some((_a, b)) => {
                let split = (*b).max(start).min(end);
                let kept = &full[start..split];
                let tail = &full[split..end];
                if !kept.is_empty() {
                    tokens.push(Token {
                        word: kept.trim_end().to_string(),
                        highlight: true,
                        space_before: true,
                    });
                }
                if !tail.trim_start().is_empty() {
                    tokens.push(Token {
                        word: tail.trim_start().to_string(),
                        highlight: false,
                        space_before: kept.is_empty(),
                    });
                }
            }
        }
    }
    tokens
}

fn layout_sentence(
    font: &Font,
    tokens: &[Token],
    px_size: f32,
    max_width: f32,
) -> Vec<Vec<LaidToken>> {
    let space_width = font.metrics(' ', px_size).advance_width;
    let mut lines: Vec<Vec<LaidToken>> = Vec::new();
    let mut line: Vec<LaidToken> = Vec::new();
    let mut line_width = 0.0f32;
    for token in tokens {
        let width = text_width(font, &token.word, px_size);
        let gap = if line.is_empty() || !token.space_before {
            0.0
        } else {
            space_width
        };
        if !line.is_empty() && line_width + gap + width > max_width {
            lines.push(std::mem::take(&mut line));
            line_width = 0.0;
        }
        let leading = if line.is_empty() || !token.space_before {
            0.0
        } else {
            space_width
        };
        let x = line_width + leading;
        line.push(LaidToken {
            word: token.word.clone(),
            highlight: token.highlight,
            x,
            width,
        });
        line_width += leading + width;
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

// ---------- the frame ----------

fn draw_grain(canvas: &mut Canvas) {
    let mut state: u32 = 20261231;
    let mut next = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state as f32 / 4_294_967_296.0
    };
    let s = canvas.s;
    for _ in 0..3600 {
        let x = next() * W;
        let y = next() * H;
        let size = if next() < 0.75 { 1.0 } else { 2.0 };
        let white = next() >= 0.62;
        let (color, alpha) = if white {
            ([255, 255, 255], 0.38)
        } else {
            (INK, 0.045)
        };
        let device_size = ((size * s).round() as i32).max(1);
        let px = (x * s).floor() as i32;
        let py = (y * s).floor() as i32;
        canvas.blend_pixel(px, py, device_size, color, alpha);
    }
}

fn shown_count(
    total_seconds: i64,
    final_parts: &[(String, &'static str)],
    count: f32,
) -> Vec<(String, &'static str)> {
    let shown = (total_seconds as f32 * count).round() as i64;
    if final_parts.len() == 2 {
        vec![
            (format!("{}", shown / 3600), "h"),
            (format!("{:02}", (shown % 3600) / 60), "m"),
        ]
    } else if final_parts[0].1 == "m" {
        vec![(format!("{}", shown / 60), "m")]
    } else {
        vec![(format!("{shown}"), "s")]
    }
}

/// Draw the whole film at one time value (seconds) onto a 9:16 pixmap at the
/// given scale. Scale 1.0 is the full 1080 x 1920 export frame.
pub fn render_frame(data: &WrappedData, time: f32, scale: f32) -> Pixmap {
    let fonts = fonts();
    let mut canvas = Canvas::new(scale);
    let t = time.clamp(0.0, WRAPPED_DURATION);
    let year = data.year;

    canvas.fill(PAPER, 1.0);
    draw_grain(&mut canvas);

    // Top bar: small mono labels and a rule.
    let top_in = ease_phase(t, T_TOP, 0.8);
    draw_spaced(
        &mut canvas,
        &fonts.mono,
        "GAME HOURS",
        PAD,
        112.0,
        28.0,
        4.0,
        INK,
        top_in,
        false,
    );
    draw_spaced(
        &mut canvas,
        &fonts.mono,
        &format!("{year} · WRAPPED"),
        W - PAD,
        112.0,
        28.0,
        4.0,
        INK,
        top_in,
        true,
    );
    let top_rule = ease_phase(t, 0.2, 0.9);
    canvas.fill_rect(PAD, 164.0, CONTENT * top_rule, 4.0, INK, 1.0);

    // Eyebrow.
    let eyebrow_in = ease_phase(t, T_EYEBROW, 0.8);
    draw_spaced(
        &mut canvas,
        &fonts.mono_medium,
        &format!("YOUR {year}, COUNTED"),
        PAD,
        560.0 + (1.0 - eyebrow_in) * 14.0,
        28.0,
        3.5,
        INK,
        eyebrow_in,
        false,
    );

    // The one huge counted number: value in ink, unit in the accent olive.
    let count_in = ease_phase(t, T_COUNT - 0.5, 0.5);
    let count = ease_phase(t, T_COUNT, D_COUNT);
    let final_parts = total_parts(data.total_seconds);
    let labels = shown_count(data.total_seconds, &final_parts, count);
    let measure_parts = |size: f32| -> f32 {
        let px = size * canvas.s;
        let mut width = 0.0;
        for (index, (number, unit)) in labels.iter().enumerate() {
            width += text_width(&fonts.bold, number, px) + 4.0 * canvas.s;
            width += text_width(&fonts.bold, unit, px);
            if index + 1 < labels.len() {
                width += 26.0 * canvas.s;
            }
        }
        width / canvas.s
    };
    let mut size = 168.0f32;
    let mut parts_width = measure_parts(size);
    while parts_width > CONTENT && size > 92.0 {
        size = 92.0f32.max((size * (CONTENT / parts_width)).floor());
        parts_width = measure_parts(size);
    }
    let big_baseline = 800.0;
    let px = size * canvas.s;
    let mut cursor = PAD;
    for (number, unit) in &labels {
        draw_glyph_run(
            &mut canvas,
            &fonts.bold,
            number,
            cursor,
            big_baseline,
            size,
            INK,
            count_in,
        );
        let number_w = text_width(&fonts.bold, number, px) / canvas.s;
        cursor += number_w + 4.0;
        draw_glyph_run(
            &mut canvas,
            &fonts.bold,
            unit,
            cursor,
            big_baseline,
            size,
            UNIT,
            count_in,
        );
        let unit_w = text_width(&fonts.bold, unit, px) / canvas.s;
        cursor += unit_w + 26.0;
    }

    // One plain sentence with the top game marked, word by word.
    let tokens = sentence_tokens(&sentence_parts(data));
    let mut sentence_size = 50.0f32;
    let mut line_height = 62.0f32;
    let px_size = sentence_size * canvas.s;
    let mut lines = layout_sentence(&fonts.medium, &tokens, px_size, CONTENT * canvas.s);
    if lines.len() > 4 {
        sentence_size = 44.0;
        line_height = 56.0;
        lines = layout_sentence(
            &fonts.medium,
            &tokens,
            sentence_size * canvas.s,
            CONTENT * canvas.s,
        );
    }
    let sentence_start = T_SENTENCE;
    let sentence_top = 898.0f32;
    let mut word_index = 0usize;
    for (line_index, line) in lines.iter().enumerate() {
        let baseline = sentence_top + line_index as f32 * line_height;
        for token in line {
            let p = ease_phase(t, sentence_start + word_index as f32 * STEP_WORD, D_WORD);
            word_index += 1;
            if p <= 0.0 {
                continue;
            }
            let x = PAD + token.x / canvas.s;
            let width = token.width / canvas.s;
            if token.highlight {
                canvas.fill_round_rect(
                    x - 9.0,
                    baseline - sentence_size * 0.86,
                    width + 18.0,
                    sentence_size * 1.14,
                    4.0,
                    HIGHLIGHT,
                    p,
                );
            }
            draw_glyph_run(
                &mut canvas,
                &fonts.medium,
                &token.word,
                x,
                baseline + (1.0 - p) * 14.0,
                sentence_size,
                INK,
                p,
            );
        }
    }
    let word_count = tokens.len();
    let sentence_end = sentence_start + (word_count.saturating_sub(1)) as f32 * STEP_WORD + D_WORD;
    let last_baseline = sentence_top + (lines.len().max(1) - 1) as f32 * line_height;

    // Rule under the sentence.
    let mid_rule_top = last_baseline + 78.0;
    let mid_rule = ease_phase(t, sentence_end + 0.2, 0.7);
    canvas.fill_rect(PAD, mid_rule_top, CONTENT * mid_rule, 4.0, INK, 1.0);

    // Three-stat row: real stats fade in one after another. Missing stats are
    // absent because wrapped_stats only returns real values.
    let stats = wrapped_stats(data);
    let stats_start = 14.4f32.max(sentence_end + 0.9);
    let value_baseline = mid_rule_top + 112.0;
    let label_baseline = value_baseline + 60.0;
    for (index, stat) in stats.iter().enumerate() {
        let p = ease_phase(t, stats_start + index as f32 * 0.7, 0.6);
        if p <= 0.0 {
            continue;
        }
        let x = PAD + index as f32 * 300.0;
        let lift = (1.0 - p) * 16.0;
        draw_glyph_run(
            &mut canvas,
            &fonts.bold,
            &stat.value,
            x,
            value_baseline + lift,
            88.0,
            INK,
            p,
        );
        draw_spaced(
            &mut canvas,
            &fonts.mono_medium,
            stat.label,
            x,
            label_baseline + lift,
            22.0,
            2.4,
            MUTED,
            p,
            false,
        );
    }

    // Bottom row: the site pill and the year mark.
    let footer_start = stats_start + stats.len() as f32 * 0.7 + 0.5;
    let footer_in = ease_phase(t, footer_start, 0.6);
    if footer_in > 0.0 {
        let pill_text = "gamehours.pages.dev";
        let pill_px = 26.0 * canvas.s;
        let pill_width =
            spaced_width(&fonts.mono_medium, pill_text, pill_px, 1.2 * canvas.s) / canvas.s + 72.0;
        let pill_top = 1776.0 + (1.0 - footer_in) * 12.0;
        canvas.stroke_round_rect(PAD, pill_top, pill_width, 70.0, 35.0, 3.0, INK, footer_in);
        draw_spaced(
            &mut canvas,
            &fonts.mono_medium,
            pill_text,
            PAD + 36.0,
            pill_top + 45.0,
            26.0,
            1.2,
            INK,
            footer_in,
            false,
        );
        draw_spaced(
            &mut canvas,
            &fonts.mono_medium,
            &format!("Game Hours · {year}"),
            W - PAD,
            pill_top + 45.0,
            24.0,
            1.6,
            INK,
            footer_in,
            true,
        );
    }

    canvas.pixmap
}

/// The finished poster frame as straight RGBA bytes at 1080 x 1920.
pub fn poster_rgba(data: &WrappedData) -> Vec<u8> {
    let pixmap = render_frame(data, WRAPPED_DURATION, 1.0);
    let mut rgba = pixmap.data().to_vec();
    // The background is opaque, so premultiplied and straight alpha match.
    rgba.as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|pixel| pixel[3] = 255);
    rgba
}

/// Save the finished poster as a 1080 x 1920 PNG still.
pub fn save_png(data: &WrappedData, path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("Could not create the folder: {err}"))?;
    }
    let rgba = poster_rgba(data);
    image::save_buffer(
        path,
        &rgba,
        STAGE_WIDTH,
        STAGE_HEIGHT,
        image::ColorType::Rgba8,
    )
    .map_err(|err| format!("Could not save the still: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> WrappedData {
        WrappedData {
            year: 2026,
            total_seconds: 412 * 3600 + 30 * 60,
            top_game: Some(("Hades II".into(), 96 * 3600 + 12 * 60)),
            games_played: Some(23),
            sessions: Some(318),
            longest_streak: Some(41),
            busiest: Some(("March".into(), 62 * 3600 + 10 * 60)),
        }
    }

    fn pixel(pixmap: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * pixmap.width() + x) * 4) as usize;
        let data = pixmap.data();
        [data[i], data[i + 1], data[i + 2], data[i + 3]]
    }

    fn non_paper_pixels(pixmap: &Pixmap) -> usize {
        pixmap
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] != PAPER[0] || px[1] != PAPER[1] || px[2] != PAPER[2])
            .count()
    }

    #[test]
    fn full_stage_frame_starts_on_paper_and_draws_ink() {
        let pixmap = render_frame(&sample(), 20.0, 1.0);
        assert_eq!(
            (pixmap.width(), pixmap.height()),
            (STAGE_WIDTH, STAGE_HEIGHT)
        );
        let corner = pixel(&pixmap, 4, 4);
        assert_eq!([corner[0], corner[1], corner[2]], PAPER);
        assert_eq!(corner[3], 255);
        // The finished poster has plenty of ink and highlight pixels.
        assert!(non_paper_pixels(&pixmap) > 40_000);
    }

    #[test]
    fn first_frame_has_only_the_masthead_and_every_scene_draws() {
        let data = sample();
        let start = render_frame(&data, 0.0, 0.25);
        let mid = render_frame(&data, 6.0, 0.25);
        let end = render_frame(&data, WRAPPED_DURATION, 0.25);
        let start_ink = non_paper_pixels(&start);
        let mid_ink = non_paper_pixels(&mid);
        let end_ink = non_paper_pixels(&end);
        assert!(start_ink > 0, "masthead is visible at the first frame");
        assert!(mid_ink > start_ink, "the count adds ink as it plays");
        assert!(
            end_ink > mid_ink,
            "the sentence, stats and footer finish the poster"
        );
    }

    #[test]
    fn extreme_data_and_long_names_render_without_panicking() {
        let huge = WrappedData {
            year: 2026,
            total_seconds: 100_000 * 3600 + 30 * 60,
            top_game: Some((
                "Supercalifragilistic Supercalifragilistic Supercalifragilistic The Final Cut"
                    .into(),
                99_000 * 3600,
            )),
            games_played: Some(1234),
            sessions: Some(98_765),
            longest_streak: Some(366),
            busiest: Some(("September".into(), 9_000 * 3600)),
        };
        let pixmap = render_frame(&huge, WRAPPED_DURATION, 0.25);
        assert!(non_paper_pixels(&pixmap) > 2_000);
        let minimal = WrappedData {
            year: 2026,
            total_seconds: 38,
            top_game: None,
            games_played: None,
            sessions: None,
            longest_streak: None,
            busiest: None,
        };
        let pixmap = render_frame(&minimal, WRAPPED_DURATION, 0.25);
        assert!(non_paper_pixels(&pixmap) > 1_000);
    }

    #[test]
    fn poster_is_still_at_the_end_and_duration_is_stable() {
        let data = sample();
        let a = render_frame(&data, WRAPPED_DURATION, 0.25);
        let b = render_frame(&data, WRAPPED_DURATION + 5.0, 0.25);
        assert_eq!(a.data(), b.data());
        assert_eq!(WRAPPED_DURATION, 32.0);
        assert_eq!(STAGE_WIDTH * 16, STAGE_HEIGHT * 9);
    }
}
