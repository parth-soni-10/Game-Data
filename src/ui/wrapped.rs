//! The In-app yearly wrapped screen: a vertical 9:16 film drawn from the
//! user's own local sessions, played in the app, with a saved 1080 x 1920
//! MP4 clip and PNG poster. The film keeps its own paper look; the screen
//! around it follows the app's light and dark theme.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::egui::{
    self, Align, Color32, ColorImage, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2,
};

use super::widgets::goal_progress_bar;
use super::*;
use crate::wrapped::{
    file_base, scene_label, wrapped_text, WrappedData, WRAPPED_DURATION, WRAPPED_FPS, WRAPPED_YEAR,
};
use crate::wrapped_render::render_frame;

/// Preview texture scale: 540 x 960, twice the largest on-screen film width.
const PREVIEW_SCALE: f32 = 0.5;

pub(super) struct ExportJob {
    progress: Arc<AtomicU32>,
    outcome: Arc<Mutex<Option<Result<PathBuf, String>>>>,
}

#[derive(Default)]
pub(super) struct WrappedUi {
    data: Option<WrappedData>,
    data_ready: bool,
    data_revision: u64,
    data_version: u64,
    time: f32,
    pub(super) playing: bool,
    last_tick: Option<Instant>,
    texture: Option<TextureHandle>,
    texture_key: (u64, i32),
    pub(super) export: Option<ExportJob>,
    note: String,
    saved_path: Option<PathBuf>,
    auto_export: Option<&'static str>,
}

impl WrappedUi {
    fn refresh(&mut self, all: &[Session], revision: u64) {
        if self.data_ready && self.data_revision == revision {
            return;
        }
        let data = crate::wrapped::build_2026(all);
        self.data_ready = true;
        self.data_revision = revision;
        if data != self.data {
            self.data = data;
            self.data_version = self.data_version.wrapping_add(1);
            self.texture = None;
        }
    }

    pub(super) fn advance(&mut self) {
        if !self.playing {
            self.last_tick = None;
            return;
        }
        let now = Instant::now();
        let dt = self
            .last_tick
            .map(|last| now.duration_since(last).as_secs_f32())
            .unwrap_or(0.0)
            .min(0.25);
        self.last_tick = Some(now);
        self.time = (self.time + dt).min(WRAPPED_DURATION);
        if self.time >= WRAPPED_DURATION {
            self.playing = false;
            self.last_tick = None;
        }
    }

    pub(super) fn pause(&mut self) {
        self.playing = false;
        self.last_tick = None;
    }

    pub(super) fn toggle(&mut self) {
        if self.data.is_none() {
            return;
        }
        if self.playing {
            self.pause();
        } else {
            if self.time >= WRAPPED_DURATION - 0.05 {
                self.time = 0.0;
            }
            self.playing = true;
            self.last_tick = Some(Instant::now());
        }
    }

    pub(super) fn replay(&mut self) {
        if self.data.is_none() {
            return;
        }
        self.time = 0.0;
        self.playing = !crate::ui_theme::reduce_motion();
        self.last_tick = self.playing.then(Instant::now);
    }

    fn seek(&mut self, delta: f32) {
        if self.data.is_none() {
            return;
        }
        self.time = (self.time + delta).clamp(0.0, WRAPPED_DURATION);
        if self.time >= WRAPPED_DURATION {
            self.pause();
        } else if self.playing {
            self.last_tick = Some(Instant::now());
        }
    }

    fn seek_to(&mut self, time: f32) {
        if self.data.is_none() {
            return;
        }
        self.time = time.clamp(0.0, WRAPPED_DURATION);
        if self.time >= WRAPPED_DURATION {
            self.pause();
        } else if self.playing {
            self.last_tick = Some(Instant::now());
        }
    }

    fn show_poster(&mut self) {
        if self.data.is_none() {
            return;
        }
        self.pause();
        self.time = WRAPPED_DURATION;
    }

    pub(super) fn poll_export(&mut self) {
        let done = self
            .export
            .as_ref()
            .and_then(|job| job.outcome.lock().ok().and_then(|mut guard| guard.take()));
        if let Some(result) = done {
            self.export = None;
            match result {
                Ok(path) => {
                    self.note = format!("Saved the video clip to {}", path.display());
                    self.saved_path = Some(path);
                }
                Err(err) => {
                    self.note = format!("Could not save the video clip. {err}");
                }
            }
        }
    }
}

fn wrapped_dir() -> PathBuf {
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("GAMEHOURS_WRAPPED_DIR") {
        return PathBuf::from(dir);
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let videos = PathBuf::from(profile).join("Videos");
        if videos.is_dir() {
            return videos.join("GameHours");
        }
    }
    crate::config::AppPaths::default().root.join("wrapped")
}

