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
        let mut open_player: Option<String> = None;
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
                if self.shared.config().local_only {
                    card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = GAP_XS;
                        section_icon(ui, "chart-02", "Leaderboard off");
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "The leaderboard is off in local-only mode. Turn off local-only mode in Settings to load it.",
                                )
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                            )
                            .wrap(),
                        );
                    });
                    return;
                }
                self.leaderboard_profile_card(ui);
                ui.add_space(GAP_LG);
                let games = board.as_ref().map(|data| data.games.as_slice());
                let players = board.as_ref().map(|data| data.players.as_slice());
                if content_w >= LEADERBOARD_COLUMNS_MIN {
                    let column_w = ((content_w - GAP_LG) / 2.0).floor();
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP_LG;
                        ui.allocate_ui_with_layout(
                            Vec2::new(column_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(column_w);
                                leaderboard_list_card(
                                    ui,
                                    "game-controller-02",
                                    "Top games",
                                    games,
                                    "No play time on the leaderboard yet.",
                                    &board_status,
                                    "Loading the leaderboard…",
                                    false,
                                );
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(column_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(column_w);
                                if let Some(name) = leaderboard_list_card(
                                    ui,
                                    "chart-02",
                                    "Top players",
                                    players,
                                    "No opted-in players yet.",
                                    &board_status,
                                    "Loading the leaderboard…",
                                    true,
                                ) {
                                    open_player = Some(name);
                                }
                            },
                        );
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
                        false,
                    );
                    ui.add_space(GAP_MD);
                    if let Some(name) = leaderboard_list_card(
                        ui,
                        "chart-02",
                        "Top players",
                        players,
                        "No opted-in players yet.",
                        &board_status,
                        "Loading the leaderboard…",
                        true,
                    ) {
                        open_player = Some(name);
                    }
                }
                ui.add_space(GAP_XL);
                ui.add_space(suggest_scroll_clearance());
            });
        if let Some(name) = open_player {
            self.open_player_popup(ui.ctx(), &name);
        }
        self.leaderboard_player_popup(ui.ctx());
    }

    /// Open the player popup for one name and ask for their public profile.
    fn open_player_popup(&self, ctx: &egui::Context, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let id = egui::Id::unique("leaderboard-player-state");
        ctx.data_mut(|data| {
            data.insert_temp(
                id,
                PlayerPopupState {
                    open: true,
                    name: name.to_string(),
                    focus_done: false,
                },
            )
        });
        self.shared.request_profile(name);
    }

    /// Player details popup over the leaderboard: name, total time, session
    /// count, top games, recent play and the play-day heatmap. Closes with the
    /// Close button, Escape or a click outside.
    fn leaderboard_player_popup(&mut self, ctx: &egui::Context) {
        let id = egui::Id::unique("leaderboard-player-state");
        let mut state = ctx
            .data(|data| data.get_temp::<PlayerPopupState>(id))
            .unwrap_or_default();
        if !state.open || state.name.trim().is_empty() {
            return;
        }
        let name = state.name.clone();
        let (reply, status) = Shared::profile_snapshot(&name);
        let loading = reply.is_none() && (status.is_empty() || status.starts_with("Loading"));
        let mut close = false;
        let mut retry = false;
        let modal_id = egui::Id::unique("leaderboard-player-popup");
        let screen_w = ctx.content_rect().width();
        let width = (screen_w - 32.0).clamp(260.0, 460.0);
        let modal = egui::Modal::new(modal_id)
            .backdrop_color(Color32::from_black_alpha(if crate::ui_theme::is_light() {
                64
            } else {
                128
            }))
            .frame(
                Frame::NONE
                    .fill(panel())
                    .stroke(Stroke::new(1.0_f32, line()))
                    .corner_radius(crate::ui_theme::CARD_RADIUS)
                    .inner_margin(Margin::same(18))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 10],
                        blur: 32,
                        spread: 0,
                        color: Color32::from_black_alpha(if crate::ui_theme::is_light() {
                            36
                        } else {
                            96
                        }),
                    }),
            );
        let response = modal.show(ctx, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                let (tile, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                ui.painter().rect(
                    tile,
                    10.0,
                    panel_soft(),
                    Stroke::new(1.0_f32, line()),
                    StrokeKind::Inside,
                );
                paint_icon(
                    ui,
                    Rect::from_center_size(tile.center(), Vec2::splat(16.0)),
                    "user-circle",
                    muted_color(),
                );
                ui.add_space(GAP_XS);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("PLAYER PROFILE")
                            .font(mono_medium(8.0))
                            .color(accent()),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(match &reply {
                                Some(crate::leaderboard::ProfileReply::Public(profile)) => {
                                    profile.display_name.clone()
                                }
                                _ => name.clone(),
                            })
                            .font(display_font(17.0))
                            .color(text_color()),
                        )
                        .truncate(),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let button = quiet_button(ui, "Close");
                    let clicked = button.clicked() || activated(ui, &button);
                    let response = button.on_hover_text("Close player profile (Esc)");
                    if !state.focus_done {
                        response.request_focus();
                        state.focus_done = true;
                    }
                    if clicked {
                        close = true;
                    }
                });
            });
            ui.add_space(GAP_MD);
            egui::ScrollArea::vertical()
                .id_salt("player-popup-scroll")
                .max_height((ctx.content_rect().height() - 180.0).max(140.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match &reply {
                        Some(crate::leaderboard::ProfileReply::Private) => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new("This profile is private. Its stats are hidden.")
                                        .font(FontId::proportional(11.5))
                                        .color(muted_color()),
                                )
                                .wrap(),
                            );
                        }
                        Some(crate::leaderboard::ProfileReply::Public(profile)) => {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = GAP_LG;
                                ui.vertical(|ui| {
                                    ui.label(mono_label("TOTAL PLAY TIME", 8.5));
                                    ui.label(
                                        RichText::new(fmt_duration(profile.total_seconds, false))
                                            .font(display_font(16.0))
                                            .color(text_color()),
                                    );
                                });
                                ui.vertical(|ui| {
                                    ui.label(mono_label("SESSIONS", 8.5));
                                    ui.label(
                                        RichText::new(profile.session_count.to_string())
                                            .font(display_font(16.0))
                                            .color(text_color()),
                                    );
                                });
                            });
                            ui.add_space(GAP_MD);
                            if !profile.top_games.is_empty() {
                                section_icon(ui, "game-controller-02", "Top games");
                                ui.add_space(GAP_XS);
                                for game in &profile.top_games {
                                    kv_row(
                                        ui,
                                        24.0,
                                        &game.name,
                                        FontId::proportional(11.0),
                                        text_color(),
                                        &fmt_duration(game.seconds, false),
                                        mono(9.5),
                                        muted_color(),
                                    );
                                }
                                ui.add_space(GAP_MD);
                            }
                            section_icon(ui, "clock-01", "Recent play");
                            ui.add_space(GAP_XS);
                            if profile.recent.is_empty() {
                                ui.label(muted("No recent play yet."));
                            } else {
                                for row in &profile.recent {
                                    kv_row(
                                        ui,
                                        24.0,
                                        &format!("{} · {}", row.game, short_date(&row.started_at)),
                                        FontId::proportional(11.0),
                                        text_color(),
                                        &fmt_duration(row.seconds, false),
                                        mono(9.5),
                                        muted_color(),
                                    );
                                }
                            }
                            ui.add_space(GAP_MD);
                            section_icon(ui, "calendar-03", "Play-day heatmap");
                            ui.add_space(GAP_XS);
                            let today = crate::timeutil::local_date(crate::timeutil::utcnow());
                            let cells = heatmap_cells(&profile.play_days, today, 26);
                            heatmap_grid(ui, &cells);
                            ui.add_space(GAP_XS);
                            ui.label(
                                RichText::new(
                                    "Last 26 weeks. Darker cells mean more play time that day.",
                                )
                                .font(FontId::proportional(9.5))
                                .color(faint_color()),
                            );
                        }
                        None if loading => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    RichText::new("Loading the profile…")
                                        .font(FontId::proportional(11.0))
                                        .color(muted_color()),
                                );
                            });
                            ctx.request_repaint_after(Duration::from_millis(120));
                        }
                        None => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(if status.is_empty() {
                                        "Could not load this profile right now. Try again soon."
                                    } else {
                                        status.as_str()
                                    })
                                    .font(FontId::proportional(11.0))
                                    .color(muted_color()),
                                )
                                .wrap(),
                            );
                            ui.add_space(GAP_SM);
                            if secondary_button(ui, "Try again").clicked() {
                                retry = true;
                            }
                        }
                    }
                });
            ui.add_space(GAP_MD);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if quiet_button(ui, "Done").clicked() {
                    close = true;
                }
            });
        });
        if response.should_close() || ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if close {
            state.open = false;
            ctx.data_mut(|data| data.insert_temp(id, state));
        }
        if retry {
            self.shared.request_profile(&name);
            ctx.request_repaint();
        }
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
                }
                Ok(name) => {
                    self.username_error.clear();
                    self.shared.request_account_change(
                        crate::leaderboard::AccountChange::SetUsername(name),
                    );
                }
            }
        }
        if let Some(on) = toggle_opt_in {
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
    clickable: bool,
) -> Option<String> {
    let mut clicked: Option<String> = None;
    tight_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading(
            ui,
            icon_name,
            heading,
            Some(if clickable {
                "All time · click a player"
            } else {
                "All time"
            }),
        );
        match rows {
            Some(entries) if !entries.is_empty() => {
                for entry in entries {
                    if clickable {
                        if player_row_button(ui, entry) {
                            clicked = Some(entry.name.clone());
                        }
                    } else {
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
    clicked
}

/// One clickable player row on the leaderboard. Keyboard reachable: Tab moves
/// to it and Enter or Space opens the player popup.
fn player_row_button(ui: &mut Ui, entry: &crate::leaderboard::LeaderboardEntry) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click());
    let label = format!("{}.  {}", entry.rank, entry.name);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            format!("Open player profile for {}", entry.name),
        )
    });
    let keyboard = activated(ui, &response);
    let hovered = response.hovered() || response.has_focus();
    if hovered {
        ui.painter().rect_filled(
            rect,
            8.0,
            with_alpha(accent(), if crate::ui_theme::is_light() { 18 } else { 28 }),
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            8.0,
            Stroke::new(1.2_f32, accent()),
            StrokeKind::Inside,
        );
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let label_font = FontId::proportional(11.5);
    let label_text = fit_text(ui, &label, &label_font, (width - 90.0).max(40.0));
    ui.painter().text(
        egui::pos2(rect.left() + 6.0, rect.center().y),
        Align2::LEFT_CENTER,
        label_text,
        label_font,
        if hovered { accent() } else { text_color() },
    );
    ui.painter().text(
        egui::pos2(rect.right() - 6.0, rect.center().y),
        Align2::RIGHT_CENTER,
        fmt_duration(entry.seconds, false),
        mono(10.0),
        muted_color(),
    );
    response.clicked() || keyboard
}

