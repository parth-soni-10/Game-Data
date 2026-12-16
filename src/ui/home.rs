use super::posters::*;
use super::widgets::*;
use super::*;

pub(super) const SIDE_COL: f32 = 280.0;

/// The side column needs the poster grid beside it. At 640 it moves below the
/// grid, so the two never overlap.
pub(super) fn home_side_by_side(width: f32) -> bool {
    width >= SIDE_COL + GAP_LG + 320.0
}

/// The games block: section label, gap, poster rows and the gap after each row.
pub(super) fn games_section_height(cols: usize, tile_w: f32, count: usize) -> f32 {
    let rows = count.div_ceil(cols.max(1));
    let tile_h = poster_height(tile_w) + GAP_SM + TILE_NAME_H;
    14.0 + GAP_MD + rows as f32 * (tile_h + GAP_LG)
}

/// The "This week" card: card padding, header, bars, day letters and one row.
pub(super) fn week_card_height() -> f32 {
    16.0 + 10.0 + GAP_MD + 28.0 + 14.0 + GAP_SM + 14.0 + 16.0
}

/// The "Last 12 weeks" card at a given width, with up to three store rows.
pub(super) fn heatmap_card_height(width: f32, stores: usize) -> f32 {
    let cell = ((width - GAP_XS * 11.0) / 12.0).clamp(4.0, 26.0);
    let map = 7.0 * cell + GAP_XS * 6.0;
    let mut height = 16.0 + 10.0 + GAP_MD + map + GAP_SM + 10.0 + 16.0;
    if stores > 0 {
        height += GAP_MD + stores.min(3) as f32 * 18.0;
    }
    height
}

/// At 1280x800 the weekly cards do not fit under the games grid. Put them in
/// the side column and move the live cards under the grid. Larger windows keep
/// the usual layout; the 640 layout stacks and is unchanged.
pub(super) fn home_compact(
    width: f32,
    available: f32,
    games_height: f32,
    weekly_height: f32,
) -> bool {
    (700.0..1100.0).contains(&width)
        && games_height + GAP_LG + weekly_height > available
        && games_height + GAP_SM + 122.0 <= available
}

/// A 1280-wide page cannot hold the title and all six controls on one line.
pub(super) fn home_header_stacked(width: f32) -> bool {
    width < 1200.0
}

/// At 640 the six controls need two rows to keep Refresh whole.
pub(super) fn home_controls_split(width: f32) -> bool {
    width < 620.0
}

/// Two cards side by side need real width; at 640 they stack.
pub(super) fn home_more_columns(width: f32) -> usize {
    if width >= 520.0 {
        2
    } else {
        1
    }
}

/// Four totals in one row need real width; at 640 they make a 2 x 2 grid.
pub(super) fn totals_columns(width: f32) -> usize {
    if width < 520.0 {
        2
    } else {
        4
    }
}

impl GameHoursApp {
    // ------------------------------------------------------------------- home

