use super::posters::*;
use super::widgets::*;
use super::*;
use crate::ui_theme::{activated, danger_icon_button};

fn recent_game_card(
    ui: &mut Ui,
    width: f32,
    name: &str,
    meta: &str,
    selected: bool,
    icon_texture: Option<&egui::TextureHandle>,
) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::click());
    let keyboard = activated(ui, &response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), selected, name)
    });
    if response.clicked() || keyboard {
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let hovered = response.hovered();
        let focused = response.has_focus();
        painter.rect(
            rect,
            RADIUS,
            if selected {
                crate::ui_theme::accent_soft()
            } else if hovered {
                panel_soft()
            } else {
                panel()
            },
            Stroke::new(
                if focused { 1.6_f32 } else { 1.0_f32 },
                if selected || hovered || focused {
                    accent()
                } else {
                    line()
                },
            ),
            StrokeKind::Inside,
        );
        let icon = Rect::from_min_size(rect.left_top() + Vec2::splat(9.0), Vec2::splat(28.0));
        painter.rect_filled(
            icon,
            RADIUS - 2.0,
            if selected {
                with_alpha(accent(), 46)
            } else {
                panel_soft()
            },
        );
        match icon_texture {
            Some(texture) => draw_icon_fit(ui, icon.shrink(2.0), texture),
            None => {
                painter.text(
                    icon.center(),
                    Align2::CENTER_CENTER,
                    initials(name),
                    mono_semibold(10.0),
                    if selected { accent() } else { muted_color() },
                );
            }
        }
        let text_left = icon.right() + 10.0;
        let text_w = (rect.right() - text_left - 8.0).max(24.0);
        let title_font = display_font(11.5);
        let title = fit_text(ui, name, &title_font, text_w);
        painter.text(
            egui::pos2(text_left, rect.center().y - 7.0),
            Align2::LEFT_CENTER,
            title,
            title_font,
            text_color(),
        );
        let meta_font = FontId::proportional(10.0);
        let meta = fit_text(ui, meta, &meta_font, text_w);
        painter.text(
            egui::pos2(text_left, rect.center().y + 9.0),
            Align2::LEFT_CENTER,
            meta,
            meta_font,
            muted_color(),
        );
    }
    response
}

/// Local start time and length for a row in the Track review list.
pub(super) fn track_review_details(session: &Session) -> String {
    let mut details = format!(
        "{} · {}",
        super::sessions::session_range(session),
        fmt_duration(session.duration, false)
    );
    if let Some(rating) = session.rating() {
        details.push_str(&format!(" · {rating}/5"));
    }
    if session.is_finished() {
        details.push_str(" · finished");
    }
    if session.is_streamed() {
        match session.stream_client() {
            Some(client) => details.push_str(&format!(" · streamed via {}", client.label())),
            None => details.push_str(" · streamed"),
        }
    }
    details
}