#[derive(Clone, Default)]
struct PlayerPopupState {
    open: bool,
    name: String,
    focus_done: bool,
}

/// One heatmap cell: a local day, its seconds and an intensity level 0..4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HeatCell {
    pub date: chrono::NaiveDate,
    pub seconds: i64,
    pub level: u8,
}

pub(super) fn heat_level(seconds: i64) -> u8 {
    match seconds {
        s if s <= 0 => 0,
        s if s < 1800 => 1,
        s if s < 3600 => 2,
        s if s < 7200 => 3,
        _ => 4,
    }
}

/// Calendar cells for the last `weeks` weeks (Monday-first columns, ending on
/// the Sunday of the current week). Days in the future stay at level 0.
pub(super) fn heatmap_cells(
    days: &[crate::leaderboard::PlayDay],
    today: chrono::NaiveDate,
    weeks: usize,
) -> Vec<HeatCell> {
    use chrono::Datelike;
    let weeks = weeks.clamp(1, 60) as i64;
    let offset = today.weekday().num_days_from_monday() as i64;
    let end = today + chrono::Duration::days(6 - offset);
    let start = end - chrono::Duration::days(weeks * 7 - 1);
    let mut by_date: HashMap<&str, i64> = HashMap::new();
    for day in days {
        *by_date.entry(day.date.as_str()).or_default() += day.seconds.max(0);
    }
    let mut cells = Vec::with_capacity((weeks * 7) as usize);
    for index in 0..weeks * 7 {
        let date = start + chrono::Duration::days(index);
        let key = date.format("%Y-%m-%d").to_string();
        let seconds = if date > today {
            0
        } else {
            *by_date.get(key.as_str()).unwrap_or(&0)
        };
        cells.push(HeatCell {
            date,
            seconds,
            level: heat_level(seconds),
        });
    }
    cells
}

