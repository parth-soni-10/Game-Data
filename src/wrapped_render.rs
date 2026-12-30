//! The in-app wrapped film renderer: one deterministic 1080 x 1920 canvas
//! composition, drawn on the CPU with the same Space Grotesk and IBM Plex
//! Mono fonts as the rest of the app. The in-app player, the saved PNG still
//! and the frame stream for the saved video all use this one renderer, so
//! what the user watches is exactly what they save.
//!
//! The film keeps its light paper look in both app themes, like the website
//! film. All motion is driven by the time value in seconds, so any frame can
//! be drawn on its own.
//!
//! Design: one printed paper page being filled in.
//!  1. The count: a factual label and the huge counted total, digits at a
//!     fixed width, settled by a double lime marker stroke under the number.
//!  2. The sentence: one plain sentence with the top game marked by a marker
//!     stroke that draws in from the left, word by word.
//!  3. The ledger: a receipt-style list of real numbers with dotted-free ink
//!     rules, a featured "Most played" row with the game's real hours and
//!     share of the year, and one row per real stat.
//!  4. The sign-off: a full-width ink band wipes up from the bottom and holds
//!     a closing line built only from the user's real numbers.
//!
//! One ease family runs through all of it: a soft settle for entries and an
//! in-out for wipes and rules. Nothing is shown that the data does not hold.

use std::sync::OnceLock;

use fontdue::{Font, FontSettings};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

use crate::wrapped::{
    closing_line, sentence_parts, top_game_share, total_parts, wrapped_stats, SentencePart,
    WrappedData, WRAPPED_DURATION,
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

// Timeline in seconds. The count lands at 8.4, the marker at 9.1, the
// sentence runs from 10.0, the ledger prints row by row, and the closing
// band wipes up from about 16.6. All motion settles by about 18.1 seconds,
// then the finished page holds so it can be read, saved and shared.
pub const T_TOP: f32 = 0.0;
pub const T_COUNT: f32 = 2.0;
pub const D_COUNT: f32 = 6.4;
pub const T_MARK: f32 = 8.3;
pub const T_SENTENCE: f32 = 10.0;
pub const STEP_WORD: f32 = 0.13;
pub const D_WORD: f32 = 0.45;
/// Earliest start of the ledger rows, after the sentence and its rule.
pub const T_LEDGER: f32 = 14.2;
/// Top of the ink sign-off band, in stage pixels.
pub const BAND_TOP: f32 = 1608.0;

// Display tracking: big type is set tight, body text nearly normal.
const TRACK_TIGHT: f32 = -0.035;
const TRACK_TEXT: f32 = -0.01;

const HERO_LABEL_BASELINE: f32 = 262.0;
const HERO_BASELINE: f32 = 610.0;
const HERO_SIZE: f32 = 206.0;
const HERO_MIN_SIZE: f32 = 92.0;
const SENTENCE_TOP: f32 = 776.0;
const STAT_ROW: f32 = 84.0;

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

/// Ease in-out: used for rules, marker strokes and the closing band, so a
/// wipe starts gently, moves, and lands gently.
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

fn ease_phase(time: f32, start: f32, duration: f32) -> f32 {
    ease_out(phase(time, start, duration))
}

fn inout_phase(time: f32, start: f32, duration: f32) -> f32 {
    ease_in_out(phase(time, start, duration))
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

/// Width of a run in the units of `px`, with optional tracking in em added
/// between glyphs (not after the last one).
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
    let mut width = 0.0;
    for (index, ch) in chars.iter().enumerate() {
        width += font.metrics(*ch, px).advance_width;
        if index + 1 < chars.len() {
            width += spacing;
        }
    }
    width
}

/// The widest digit advance at this size. Counted and ledger numbers use it
/// for every digit, so a counting total never jitters sideways.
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

/// Draw a glyph run at a logical pen position and baseline. `tracking` is in
/// em. Returns the drawn width in logical pixels.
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
    tracking: f32,
) -> f32 {
    let s = canvas.s;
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
                blit_glyph(canvas, &metrics, &bitmap, gx, gy, color, alpha);
            }
            x += metrics.advance_width + tracking * px;
        }
    }
    width / s
}