    pub(super) fn home(&mut self, ui: &mut Ui) {
        let fold = ui.clip_rect().bottom();
        egui::ScrollArea::vertical()
            .id_salt("home-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // The scroll clip is wider than the page, so measure the page
                // from the window itself. This keeps the right margin exact and
                // puts the side column inside the content, not on the edge.
                let content_w = page_content_width(ui.ctx().content_rect().width());
                ui.set_width(content_w);
                self.page_header(
                    ui,
                    "HOME",
                    "Game Hours",
                    "Your games, in order of play time.",
                );
                ui.add_space(GAP_LG);
                self.totals_strip(ui);
                ui.add_space(GAP_LG);
                let games = self.cache.game_totals.clone();
                let live = self.shared.snapshot().live;
                let content_w = page_content_width(ui.ctx().content_rect().width());
                let wide = home_side_by_side(content_w);
                let grid_width = if wide {
                    (content_w - SIDE_COL - GAP_LG).max(320.0)
                } else {
                    content_w
                };
                let (cols, tile_w) = grid_layout(grid_width, games.len());
                let used = cols as f32 * tile_w + GAP_LG * (cols as f32 - 1.0);
                let page_left = ui.cursor().min.x;
                let top = ui.cursor().min.y;
                let games_height = games_section_height(cols, tile_w, games.len());
                let more_col = ((used - GAP_LG) / 2.0).max(240.0);
                let weekly_height = week_card_height()
                    + GAP_LG
                    + heatmap_card_height(more_col, self.cache.store_totals.len());
                let available = (fold - top).max(0.0);
                let compact =
                    wide && home_compact(content_w, available, games_height, weekly_height);
                ui.allocate_ui_with_layout(
                    Vec2::new(used, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(used);
                        section_meta(ui, "Games", &count_label(games.len(), "title", "titles"));
                        ui.add_space(GAP_MD);
                        if games.is_empty() {
                            empty_state(
                                ui,
                                "No games yet",
                                "Start a game — it appears here with its poster.",
                            );
                        } else {
                            self.tile_grid(ui, &games, tile_w, cols);
                        }
                    },
                );
                let grid_bottom = ui.cursor().min.y;
                if compact {
                    // At 1280x800 the weekly cards do not fit under the games
                    // grid. Put them in the right column and move the live
                    // cards under the grid, so every card is whole on the
                    // first screen. Larger windows keep the usual layout.
                    let side_rect = Rect::from_min_size(
                        egui::pos2(page_left + content_w - SIDE_COL, top),
                        Vec2::new(SIDE_COL, available),
                    );
                    let mut side = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(side_rect)
                            .layout(Layout::top_down(Align::Min)),
                    );
                    side.set_width(SIDE_COL);
                    self.week_card(&mut side);
                    side.add_space(GAP_LG);
                    self.heatmap_card(&mut side);
                    let weekly_bottom = side.min_rect().bottom();

                    ui.add_space(GAP_SM);
                    let row_space = (fold - ui.cursor().min.y).max(0.0);
                    let live_h: f32 = 122.0;
                    let most_rows = (((row_space - 54.0) / 30.0).floor() as usize).clamp(1, 6);
                    let row_h = live_h.max(54.0 + 30.0 * most_rows as f32);
                    let row_col = ((used - GAP_LG) / 2.0).max(240.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.allocate_ui_with_layout(
                            Vec2::new(row_col, row_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(row_col);
                                self.now_card(ui, &live);
                            },
                        );
                        ui.add_space(GAP_LG);
                        ui.allocate_ui_with_layout(
                            Vec2::new(row_col, row_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(row_col);
                                self.top_games_card(ui, &games, most_rows);
                            },
                        );
                    });
                    let left_bottom = ui.cursor().min.y;
                    if weekly_bottom > left_bottom {
                        ui.allocate_space(Vec2::new(0.0, weekly_bottom - left_bottom));
                    }
                } else {
                    let mut side_bottom = grid_bottom;
                    if wide {
                        // Side column pinned to the page's right edge, so its cards
                        // end on the same line as the totals strip at every width.
                        let side_rect = Rect::from_min_size(
                            egui::pos2(page_left + content_w - SIDE_COL, top),
                            Vec2::new(SIDE_COL, 640.0),
                        );
                        let mut side = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(side_rect)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        side.set_width(SIDE_COL);
                        // The side column fits the cards that the first screen can
                        // hold. Live is 122 px, the most-played card is 116 px plus
                        // 30 px a row. The rest of the rows stay out instead of
                        // being cut.
                        let side_space = (fold - top - 26.0).max(0.0);
                        let side_gap = GAP_SM;
                        let mut show_live = side_space >= 122.0 + side_gap + 116.0;
                        let mut most_space = if show_live {
                            side_space - 122.0 - side_gap
                        } else {
                            side_space
                        };
                        let mut most_limit =
                            (((most_space - 116.0) / 30.0).floor() as usize).clamp(1, 6);
                        // A live card and a single leaderboard row is a poor trade.
                        // At that size the leaderboard wins and the sidebar shows
                        // IDLE.
                        if show_live && most_limit < 2 {
                            show_live = false;
                            most_space = side_space;
                            most_limit =
                                (((most_space - 116.0) / 30.0).floor() as usize).clamp(1, 6);
                        }
                        self.side_cards(&mut side, &live, &games, most_limit, show_live);
                        side_bottom = side.min_rect().bottom();
                    } else {
                        // At 640 the side cards sit under the grid and use the full
                        // page width. No card can overlap the posters.
                        ui.add_space(GAP_LG);
                        self.side_cards(ui, &live, &games, 6, true);
                    }
                    // Start the weekly cards at the grid bottom, not below the
                    // taller side column. At 1920 one poster row leaves no gap.
                    ui.add_space(GAP_LG);
                    if home_more_columns(content_w) == 2 {
                        let more_gap = GAP_LG;
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.allocate_ui_with_layout(
                                Vec2::new(more_col, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(more_col);
                                    self.week_card(ui);
                                },
                            );
                            ui.add_space(more_gap);
                            ui.allocate_ui_with_layout(
                                Vec2::new(more_col, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(more_col);
                                    self.heatmap_card(ui);
                                },
                            );
                        });
                    } else {
                        // Two 240 px cards cannot fit a 368 px page. Stack them.
                        self.week_card(ui);
                        ui.add_space(GAP_LG);
                        self.heatmap_card(ui);
                    }
                    if wide && side_bottom > ui.cursor().min.y {
                        ui.allocate_space(Vec2::new(0.0, side_bottom - ui.cursor().min.y));
                    }
                }
                ui.add_space(GAP_SM);
            });
    }

    fn totals_strip(&mut self, ui: &mut Ui) {
        let cells = [
            ("Today", self.cache.today_seconds, true),
            ("This week", self.cache.week.total_seconds, true),
            (
                self.cache.period.label.as_str(),
                self.cache.period.total_seconds,
                false,
            ),
            ("Sessions", self.cache.history.len() as i64, false),
        ];
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let width = ui.available_width();
            let notes = [
                format!("{} tracked", self.shared.tracked_games().len()),
                count_label(self.cache.week_sessions, "session", "sessions"),
                format!(
                    "{} active days · avg {}",
                    self.cache
                        .period
                        .buckets
                        .iter()
                        .filter(|b| b.seconds > 0)
                        .count(),
                    fmt_duration(self.cache.period.avg_per_day, false)
                ),
                count_label(self.cache.game_totals.len(), "title", "titles"),
            ];
            let cols = totals_columns(width);
            let gap = GAP_LG;
            let cell_w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).max(100.0);
            for (row_index, row) in cells.chunks(cols).enumerate() {
                if row_index > 0 {
                    ui.add_space(GAP_SM);
                }
                ui.horizontal(|ui| {
                    // The explicit gaps below are the only gaps. The default item
                    // spacing would add 24 px and push the banner past the margin.
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (index, (label, seconds, primary)) in row.iter().enumerate() {
                        if index > 0 {
                            ui.add_space(gap);
                        }
                        // Exact width, so cells keep the same left edges even
                        // when one value is short.
                        let (cell_rect, _) =
                            ui.allocate_exact_size(Vec2::new(cell_w, 64.0), Sense::hover());
                        let mut cell = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(cell_rect)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        cell.spacing_mut().item_spacing.y = 0.0;
                        cell.label(mono_label(label.to_uppercase(), 8.0));
                        cell.add_space(GAP_XS);
                        let text = if *label == "Sessions" {
                            seconds.to_string()
                        } else {
                            fmt_duration(*seconds, false)
                        };
                        cell.label(
                            RichText::new(text)
                                .font(mono_semibold(24.0))
                                .color(if *primary { accent() } else { text_color() }),
                        );
                        cell.add_space(GAP_XS);
                        let note_index = row_index * cols + index;
                        cell.add(
                            egui::Label::new(
                                RichText::new(notes[note_index].clone())
                                    .font(FontId::proportional(10.0))
                                    .color(faint_color()),
                            )
                            .truncate(),
                        );
                    }
                });
            }
        });
    }

    fn tile_grid(&mut self, ui: &mut Ui, games: &[(String, i64)], tile_w: f32, cols: usize) {
        let gap = GAP_LG;
        let mut index = 0;
        while index < games.len() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for _ in 0..cols {
                    let Some((name, seconds)) = games.get(index) else {
                        break;
                    };
                    self.tile(ui, tile_w, name, *seconds);
                    index += 1;
                }
            });
            ui.add_space(gap);
        }
    }

    fn tile(&mut self, ui: &mut Ui, width: f32, game: &str, seconds: i64) {
        let poster_h = poster_height(width);
        let total_h = poster_h + GAP_SM + TILE_NAME_H;
        ui.allocate_ui_with_layout(
            Vec2::new(width, total_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(width);
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(width, poster_h), Sense::click());
                if ui.is_rect_visible(rect) {
                    let texture = self.poster(ui.ctx(), game);
                    match texture {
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
                        None => placeholder(ui, rect, game, poster_h),
                    }
                    let label = fmt_duration(seconds, false);
                    let font = mono_semibold(10.0);
                    let text_w = ui
                        .painter()
                        .layout_no_wrap(label.clone(), font.clone(), accent())
                        .size()
                        .x;
                    let pill = Rect::from_min_size(
                        egui::pos2(rect.left() + GAP_SM, rect.bottom() - GAP_SM - 22.0),
                        Vec2::new(text_w + GAP_MD, 22.0),
                    );
                    ui.painter()
                        .rect_filled(pill, GAP_XS, with_alpha(bg(), 224));
                    ui.painter()
                        .text(pill.center(), Align2::CENTER_CENTER, label, font, accent());
                }
                ui.add_space(GAP_SM);
                let title_font = poster_title_font(ui, game, width);
                ui.add(
                    egui::Label::new(RichText::new(game).font(title_font).color(text_color()))
                        .truncate(),
                );
                if response.clicked() || crate::ui_theme::activated(ui, &response) {
                    self.search = game.to_string();
                    self.screen = Screen::Sessions;
                }
            },
        );
    }

    fn side_cards(
        &mut self,
        ui: &mut Ui,
        live: &[LiveSession],
        games: &[(String, i64)],
        limit: usize,
        show_live: bool,
    ) {
        section_meta(ui, "Live", "");
        ui.add_space(GAP_MD);
        if show_live {
            self.now_card(ui, live);
            ui.add_space(GAP_SM);
        }
        self.top_games_card(ui, games, limit);
    }

    fn now_card(&self, ui: &mut Ui, live: &[LiveSession]) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                live_dot(ui, !live.is_empty());
                ui.add_space(GAP_SM);
                ui.label(mono_label(
                    if live.is_empty() {
                        "IDLE"
                    } else {
                        "NOW PLAYING"
                    },
                    8.0,
                ));
            });
            ui.add_space(GAP_MD);
            let heading = live
                .first()
                .map(|session| session.game.as_str())
                .unwrap_or("No game running");
            ui.add(
                egui::Label::new(RichText::new(heading).font(display_font(16.0)).color(
                    if live.is_empty() {
                        muted_color()
                    } else {
                        text_color()
                    },
                ))
                .truncate(),
            );
            ui.add_space(GAP_SM);
            match live.first() {
                Some(session) => {
                    let elapsed = parse_iso(&session.start)
                        .map(|start| (utcnow() - start).num_seconds().max(0))
                        .unwrap_or(0);
                    ui.horizontal(|ui| {
                        badge(ui, &session.store);
                        ui.add_space(GAP_SM);
                        ui.label(
                            RichText::new(fmt_duration(elapsed, true))
                                .font(mono_semibold(12.0))
                                .color(accent()),
                        );
                    });
                }
                None => {
                    ui.label(
                        RichText::new("Detection runs in the background.")
                            .font(FontId::proportional(10.5))
                            .color(faint_color()),
                    );
                }
            }
            if live.len() > 1 {
                ui.add_space(GAP_SM);
                ui.label(mono_label(
                    format!("+ {} MORE RUNNING", live.len() - 1),
                    7.5,
                ));
            }
        });
    }

    fn top_games_card(&self, ui: &mut Ui, games: &[(String, i64)], limit: usize) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                section(ui, "Most played");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(mono_label(
                        self.cache.period.kind.label().to_uppercase(),
                        7.5,
                    ));
                });
            });
            ui.add_space(GAP_MD);
            if games.is_empty() {
                ui.label(mono_label("NOTHING YET", 8.0));
                return;
            }
            let max = games.first().map(|entry| entry.1).unwrap_or(1).max(1);
            for (name, seconds) in games.iter().take(limit) {
                kv_row(
                    ui,
                    20.0,
                    name,
                    FontId::proportional(11.5),
                    text_color(),
                    &fmt_duration(*seconds, false),
                    mono_semibold(10.0),
                    text_color(),
                );
                let fraction = *seconds as f32 / max as f32;
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
                ui.painter().rect_filled(rect, 1.0, with_alpha(line(), 160));
                let filled = Rect::from_min_size(
                    rect.min,
                    Vec2::new(rect.width() * fraction.clamp(0.0, 1.0), rect.height()),
                );
                ui.painter().rect_filled(filled, 1.0, accent());
                ui.add_space(GAP_SM);
            }
        });
    }

    fn week_card(&self, ui: &mut Ui) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                section(ui, "This week");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(fmt_duration(self.cache.week.total_seconds, false))
                            .font(mono_semibold(12.0))
                            .color(accent()),
                    );
                });
            });
            ui.add_space(GAP_MD);
            mini_bars(ui, &self.cache.week.buckets);
            bucket_labels(ui, &self.cache.week.buckets);
            ui.add_space(GAP_SM);
            let delta = self.cache.period.total_seconds - self.cache.previous_total;
            let delta_text = format!(
                "{} VS PREVIOUS",
                if delta >= 0 {
                    format!("+{}", fmt_duration(delta, false))
                } else {
                    format!("-{}", fmt_duration(-delta, false))
                }
            );
            kv_row(
                ui,
                14.0,
                &count_label(self.cache.week_sessions, "SESSION", "SESSIONS"),
                mono(7.5),
                muted_color(),
                &delta_text,
                mono(7.5),
                faint_color(),
            );
        });
    }

    fn heatmap_card(&self, ui: &mut Ui) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section(ui, "Last 12 weeks");
            ui.add_space(GAP_MD);
            draw_heatmap(ui, &self.cache.heatmap);
            if !self.cache.store_totals.is_empty() {
                ui.add_space(GAP_MD);
                for (store, seconds) in self.cache.store_totals.iter().take(3) {
                    kv_row(
                        ui,
                        18.0,
                        store,
                        FontId::proportional(11.0),
                        muted_color(),
                        &fmt_duration(*seconds, false),
                        mono_semibold(9.5),
                        text_color(),
                    );
                }
            }
            ui.add_space(GAP_SM);
            ui.label(mono_label(
                format!(
                    "STREAK {} · GOAL {}M",
                    self.cache.streak,
                    self.shared.config().daily_goal_minutes
                ),
                7.5,
            ));
        });
    }
}