/// Short play time for a heatmap tooltip: `1h 38m`, `45m`, `<1m`, `0m`.
pub(super) fn heat_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    if seconds == 0 {
        return "0m".into();
    }
    if seconds < 60 {
        return "<1m".into();
    }
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    if hours > 0 {
        if minutes > 0 {
            format!("{hours}h {minutes}m")
        } else {
            format!("{hours}h")
        }
    } else {
        format!("{minutes}m")
    }
}

/// Tooltip for one heatmap cell: `Wed 24 Dec · 1h 38m` on a played day and a
/// plain `3 Dec · 0m` on an empty day.
pub(super) fn heatmap_tooltip(date: chrono::NaiveDate, seconds: i64) -> String {
    use chrono::Datelike;
    const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let day = date.day();
    let month = MONTHS[(date.month0() as usize).min(11)];
    if seconds <= 0 {
        format!("{day} {month} · 0m")
    } else {
        let weekday = WEEKDAYS[(date.weekday().num_days_from_monday() as usize).min(6)];
        format!("{weekday} {day} {month} · {}", heat_duration(seconds))
    }
}

fn short_date(value: &str) -> String {
    let text = value.trim();
    let date = text.get(..10).unwrap_or(text);
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|d| d.format("%d %b %Y").to_string())
        .unwrap_or_else(|_| date.to_string())
}

