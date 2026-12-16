use super::posters::*;
use super::widgets::*;
use super::*;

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

                if let Some(manual) = self.shared.manual_active() {
                    self.track_manual_card(ui, content_w, &manual);
                } else {
                    let live = self.shared.snapshot().live;
                    if !live.is_empty() {
                        for session in &live {
                            self.track_live_card(ui, content_w, session);
                            ui.add_space(GAP_MD);
                        }
                    }
                    self.track_start_card(ui, content_w);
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
                ui.label(mono_label("MANUAL SESSION · TRACKING NOW", 8.5));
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
                        ui.label(muted(
                            "Automatic detection is paused while this manual session runs.",
                        ));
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
                ui.label(muted(
                    "Automatic detection is paused while this manual session runs.",
                ));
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

    fn track_live_card(&mut self, ui: &mut Ui, width: f32, session: &LiveSession) {
        let start = parse_iso(&session.start).unwrap_or_else(utcnow);
        let elapsed = (utcnow() - start).num_seconds().max(0);
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                live_dot(ui, true);
                ui.label(mono_label("TRACKING NOW · AUTOMATIC", 8.5));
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
                "The session is saved when the game closes or the grace period ends. You can then rate it and add moods.",
            ));
        });
    }

    fn track_start_card(&mut self, ui: &mut Ui, width: f32) {
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            section(ui, "Start a session by hand");
            ui.add_space(GAP_SM);
            ui.label(muted(
                "Play a game that is not tracked automatically, or add a session you played earlier. Automatic detection pauses while the manual session runs.",
            ));
            ui.add_space(GAP_MD);
            let button_w = 116.0;
            let mut start = false;
            ui.horizontal(|ui| {
                let field_w = (ui.available_width() - button_w - GAP_SM).max(140.0);
                let response = ui.add_sized(
                    [field_w, CONTROL_H],
                    egui::TextEdit::singleline(&mut self.track_game)
                        .hint_text("Game name, e.g. Hollow Knight")
                        .font(mono(9.5))
                        .text_color(text_color())
                        .margin(Margin::symmetric(GAP_MD as i8, 6)),
                );
                if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    start = true;
                }
                if ui
                    .add_enabled(!self.track_game.trim().is_empty(), accent_button("Start session"))
                    .clicked()
                {
                    start = true;
                }
            });
            if !self.track_error.is_empty() {
                ui.add_space(GAP_SM);
                ui.label(
                    RichText::new(&self.track_error)
                        .font(mono(9.0))
                        .color(if self.track_error.contains("saved") {
                            accent()
                        } else {
                            muted_color()
                        }),
                );
            }
            let recent: Vec<String> = self
                .cache
                .all
                .iter()
                .map(|session| session.game.clone())
                .filter(|name| !name.trim().is_empty())
                .fold(Vec::new(), |mut names, name| {
                    if !names.contains(&name) {
                        names.push(name);
                    }
                    names
                });
            if !recent.is_empty() {
                ui.add_space(GAP_MD);
                ui.label(mono_label("RECENT GAMES", 7.5));
                ui.add_space(GAP_XS);
                ui.horizontal_wrapped(|ui| {
                    for name in recent.iter().take(10) {
                        if ui.selectable_label(self.track_game == *name, name).clicked() {
                            self.track_game = name.clone();
                        }
                    }
                });
            }
            if start {
                match self.shared.start_manual(&self.track_game) {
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
            None => placeholder(ui, rect, game, rect.height()),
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
            section(ui, "Recent sessions · add a review");
            ui.add_space(GAP_XS);
            ui.label(muted(
                "Rate 1–5, mark a game finished, or tag moods. These entries feed the recap; skipping keeps the session as it is.",
            ));
            ui.add_space(GAP_MD);
            if sessions.is_empty() {
                ui.label(muted(
                    "No sessions yet. Start a manual session above, or play a tracked game — it appears here when it ends.",
                ));
                return;
            }
            for session in &sessions {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(&session.game)
                                .font(display_font(13.0))
                                .color(text_color()),
                        );
                        let mut details = format!(
                            "{} · {}",
                            session.start.get(..16).unwrap_or(&session.start).replace('T', " "),
                            fmt_duration(session.duration, false)
                        );
                        if let Some(rating) = session.rating() {
                            details.push_str(&format!(" · {rating}/5"));
                        }
                        if session.is_finished() {
                            details.push_str(" · finished");
                        }
                        let moods = session.moods();
                        if !moods.is_empty() {
                            details.push_str(&format!(" · {}", moods.join(", ")));
                        }
                        ui.label(RichText::new(details).font(mono(8.0)).color(muted_color()));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if quiet_button(ui, "Review").clicked() {
                            self.dialog = Some(Dialog::Review(ReviewDialog::new(session)));
                        }
                    });
                });
                ui.add_space(GAP_SM);
            }
        });
    }
}