impl GameHoursApp {
    /// Tracking screen: automatic detection plus a manual Start/Stop session.
    /// The live timer and controls live here, apart from the Recap screen.
    pub(super) fn track(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("track-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let content_w = page_content_width(ui.ctx().content_rect().width());
                ui.set_width(content_w);
                self.page_header(
                    ui,
                    "TRACK",
                    "Now playing",
                    "Start or stop a session by hand, or review a session that just ended.",
                );
                ui.add_space(GAP_LG);
                if self.shared.is_tracking_paused() {
                    soft_frame().show(ui, |ui| {
                        ui.set_width((content_w - 32.0).max(200.0));
                        ui.horizontal(|ui| {
                            section_icon(ui, "clock-01", "Tracking paused");
                            ui.label(
                                RichText::new(format!(
                                    "{} · Nothing is recorded until you turn tracking back on.",
                                    self.shared.pause_status_label()
                                ))
                                .font(FontId::proportional(11.0))
                                .color(muted_color()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if secondary_button(ui, "Resume tracking").clicked() {
                                    self.shared.resume_tracking();
                                }
                            });
                        });
                    });
                    ui.add_space(GAP_MD);
                }

                let idle_paused = self.shared.snapshot().idle_paused;
                if idle_paused && self.shared.manual_active().is_none() {
                    soft_frame().show(ui, |ui| {
                        ui.set_width((content_w - 32.0).max(200.0));
                        ui.horizontal(|ui| {
                            section_icon(ui, "clock-01", "Paused - no input");
                            ui.label(
                                RichText::new("Tracking is paused because there was no keyboard or mouse input. It resumes by itself on your next input, and the idle time is not counted.")
                                    .font(FontId::proportional(11.0))
                                    .color(muted_color()),
                            );
                        });
                    });
                    ui.add_space(GAP_MD);
                }
                let recovered_auto = self.shared.recovered_sessions();
                for session in &recovered_auto {
                    self.track_recovered_session_card(ui, content_w, session);
                    ui.add_space(GAP_MD);
                }
                if let Some(manual) = self.shared.manual_active() {
                    self.track_manual_card(ui, content_w, &manual);
                } else {
                    let recovered = self.shared.manual_recovered();
                    if let Some(recovered) = &recovered {
                        self.track_recovered_card(ui, content_w, recovered);
                        ui.add_space(GAP_MD);
                    }
                    let live = self.shared.snapshot().live;
                    if !live.is_empty() {
                        for session in &live {
                            self.track_live_card(ui, content_w, session);
                            ui.add_space(GAP_MD);
                        }
                    }
                    if recovered.is_none() {
                        self.discard_recovered_confirm = false;
                        self.track_start_card(ui, content_w);
                    }
                }
                ui.add_space(GAP_LG);
                self.track_review_list(ui, content_w);
                ui.add_space(GAP_XL);
            });
    }

    fn track_manual_card(
        &mut self,
        ui: &mut Ui,
        width: f32,
        manual: &crate::shared::ManualSession,
    ) {
        let start = parse_iso(&manual.start).unwrap_or_else(utcnow);
        let elapsed = (utcnow() - start).num_seconds().max(0);
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                live_dot(ui, true);
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_icon(ui, icon_rect, "timer-01", muted_color());
                ui.label(mono_label("MANUAL SESSION · TRACKING NOW", 10.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(fmt_duration(elapsed, true))
                            .font(mono_semibold(18.0))
                            .color(accent()),
                    );
                });
            });
            ui.add_space(GAP_MD);
            let wide = width >= 420.0;
            let poster_w = if wide { 96.0 } else { 76.0 };
            let mut stop = false;
            let stream_note = if manual.streamed {
                match manual
                    .stream_client
                    .as_deref()
                    .and_then(crate::streaming::CloudClient::from_key)
                {
                    Some(client) => format!(" · Streamed via {}", client.label()),
                    None => " · Streamed".into(),
                }
            } else {
                String::new()
            };
            if wide {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP_LG;
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::new(poster_w, poster_height(poster_w)),
                        Sense::hover(),
                    );
                    self.track_poster(ui, rect, &manual.game);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(&manual.game)
                                .font(display_font(20.0))
                                .color(text_color()),
                        );
                        ui.label(muted(format!(
                            "Automatic detection is paused while this manual session runs.{stream_note}"
                        )));
                        ui.add_space(GAP_MD);
                        if primary_button(ui, "Stop session").clicked() {
                            stop = true;
                        }
                    });
                });
            } else {
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(poster_w, poster_height(poster_w)),
                    Sense::hover(),
                );
                self.track_poster(ui, rect, &manual.game);
                ui.add_space(GAP_SM);
                ui.label(
                    RichText::new(&manual.game)
                        .font(display_font(18.0))
                        .color(text_color()),
                );
                ui.label(muted(format!(
                    "Automatic detection is paused while this manual session runs.{stream_note}"
                )));
                ui.add_space(GAP_MD);
                if primary_button(ui, "Stop session").clicked() {
                    stop = true;
                }
            }
            if stop {
                self.shared.stop_manual();
                self.track_error =
                    "Manual session saved. Add a review from the list below if you like.".into();
            }
        });
    }

    /// The last manual session was still open when the app closed. Save it at
    /// the last known time, or discard it before a new manual session starts.
    /// A session left in the crash-safe journal by an unexpected exit or
    /// reboot. Asks before saving; never saves the same span twice.
    fn track_recovered_session_card(&mut self, ui: &mut Ui, width: f32, session: &Session) {
        let start = parse_iso(&session.start).unwrap_or_else(utcnow);
        let end = parse_iso(&session.end).unwrap_or(start);
        let started = local_naive(start).format("%b %d %H:%M").to_string();
        let ended = local_naive(end).format("%b %d %H:%M").to_string();
        let mut save = false;
        let mut discard = false;
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_icon(ui, icon_rect, "alert-circle", accent());
                ui.label(mono_label("SESSION \u{2014} RECOVERED AFTER UNEXPECTED EXIT", 10.0));
            });
            ui.add_space(GAP_XS);
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "{} \u{2014} {} to {} ({})",
                        session.game,
                        started,
                        ended,
                        fmt_duration(session.duration, false)
                    ))
                    .font(FontId::proportional(12.0))
                    .color(text_color()),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(
                    RichText::new("Game Hours wrote this session to disk while it ran. Save it to keep the real time up to the last saved moment, or discard it if you do not want it. It is never added twice.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = GAP_SM;
                if primary_button(ui, "Save recovered session").clicked() {
                    save = true;
                }
                if secondary_button(ui, "Discard").clicked() {
                    discard = true;
                }
            });
        });
        if save {
            match self.shared.save_recovered_session(&session.id) {
                Some(saved) => {
                    self.track_error = format!(
                        "Recovered {} saved ({}).",
                        saved.game,
                        fmt_duration(saved.duration, false)
                    );
                }
                None => {
                    self.track_error =
                        "That session was already saved, so it was not counted twice.".into();
                }
            }
        }
        if discard && self.shared.discard_recovered_session(&session.id) {
            self.track_error = "Recovered session discarded.".into();
        }
    }

    fn track_recovered_card(
        &mut self,
        ui: &mut Ui,
        width: f32,
        manual: &crate::shared::ManualSession,
    ) {
        let start = parse_iso(&manual.start).unwrap_or_else(utcnow);
        let last_seen = parse_iso(&manual.last_seen)
            .map(|seen| seen.max(start))
            .unwrap_or(start);
        let saved_seconds = (last_seen - start).num_seconds().max(0);
        let started = local_naive(start).format("%b %d %H:%M").to_string();
        let seen = local_naive(last_seen).format("%b %d %H:%M").to_string();
        let mut save = false;
        let mut discard = false;
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                let (icon_rect, _) =
                    ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_icon(ui, icon_rect, "alert-circle", accent());
                ui.label(mono_label("MANUAL SESSION · RECOVERED", 10.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(fmt_duration(saved_seconds, true))
                            .font(mono_semibold(16.0))
                            .color(accent()),
                    );
                });
            });
            ui.add_space(GAP_SM);
            ui.label(
                RichText::new(&manual.game)
                    .font(display_font(18.0))
                    .color(text_color()),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "Game Hours closed while this manual session was running. Save it up to the last known time, or discard it.",
                    )
                    .font(FontId::proportional(11.5))
                    .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_XS);
            ui.label(
                RichText::new(format!("Started {started} · Last seen {seen}"))
                    .font(mono(10.0))
                    .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            if self.discard_recovered_confirm {
                ui.label(
                    RichText::new("Discard this recovered session? It will not be saved.")
                        .font(FontId::proportional(11.0))
                        .color(crate::ui_theme::bad()),
                );
                ui.add_space(GAP_XS);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP_SM;
                    if danger_icon_button(ui, "trash", "Discard session").clicked() {
                        discard = true;
                    }
                    if secondary_button(ui, "Cancel").clicked() {
                        self.discard_recovered_confirm = false;
                    }
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP_SM;
                    if primary_icon_button(ui, "checkmark-circle-02", "Stop and save").clicked() {
                        save = true;
                    }
                    if secondary_button(ui, "Discard").clicked() {
                        self.discard_recovered_confirm = true;
                    }
                });
            }
        });
        if save {
            self.discard_recovered_confirm = false;
            match self.shared.save_recovered_manual() {
                Some(saved) => {
                    self.track_error = format!(
                        "Recovered manual session saved ({}).",
                        fmt_duration(saved.duration, false)
                    );
                }
                None => self.track_error = "Could not save the recovered session.".into(),
            }
        }
        if discard {
            self.discard_recovered_confirm = false;
            if self.shared.discard_recovered_manual() {
                self.track_error = "Recovered manual session discarded.".into();
            } else {
                self.track_error = "Could not discard the recovered session.".into();
            }
        }
    }

    fn track_live_card(&mut self, ui: &mut Ui, width: f32, session: &LiveSession) {
        let start = parse_iso(&session.start).unwrap_or_else(utcnow);
        let elapsed = (utcnow() - start).num_seconds().max(0);
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                live_dot(ui, true);
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_icon(ui, icon_rect, "play-circle", muted_color());
                ui.label(mono_label("TRACKING NOW · AUTOMATIC", 10.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(fmt_duration(elapsed, true))
                            .font(mono_semibold(17.0))
                            .color(accent()),
                    );
                });
            });
            ui.add_space(GAP_SM);
            ui.label(
                RichText::new(&session.game)
                    .font(display_font(18.0))
                    .color(text_color()),
            );
            ui.label(muted(
                "The session is saved when the game closes or the grace period ends. You can then rate it or mark it finished.",
            ));
        });
    }

    fn track_start_card(&mut self, ui: &mut Ui, width: f32) {
        card_frame().show(ui, |ui| {
            let inner_w = (width - 32.0).max(200.0);
            ui.set_width(inner_w);
            ui.horizontal(|ui| {
                section_icon(ui, "play", "Start a session by hand");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(ui, "Manual");
                });
            });
            ui.add_space(GAP_SM);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "Play a game that is not tracked automatically, or add a session you played earlier. Automatic detection pauses while the manual session runs.",
                    )
                    .font(FontId::proportional(11.5))
                    .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_LG);
            ui.label(
                RichText::new("Game name")
                    .font(FontId::proportional(11.0))
                    .color(text_color()),
            );
            ui.add_space(GAP_XS + 2.0);
            let mut start = false;
            let enabled = !self.track_game.trim().is_empty();
            let field_h = CONTROL_H;
            let button_w = pill_button_width(ui, Some("play"), "Start session");
            if inner_w >= 460.0 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP_SM;
                    let field_w = (inner_w - button_w - GAP_SM).max(140.0);
                    let response = text_field(
                        ui,
                        "track-game-name",
                        &mut self.track_game,
                        "Game name, e.g. Hollow Knight",
                        field_w,
                        field_h,
                    );
                    if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                        start = true;
                    }
                    let clicked = ui
                        .add_enabled_ui(enabled, |ui| {
                            primary_icon_button(ui, "play", "Start session")
                        })
                        .inner
                        .clicked();
                    if clicked {
                        start = true;
                    }
                });
            } else {
                let field_w = ui.available_width();
                let response = text_field(
                    ui,
                    "track-game-name",
                    &mut self.track_game,
                    "Game name, e.g. Hollow Knight",
                    field_w,
                    field_h,
                );
                if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    start = true;
                }
                ui.add_space(GAP_SM);
                let clicked = ui
                    .horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_enabled_ui(enabled, |ui| {
                                primary_icon_button(ui, "play", "Start session")
                            })
                            .inner
                            .clicked()
                        })
                        .inner
                    })
                    .inner;
                if clicked {
                    start = true;
                }
            }
            ui.add_space(GAP_MD);
            ui.horizontal(|ui| {
                crate::ui_theme::switch(ui, "Streamed (cloud gaming)", &mut self.track_streamed);
            });
            if !self.track_streamed {
                self.track_stream_client = None;
            } else {
                ui.add_space(GAP_SM);
                egui::ComboBox::from_id_salt("track-stream-client")
                    .selected_text(
                        self.track_stream_client
                            .map(|client| client.label())
                            .unwrap_or("Detect running client"),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.track_stream_client,
                            None,
                            "Detect running client",
                        );
                        for client in crate::streaming::CloudClient::ALL {
                            ui.selectable_value(
                                &mut self.track_stream_client,
                                Some(client),
                                client.label(),
                            );
                        }
                    });
            }
            if !self.track_error.is_empty() {
                ui.add_space(GAP_SM);
                ui.label(
                    RichText::new(&self.track_error)
                        .font(FontId::proportional(10.5))
                        .color(if self.track_error.contains("saved")
                            || self.track_error.contains("discarded")
                        {
                            accent()
                        } else {
                            crate::ui_theme::bad()
                        }),
                );
            }

            ui.add_space(GAP_SM);
            if secondary_icon_button(ui, "add-01", "Add a game yourself").clicked() {
                self.dialog = Some(Dialog::AddGame(AddGameDialog::new()));
            }

            let mut recent: Vec<(String, i64, usize, String)> = Vec::new();
            for session in &self.cache.all {
                let name = session.game.trim();
                if name.is_empty() {
                    continue;
                }
                let exe_path = crate::shared::session_exe_path(session);
                if let Some(entry) = recent.iter_mut().find(|(game, _, _, _)| game == name) {
                    entry.1 += session.duration.max(0);
                    entry.2 += 1;
                    if entry.3.is_empty() && !exe_path.is_empty() {
                        entry.3 = exe_path;
                    }
                } else {
                    recent.push((name.to_string(), session.duration.max(0), 1, exe_path));
                }
            }
            ui.add_space(GAP_LG);
            ui.painter().line_segment(
                [
                    egui::pos2(ui.cursor().left(), ui.cursor().top()),
                    egui::pos2(ui.cursor().right(), ui.cursor().top()),
                ],
                Stroke::new(1.0_f32, with_alpha(line(), 190)),
            );
            ui.add_space(GAP_MD);
            ui.horizontal(|ui| {
                section_icon(ui, "clock-01", "Recent games");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(if recent.is_empty() {
                            "Nothing played yet"
                        } else {
                            "Pick one to fill the field"
                        })
                        .font(FontId::proportional(10.0))
                        .color(faint_color()),
                    );
                });
            });
            ui.add_space(GAP_SM);
            if recent.is_empty() {
                soft_frame().show(ui, |ui| {
                    ui.set_width((ui.available_width() - 2.0).max(80.0));
                    ui.label(
                        RichText::new(
                            "Your recent games will show here after your first session.",
                        )
                        .font(FontId::proportional(11.0))
                        .color(muted_color()),
                    );
                });
            } else {
                let gap = GAP_SM;
                let cols = (((inner_w + gap) / (164.0 + gap)).floor() as usize).clamp(2, 4);
                let tile_w = ((inner_w - gap * (cols as f32 - 1.0)) / cols as f32).max(120.0);
                let shown = recent.len().min(8);
                let mut index = 0;
                while index < shown {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for _ in 0..cols {
                            let Some((name, seconds, count, exe_path)) = recent.get(index) else {
                                break;
                            };
                            let meta = format!(
                                "{} · {}",
                                fmt_duration(*seconds, false),
                                count_label(*count, "session", "sessions")
                            );
                            let icon = self.icon_for_game(
                                ui.ctx(),
                                name,
                                Some(exe_path),
                                None,
                            );
                            if recent_game_card(
                                ui,
                                tile_w,
                                name,
                                &meta,
                                self.track_game == *name,
                                icon.as_ref(),
                            )
                            .changed()
                            {
                                self.track_game = name.clone();
                            }
                            index += 1;
                        }
                    });
                    if index < shown {
                        ui.add_space(gap);
                    }
                }
            }
            if start {
                match self.shared.start_manual_streamed(
                    &self.track_game,
                    self.track_streamed,
                    self.track_stream_client,
                ) {
                    Ok(()) => {
                        self.track_error.clear();
                        self.track_game.clear();
                    }
                    Err(err) => self.track_error = err,
                }
            }
        });
    }

    fn track_poster(&mut self, ui: &mut Ui, rect: Rect, game: &str) {
        match self.poster(ui.ctx(), game) {
            Some(texture) => {
                let uv = crop_uv(&texture, rect.width() / rect.height());
                ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
                ui.painter().rect_stroke(
                    rect,
                    GAP_XS,
                    Stroke::new(1.0_f32, line()),
                    StrokeKind::Inside,
                );
            }
            None => {
                let icon = self.icon_for_game(ui.ctx(), game, None, None);
                placeholder_with_icon(ui, rect, game, rect.height(), icon.as_ref());
            }
        }
    }

    fn track_review_list(&mut self, ui: &mut Ui, width: f32) {
        let sessions = self
            .cache
            .all
            .iter()
            .filter(|session| !session.deleted)
            .take(12)
            .cloned()
            .collect::<Vec<_>>();
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            section_icon(ui, "smile", "Recent sessions · add a review");
            ui.add_space(GAP_XS);
            ui.label(muted(
                "Rate 1–5 or mark a game finished. These entries feed the recap; skipping keeps the session as it is.",
            ));
            ui.add_space(GAP_MD);
            if sessions.is_empty() {
                ui.label(muted(
                    "No sessions yet. Start a manual session above, play a tracked game, or add a game in Library and scan — it appears here when it ends.",
                ));
                return;
            }
            for session in &sessions {
                ui.horizontal(|ui| {
                    let review_w = pill_button_width(ui, Some("edit-02"), "Review") + GAP_MD;
                    let text_w = (ui.available_width() - review_w).max(120.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(text_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(text_w);
                            let title_font = display_font(13.0);
                            let title = fit_text(ui, &session.game, &title_font, text_w);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(title).font(title_font).color(text_color()),
                                )
                                .truncate(),
                            );
                            let details = track_review_details(session);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(details)
                                        .font(mono(10.0))
                                        .color(muted_color()),
                                )
                                .truncate(),
                            );
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_icon_button(ui, "edit-02", "Review").clicked() {
                            self.dialog = Some(Dialog::Review(ReviewDialog::for_session(session)));
                        }
                    });
                });
                ui.add_space(GAP_SM);
            }
        });
    }
}
