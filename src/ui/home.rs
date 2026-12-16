use super::posters::*;
use super::widgets::*;
use super::*;

/// The recap header stacks earlier than the old home page, so the period
/// controls and Refresh stay whole on smaller desktop windows.
pub(super) fn home_header_stacked(width: f32) -> bool {
    width < 900.0
}

/// At the smallest supported window the six controls need two rows.
pub(super) fn home_controls_split(width: f32) -> bool {
    width < 560.0
}

/// Dense poster grid: smaller tiles so a month of games fits in a tight block.
fn dense_layout(width: f32, count: usize) -> (usize, f32) {
    let gap = GAP_MD;
    let fit = (((width + gap) / (92.0 + gap)).floor() as usize).clamp(2, 10);
    let cols = fit.min(count.max(2));
    let tile = ((width - gap * (cols as f32 - 1.0)) / cols as f32).clamp(78.0, 190.0);
    (cols, tile)
}

/// The soft card frame adds 12 px padding and a 1 px stroke on each side.
pub(super) const STAT_CARD_CHROME: f32 = (GAP_MD + 1.0) * 2.0;

pub(super) fn recap_stat_card_width(width: f32) -> f32 {
    ((width - GAP_SM * 3.0) / 4.0).max(78.0)
}

pub(super) fn recap_stat_inner_width(card_w: f32) -> f32 {
    (card_w - STAT_CARD_CHROME).max(40.0)
}

