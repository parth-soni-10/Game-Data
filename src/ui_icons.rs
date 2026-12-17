//! Native painter for the free Hugeicons Stroke Rounded set (MIT).
//!
//! `ui_icons_data.rs` embeds the original 24×24 SVG paths. This module turns
//! them into egui shapes once per icon and paints them at the requested size
//! with the same 1.5 stroke and round feel as the web sprites.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Ui};

#[path = "ui_icons_data.rs"]
mod data;

const GRID: f32 = 24.0;

#[derive(Default)]
struct Icon {
    paths: Vec<Vec<Pos2>>,
    circles: Vec<(f32, f32, f32)>,
}

enum Token {
    Command(char),
    Number(f32),
}

fn attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("{key}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')?;
    Some(&tag[start..start + end])
}

fn tokenize(data: &str) -> Vec<Token> {
    let chars: Vec<char> = data.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphabetic() {
            tokens.push(Token::Command(c));
            i += 1;
        } else if c.is_ascii_digit() || c == '-' || c == '+' || c == '.' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            if let Ok(value) = text.parse::<f32>() {
                tokens.push(Token::Number(value));
            }
        } else {
            i += 1;
        }
    }
    tokens
}

fn cubic(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, steps: usize) -> Vec<Pos2> {
    let mut points = Vec::with_capacity(steps);
    for step in 1..=steps {
        let t = step as f32 / steps as f32;
        let u = 1.0 - t;
        let x =
            u * u * u * p0.x + 3.0 * u * u * t * p1.x + 3.0 * u * t * t * p2.x + t * t * t * p3.x;
        let y =
            u * u * u * p0.y + 3.0 * u * u * t * p1.y + 3.0 * u * t * t * p2.y + t * t * t * p3.y;
        points.push(egui::pos2(x, y));
    }
    points
}

fn parse_path(data: &str, paths: &mut Vec<Vec<Pos2>>) {
    let tokens = tokenize(data);
    let mut index = 0usize;
    let mut command: Option<char> = None;
    let mut current = (0.0_f32, 0.0_f32);
    let mut start = current;
    let mut poly: Vec<Pos2> = Vec::new();

    let take = |index: &mut usize| -> Option<f32> {
        if let Some(Token::Number(value)) = tokens.get(*index) {
            *index += 1;
            Some(*value)
        } else {
            None
        }
    };

    while index < tokens.len() {
        if let Token::Command(next) = tokens[index] {
            command = Some(next);
            index += 1;
            if next == 'Z' || next == 'z' {
                if poly.len() > 1 {
                    paths.push(std::mem::take(&mut poly));
                } else {
                    poly.clear();
                }
                current = start;
                continue;
            }
        }
        let Some(cmd) = command else {
            index += 1;
            continue;
        };
        if poly.is_empty() {
            poly.push(egui::pos2(current.0, current.1));
        }
        match cmd {
            'M' | 'm' => {
                let Some(x) = take(&mut index) else { break };
                let Some(y) = take(&mut index) else { break };
                if poly.len() > 1 {
                    paths.push(std::mem::take(&mut poly));
                } else {
                    poly.clear();
                }
                let (nx, ny) = if cmd == 'm' {
                    (current.0 + x, current.1 + y)
                } else {
                    (x, y)
                };
                current = (nx, ny);
                start = current;
                poly.push(egui::pos2(nx, ny));
            }
            'L' | 'l' => {
                let Some(x) = take(&mut index) else { break };
                let Some(y) = take(&mut index) else { break };
                let (nx, ny) = if cmd == 'l' {
                    (current.0 + x, current.1 + y)
                } else {
                    (x, y)
                };
                current = (nx, ny);
                poly.push(egui::pos2(nx, ny));
            }
            'H' | 'h' => {
                let Some(x) = take(&mut index) else { break };
                current.0 = if cmd == 'h' { current.0 + x } else { x };
                poly.push(egui::pos2(current.0, current.1));
            }
            'V' | 'v' => {
                let Some(y) = take(&mut index) else { break };
                current.1 = if cmd == 'v' { current.1 + y } else { y };
                poly.push(egui::pos2(current.0, current.1));
            }
            'C' | 'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x3), Some(y3)) = (
                    take(&mut index),
                    take(&mut index),
                    take(&mut index),
                    take(&mut index),
                    take(&mut index),
                    take(&mut index),
                ) else {
                    break;
                };
                let relative = cmd == 'c';
                let p1 = if relative {
                    egui::pos2(current.0 + x1, current.1 + y1)
                } else {
                    egui::pos2(x1, y1)
                };
                let p2 = if relative {
                    egui::pos2(current.0 + x2, current.1 + y2)
                } else {
                    egui::pos2(x2, y2)
                };
                let p3 = if relative {
                    egui::pos2(current.0 + x3, current.1 + y3)
                } else {
                    egui::pos2(x3, y3)
                };
                let p0 = egui::pos2(current.0, current.1);
                poly.extend(cubic(p0, p1, p2, p3, 10));
                current = (p3.x, p3.y);
            }
            _ => {
                // A command we do not know: skip its numbers so parsing can resume.
                while matches!(tokens.get(index), Some(Token::Number(_))) {
                    index += 1;
                }
            }
        }
    }
    if poly.len() > 1 {
        paths.push(poly);
    }
}