fn heatmap_grid(ui: &mut Ui, cells: &[HeatCell]) {
    let cell = 10.0;
    let gap = 3.0;
    let rows = 7usize;
    let cols = (cells.len() / rows).max(1);
    let label_w = 24.0;
    let width = ui
        .available_width()
        .max(label_w + cols as f32 * (cell + gap));
    let height = rows as f32 * (cell + gap) + 2.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let total: i64 = cells.iter().map(|c| c.seconds).sum();
    let played_days = cells.iter().filter(|c| c.seconds > 0).count();
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Image,
            ui.is_enabled(),
            format!(
                "Play-day heatmap for the last {cols} weeks: {played_days} days played, total {}.",
                fmt_duration(total, false)
            ),
        )
    });
    if !ui.is_rect_visible(rect) {
        return;
    }
    // One cell under the pointer shows its real date and play time.
    let hovered = response.hover_pos().and_then(|pos| {
        if pos.x < rect.left() + label_w || pos.y < rect.top() {
            return None;
        }
        let col = ((pos.x - rect.left() - label_w) / (cell + gap)).floor() as isize;
        let row = ((pos.y - rect.top()) / (cell + gap)).floor() as isize;
        if col < 0 || row < 0 || col >= cols as isize || row >= rows as isize {
            return None;
        }
        let index = col as usize * rows + row as usize;
        cells.get(index)
    });
    let painter = ui.painter();
    for (row, name) in [(0usize, "Mon"), (2, "Wed"), (4, "Fri"), (6, "Sun")] {
        painter.text(
            egui::pos2(
                rect.left(),
                rect.top() + row as f32 * (cell + gap) + cell / 2.0,
            ),
            Align2::LEFT_CENTER,
            name,
            mono(7.5),
            faint_color(),
        );
    }
    let base = with_alpha(line(), 90);
    for (index, entry) in cells.iter().enumerate() {
        let col = index / rows;
        let row = index % rows;
        let x = rect.left() + label_w + col as f32 * (cell + gap);
        let y = rect.top() + row as f32 * (cell + gap);
        let graph = crate::ui_theme::graph_color();
        let color = match entry.level {
            0 => base,
            1 => with_alpha(graph, 70),
            2 => with_alpha(graph, 120),
            3 => with_alpha(graph, 180),
            _ => graph,
        };
        let cell_rect = Rect::from_min_size(egui::pos2(x, y), Vec2::splat(cell));
        painter.rect_filled(cell_rect, 2.0, color);
    }
    if let Some(entry) = hovered {
        let _ = response.on_hover_text(heatmap_tooltip(entry.date, entry.seconds));
    }
}