impl GameHoursApp {
    pub(super) fn home(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("recap-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let content_w = page_content_width(ui.ctx().content_rect().width());
                ui.set_width(content_w);
                self.page_header(
                    ui,
                    "RECAP",
                    "Game Hours",
                    "Your play time, wrapped up from real sessions.",
                );
                ui.add_space(GAP_LG);
                self.recap_hero(ui, content_w);
                ui.add_space(GAP_MD);
                self.recap_mood_line(ui, content_w);
                ui.add_space(GAP_LG);
                if !self.cache.recap.has_sessions {
                    self.recap_empty(ui);
                    return;
                }
                self.recap_stats(ui, content_w);
                ui.add_space(GAP_LG);
                self.recap_bars(ui, content_w);
                ui.add_space(GAP_LG);
                self.recap_games(ui, content_w);
                ui.add_space(GAP_LG);
                self.recap_insights(ui, content_w);
                ui.add_space(GAP_LG);
                ui.label(
                    RichText::new(
                        "Finished, average rating, mood tags and five-star games use only the entries you added. Nothing is filled in for you.",
                    )
                    .font(FontId::proportional(10.0))
                    .color(faint_color()),
                );
                ui.add_space(GAP_XL);
            });
    }

    fn recap_hero(&mut self, ui: &mut Ui, width: f32) {
        let height = if width < 520.0 { 196.0 } else { 236.0 };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, RADIUS, panel());
        let top_game = self.cache.recap.games.first().map(|(name, _)| name.clone());
        if let Some(game) = top_game {
            if let Some(texture) = self.artwork(ui.ctx(), &game) {
                let uv = crop_uv(&texture, rect.width() / rect.height());
                painter.image(
                    texture.id(),
                    rect,
                    uv,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 170),
                );
            }
        }
        // A dark layer keeps the words readable over any hero art.
        painter.rect_filled(rect, RADIUS, with_alpha(bg(), 150));
        painter.rect_stroke(
            rect,
            RADIUS,
            Stroke::new(1.0_f32, line()),
            StrokeKind::Inside,
        );
        let pad = if width < 520.0 { GAP_LG } else { GAP_XL };
        let device = self.shared.upload.device_name();
        painter.text(
            rect.left_top() + Vec2::new(pad, pad),
            Align2::LEFT_TOP,
            "GAME HOURS · RECAP",
            mono_medium(8.5),
            accent(),
        );
        painter.text(
            rect.left_top() + Vec2::new(pad, pad + 18.0),
            Align2::LEFT_TOP,
            format!("Played by {device}"),
            display_font(if width < 520.0 { 15.0 } else { 19.0 }),
            text_color(),
        );
        let big_size = if width < 520.0 { 42.0 } else { 58.0 };
        painter.text(
            rect.left_bottom() + Vec2::new(pad, -pad - 22.0),
            Align2::LEFT_BOTTOM,
            crate::recap::format_hours_big(self.cache.recap.total_seconds),
            display_font(big_size),
            text_color(),
        );
        painter.text(
            rect.left_bottom() + Vec2::new(pad, -pad),
            Align2::LEFT_BOTTOM,
            format!(
                "TOTAL PLAY TIME · {} · {}",
                self.cache.period.label.to_uppercase(),
                fmt_duration(self.cache.recap.total_seconds, true).to_uppercase()
            ),
            mono_medium(8.0),
            muted_color(),
        );
    }

    fn recap_mood_line(&mut self, ui: &mut Ui, width: f32) {
        let recap = &self.cache.recap;
        let change = match (recap.change_percent, recap.previous_seconds) {
            (Some(percent), _) if percent >= 0 => {
                format!("+{percent}% vs {}", recap.previous_label)
            }
            (Some(percent), _) => format!("{percent}% vs {}", recap.previous_label),
            (None, _) => format!("No play time in {}", recap.previous_label),
        };
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            ui.label(
                RichText::new(&recap.mood_headline)
                    .font(display_font(if width < 520.0 { 15.0 } else { 19.0 }))
                    .color(text_color()),
            );
            ui.add_space(GAP_SM);
            badge(ui, &change);
        });
        if recap.tagged_sessions > 0 {
            ui.add_space(GAP_XS);
            ui.label(
                RichText::new(format!(
                    "Based on {} tagged {}.",
                    recap.tagged_sessions,
                    if recap.tagged_sessions == 1 {
                        "session"
                    } else {
                        "sessions"
                    }
                ))
                .font(mono(8.5))
                .color(faint_color()),
            );
        }
    }

    fn recap_empty(&mut self, ui: &mut Ui) {
        let label = self.cache.period.label.clone();
        let kind = self.kind;
        soft_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(GAP_LG);
                ui.label(
                    RichText::new(format!("No sessions in {label}"))
                        .font(display_font(16.0))
                        .color(text_color()),
                );
                ui.add_space(GAP_SM);
                ui.label(
                    RichText::new(match kind {
                        PeriodKind::Weekly => "Start or stop a session on the Track screen, or play a tracked game. Your week appears here as soon as a session ends.",
                        PeriodKind::Monthly => "Start or stop a session on the Track screen, or play a tracked game. Your month appears here as soon as a session ends.",
                        PeriodKind::Yearly => "Start or stop a session on the Track screen, or play a tracked game. Your year appears here as soon as a session ends.",
                    })
                    .font(FontId::proportional(11.0))
                    .color(muted_color()),
                );
                ui.add_space(GAP_MD);
                if primary_button(ui, "Go to Track").clicked() {
                    self.screen = Screen::Track;
                }
                ui.add_space(GAP_LG);
            });
        });
    }

    fn recap_stats(&mut self, ui: &mut Ui, width: f32) {
        let recap = &self.cache.recap;
        let rating = recap
            .average_rating
            .map(|value| format!("{value:.1}"))
            .unwrap_or_else(|| "—".into());
        let stats = [
            ("Games played", recap.games_played.to_string(), ""),
            ("Finished", recap.finished.to_string(), "marked by you"),
            (
                "Average rating",
                rating,
                if recap.rated_count > 0 {
                    "out of 5"
                } else {
                    "no ratings yet"
                },
            ),
            (
                "Mood tags",
                recap.tagged_sessions.to_string(),
                "tagged sessions",
            ),
        ];
        let gap = GAP_SM;
        let card_w = recap_stat_card_width(width);
        let inner_w = recap_stat_inner_width(card_w);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (label, value, note) in stats {
                ui.allocate_ui_with_layout(
                    Vec2::new(card_w, 78.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(card_w);
                        soft_frame().show(ui, |ui| {
                            ui.set_width(inner_w);
                            ui.label(mono_label(label.to_uppercase(), 7.5));
                            ui.add_space(GAP_XS);
                            ui.label(
                                RichText::new(value)
                                    .font(display_font(22.0))
                                    .color(text_color()),
                            );
                            if !note.is_empty() {
                                ui.label(RichText::new(note).font(mono(7.0)).color(faint_color()));
                            }
                        });
                    },
                );
            }
        });
    }

    fn recap_bars(&mut self, ui: &mut Ui, width: f32) {
        let recap = &self.cache.recap;
        let buckets = self.cache.period.buckets.clone();
        let busiest = recap.busiest;
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                section(ui, "Play time rhythm");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some((index, seconds)) = busiest {
                        if let Some(bucket) = buckets.get(index) {
                            ui.label(
                                RichText::new(format!(
                                    "Busiest: {} · {}",
                                    bucket.label,
                                    fmt_duration(seconds, false)
                                ))
                                .font(mono_medium(8.5))
                                .color(accent()),
                            );
                        }
                    }
                });
            });
            ui.add_space(GAP_MD);
            let height = 156.0;
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
            let painter = ui.painter_at(rect);
            let count = buckets.len().max(1);
            let slot = rect.width() / count as f32;
            let max = buckets
                .iter()
                .map(|bucket| bucket.seconds)
                .max()
                .unwrap_or(0)
                .max(1);
            let label_h = 16.0;
            let chart_h = (height - label_h).max(10.0);
            let step = (count / 8).max(1);
            for (index, bucket) in buckets.iter().enumerate() {
                let bar_w = (slot * 0.6).clamp(3.0, 18.0);
                let h = if bucket.seconds > 0 {
                    ((bucket.seconds as f32 / max as f32) * (chart_h - 2.0)).max(3.0)
                } else {
                    0.0
                };
                let x = rect.left() + index as f32 * slot + (slot - bar_w) / 2.0;
                if h > 0.0 {
                    let bar = Rect::from_min_max(
                        egui::pos2(x, rect.top() + chart_h - h),
                        egui::pos2(x + bar_w, rect.top() + chart_h),
                    );
                    let color = if busiest.map(|(hit, _)| hit) == Some(index) {
                        accent()
                    } else {
                        with_alpha(accent(), 78)
                    };
                    painter.rect_filled(bar, 2.0, color);
                }
                if index == 0
                    || index + 1 == count
                    || busiest.map(|(hit, _)| hit) == Some(index)
                    || count <= 12
                    || index % step == 0
                {
                    painter.text(
                        egui::pos2(
                            rect.left() + index as f32 * slot + slot / 2.0,
                            rect.bottom() - 6.0,
                        ),
                        Align2::CENTER_CENTER,
                        truncate(&bucket.label, 5),
                        mono(7.0),
                        if busiest.map(|(hit, _)| hit) == Some(index) {
                            accent()
                        } else {
                            faint_color()
                        },
                    );
                }
            }
        });
    }

    fn recap_games(&mut self, ui: &mut Ui, width: f32) {
        let games = self.cache.recap.games.clone();
        let (cols, tile_w) = dense_layout(width - 32.0, games.len());
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            section_meta(
                ui,
                "Every game played",
                &count_label(games.len(), "title", "titles"),
            );
            ui.add_space(GAP_MD);
            let mut index = 0;
            while index < games.len() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP_MD;
                    for _ in 0..cols {
                        let Some((name, seconds)) = games.get(index) else {
                            break;
                        };
                        self.recap_tile(ui, tile_w, name, *seconds);
                        index += 1;
                    }
                });
                ui.add_space(GAP_MD);
            }
        });
    }

    fn recap_tile(&mut self, ui: &mut Ui, width: f32, game: &str, seconds: i64) {
        let poster_h = (width * 4.0 / 3.0).round();
        let total_h = poster_h + GAP_SM + TILE_NAME_H;
        ui.allocate_ui_with_layout(
            Vec2::new(width, total_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(width);
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(width, poster_h), Sense::click());
                if ui.is_rect_visible(rect) {
                    match self.poster(ui.ctx(), game) {
                        Some(texture) => {
                            let uv = crop_uv(&texture, rect.width() / rect.height());
                            ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
                        }
                        None => placeholder(ui, rect, game, poster_h),
                    }
                    ui.painter().rect_stroke(
                        rect,
                        GAP_XS,
                        Stroke::new(1.0_f32, line()),
                        StrokeKind::Inside,
                    );
                    let label = fmt_duration(seconds, false);
                    let font = mono_semibold(8.5);
                    let text_w = ui
                        .painter()
                        .layout_no_wrap(label.clone(), font.clone(), accent())
                        .size()
                        .x;
                    let pill = Rect::from_min_size(
                        egui::pos2(rect.left() + 6.0, rect.bottom() - 24.0),
                        Vec2::new(text_w + 12.0, 18.0),
                    );
                    ui.painter()
                        .rect_filled(pill, GAP_XS, with_alpha(bg(), 224));
                    ui.painter()
                        .text(pill.center(), Align2::CENTER_CENTER, label, font, accent());
                }
                ui.add_space(6.0);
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

    fn recap_insights(&mut self, ui: &mut Ui, width: f32) {
        let recap = self.cache.recap.clone();
        let side_by_side = width >= 720.0;
        let panel_w = if side_by_side {
            (width - GAP_LG) / 2.0
        } else {
            width
        };
        if side_by_side {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP_LG;
                ui.allocate_ui_with_layout(
                    Vec2::new(panel_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(panel_w);
                        self.recap_mood_panel(ui, panel_w, &recap);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(panel_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(panel_w);
                        self.recap_star_panel(ui, panel_w, &recap);
                    },
                );
            });
        } else {
            self.recap_mood_panel(ui, panel_w, &recap);
            ui.add_space(GAP_LG);
            self.recap_star_panel(ui, panel_w, &recap);
        }
    }

    fn recap_mood_panel(&mut self, ui: &mut Ui, width: f32, recap: &RecapSummary) {
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            section(ui, "How it felt");
            ui.add_space(GAP_SM);
            if recap.tagged_sessions == 0 {
                ui.label(
                    RichText::new(
                        "No mood tags in this period yet. After a session, pick moods in its review to fill this chart.",
                    )
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
                );
                ui.add_space(GAP_MD);
                return;
            }
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 214.0), Sense::hover());
            let painter = ui.painter_at(rect);
            let center = rect.center();
            let radius = (rect.width().min(rect.height()) * 0.32).max(34.0);
            let tau = std::f32::consts::TAU;
            let point = |index: usize, frac: f32| -> egui::Pos2 {
                let angle = -std::f32::consts::FRAC_PI_2 + index as f32 * tau / 5.0;
                egui::pos2(
                    center.x + radius * frac * angle.cos(),
                    center.y + radius * frac * angle.sin(),
                )
            };
            for level in [0.25_f32, 0.5, 0.75, 1.0] {
                let ring: Vec<egui::Pos2> = (0..5).map(|i| point(i, level)).collect();
                painter.add(egui::Shape::closed_line(
                    ring,
                    Stroke::new(1.0_f32, with_alpha(line(), 170)),
                ));
            }
            for index in 0..5 {
                painter.line_segment(
                    [center, point(index, 1.0)],
                    Stroke::new(1.0_f32, with_alpha(line(), 150)),
                );
            }
            let polygon: Vec<egui::Pos2> = (0..5)
                .map(|index| {
                    let frac = (recap.mood_percent[index] as f32 / 100.0).max(0.03);
                    point(index, frac)
                })
                .collect();
            painter.add(egui::Shape::convex_polygon(
                polygon.clone(),
                with_alpha(accent(), 80),
                Stroke::new(1.8_f32, accent()),
            ));
            for (index, pos) in polygon.iter().enumerate() {
                painter.circle_filled(*pos, 3.0, accent());
                let angle = -std::f32::consts::FRAC_PI_2 + index as f32 * tau / 5.0;
                let label_pos = egui::pos2(
                    center.x + (radius + 22.0) * angle.cos(),
                    center.y + (radius + 16.0) * angle.sin(),
                );
                painter.text(
                    label_pos,
                    Align2::CENTER_CENTER,
                    crate::recap::MOODS[index].to_uppercase(),
                    mono_medium(7.5),
                    muted_color(),
                );
            }
            ui.add_space(GAP_SM);
            for (mood, percent) in crate::recap::MOODS.iter().zip(recap.mood_percent.iter()) {
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                    ui.painter().circle_filled(
                        dot.center(),
                        3.0,
                        with_alpha(accent(), 70u8.saturating_add(*percent)),
                    );
                    ui.label(
                        RichText::new(*mood)
                            .font(mono_medium(9.0))
                            .color(text_color()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}%", percent))
                                .font(mono_semibold(9.0))
                                .color(accent()),
                        );
                    });
                });
            }
            ui.add_space(GAP_SM);
        });
    }

    fn recap_star_panel(&mut self, ui: &mut Ui, width: f32, recap: &RecapSummary) {
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            section(ui, "Five-star games");
            ui.add_space(GAP_SM);
            if recap.five_star.is_empty() {
                ui.label(
                    RichText::new(
                        "No five-star games in this period yet. Rate a session 5 out of 5 in its review to put the game here.",
                    )
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
                );
                return;
            }
            let star_games: Vec<(String, i64)> = recap
                .five_star
                .iter()
                .map(|name| {
                    let seconds = recap
                        .games
                        .iter()
                        .find(|(game, _)| game == name)
                        .map(|(_, seconds)| *seconds)
                        .unwrap_or(0);
                    (name.clone(), seconds)
                })
                .collect();
            let tile_w = 104.0;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(GAP_MD, GAP_MD);
                for (name, seconds) in &star_games {
                    ui.allocate_ui_with_layout(
                        Vec2::new(tile_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(tile_w);
                            let poster_h = poster_height(tile_w);
                            let (rect, response) =
                                ui.allocate_exact_size(Vec2::new(tile_w, poster_h), Sense::click());
                            if ui.is_rect_visible(rect) {
                                match self.poster(ui.ctx(), name) {
                                    Some(texture) => {
                                        let uv = crop_uv(&texture, rect.width() / rect.height());
                                        ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
                                    }
                                    None => placeholder(ui, rect, name, poster_h),
                                }
                                ui.painter().rect_stroke(
                                    rect,
                                    GAP_XS,
                                    Stroke::new(1.0_f32, line()),
                                    StrokeKind::Inside,
                                );
                            }
                            ui.add_space(6.0);
                            let font = poster_title_font(ui, name, tile_w);
                            ui.add(
                                egui::Label::new(RichText::new(name).font(font).color(text_color()))
                                    .truncate(),
                            );
                            ui.label(
                                RichText::new(format!("★ 5 · {}", fmt_duration(*seconds, false)))
                                    .font(mono(7.5))
                                    .color(accent()),
                            );
                            if response.clicked() || crate::ui_theme::activated(ui, &response) {
                                self.search = name.clone();
                                self.screen = Screen::Sessions;
                            }
                        },
                    );
                }
            });
            ui.add_space(GAP_MD);
        });
    }
}
