use super::settings::card_heading;
use super::widgets::*;
use super::*;

/// Minimum page width for the top games and top players cards to sit side by
/// side. Narrower windows stack them so names and times stay legible.
pub(super) const LEADERBOARD_COLUMNS_MIN: f32 = 720.0;

/// The username field shares its row with the Save button and must stay usable
/// in a narrow card, down to the single-column 640 px window.
pub(super) fn leaderboard_field_width(available: f32, button_w: f32) -> f32 {
    (available - button_w - GAP_SM).max(120.0)
}

impl GameHoursApp {
    // ------------------------------------------------------------ leaderboard

    /// Public leaderboard page. The optional profile controls live at the top;
    /// the two public lists read the same all-time snapshot as the website.
    pub(super) fn leaderboard(&mut self, ui: &mut Ui) {
        let (board, board_status) = self.shared.leaderboard_snapshot();
        egui::ScrollArea::vertical()
            .id_salt("leaderboard-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let content_w = page_content_width(ui.ctx().content_rect().width());
                ui.set_width(content_w);
                self.page_header(
                    ui,
                    "LEADERBOARD",
                    "Leaderboard",
                    "Top games and players by total play time, all time. Only players who turn it on appear here.",
                );
                ui.add_space(GAP_LG);
                self.update_banner(ui);
                self.leaderboard_profile_card(ui);
                ui.add_space(GAP_LG);
                let games = board.as_ref().map(|data| data.games.as_slice());
                let players = board.as_ref().map(|data| data.players.as_slice());
                if content_w >= LEADERBOARD_COLUMNS_MIN {
                    let column_w = ((content_w - GAP_LG) / 2.0).floor();
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP_LG;
                        for (icon_name, heading, rows, empty, loading) in [
                            (
                                "game-controller-02",
                                "Top games",
                                games,
                                "No play time on the leaderboard yet.",
                                "Loading the leaderboard…",
                            ),
                            (
                                "chart-02",
                                "Top players",
                                players,
                                "No opted-in players yet.",
                                "Loading the leaderboard…",
                            ),
                        ] {
                            ui.allocate_ui_with_layout(
                                Vec2::new(column_w, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(column_w);
                                    leaderboard_list_card(
                                        ui,
                                        icon_name,
                                        heading,
                                        rows,
                                        empty,
                                        &board_status,
                                        loading,
                                    );
                                },
                            );
                        }
                    });
                } else {
                    leaderboard_list_card(
                        ui,
                        "game-controller-02",
                        "Top games",
                        games,
                        "No play time on the leaderboard yet.",
                        &board_status,
                        "Loading the leaderboard…",
                    );
                    ui.add_space(GAP_MD);
                    leaderboard_list_card(
                        ui,
                        "chart-02",
                        "Top players",
                        players,
                        "No opted-in players yet.",
                        &board_status,
                        "Loading the leaderboard…",
                    );
                }
                ui.add_space(GAP_XL);
            });
    }

    /// Username and visibility. The opt-in is off by default and its state
    /// lives on the account in Supabase, so every device agrees.
    fn leaderboard_profile_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        let busy = self.shared.account_busy();
        let mut save_username = false;
        let mut toggle_opt_in: Option<bool> = None;
        let mut username_edited = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "chart-02", "Your public profile", Some("Optional"));
            ui.label(
                RichText::new(
                    "Pick the name shown on the public leaderboard and choose whether you appear. Off by default; you can turn it off at any time.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            ui.label(
                RichText::new("Username")
                    .font(FontId::proportional(11.0))
                    .color(text_color()),
            );
            ui.add_space(GAP_XS);
            let button_w = pill_button_width(ui, None, "Save");
            let field_w = leaderboard_field_width(ui.available_width(), button_w);
            let mut submit_with_enter = false;
            let username_error = self.username_error.clone();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP_SM;
                let response = text_field(
                    ui,
                    "leaderboard-username",
                    &mut self.username_input,
                    "3–20 letters, numbers, underscore",
                    field_w,
                    CONTROL_H,
                );
                if response.changed() {
                    username_edited = true;
                }
                if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    submit_with_enter = true;
                }
                let clicked = ui
                    .add_enabled_ui(!busy, |ui| primary_button(ui, "Save"))
                    .inner
                    .clicked();
                if clicked {
                    save_username = true;
                }
            });
            if submit_with_enter && !busy {
                save_username = true;
            }
            if !username_error.is_empty() {
                ui.add_space(GAP_XS);
                ui.label(
                    RichText::new(&username_error)
                        .font(FontId::proportional(10.5))
                        .color(crate::ui_theme::bad()),
                );
            }
            let shown_as = if !config.leaderboard_display_name.is_empty() {
                config.leaderboard_display_name.clone()
            } else if !config.leaderboard_username.is_empty() {
                config.leaderboard_username.clone()
            } else {
                "Player".into()
            };
            ui.label(
                RichText::new(
                    "One name per account. 3–20 letters, numbers or underscore; not case-sensitive.",
                )
                .font(FontId::proportional(10.0))
                .color(faint_color()),
            );
            ui.add_space(GAP_MD);
            let mut opt_in = config.leaderboard_opt_in;
            ui.horizontal(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new("Show me on the public leaderboard")
                            .font(FontId::proportional(12.0))
                            .color(text_color()),
                    )
                    .truncate(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        if switch(ui, "Show me on the public leaderboard", &mut opt_in).changed()
                            && !busy
                        {
                            toggle_opt_in = Some(opt_in);
                        }
                    });
                });
            });
            ui.add_space(GAP_XS);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "Turning this on shows your username and total play time on the public leaderboard. You can turn it off at any time.",
                    )
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_XS);
            ui.add(
                egui::Label::new(
                    RichText::new(if config.leaderboard_opt_in {
                        format!("On the public leaderboard as {shown_as}.")
                    } else {
                        "Not on the public leaderboard.".to_string()
                    })
                    .font(FontId::proportional(10.5))
                    .color(if config.leaderboard_opt_in {
                        accent()
                    } else {
                        muted_color()
                    }),
                )
                .wrap(),
            );
            if busy {
                ui.add_space(GAP_XS);
                ui.label(mono_label("SAVING…", 10.0).color(faint_color()));
            }
        });
        if username_edited {
            self.username_error.clear();
        }
        if save_username {
            match crate::leaderboard::validate_username(&self.username_input) {
                Err(err) => {
                    self.username_error = err.message().into();
                    self.status_message.clear();
                }
                Ok(name) => {
                    self.username_error.clear();
                    self.status_message = "Checking the username…".into();
                    self.shared.request_account_change(
                        crate::leaderboard::AccountChange::SetUsername(name),
                    );
                }
            }
        }
        if let Some(on) = toggle_opt_in {
            self.status_message = if on {
                "Turning on the public leaderboard…".into()
            } else {
                "Turning off the public leaderboard…".into()
            };
            self.shared
                .request_account_change(crate::leaderboard::AccountChange::SetOptIn(on));
        }
    }
}

/// One ranked list card. Shows every row returned by the public endpoint. A
/// missing snapshot shows the loading or error status; an empty list shows its
/// own short message.
#[allow(clippy::too_many_arguments)]
fn leaderboard_list_card(
    ui: &mut Ui,
    icon_name: &str,
    heading: &str,
    rows: Option<&[crate::leaderboard::LeaderboardEntry]>,
    empty_text: &str,
    status: &str,
    loading_text: &str,
) {
    tight_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading(ui, icon_name, heading, Some("All time"));
        match rows {
            Some(entries) if !entries.is_empty() => {
                for entry in entries {
                    kv_row(
                        ui,
                        28.0,
                        &format!("{}.  {}", entry.rank, entry.name),
                        FontId::proportional(11.5),
                        text_color(),
                        &fmt_duration(entry.seconds, false),
                        mono(10.0),
                        muted_color(),
                    );
                }
            }
            Some(_) => {
                ui.label(
                    RichText::new(empty_text)
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
            }
            None => {
                ui.label(
                    RichText::new(if status.is_empty() {
                        loading_text
                    } else {
                        status
                    })
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
                );
            }
        }
    });
}