#[cfg(test)]
mod leaderboard_tests {
    use super::*;
    use crate::leaderboard::PlayDay;

    #[test]
    fn heat_levels_map_real_playtime() {
        assert_eq!(heat_level(0), 0);
        assert_eq!(heat_level(-5), 0);
        assert_eq!(heat_level(60), 1);
        assert_eq!(heat_level(1800), 2);
        assert_eq!(heat_level(3600), 3);
        assert_eq!(heat_level(7200), 4);
    }

    #[test]
    fn heatmap_has_whole_weeks_ending_this_week_and_ignores_future_days() {
        // 23 Dec 2026 is a Wednesday; that week's Sunday is 27 Dec.
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 23).expect("date");
        let days = vec![
            PlayDay {
                date: "2026-12-23".into(),
                seconds: 5400,
            },
            PlayDay {
                date: "2026-12-20".into(),
                seconds: 600,
            },
            PlayDay {
                date: "2026-12-28".into(),
                seconds: 3000,
            },
        ];
        let cells = heatmap_cells(&days, today, 4);
        assert_eq!(cells.len(), 4 * 7);
        assert_eq!(
            cells[0].date,
            chrono::NaiveDate::from_ymd_opt(2026, 11, 30).expect("start")
        );
        assert_eq!(
            cells.last().unwrap().date,
            chrono::NaiveDate::from_ymd_opt(2026, 12, 27).expect("end")
        );
        let today_cell = cells.iter().find(|c| c.date == today).expect("today");
        assert_eq!(today_cell.seconds, 5400);
        assert_eq!(today_cell.level, 3);
        // Days after today are always empty, even when data exists for them.
        assert!(cells
            .iter()
            .filter(|c| c.date > today)
            .all(|c| c.seconds == 0 && c.level == 0));
        let sunday = cells
            .iter()
            .find(|c| c.date == chrono::NaiveDate::from_ymd_opt(2026, 12, 20).expect("sun"))
            .expect("day");
        assert_eq!(sunday.level, 1);
    }

    #[test]
    fn heatmap_tooltips_show_real_date_and_play_time() {
        let wed = chrono::NaiveDate::from_ymd_opt(2025, 12, 24).expect("date");
        assert_eq!(heatmap_tooltip(wed, 5880), "Wed 24 Dec · 1h 38m");
        let empty = chrono::NaiveDate::from_ymd_opt(2026, 12, 3).expect("date");
        assert_eq!(heatmap_tooltip(empty, 0), "3 Dec · 0m");
        assert_eq!(heatmap_tooltip(empty, -5), "3 Dec · 0m");
        assert_eq!(heat_duration(3600), "1h");
        assert_eq!(heat_duration(2700), "45m");
        assert_eq!(heat_duration(59), "<1m");
        assert_eq!(heat_duration(0), "0m");
    }

    #[test]
    fn short_date_formats_known_dates_and_keeps_bad_text() {
        assert_eq!(short_date("2026-12-20T10:00:00Z"), "20 Dec 2026");
        assert_eq!(short_date("weird"), "weird");
    }
}