/// Draw a digits-only run with fixed-width digit cells. Returns the drawn
/// width in logical pixels.
#[allow(clippy::too_many_arguments)]
fn draw_number_run(
    canvas: &mut Canvas,
    font: &Font,
    text: &str,
    pen_x: f32,
    baseline: f32,
    size: f32,
    color: [u8; 3],
    alpha: f32,
    tracking: f32,
) -> f32 {
    let s = canvas.s;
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
                // Centre a digit inside its fixed cell; other glyphs sit as is.
                let offset = if ch.is_ascii_digit() {
                    (cell - metrics.advance_width) / 2.0
                } else {
                    0.0
                };
                let gx = (x + offset).round() as i32 + metrics.xmin;
                let gy = base.round() as i32 - metrics.ymin - metrics.height as i32;
                blit_glyph(canvas, &metrics, &bitmap, gx, gy, color, alpha);
            }
            x += advance + tracking * px;
        }
    }
    width / s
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

/// Wrap text into lines at word boundaries. A single word wider than the
/// column is broken between characters so it can never run off the page.
/// Widths are logical pixels at `size`.
fn wrap_words(font: &Font, text: &str, size: f32, max_width: f32, tracking: f32) -> Vec<String> {
    let measure = |value: &str| text_width_tracked(font, value, size, tracking);
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if measure(word) > max_width {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            let mut chunk = String::new();
            for ch in word.chars() {
                let mut probe = chunk.clone();
                probe.push(ch);
                if !chunk.is_empty() && measure(&probe) > max_width {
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
        if !current.is_empty() && measure(&candidate) > max_width {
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

/// Lay tokens out into lines. Sizes and widths are in device pixels.
fn layout_sentence(
    font: &Font,
    tokens: &[Token],
    px_size: f32,
    max_width: f32,
    tracking: f32,
) -> Vec<Vec<LaidToken>> {
    let space_width = font.metrics(' ', px_size).advance_width + tracking * px_size;
    let mut lines: Vec<Vec<LaidToken>> = Vec::new();
    let mut line: Vec<LaidToken> = Vec::new();
    let mut line_width = 0.0f32;
    for token in tokens {
        let width = text_width_tracked(font, &token.word, px_size, tracking);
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

/// Lay the closing line out as one or two balanced lines. It takes the
/// largest size that fits, and when two lines are needed it splits between
/// words so both lines have similar width instead of leaving an orphan word.
fn closing_layout(font: &Font, text: &str) -> (f32, Vec<String>) {
    let tracking = -0.03;
    let words: Vec<&str> = text.split_whitespace().collect();
    for size in [60.0f32, 56.0, 52.0, 48.0, 44.0, 40.0, 36.0, 32.0, 28.0] {
        let single = text_width_tracked(font, text, size, tracking);
        if single <= CONTENT {
            return (size, vec![text.to_string()]);
        }
        if words.len() < 2 {
            continue;
        }
        let mut best: Option<(f32, usize)> = None;
        for split in 1..words.len() {
            let left = words[..split].join(" ");
            let right = words[split..].join(" ");
            let left_w = text_width_tracked(font, &left, size, tracking);
            let right_w = text_width_tracked(font, &right, size, tracking);
            if left_w > CONTENT || right_w > CONTENT {
                continue;
            }
            let widest = left_w.max(right_w);
            if best.map(|(w, _)| widest < w).unwrap_or(true) {
                best = Some((widest, split));
            }
        }
        if let Some((_, split)) = best {
            return (
                size,
                vec![words[..split].join(" "), words[split..].join(" ")],
            );
        }
    }
    let size = 28.0f32;
    (size, wrap_words(font, text, size, CONTENT, tracking))
}

/// Pick the largest sentence size that keeps the sentence inside four lines
/// (five at smaller sizes) and keeps every word inside the column.
fn fit_sentence(font: &Font, tokens: &[Token], scale: f32) -> (f32, f32, Vec<Vec<LaidToken>>) {
    let max_width = CONTENT * scale;
    for size in [
        56.0f32, 52.0, 48.0, 44.0, 40.0, 36.0, 32.0, 28.0, 24.0, 20.0,
    ] {
        let px = size * scale;
        let line_height = (size * 1.21).round();
        let lines = layout_sentence(font, tokens, px, max_width, TRACK_TEXT);
        let line_cap = if size >= 44.0 {
            4
        } else if size >= 32.0 {
            5
        } else {
            6
        };
        let words_fit = tokens
            .iter()
            .all(|token| text_width_tracked(font, &token.word, px, TRACK_TEXT) <= max_width);
        if lines.len() <= line_cap && words_fit {
            return (size, line_height, lines);
        }
    }
    let size = 20.0f32;
    let line_height = (size * 1.21).round();
    let lines = layout_sentence(font, tokens, size * scale, max_width, TRACK_TEXT);
    (size, line_height, lines)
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
    let s = canvas.s;

    canvas.fill(PAPER, 1.0);
    draw_grain(&mut canvas);

    // Masthead: identity bar with a rule that draws across the page.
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
    let top_rule = inout_phase(t, 0.2, 0.9);
    canvas.fill_rect(PAD, 164.0, CONTENT * top_rule, 4.0, INK, 1.0);

    // Hero: a factual label, then the one huge counted total. Digits sit in
    // fixed cells so the count never jitters sideways.
    let label_in = ease_phase(t, 1.0, 0.6);
    draw_spaced(
        &mut canvas,
        &fonts.mono_medium,
        &format!("TIME PLAYED · JAN 1 TO DEC 31, {year}"),
        PAD,
        HERO_LABEL_BASELINE + (1.0 - label_in) * 12.0,
        26.0,
        2.6,
        INK,
        label_in,
        false,
    );

    let count_in = ease_phase(t, T_COUNT - 0.5, 0.5);
    let count = ease_phase(t, T_COUNT, D_COUNT);
    let final_labels = total_parts(data.total_seconds);
    let labels = shown_count(data.total_seconds, &final_labels, count);
    let hero_width = |labels: &[(String, &'static str)], size: f32| -> f32 {
        let px = size * s;
        let mut width = 0.0f32;
        for (index, (number, unit)) in labels.iter().enumerate() {
            width += number_width(&fonts.bold, number, px, TRACK_TIGHT) / s;
            width += 8.0;
            width += text_width_tracked(&fonts.bold, unit, px, TRACK_TIGHT) / s;
            if index + 1 < labels.len() {
                width += 30.0;
            }
        }
        width
    };
    let mut hero_size = HERO_SIZE;
    let mut parts_width = hero_width(&final_labels, hero_size);
    while parts_width > CONTENT && hero_size > HERO_MIN_SIZE {
        hero_size = HERO_MIN_SIZE.max((hero_size * (CONTENT / parts_width)).floor());
        parts_width = hero_width(&final_labels, hero_size);
    }
    let hero_px = hero_size * s;
    let mut cursor = PAD;
    for (number, unit) in &labels {
        let number_w = draw_number_run(
            &mut canvas,
            &fonts.bold,
            number,
            cursor,
            HERO_BASELINE,
            hero_size,
            INK,
            count_in,
            TRACK_TIGHT,
        );
        cursor += number_w + 8.0;
        let unit_w = text_width_tracked(&fonts.bold, unit, hero_px, TRACK_TIGHT) / s;
        draw_glyph_run(
            &mut canvas,
            &fonts.bold,
            unit,
            cursor,
            HERO_BASELINE,
            hero_size,
            UNIT,
            count_in,
            TRACK_TIGHT,
        );
        cursor += unit_w + 30.0;
    }

    // Signature stroke: a double-pass lime marker swipe under the total,
    // drawn left to right once the count lands.
    let mark = inout_phase(t, T_MARK, 0.75);
    if mark > 0.0 {
        let mark_width = (parts_width + 22.0).min(CONTENT + 14.0);
        canvas.fill_round_rect(
            PAD - 10.0,
            HERO_BASELINE + 24.0,
            mark_width * mark,
            16.0,
            8.0,
            HIGHLIGHT,
            1.0,
        );
        let mark_late = inout_phase(t, T_MARK + 0.1, 0.65);
        if mark_late > 0.0 {
            canvas.fill_round_rect(
                PAD - 2.0,
                HERO_BASELINE + 36.0,
                (mark_width - 46.0).max(0.0) * mark_late,
                8.0,
                4.0,
                HIGHLIGHT,
                0.95,
            );
        }
    }

    // The sentence: one plain sentence with the top game marked by a lime
    // marker stroke that draws in from the left as the word lands.
    let tokens = sentence_tokens(&sentence_parts(data));
    let (sentence_size, line_height, lines) = fit_sentence(&fonts.medium, &tokens, s);
    let mut word_index = 0usize;
    for (line_index, line) in lines.iter().enumerate() {
        let baseline = SENTENCE_TOP + line_index as f32 * line_height;
        for token in line {
            let start = T_SENTENCE + word_index as f32 * STEP_WORD;
            word_index += 1;
            let p = ease_phase(t, start, D_WORD);
            if p <= 0.0 {
                continue;
            }
            let x = PAD + token.x / s;
            let width = token.width / s;
            if token.highlight {
                let hp = inout_phase(t, start + 0.10, 0.45);
                if hp > 0.0 {
                    canvas.fill_round_rect(
                        x - 10.0,
                        baseline - sentence_size * 0.87,
                        (width + 20.0) * hp,
                        sentence_size * 1.16,
                        5.0,
                        HIGHLIGHT,
                        1.0,
                    );
                }
            }
            draw_glyph_run(
                &mut canvas,
                &fonts.medium,
                &token.word,
                x,
                baseline + (1.0 - p) * 16.0,
                sentence_size,
                INK,
                p,
                TRACK_TEXT,
            );
        }
    }
    let word_count = tokens.len();
    let sentence_end = T_SENTENCE + (word_count.saturating_sub(1)) as f32 * STEP_WORD + D_WORD;
    let last_baseline = SENTENCE_TOP + (lines.len().max(1) - 1) as f32 * line_height;

    // Rule under the sentence draws in from the left.
    let mid_rule_top = last_baseline + 58.0;
    let mid_rule = inout_phase(t, sentence_end + 0.25, 0.65);
    canvas.fill_rect(PAD, mid_rule_top, CONTENT * mid_rule, 4.0, INK, 1.0);

    // Ledger: a receipt-style list of real numbers. The top game gets a
    // featured row with its real hours and share of the year (both derived
    // only from real values); each stat gets one row. Missing values and a
    // missing top game leave no row behind.
    let stats = wrapped_stats(data);
    let top_game = data.top_game.as_ref().filter(|(_, seconds)| *seconds > 0);
    let has_ledger = top_game.is_some() || !stats.is_empty();
    let heading_base = mid_rule_top + 74.0;
    let mut row_top = mid_rule_top + 98.0;
    let mut row_time = T_LEDGER.max(sentence_end + 1.35);
    let row_gap = 0.42f32;
    let mut ledger_end = T_LEDGER;

    if has_ledger {
        let heading_in = ease_phase(t, sentence_end + 0.95, 0.5);
        if heading_in > 0.0 {
            draw_spaced(
                &mut canvas,
                &fonts.mono_medium,
                &format!("YOUR {year}, BY THE NUMBERS"),
                PAD,
                heading_base + (1.0 - heading_in) * 10.0,
                26.0,
                3.0,
                INK,
                heading_in,
                false,
            );
        }

        if let Some((name, seconds)) = top_game {
            let rt = row_time;
            let rule = inout_phase(t, rt, 0.5);
            canvas.fill_rect(PAD, row_top, CONTENT * rule, 3.0, INK, 1.0);
            let p = ease_phase(t, rt + 0.08, 0.45);
            if p > 0.0 {
                let lift = (1.0 - p) * 12.0;
                let parts = total_parts(*seconds);
                let value_size = 68.0f32;
                let vpx = value_size * s;
                let mut value_w = 0.0f32;
                for (index, (number, unit)) in parts.iter().enumerate() {
                    value_w += number_width(&fonts.bold, number, vpx, TRACK_TIGHT) / s
                        + 6.0
                        + text_width_tracked(&fonts.bold, unit, vpx, TRACK_TIGHT) / s;
                    if index + 1 < parts.len() {
                        value_w += 16.0;
                    }
                }
                let share_text =
                    top_game_share(data).map(|share| format!("{share}% OF YOUR {year}"));
                let share_w = share_text
                    .as_ref()
                    .map(|text| spaced_width(&fonts.mono_medium, text, 22.0 * s, 2.2 * s) / s)
                    .unwrap_or(0.0);
                let right_w = value_w.max(share_w);
                let left_max = (CONTENT - right_w - 48.0).max(220.0);
                let mut name_size = 34.0f32;
                let mut name_lines =
                    wrap_words(&fonts.medium, name, name_size, left_max, TRACK_TEXT);
                for size in [30.0f32, 26.0, 22.0] {
                    if name_lines.len() <= 2 {
                        break;
                    }
                    name_size = size;
                    name_lines = wrap_words(&fonts.medium, name, size, left_max, TRACK_TEXT);
                }
                let name_lh = (name_size * 1.08).round();
                let label_base = row_top + 50.0;
                let name_base = row_top + 96.0;
                let value_base = row_top + 96.0;
                let share_base = row_top + 130.0;
                draw_spaced(
                    &mut canvas,
                    &fonts.mono_medium,
                    "MOST PLAYED",
                    PAD,
                    label_base + lift,
                    22.0,
                    2.4,
                    MUTED,
                    p,
                    false,
                );
                for (index, line) in name_lines.iter().enumerate() {
                    draw_glyph_run(
                        &mut canvas,
                        &fonts.medium,
                        line,
                        PAD,
                        name_base + index as f32 * name_lh + lift,
                        name_size,
                        INK,
                        p,
                        TRACK_TEXT,
                    );
                }
                let mut vx = W - PAD - value_w;
                for (number, unit) in &parts {
                    let number_w = draw_number_run(
                        &mut canvas,
                        &fonts.bold,
                        number,
                        vx,
                        value_base + lift,
                        value_size,
                        INK,
                        p,
                        TRACK_TIGHT,
                    );
                    vx += number_w + 6.0;
                    draw_glyph_run(
                        &mut canvas,
                        &fonts.bold,
                        unit,
                        vx,
                        value_base + lift,
                        value_size,
                        UNIT,
                        p,
                        TRACK_TIGHT,
                    );
                    vx += text_width_tracked(&fonts.bold, unit, vpx, TRACK_TIGHT) / s + 16.0;
                }
                if let Some(share) = &share_text {
                    draw_spaced(
                        &mut canvas,
                        &fonts.mono_medium,
                        share,
                        W - PAD,
                        share_base + lift,
                        22.0,
                        2.2,
                        MUTED,
                        p,
                        true,
                    );
                }
                row_top += if name_lines.len() > 1 {
                    140.0 + name_lh
                } else {
                    140.0
                };
            } else {
                row_top += 140.0;
            }
            row_time += row_gap;
        }

        for stat in &stats {
            let rt = row_time;
            let rule = inout_phase(t, rt, 0.5);
            canvas.fill_rect(PAD, row_top, CONTENT * rule, 3.0, INK, 1.0);
            let p = ease_phase(t, rt + 0.08, 0.45);
            if p > 0.0 {
                let lift = (1.0 - p) * 12.0;
                draw_spaced(
                    &mut canvas,
                    &fonts.mono_medium,
                    stat.label,
                    PAD,
                    row_top + 52.0 + lift,
                    23.0,
                    2.4,
                    MUTED,
                    p,
                    false,
                );
                let value_size = 52.0;
                let value_w =
                    number_width(&fonts.bold, &stat.value, value_size * s, TRACK_TIGHT) / s;
                draw_number_run(
                    &mut canvas,
                    &fonts.bold,
                    &stat.value,
                    W - PAD - value_w,
                    row_top + 56.0 + lift,
                    value_size,
                    INK,
                    p,
                    TRACK_TIGHT,
                );
            }
            row_top += STAT_ROW;
            row_time += row_gap;
        }

        // Closing rule of the ledger.
        let bottom_rule = inout_phase(t, row_time, 0.5);
        canvas.fill_rect(PAD, row_top, CONTENT * bottom_rule, 3.0, INK, 1.0);
        ledger_end = row_time + 0.5;
    }

    // Sign-off: a full-width ink band wipes up from the bottom and holds the
    // closing line, built only from the user's real numbers.
    let band_time = (ledger_end + 0.55).max(16.6);
    let band_in = inout_phase(t, band_time, 0.85);
    if band_in > 0.0 {
        let band_height = (H - BAND_TOP) * band_in;
        canvas.fill_rect(0.0, H - band_height, W, band_height, INK, 1.0);
    }
    let text_time = band_time + 0.55;
    let closing = closing_line(data);
    let (close_size, close_lines) = closing_layout(&fonts.bold, &closing);
    let close_lh = (close_size * 1.1).round();
    let block_lines = close_lines.len().max(1) as f32;
    let block_height = (block_lines - 1.0) * close_lh + close_size;
    // Centre the closing block in the upper part of the band, above the
    // bottom row (baseline 1872).
    let first_baseline = 1730.0 + close_size * 0.75 - block_height / 2.0;
    for (index, line) in close_lines.iter().enumerate() {
        let p = ease_phase(t, text_time + index as f32 * 0.12, 0.5);
        if p <= 0.0 {
            continue;
        }
        draw_glyph_run(
            &mut canvas,
            &fonts.bold,
            line,
            PAD,
            first_baseline + index as f32 * close_lh + (1.0 - p) * 22.0,
            close_size,
            PAPER,
            p,
            -0.03,
        );
    }
    let foot_time = text_time + block_lines * 0.12 + 0.15;
    let foot_in = ease_phase(t, foot_time, 0.5);
    if foot_in > 0.0 {
        let lift = (1.0 - foot_in) * 10.0;
        draw_spaced(
            &mut canvas,
            &fonts.mono_medium,
            "gamehours.pages.dev",
            PAD,
            1872.0 + lift,
            26.0,
            1.4,
            HIGHLIGHT,
            foot_in,
            false,
        );
        draw_spaced(
            &mut canvas,
            &fonts.mono_medium,
            &format!("GAME HOURS · {year}"),
            W - PAD,
            1872.0 + lift,
            22.0,
            2.2,
            PAPER,
            foot_in,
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

    /// Pixels in the sign-off band that are darker than the paper (the ink
    /// band and its text), at the given scale.
    fn band_ink_pixels(pixmap: &Pixmap, scale: f32) -> usize {
        let top = (BAND_TOP * scale) as u32;
        let w = pixmap.width();
        pixmap
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(index, px)| {
                let y = (*index as u32) / w;
                y >= top && px[0] < 90 && px[1] < 100 && px[2] < 90
            })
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
            "the sentence, ledger and closing band finish the poster"
        );
    }

    #[test]
    fn closing_band_wipes_in_after_the_ledger_and_holds_the_sign_off() {
        let data = sample();
        // Before the band starts there is no ink band at the bottom.
        let early = render_frame(&data, 12.0, 0.25);
        assert!(
            band_ink_pixels(&early, 0.25) < 2_000,
            "band is not up while the sentence is still playing"
        );
        // At the end, the full ink band is up (312 px tall at 1080 wide).
        let end = render_frame(&data, WRAPPED_DURATION, 0.25);
        let ink = band_ink_pixels(&end, 0.25);
        let band_area = (W * (H - BAND_TOP) * 0.25 * 0.25) as usize;
        assert!(ink > band_area * 3 / 4, "closing band fills the bottom");
        // The final frame is the same as the finished frame at 20 s.
        let held = render_frame(&data, 20.0, 0.25);
        assert_eq!(end.data(), held.data());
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
        // An 80-character name with no spaces still stays inside the page.
        let word = format!(
            "{}…",
            "Supercalifragilistic"
                .repeat(8)
                .chars()
                .take(79)
                .collect::<String>()
        );
        let long_word = WrappedData {
            year: 2026,
            total_seconds: 38,
            top_game: Some((word, 30)),
            games_played: None,
            sessions: None,
            longest_streak: None,
            busiest: None,
        };
        let pixmap = render_frame(&long_word, WRAPPED_DURATION, 0.25);
        assert!(non_paper_pixels(&pixmap) > 1_000);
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

    #[test]
    fn sentence_and_closing_line_fit_the_page_for_the_sample() {
        let fonts = fonts();
        let data = sample();
        let tokens = sentence_tokens(&sentence_parts(&data));
        let (_, _, lines) = fit_sentence(&fonts.medium, &tokens, 1.0);
        assert!(lines.len() <= 4);
        let closing = closing_line(&data);
        assert_eq!(closing, "318 sessions. 23 games. 41 days in a row.");
        let (close_size, wrapped) = closing_layout(&fonts.bold, &closing);
        assert_eq!((close_size, wrapped.len()), (60.0, 2));
        assert_eq!(
            wrapped,
            vec!["318 sessions. 23 games.", "41 days in a row."]
        );
        // A short closing line stays on one line at the largest size.
        let (size, one) = closing_layout(&fonts.bold, "38s in 2026.");
        assert_eq!((size, one.len()), (60.0, 1));
        let word = "Supercalifragilistic".repeat(8);
        let broken = wrap_words(&fonts.medium, &word, 34.0, 200.0, TRACK_TEXT);
        assert!(broken.len() > 1);
        for line in &broken {
            assert!(text_width_tracked(&fonts.medium, line, 34.0, TRACK_TEXT) <= 200.5);
        }
        // Digits are fixed width, so a changing count has a stable advance.
        let px = 100.0;
        let cell = digit_cell(&fonts.bold, px);
        assert_eq!(number_width(&fonts.bold, "111", px, 0.0), cell * 3.0);
        assert_eq!(number_width(&fonts.bold, "000", px, 0.0), cell * 3.0);
    }

    #[test]
    fn ease_curves_land_on_exact_ends() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert_eq!(ease_in_out(0.0), 0.0);
        assert_eq!(ease_in_out(0.5), 0.5);
        assert_eq!(ease_in_out(1.0), 1.0);
        assert_eq!(inout_phase(5.0, 4.0, 1.0), 1.0);
        assert_eq!(ease_phase(5.0, 6.0, 1.0), 0.0);
    }
}