impl GameHoursApp {
    /// Opens the wrapped screen, builds the film from real 2026 sessions and
    /// starts playback (or shows the poster under reduced motion).
    pub(super) fn wrapped_open(&mut self) {
        self.screen = Screen::Wrapped;
        self.rebuild();
        self.wrapped.refresh(&self.cache.all, self.cache.revision);
        self.wrapped.time = 0.0;
        self.wrapped.playing = !crate::ui_theme::reduce_motion() && self.wrapped.data.is_some();
        self.wrapped.last_tick = self.wrapped.playing.then(Instant::now);
        if crate::ui_theme::reduce_motion() && self.wrapped.data.is_some() {
            // Under reduced motion the screen opens on the finished poster.
            self.wrapped.time = WRAPPED_DURATION;
        }
        self.wrapped.note.clear();
        self.wrapped.texture = None;
        #[cfg(debug_assertions)]
        {
            if let Ok(value) = std::env::var("GAMEHOURS_WRAPPED_TIME") {
                if let Ok(seconds) = value.trim().parse::<f32>() {
                    self.wrapped.time = seconds.clamp(0.0, WRAPPED_DURATION);
                    self.wrapped.playing = false;
                    self.wrapped.last_tick = None;
                }
            }
            self.wrapped.auto_export = match std::env::var("GAMEHOURS_WRAPPED_EXPORT").as_deref() {
                Ok("still") => Some("still"),
                Ok("video") => Some("video"),
                _ => None,
            };
        }
    }

    /// Keyboard control while the wrapped screen is open and no text field
    /// owns the keyboard. Space stays with focused buttons so they still work.
    pub(super) fn wrapped_shortcuts(&mut self, ctx: &egui::Context) {
        if self.screen != Screen::Wrapped
            || self.dialog.is_some()
            || ctx.egui_wants_keyboard_input()
        {
            return;
        }
        let (space, replay, left, right, home, end) = ctx.input(|input| {
            (
                input.key_pressed(egui::Key::Space),
                input.key_pressed(egui::Key::R),
                input.key_pressed(egui::Key::ArrowLeft),
                input.key_pressed(egui::Key::ArrowRight),
                input.key_pressed(egui::Key::Home),
                input.key_pressed(egui::Key::End),
            )
        });
        let focused = ctx.memory(|memory| memory.focused().is_some());
        if space && !focused {
            self.wrapped.toggle();
        }
        if replay {
            self.wrapped.replay();
        }
        if left {
            self.wrapped.seek(-2.0);
        }
        if right {
            self.wrapped.seek(2.0);
        }
        if home {
            self.wrapped.seek_to(0.0);
        }
        if end {
            self.wrapped.show_poster();
        }
    }

