//! Window size and position saved between runs.
//!
//! The desktop window writes its last inner size and outer position to
//! `window.json` under the data folder. On the next launch the saved values
//! are clamped to a visible monitor before they are used. A missing, corrupt
//! or impossible value falls back to the default 1320x900 size, centered by
//! the window manager.

use std::fs;
use std::path::Path;

use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};

pub const DEFAULT_SIZE: Vec2 = Vec2::new(1320.0, 900.0);
pub const MIN_SIZE: Vec2 = Vec2::new(640.0, 600.0);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: DEFAULT_SIZE.x,
            height: DEFAULT_SIZE.y,
            x: None,
            y: None,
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
    /// the minimum is raised to the minimum; a position needs both numbers
    /// and they must be finite, otherwise the window manager places the
    /// window as on a first run.
    pub fn sanitized(self) -> Option<Self> {
        if !self.width.is_finite()
            || !self.height.is_finite()
            || self.width <= 0.0
            || self.height <= 0.0
        {
            return None;
        }
        let width = self.width.max(MIN_SIZE.x);
        let height = self.height.max(MIN_SIZE.y);
        let (x, y) = match (self.x, self.y) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() => (Some(x), Some(y)),
            _ => (None, None),
        };
        Some(Self {
            width,
            height,
            x,
            y,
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
            }
            .sanitized(),
            None
        );
        let small = WindowState {
            width: 200.0,
            height: 100.0,
            x: Some(10.0),
            y: Some(20.0),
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
        }
        .sanitized()
        .expect("size is fine");
        assert_eq!(half_pos.position(), None, "a single coordinate is ignored");
        let bad_pos = WindowState {
            width: 900.0,
            height: 700.0,
            x: Some(f32::INFINITY),
            y: Some(0.0),
        }
        .sanitized()
        .expect("size is fine");
        assert_eq!(bad_pos.position(), None);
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
    fn saved_state_round_trips() {
        let dir = std::env::temp_dir().join(format!("gh-window-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("window.json");
        let state = WindowState {
            width: 1100.0,
            height: 720.0,
            x: Some(120.0),
            y: Some(80.0),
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
            },
            &[],
        );
        assert_eq!(unknown.position(), None);
        assert_eq!(unknown.width, 1000.0);
    }
}
