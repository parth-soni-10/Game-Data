//! The In-app yearly wrapped screen: a 10-slide story drawn from the user's
//! own local sessions, played in the app, with a 1080 x 1350 PNG share card.
//! The 32-second film stays one click away in the same screen ("Watch the
//! 32-second film") with its saved 1080 x 1920 MP4 clip and PNG poster. Both
//! keep their own paper look; the screen around them follows the app's light
//! and dark theme.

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
use crate::wrapped_story::{build_story_2026, SlideKind, StoryPlayback, WrappedStory};
use crate::wrapped_story_render::render_slide;

/// Preview texture scale: 540 x 960, twice the largest on-screen film width.
const PREVIEW_SCALE: f32 = 0.5;

/// How long a press on the story must last before it counts as "hold to
/// pause" instead of a tap to move on.
const HOLD_SECONDS: f32 = 0.35;

pub(super) struct ExportJob {
    progress: Arc<AtomicU32>,
    outcome: Arc<Mutex<Option<Result<PathBuf, String>>>>,
}

/// Which wrapped player is on the stage. The story is the default; the film
/// keeps the existing 32-second clip and poster export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum WrappedMode {
    #[default]
    Story,
    Film,
}

#[derive(Default)]
pub(super) struct WrappedUi {
    data: Option<WrappedData>,
    story: Option<WrappedStory>,
    data_ready: bool,
    data_revision: u64,
    data_version: u64,
    mode: WrappedMode,
    /// Story playback: current slide, local time, autoplay.
    playback: StoryPlayback,
    story_last_tick: Option<Instant>,
    story_texture: Option<TextureHandle>,
    story_texture_key: (u64, usize, usize, i32),
    hold_since: Option<Instant>,
    hold_consumed: bool,
    hold_paused: bool,
    /// Film playback and export (existing 32-second film).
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
        let story = build_story_2026(all);
        self.data_ready = true;
        self.data_revision = revision;
        if data != self.data || story != self.story {
            self.data = data;
            self.story = story;
            self.data_version = self.data_version.wrapping_add(1);
            self.texture = None;
            self.story_texture = None;
        }
    }

    fn slides(&self) -> Option<Vec<SlideKind>> {
        self.story.as_ref().map(|story| story.slides())
    }

    /// Autoplay clock. In story mode a finished slide moves to the next one
    /// and the last slide holds; a held press freezes the clock.
    pub(super) fn advance(&mut self) {
        match self.mode {
            WrappedMode::Story => {
                let Some(slides) = self.slides() else {
                    self.playing = false;
                    return;
                };
                self.playback.clamp(&slides);
                if !self.playback.playing {
                    self.playing = false;
                    self.story_last_tick = None;
                    return;
                }
                let now = Instant::now();
                if self.hold_paused {
                    self.story_last_tick = Some(now);
                    self.playing = true;
                    return;
                }
                let dt = self
                    .story_last_tick
                    .map(|last| now.duration_since(last).as_secs_f32())
                    .unwrap_or(0.0)
                    .min(0.25);
                self.story_last_tick = Some(now);
                self.playback.advance(&slides, dt);
                if !self.playback.playing {
                    self.story_last_tick = None;
                }
                self.playing = self.playback.playing;
            }
            WrappedMode::Film => {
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
        }
    }

    pub(super) fn pause(&mut self) {
        self.playback.playing = false;
        self.story_last_tick = None;
        self.hold_since = None;
        self.hold_consumed = false;
        self.hold_paused = false;
        self.playing = false;
        self.last_tick = None;
    }

    pub(super) fn toggle(&mut self) {
        match self.mode {
            WrappedMode::Story => {
                let Some(slides) = self.slides() else {
                    return;
                };
                if self.story.is_none() {
                    return;
                }
                self.playback.clamp(&slides);
                self.playback.toggle(&slides);
                self.story_last_tick = self.playback.playing.then(Instant::now);
                self.playing = self.playback.playing;
            }
            WrappedMode::Film => {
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
        }
    }

    pub(super) fn replay(&mut self) {
        match self.mode {
            WrappedMode::Story => {
                if self.story.is_none() {
                    return;
                }
                self.playback.restart(!crate::ui_theme::reduce_motion());
                self.story_last_tick = self.playback.playing.then(Instant::now);
                self.playing = self.playback.playing;
            }
            WrappedMode::Film => {
                if self.data.is_none() {
                    return;
                }
                self.time = 0.0;
                self.playing = !crate::ui_theme::reduce_motion();
                self.last_tick = self.playing.then(Instant::now);
            }
        }
    }

    /// Tap, Right arrow or keyboard activation: move to the next slide.
    pub(super) fn story_next(&mut self) {
        let Some(slides) = self.slides() else {
            return;
        };
        if self.story.is_none() {
            return;
        }
        let autoplay = !crate::ui_theme::reduce_motion();
        self.playback.next(&slides, autoplay);
        self.story_last_tick = self.playback.playing.then(Instant::now);
        self.holding_reset();
        self.playing = self.playback.playing;
    }

    pub(super) fn story_prev(&mut self) {
        let Some(slides) = self.slides() else {
            return;
        };
        self.playback.prev(&slides);
        if self.playback.playing {
            self.story_last_tick = Some(Instant::now());
        }
        self.playing = self.playback.playing;
    }

    /// Home: back to the cover, keeping the play or pause state.
    pub(super) fn story_home(&mut self) {
        let Some(slides) = self.slides() else {
            return;
        };
        self.playback.slide = 0;
        self.playback.time = 0.0;
        self.playback.clamp(&slides);
        self.story_last_tick = self.playback.playing.then(Instant::now);
        self.playing = self.playback.playing;
    }

    /// End: jump to the share card and hold it.
    pub(super) fn story_end(&mut self) {
        let Some(slides) = self.slides() else {
            return;
        };
        self.playback.show_end(&slides);
        self.playing = false;
        self.story_last_tick = None;
    }

    fn holding_reset(&mut self) {
        self.hold_since = None;
        self.hold_consumed = false;
        self.hold_paused = false;
    }

    fn switch_to_film(&mut self) {
        self.mode = WrappedMode::Film;
        self.playback.playing = false;
        self.story_last_tick = None;
        self.holding_reset();
        self.time = 0.0;
        self.playing = self.data.is_some() && !crate::ui_theme::reduce_motion();
        self.last_tick = self.playing.then(Instant::now);
        self.note.clear();
    }

    fn switch_to_story(&mut self) {
        self.mode = WrappedMode::Story;
        self.playback.playing = false;
        self.story_last_tick = None;
        self.holding_reset();
        self.playing = false;
        self.last_tick = None;
        self.note.clear();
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
    /// Opens the wrapped screen, builds the story and film from real 2026
    /// sessions and starts the story autoplay (or holds the first slide under
    /// reduced motion).
    pub(super) fn wrapped_open(&mut self) {
        self.screen = Screen::Wrapped;
        self.rebuild();
        self.wrapped.refresh(&self.cache.all, self.cache.revision);
        let autoplay = !crate::ui_theme::reduce_motion();
        let has_story = self.wrapped.story.is_some();
        let has_film = self.wrapped.data.is_some();
        self.wrapped.mode = WrappedMode::Story;
        self.wrapped.playback = StoryPlayback::new(autoplay && has_story);
        self.wrapped.story_last_tick = (autoplay && has_story).then(Instant::now);
        self.wrapped.holding_reset();
        self.wrapped.time = 0.0;
        self.wrapped.playing = autoplay && has_story;
        self.wrapped.last_tick = self.wrapped.playing.then(Instant::now);
        self.wrapped.note.clear();
        self.wrapped.texture = None;
        self.wrapped.story_texture = None;
        self.wrapped.export = None;
        self.wrapped.saved_path = None;
        self.wrapped.auto_export = None;
        let mut film_playing = autoplay && has_film;
        #[cfg(debug_assertions)]
        {
            let export = std::env::var("GAMEHOURS_WRAPPED_EXPORT").ok();
            let want_film = std::env::var("GAMEHOURS_WRAPPED_MODE")
                .map(|value| value.trim().eq_ignore_ascii_case("film"))
                .unwrap_or(false)
                || matches!(export.as_deref(), Some("still") | Some("video"));
            self.wrapped.auto_export = match export.as_deref() {
                Some("still") => Some("still"),
                Some("video") => Some("video"),
                Some("share") => Some("share"),
                Some("storyboard") => Some("storyboard"),
                _ => None,
            };
            if want_film {
                self.wrapped.mode = WrappedMode::Film;
            }
            if let Ok(value) = std::env::var("GAMEHOURS_WRAPPED_TIME") {
                if let Ok(seconds) = value.trim().parse::<f32>() {
                    self.wrapped.mode = WrappedMode::Film;
                    self.wrapped.time = seconds.clamp(0.0, WRAPPED_DURATION);
                    film_playing = false;
                }
            }
            if self.wrapped.mode == WrappedMode::Story {
                if let Ok(value) = std::env::var("GAMEHOURS_WRAPPED_SLIDE") {
                    if let Ok(index) = value.trim().parse::<usize>() {
                        let slides = self.wrapped.slides().unwrap_or_default();
                        if !slides.is_empty() {
                            let slide = index.min(slides.len() - 1);
                            self.wrapped.playback.slide = slide;
                            self.wrapped.playback.time = slides[slide].duration();
                            self.wrapped.playback.playing = false;
                            if let Ok(value) = std::env::var("GAMEHOURS_WRAPPED_AT") {
                                if let Ok(seconds) = value.trim().parse::<f32>() {
                                    self.wrapped.playback.time =
                                        seconds.clamp(0.0, slides[slide].duration());
                                }
                            }
                            self.wrapped.story_last_tick = None;
                        }
                    }
                }
            }
        }
        match self.wrapped.mode {
            WrappedMode::Story => {
                self.wrapped.playing = self.wrapped.playback.playing;
                self.wrapped.last_tick = None;
            }
            WrappedMode::Film => {
                self.wrapped.playback.playing = false;
                self.wrapped.story_last_tick = None;
                self.wrapped.playing = film_playing;
                self.wrapped.last_tick = film_playing.then(Instant::now);
            }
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
        match self.wrapped.mode {
            WrappedMode::Story => {
                if left {
                    self.wrapped.story_prev();
                }
                if right {
                    self.wrapped.story_next();
                }
                if home {
                    self.wrapped.story_home();
                }
                if end {
                    self.wrapped.story_end();
                }
            }
            WrappedMode::Film => {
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
        }
    }

    pub(super) fn wrapped_screen(&mut self, ui: &mut Ui) {
        self.wrapped.refresh(&self.cache.all, self.cache.revision);
        self.wrapped.poll_export();

        #[cfg(debug_assertions)]
        if let Some(kind) = self.wrapped.auto_export.take() {
            match kind {
                "share" => {
                    if self.wrapped.story.is_some() {
                        self.wrapped_save_share();
                    }
                }
                "storyboard" => {
                    if self.wrapped.story.is_some() {
                        self.wrapped_dump_storyboard();
                    }
                }
                "still" if self.wrapped.data.is_some() => self.wrapped_save_still(),
                "video" if self.wrapped.data.is_some() => self.wrapped_save_video(ui.ctx()),
                _ => {}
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
                if self.wrapped.story.is_none() && self.wrapped.data.is_none() {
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
                                match self.wrapped.mode {
                                    WrappedMode::Story => {
                                        self.wrapped_story_stage(ui, film_w, film_h)
                                    }
                                    WrappedMode::Film => self.wrapped_film(ui, film_w, film_h),
                                }
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(info_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(info_w);
                                match self.wrapped.mode {
                                    WrappedMode::Story => self.wrapped_story_controls(ui, info_w),
                                    WrappedMode::Film => self.wrapped_film_controls(ui, info_w),
                                }
                            },
                        );
                    });
                } else {
                    let film_h = film_height_for_width(content_w);
                    let film_w = (film_h * 9.0 / 16.0).round();
                    ui.vertical_centered(|ui| match self.wrapped.mode {
                        WrappedMode::Story => self.wrapped_story_stage(ui, film_w, film_h),
                        WrappedMode::Film => self.wrapped_film(ui, film_w, film_h),
                    });
                    ui.add_space(GAP_LG);
                    match self.wrapped.mode {
                        WrappedMode::Story => self.wrapped_story_controls(ui, content_w),
                        WrappedMode::Film => self.wrapped_film_controls(ui, content_w),
                    }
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

    /// The story stage: the current slide drawn on paper, with tap to move on
    /// and press-and-hold to pause.
    fn wrapped_story_stage(&mut self, ui: &mut Ui, width: f32, height: f32) {
        let Some(story) = self.wrapped.story.clone() else {
            return;
        };
        let slides = story.slides();
        if slides.is_empty() {
            return;
        }
        self.wrapped.playback.clamp(&slides);
        let reduced = crate::ui_theme::reduce_motion();
        let index = self.wrapped.playback.slide.min(slides.len() - 1);
        let duration = slides[index].duration();
        let local = if reduced {
            duration
        } else {
            self.wrapped.playback.time.clamp(0.0, duration)
        };
        let progress = if reduced {
            1.0
        } else {
            (self.wrapped.playback.time / duration).clamp(0.0, 1.0)
        };
        let frame_index = (local * WRAPPED_FPS as f32).round() as i32;
        let key = (self.wrapped.data_version, slides.len(), index, frame_index);
        if self.wrapped.story_texture.is_none() || self.wrapped.story_texture_key != key {
            let pixmap = render_slide(&story, &slides, index, local, progress, PREVIEW_SCALE);
            let image = ColorImage::from_rgba_premultiplied(
                [pixmap.width() as usize, pixmap.height() as usize],
                pixmap.data(),
            );
            match &mut self.wrapped.story_texture {
                Some(texture) => texture.set(image, TextureOptions::LINEAR),
                None => {
                    self.wrapped.story_texture = Some(ui.ctx().load_texture(
                        "wrapped-story",
                        image,
                        TextureOptions::LINEAR,
                    ));
                }
            }
            self.wrapped.story_texture_key = key;
        }

        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
        let transcript = story.story_text();
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), &transcript)
        });
        if let Some(texture) = &self.wrapped.story_texture {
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

        // Tap to move on, hold to pause. A press becomes a hold after
        // HOLD_SECONDS; a shorter press is a tap on release.
        let now = Instant::now();
        let down = response.is_pointer_button_down_on();
        if down {
            if self.wrapped.hold_since.is_none() {
                self.wrapped.hold_since = Some(now);
                self.wrapped.hold_consumed = false;
            }
            if !self.wrapped.hold_consumed {
                if let Some(since) = self.wrapped.hold_since {
                    if now.duration_since(since).as_secs_f32() >= HOLD_SECONDS {
                        self.wrapped.hold_consumed = true;
                        self.wrapped.hold_paused = true;
                    }
                }
            }
        } else if self.wrapped.hold_since.is_some() {
            let held = self.wrapped.hold_consumed;
            self.wrapped.hold_since = None;
            self.wrapped.hold_consumed = false;
            self.wrapped.hold_paused = false;
            if held {
                // Release after holding: the story keeps going, same slide.
                if self.wrapped.playback.playing {
                    self.wrapped.story_last_tick = Some(now);
                }
            } else if response.clicked() {
                self.wrapped.story_next();
            }
        }
        if crate::ui_theme::activated(ui, &response) {
            self.wrapped.story_next();
            ui.ctx().request_repaint();
        }
        if self.wrapped.hold_paused {
            let chip = Rect::from_center_size(
                egui::pos2(rect.center().x, rect.top() + 62.0),
                Vec2::new(164.0, 30.0),
            );
            painter.rect_filled(chip, 15.0, Color32::from_rgb(0x1c, 0x22, 0x15));
            painter.text(
                chip.center(),
                egui::Align2::CENTER_CENTER,
                "PAUSED — HOLD",
                FontId::new(10.5, egui::FontFamily::Monospace),
                Color32::from_rgb(0xf4, 0xf1, 0xe8),
            );
        }

        ui.add_space(GAP_SM);
        let pct = self.wrapped.playback.progress(&slides);
        goal_progress_bar(ui, pct, false);
        ui.add_space(GAP_XS);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(slides[index].label())
                    .font(mono(9.0))
                    .color(muted_color()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{:02} / {:02}", index + 1, slides.len()))
                        .font(mono(9.0))
                        .color(faint_color()),
                );
            });
        });
    }

    /// Story controls: play or pause, Save image (1080 x 1350 PNG share card)
    /// and the link to the 32-second film. The words follow below.
    fn wrapped_story_controls(&mut self, ui: &mut Ui, width: f32) {
        let Some(story) = self.wrapped.story.clone() else {
            return;
        };
        let slides = story.slides();
        let reduced = crate::ui_theme::reduce_motion();
        let ended = self.wrapped.playback.ended(&slides);
        let play_label = if self.wrapped.playback.playing {
            "Pause"
        } else if ended && !reduced {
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
                if secondary_button(ui, "Save image").clicked() {
                    self.wrapped_save_share();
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
                if quiet_button(ui, "Watch the 32-second film").clicked() {
                    self.wrapped.switch_to_film();
                    ui.ctx().request_repaint();
                }
            });
            ui.add_space(GAP_XS);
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
            if reduced {
                ui.label(
                    RichText::new(
                        "Reduced motion is on, so each slide stays still. Tap the story or press Play to move through it.",
                    )
                    .font(FontId::proportional(10.0))
                    .color(faint_color()),
                );
            }
            ui.label(
                RichText::new(
                    "Tap the story to move on · hold to pause · Space play or pause · Left and Right change slide · R replay · the share card saves as a 1080 × 1350 PNG.",
                )
                .font(FontId::proportional(10.0))
                .color(faint_color()),
            );
        });

        ui.add_space(GAP_MD);
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            section_icon(ui, "list-view", "The story, in words");
            ui.add_space(GAP_SM);
            for line in story.story_text().lines() {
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

    /// Save the 1080 x 1350 share card PNG to the wrapped folder.
    fn wrapped_save_share(&mut self) {
        let Some(story) = self.wrapped.story.clone() else {
            return;
        };
        let path = wrapped_dir().join(format!("{}-share.png", file_base()));
        match crate::wrapped_story_render::save_share_card(&story, &path) {
            Ok(()) => {
                self.wrapped.note = format!("Saved the share card to {}", path.display());
                self.wrapped.saved_path = Some(path);
            }
            Err(err) => {
                self.wrapped.note = format!("Could not save the share card. {err}");
                self.wrapped.saved_path = None;
            }
        }
    }

    /// Debug-only: write every supported slide at its finished frame plus the
    /// real 1080 x 1350 share card, for visual review.
    #[cfg(debug_assertions)]
    fn wrapped_dump_storyboard(&mut self) {
        let Some(story) = self.wrapped.story.clone() else {
            return;
        };
        let slides = story.slides();
        let dir = wrapped_dir().join("storyboard");
        if std::fs::create_dir_all(&dir).is_err() {
            self.wrapped.note = "Could not create the storyboard folder.".into();
            return;
        }
        for (index, kind) in slides.iter().enumerate() {
            let pixmap = render_slide(&story, &slides, index, kind.duration(), 1.0, 0.5);
            let mut rgba = pixmap.data().to_vec();
            rgba.as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|pixel| pixel[3] = 255);
            let name = kind.label().to_lowercase().replace(' ', "-");
            let _ = image::save_buffer(
                dir.join(format!("slide-{:02}-{name}.png", index + 1)),
                &rgba,
                pixmap.width(),
                pixmap.height(),
                image::ColorType::Rgba8,
            );
        }
        let _ = crate::wrapped_story_render::save_share_card(
            &story,
            &dir.join("share-card-1080x1350.png"),
        );
        self.wrapped.note = format!("Storyboard written to {}", dir.display());
    }

    // ---------- the 32-second film (kept from 2.24.0) ----------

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

    fn wrapped_film_controls(&mut self, ui: &mut Ui, width: f32) {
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
                if quiet_button(ui, "Back to the story").clicked() {
                    self.wrapped.switch_to_story();
                    ui.ctx().request_repaint();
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

    #[test]
    fn the_story_is_the_default_mode_and_the_film_is_kept_apart() {
        assert_eq!(WrappedMode::default(), WrappedMode::Story);
        assert_ne!(WrappedMode::Story, WrappedMode::Film);
    }
}
