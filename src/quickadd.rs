//! Tray quick-add window: save a past or current manual session without
//! opening the dashboard. It lives in its own small viewport.

use std::sync::Arc;

use chrono::{DateTime, NaiveDateTime, Utc};
use eframe::egui::{self, FontId, Frame, Margin, RichText};

use crate::shared::Shared;
use crate::timeutil::{local_naive, local_to_utc, utcnow};
use crate::ui_theme::*;

pub const QUICK_ADD_TITLE: &str = "Add a session — Game Hours";

/// State of the small tray quick-add window. It closes after one save or a
/// cancel, so every tray click starts with clean fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickAddState {
    pub game: String,
    /// True starts a manual session that keeps running now. False saves a
    /// finished past or current session from the two local-time fields.
    pub current: bool,
    /// Local start time, `YYYY-MM-DD HH:MM`.
    pub start: String,
    /// Local end time, `YYYY-MM-DD HH:MM`.
    pub end: String,
    pub error: String,
    pub close_requested: bool,
}

pub fn format_local_input(naive: NaiveDateTime) -> String {
    naive.format("%Y-%m-%d %H:%M").to_string()
}

/// Parse a local time typed as `YYYY-MM-DD HH:MM` (seconds optional) into UTC.
pub fn parse_local_input(text: &str) -> Option<DateTime<Utc>> {
    let text = text.trim();
    for format in ["%Y-%m-%d %H:%M", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(text, format) {
            return local_to_utc(naive);
        }
    }
    None
}

impl QuickAddState {
    /// Empty game, end at now, start one hour ago.
    pub fn new(now: DateTime<Utc>) -> Self {
        let local = local_naive(now);
        Self {
            game: String::new(),
            current: false,
            start: format_local_input(local - chrono::Duration::hours(1)),
            end: format_local_input(local),
            error: String::new(),
            close_requested: false,
        }
    }
}

/// Save the form. Returns true when the session was saved or started.
pub fn submit(state: &mut QuickAddState, shared: &Shared, now: DateTime<Utc>) -> bool {
    let game = state.game.trim();
    if game.is_empty() {
        state.error = "Type the game name.".into();
        return false;
    }
    if state.current {
        return match shared.start_game_now(game) {
            Ok(()) => true,
            Err(message) => {
                state.error = message;
                false
            }
        };
    }
    let Some(start) = parse_local_input(&state.start) else {
        state.error =
            "Type the start time as YYYY-MM-DD HH:MM, for example 2026-12-28 19:30.".into();
        return false;
    };
    let Some(end) = parse_local_input(&state.end) else {
        state.error = "Type the end time as YYYY-MM-DD HH:MM, for example 2026-12-28 21:00.".into();
        return false;
    };
    if end > now + chrono::Duration::seconds(60) {
        state.error =
            "The end time cannot be in the future. Use “I am playing now” for a current session."
                .into();
        return false;
    }
    match shared.add_manual_session(game, start, end) {
        Ok(_) => true,
        Err(message) => {
            state.error = message;
            false
        }
    }
}

/// Draw the quick-add form in its own viewport. Returns true when the form
/// was saved this frame so the caller can close the viewport.
pub fn show(ctx: &egui::Context, state: &mut QuickAddState, shared: &Arc<Shared>) -> bool {
    let mut saved = false;
    let builder = egui::ViewportBuilder::default()
        .with_title(QUICK_ADD_TITLE)
        .with_inner_size([430.0, 330.0])
        .with_min_inner_size([360.0, 280.0])
        .with_resizable(false)
        .with_always_on_top();
    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of("gamehours-quick-add"),
        builder,
        |ctx, _class| {
            if ctx.input(|input| input.viewport().close_requested()) {
                state.close_requested = true;
            }
            let now = utcnow();
            egui::CentralPanel::default()
                .frame(
                    Frame::NONE
                        .fill(panel())
                        .inner_margin(Margin::same(18)),
                )
                .show(ctx, |ui| {
                    ui.label(RichText::new("ADD A SESSION").font(mono_medium(9.0)).color(faint_color()));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Manual session")
                            .font(display_font(20.0))
                            .color(text_color()),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Save a past or current session without opening the dashboard.")
                            .font(FontId::proportional(11.0))
                            .color(muted_color()),
                    );
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("Game")
                            .font(FontId::proportional(11.0))
                            .color(text_color()),
                    );
                    ui.add_space(4.0);
                    text_field(
                        ui,
                        "quick-add-game",
                        &mut state.game,
                        "Game name",
                        ui.available_width(),
                        CONTROL_H,
                    );
                    ui.add_space(10.0);
                    let mut current = state.current;
                    if switch(ui, "I am playing now", &mut current).changed() {
                        state.current = current;
                    }
                    ui.add_space(8.0);
                    if state.current {
                        ui.label(
                            RichText::new("Starts now and keeps running until you stop it on the Track screen. The dashboard stays closed.")
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        );
                    } else {
                        let gap = 10.0;
                        let field_w = ((ui.available_width() - gap) * 0.5).max(120.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("Start (local time)")
                                        .font(FontId::proportional(10.5))
                                        .color(text_color()),
                                );
                                ui.add_space(4.0);
                                text_field(
                                    ui,
                                    "quick-add-start",
                                    &mut state.start,
                                    "YYYY-MM-DD HH:MM",
                                    field_w,
                                    CONTROL_H,
                                );
                            });
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("End (local time)")
                                        .font(FontId::proportional(10.5))
                                        .color(text_color()),
                                );
                                ui.add_space(4.0);
                                text_field(
                                    ui,
                                    "quick-add-end",
                                    &mut state.end,
                                    "YYYY-MM-DD HH:MM",
                                    field_w,
                                    CONTROL_H,
                                );
                            });
                        });
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Use your local 24-hour time, for example 2026-12-28 19:30.")
                                .font(FontId::proportional(10.0))
                                .color(faint_color()),
                        );
                    }
                    if !state.error.is_empty() {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(&state.error)
                                .font(FontId::proportional(10.5))
                                .color(accent()),
                        );
                    }
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        let label = if state.current {
                            "Start playing"
                        } else {
                            "Save session"
                        };
                        if primary_button(ui, label).clicked() && submit(state, shared, now) {
                            saved = true;
                        }
                        if secondary_button(ui, "Cancel").clicked() {
                            state.close_requested = true;
                        }
                    });
                });
        },
    );
    saved
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn quick_add_defaults_to_the_last_hour() {
        let now = Utc.with_ymd_and_hms(2026, 12, 28, 20, 0, 0).unwrap();
        let state = QuickAddState::new(now);
        assert!(!state.current);
        assert!(state.game.is_empty());
        assert_eq!(
            parse_local_input(&state.end).expect("end"),
            parse_local_input(&format_local_input(local_naive(now))).expect("now")
        );
        let start = parse_local_input(&state.start).expect("start");
        let end = parse_local_input(&state.end).expect("end");
        assert_eq!((end - start).num_minutes(), 60);
    }

    #[test]
    fn local_time_input_needs_the_documented_format() {
        assert!(parse_local_input("2026-12-28 19:30").is_some());
        assert!(parse_local_input("2026-12-28 19:30:00").is_some());
        assert!(parse_local_input("28/12/2026 19:30").is_none());
        assert!(parse_local_input("not a time").is_none());
        assert!(parse_local_input("").is_none());
    }
}