fn parse(markup: &str) -> Icon {
    let mut icon = Icon::default();
    let mut rest = markup;
    while let Some(open) = rest.find('<') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('>') else { break };
        let tag = &after[..close];
        rest = &after[close + 1..];
        if tag.starts_with("path") {
            if let Some(d) = attr(tag, "d") {
                parse_path(d, &mut icon.paths);
            }
        } else if tag.starts_with("circle") {
            let num = |key: &str| attr(tag, key).and_then(|value| value.parse::<f32>().ok());
            if let (Some(cx), Some(cy), Some(r)) = (num("cx"), num("cy"), num("r")) {
                icon.circles.push((cx, cy, r));
            }
        } else if tag.starts_with("ellipse") {
            let num = |key: &str| attr(tag, key).and_then(|value| value.parse::<f32>().ok());
            if let (Some(cx), Some(cy), Some(rx), Some(ry)) =
                (num("cx"), num("cy"), num("rx"), num("ry"))
            {
                let mut points = Vec::with_capacity(25);
                for step in 0..=24 {
                    let angle = step as f32 / 24.0 * std::f32::consts::TAU;
                    points.push(egui::pos2(cx + rx * angle.cos(), cy + ry * angle.sin()));
                }
                icon.paths.push(points);
            }
        }
    }
    icon
}

fn load(name: &str) -> Option<Arc<Icon>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Icon>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(icon) = cache
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(name)
    {
        return Some(icon.clone());
    }
    let markup = data::markup(name)?;
    let icon = Arc::new(parse(markup));
    cache
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(name.to_string(), icon.clone());
    Some(icon)
}

/// Paint a Hugeicons glyph inside `rect`. The 24 px grid is scaled to the
/// rect, so a 16 px icon keeps its 1.5 px stroke weight in proportion.
pub(crate) fn paint_icon(ui: &Ui, rect: Rect, name: &str, color: Color32) {
    if !ui.is_rect_visible(rect) || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let Some(icon) = load(name) else {
        return;
    };
    let scale = rect.width().min(rect.height()) / GRID;
    let origin = rect.center() - egui::vec2(GRID * 0.5 * scale, GRID * 0.5 * scale);
    let map = |point: Pos2| origin + egui::vec2(point.x * scale, point.y * scale);
    let stroke = Stroke::new((1.5 * scale).clamp(1.0, 2.4), color);
    let painter = ui.painter();
    for path in &icon.paths {
        let points: Vec<Pos2> = path.iter().map(|point| map(*point)).collect();
        if points.len() >= 2 {
            painter.add(egui::Shape::line(points, stroke));
        }
    }
    for &(cx, cy, r) in &icon.circles {
        painter.circle_stroke(map(egui::pos2(cx, cy)), r * scale, stroke);
    }
}

/// Allocate a square for an icon and paint it.
pub(crate) fn icon(ui: &mut Ui, name: &str, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    paint_icon(ui, rect, name, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines_curves_and_circles() {
        let icon = parse(
            r#"<path d="M2 12H22M12 2V22"/><path d="M4 4C5 4 6 5 7 6Z"/><circle cx="12" cy="12" r="10"/><ellipse cx="12" cy="12" rx="4" ry="2"/>"#,
        );
        assert!(icon.paths.len() >= 3);
        assert_eq!(icon.circles.len(), 1);
        assert_eq!(icon.circles[0], (12.0, 12.0, 10.0));
        assert!(icon.paths.iter().any(|path| path.len() > 10));
    }

    #[test]
    fn every_vendored_icon_has_shapes() {
        for name in data::NAMES {
            let markup = data::markup(name).expect("markup for every icon");
            let icon = parse(markup);
            assert!(
                !icon.paths.is_empty() || !icon.circles.is_empty(),
                "{name} produced no shapes"
            );
        }
    }

    #[test]
    fn unknown_icon_is_ignored() {
        assert!(load("not-a-real-icon").is_none());
    }
}