    pub(super) fn wrapped_screen(&mut self, ui: &mut Ui) {
        self.wrapped.refresh(&self.cache.all, self.cache.revision);
        self.wrapped.poll_export();

        #[cfg(debug_assertions)]
        if let Some(kind) = self.wrapped.auto_export.take() {
            if self.wrapped.data.is_some() {
                match kind {
                    "still" => self.wrapped_save_still(),
                    "video" => self.wrapped_save_video(ui.ctx()),
                    _ => {}
                }
            }
        }

        egui::ScrollArea::vertical()
            .id_salt("wrapped-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let content_w = page_content_width(ui.ctx().content_rect().width());
                ui.set_width(content_w);
                self.page_header(
                    ui,
                    "WRAPPED",
                    "Your 2026, wrapped",
                    "Your year in play, from your real sessions on this PC.",
                );
                ui.add_space(GAP_LG);
                if self.wrapped.data.is_none() {
                    self.wrapped_empty(ui, content_w);
                    return;
                }
                let wide = content_w >= 720.0;
                if wide {
                    let height_room = ui.ctx().content_rect().height();
                    let film_h = (height_room - 150.0).clamp(420.0, 620.0);
                    let film_w = (film_h * 9.0 / 16.0).round();
                    let info_w = (content_w - film_w - GAP_LG).max(260.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP_LG;
                        ui.allocate_ui_with_layout(
                            Vec2::new(film_w, 0.0),
                            Layout::top_down(Align::Center),
                            |ui| {
                                ui.set_width(film_w);
                                self.wrapped_film(ui, film_w, film_h);
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(info_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(info_w);
                                self.wrapped_controls(ui, info_w);
                            },
                        );
                    });
                } else {
                    let film_h = film_height_for_width(content_w);
                    let film_w = (film_h * 9.0 / 16.0).round();
                    ui.vertical_centered(|ui| {
                        self.wrapped_film(ui, film_w, film_h);
                    });
                    ui.add_space(GAP_LG);
                    self.wrapped_controls(ui, content_w);
                }
                ui.add_space(GAP_XL);
            });
    }

    fn wrapped_empty(&mut self, ui: &mut Ui, width: f32) {
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            section_icon(ui, "play-circle", "No 2026 play time yet");
            ui.add_space(GAP_XS);
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "Your {WRAPPED_YEAR} wrapped is built only from sessions you really played between 1 January and 31 December {WRAPPED_YEAR} on this PC. Nothing is filled in."
                    ))
                    .font(FontId::proportional(11.5))
                    .color(text_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_XS);
            ui.label(
                RichText::new("Play a game or add a past session in 2026, then come back.")
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
        });
    }

    fn wrapped_film(&mut self, ui: &mut Ui, width: f32, height: f32) {
        let Some(data) = self.wrapped.data.clone() else {
            return;
        };
        let frame_index = (self.wrapped.time * WRAPPED_FPS as f32).round() as i32;
        let key = (self.wrapped.data_version, frame_index);
        if self.wrapped.texture.is_none() || self.wrapped.texture_key != key {
            let pixmap = render_frame(&data, self.wrapped.time, PREVIEW_SCALE);
            let image = ColorImage::from_rgba_premultiplied(
                [pixmap.width() as usize, pixmap.height() as usize],
                pixmap.data(),
            );
            match &mut self.wrapped.texture {
                Some(texture) => texture.set(image, TextureOptions::LINEAR),
                None => {
                    self.wrapped.texture = Some(ui.ctx().load_texture(
                        "wrapped-film",
                        image,
                        TextureOptions::LINEAR,
                    ));
                }
            }
            self.wrapped.texture_key = key;
        }

        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
        let transcript = wrapped_text(&data);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), &transcript)
        });
        if let Some(texture) = &self.wrapped.texture {
            ui.painter().image(
                texture.id(),
                rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        let painter = ui.painter_at(rect.expand(4.0));
        painter.rect_stroke(
            rect,
            14.0,
            Stroke::new(1.0_f32, with_alpha(line(), 220)),
            StrokeKind::Outside,
        );
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(4.0),
                16.0,
                Stroke::new(1.6_f32, accent()),
                StrokeKind::Outside,
            );
        }
        if response.clicked() || crate::ui_theme::activated(ui, &response) {
            self.wrapped.toggle();
            ui.ctx().request_repaint();
        }

        ui.add_space(GAP_SM);
        let total_seconds = WRAPPED_DURATION.max(1.0);
        let pct = (self.wrapped.time / total_seconds).clamp(0.0, 1.0);
        goal_progress_bar(ui, pct, false);
        ui.add_space(GAP_XS);
        let elapsed = self.wrapped.time.round() as i32;
        let total = WRAPPED_DURATION.round() as i32;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(scene_label(self.wrapped.time))
                    .font(mono(9.0))
                    .color(muted_color()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("0:{elapsed:02} / 0:{total:02}"))
                        .font(mono(9.0))
                        .color(faint_color()),
                );
            });
        });
    }

    fn wrapped_controls(&mut self, ui: &mut Ui, width: f32) {
        let Some(data) = self.wrapped.data.clone() else {
            return;
        };
        let recording = self.wrapped.export.is_some();
        let video_supported = crate::wrapped_video::video_supported();
        let ended = self.wrapped.time >= WRAPPED_DURATION - 0.05;
        let play_label = if self.wrapped.playing {
            "Pause"
        } else if ended && !crate::ui_theme::reduce_motion() {
            "Replay"
        } else {
            "Play"
        };

        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                if primary_button(ui, play_label).clicked() {
                    self.wrapped.toggle();
                    ui.ctx().request_repaint();
                }
                let video_response = ui
                    .add_enabled_ui(video_supported && !recording, |ui| {
                        secondary_button(ui, "Save video clip")
                    })
                    .inner;
                if video_response.clicked() {
                    self.wrapped_save_video(ui.ctx());
                }
                let still_response = ui
                    .add_enabled_ui(!recording, |ui| secondary_button(ui, "Save still PNG"))
                    .inner;
                if still_response.clicked() {
                    self.wrapped_save_still();
                }
                if let Some(path) = self.wrapped.saved_path.clone() {
                    if quiet_button(ui, "Open folder").clicked() {
                        let folder = path
                            .parent()
                            .map(|parent| parent.to_path_buf())
                            .unwrap_or_else(|| path.clone());
                        if let Err(err) = open::that(&folder) {
                            self.wrapped.note = format!("Could not open the folder: {err}");
                        }
                    }
                }
            });
            ui.add_space(GAP_XS);
            if let Some(job) = &self.wrapped.export {
                let pct = job.progress.load(Ordering::Relaxed) as f32 / 1000.0;
                ui.label(
                    RichText::new(format!(
                        "Recording your wrapped clip… {}%",
                        (pct * 100.0).round() as i32
                    ))
                    .font(FontId::proportional(10.5))
                    .color(text_color()),
                );
                ui.add_space(GAP_XS);
                goal_progress_bar(ui, pct, true);
            } else if !video_supported {
                ui.label(
                    RichText::new("Video export is only available on Windows in this app.")
                        .font(FontId::proportional(10.0))
                        .color(faint_color()),
                );
            }
            if !self.wrapped.note.is_empty() {
                let is_error = self.wrapped.note.starts_with("Could not");
                ui.add(
                    egui::Label::new(
                        RichText::new(&self.wrapped.note)
                            .font(FontId::proportional(10.5))
                            .color(if is_error { crate::ui_theme::bad() } else { text_color() }),
                    )
                    .wrap(),
                );
            }
            if crate::ui_theme::reduce_motion() {
                ui.label(
                    RichText::new(
                        "Reduced motion is on, so the poster frame is shown. Press Play to watch the film.",
                    )
                    .font(FontId::proportional(10.0))
                    .color(faint_color()),
                );
            }
            ui.label(
                RichText::new(
                    "Space play or pause · Left and Right seek · R replay · the clip saves as a 1080 × 1920 MP4.",
                )
                .font(FontId::proportional(10.0))
                .color(faint_color()),
            );
        });

        ui.add_space(GAP_MD);
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            section_icon(ui, "list-view", "The film, in words");
            ui.add_space(GAP_SM);
            for line in wrapped_text(&data).lines() {
                if line.is_empty() {
                    continue;
                }
                let url_line = line == "gamehours.pages.dev";
                ui.add(
                    egui::Label::new(
                        RichText::new(line)
                            .font(if url_line {
                                mono(9.5)
                            } else {
                                FontId::proportional(11.0)
                            })
                            .color(if url_line {
                                faint_color()
                            } else {
                                text_color()
                            }),
                    )
                    .wrap(),
                );
                ui.add_space(2.0);
            }
        });
    }

    fn wrapped_save_still(&mut self) {
        let Some(data) = self.wrapped.data.clone() else {
            return;
        };
        let path = wrapped_dir().join(format!("{}.png", file_base()));
        match crate::wrapped_render::save_png(&data, &path) {
            Ok(()) => {
                self.wrapped.note = format!("Saved the still to {}", path.display());
                self.wrapped.saved_path = Some(path);
            }
            Err(err) => {
                self.wrapped.note = format!("Could not save the still. {err}");
                self.wrapped.saved_path = None;
            }
        }
    }

    fn wrapped_save_video(&mut self, ctx: &egui::Context) {
        if self.wrapped.export.is_some() {
            return;
        }
        let Some(data) = self.wrapped.data.clone() else {
            return;
        };
        if !crate::wrapped_video::video_supported() {
            self.wrapped.note = "Could not save the video clip. Video export is only available on Windows in this app.".into();
            return;
        }
        let dir = wrapped_dir();
        if let Err(err) = std::fs::create_dir_all(&dir) {
            self.wrapped.note = format!("Could not create the folder: {err}");
            return;
        }
        let path = dir.join(format!("{}.mp4", file_base()));
        let progress = Arc::new(AtomicU32::new(0));
        let outcome: Arc<Mutex<Option<Result<PathBuf, String>>>> = Arc::new(Mutex::new(None));
        let worker_progress = progress.clone();
        let worker_outcome = outcome.clone();
        let worker_ctx = ctx.clone();
        let tick_ctx = ctx.clone();
        let spawn = std::thread::Builder::new()
            .name("wrapped-export".into())
            .spawn(move || {
                let result =
                    crate::wrapped_video::save_mp4(&data, &path, &worker_progress, &move || {
                        tick_ctx.request_repaint();
                    });
                if let Ok(mut guard) = worker_outcome.lock() {
                    *guard = Some(result.map(|()| path));
                }
                worker_ctx.request_repaint();
            });
        if let Err(err) = spawn {
            self.wrapped.note = format!("Could not start the video clip export: {err}");
            return;
        }
        self.wrapped.export = Some(ExportJob { progress, outcome });
        self.wrapped.note = "Recording your wrapped clip at 1080 × 1920. Keep the app open.".into();
        self.wrapped.saved_path = None;
        ctx.request_repaint();
    }
}

/// Film height for the stacked (narrow) layout: 9:16, capped so the player
/// and its controls both fit in a small window.
fn film_height_for_width(width: f32) -> f32 {
    (width * 16.0 / 9.0).clamp(320.0, 520.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_film_keeps_nine_by_sixteen_and_stays_bounded() {
        assert_eq!(film_height_for_width(270.0), 480.0);
        assert_eq!(film_height_for_width(200.0), 355.55554);
        assert_eq!(film_height_for_width(600.0), 520.0);
        assert!(film_height_for_width(120.0) >= 320.0);
    }
}
