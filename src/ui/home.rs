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
    let fit = (((width + gap) / (96.0 + gap)).floor() as usize).clamp(2, 10);
    let cols = fit.min(count.max(2));
    let tile = ((width - gap * (cols as f32 - 1.0)) / cols as f32).clamp(80.0, 190.0);
    (cols, tile)
}

/// Every KPI strip cell shares one height, whatever its note says.
pub(super) const STAT_CARD_H: f32 = 104.0;

/// Four KPI columns in one strip when there is room; a 2×2 grid on narrow
/// windows so labels and notes never get clipped.
pub(super) fn recap_stat_columns(width: f32) -> usize {
    if width >= 600.0 {
        4
    } else {
        2
    }
}

#[allow(dead_code)]
pub(super) fn recap_stat_card_width(width: f32) -> f32 {
    let cols = recap_stat_columns(width) as f32;
    ((width - GAP_MD * (cols - 1.0)) / cols).max(78.0)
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
                    "Your recap",
                    "Your play time, wrapped up from real sessions.",
                );
                ui.add_space(GAP_LG);
                self.update_banner(ui);
                if !self.cache.recap.has_sessions {
                    self.recap_hero(ui, content_w);
                    ui.add_space(GAP_MD);
                    self.recap_mood_line(ui, content_w);
                    ui.add_space(GAP_LG);
                    self.recap_empty(ui);
                    return;
                }
                self.recap_top(ui, content_w);
                ui.add_space(GAP_MD);
                self.recap_mood_line(ui, content_w);
                ui.add_space(GAP_LG);
                self.recap_stats(ui, content_w);
                ui.add_space(GAP_LG);
                self.recap_charts(ui, content_w);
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

    /// Hero panel on the left, "Period at a glance" card on the right.
    fn recap_top(&mut self, ui: &mut Ui, width: f32) {
        if width >= 780.0 {
            let gap = GAP_LG;
            let hero_w = ((width - gap) * 0.585).floor();
            let side_w = width - gap - hero_w;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    Vec2::new(hero_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(hero_w);
                        self.recap_hero(ui, hero_w);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(side_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(side_w);
                        self.recap_glance(ui, side_w);
                    },
                );
            });
        } else {
            self.recap_hero(ui, width);
            ui.add_space(GAP_MD);
            self.recap_glance(ui, width);
        }
    }

    fn recap_hero(&mut self, ui: &mut Ui, width: f32) {
        let height = if width < 520.0 { 200.0 } else { 228.0 };
        let panel_rect = hero_panel(ui, Vec2::new(width, height)).rect;
        let painter = ui.painter_at(panel_rect);
        let pad = if width < 520.0 { GAP_LG } else { GAP_XL };
        let top_game = self.cache.recap.games.first().map(|(name, _)| name.clone());
        if let Some(game) = top_game {
            if let Some(texture) = self.artwork(ui.ctx(), &game) {
                let poster_w = if width < 520.0 { 0.0 } else { 86.0 };
                if poster_w > 0.0 {
                    let poster = Rect::from_min_size(
                        egui::pos2(panel_rect.right() - pad - poster_w, panel_rect.top() + pad),
                        Vec2::new(poster_w, poster_w * 4.0 / 3.0),
                    );
                    let uv = crop_uv(&texture, poster.width() / poster.height());
                    painter.image(
                        texture.id(),
                        poster,
                        uv,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 235),
                    );
                    painter.rect_stroke(
                        poster,
                        12.0,
                        Stroke::new(1.0_f32, with_alpha(line(), 200)),
                        StrokeKind::Inside,
                    );
                }
            }
        }
        let device = self.shared.upload.device_name();
        paint_icon(
            ui,
            Rect::from_min_size(
                panel_rect.left_top() + Vec2::new(pad, pad + 1.0),
                Vec2::splat(13.0),
            ),
            "sparkles",
            accent(),
        );
        painter.text(
            panel_rect.left_top() + Vec2::new(pad + 19.0, pad + 8.0),
            Align2::LEFT_CENTER,
            "TOTAL PLAY TIME",
            mono_medium(8.5),
            accent(),
        );
        painter.text(
            panel_rect.left_top() + Vec2::new(pad, pad + 24.0),
            Align2::LEFT_TOP,
            format!("Played by {device}"),
            FontId::new(11.5, egui::FontFamily::Proportional),
            muted_color(),
        );
        let big_size = if width < 520.0 { 42.0 } else { 56.0 };
        let total_text = crate::recap::format_hours_big(self.cache.recap.total_seconds);
        painter.text(
            panel_rect.left_bottom() + Vec2::new(pad, -pad - 40.0),
            Align2::LEFT_BOTTOM,
            total_text,
            display_font(big_size),
            text_color(),
        );
        painter.text(
            panel_rect.left_bottom() + Vec2::new(pad, -pad - 12.0),
            Align2::LEFT_BOTTOM,
            format!(
                "{} · {}",
                self.cache.period.label,
                fmt_duration(self.cache.recap.total_seconds, true)
            ),
            mono_medium(8.5),
            muted_color(),
        );
        // Share bar of the top games, from real period values only.
        let total_seconds = self.cache.recap.total_seconds.max(1) as f32;
        let games = &self.cache.recap.games;
        if width >= 520.0 && !games.is_empty() {
            let bar_w = (panel_rect.width() - pad * 2.0 - 110.0).max(120.0);
            let segments: Vec<(f32, Color32, String, String)> = games
                .iter()
                .take(4)
                .enumerate()
                .map(|(index, (name, seconds))| {
                    let color = if index == 0 {
                        accent()
                    } else {
                        with_alpha(accent(), (150_i32 - index as i32 * 30).max(60) as u8)
                    };
                    (
                        *seconds as f32 / total_seconds,
                        color,
                        name.clone(),
                        fmt_duration(*seconds, false),
                    )
                })
                .collect();
            let bar_rect = Rect::from_min_size(
                egui::pos2(panel_rect.left() + pad, panel_rect.bottom() - pad - 4.0),
                Vec2::new(bar_w, 6.0),
            );
            let mut x = bar_rect.left();
            for (fraction, color, _, _) in &segments {
                let w = bar_rect.width() * fraction.clamp(0.0, 1.0);
                if w > 0.5 {
                    painter.rect_filled(
                        Rect::from_min_max(
                            egui::pos2(x, bar_rect.top()),
                            egui::pos2(x + w - 1.5, bar_rect.bottom()),
                        ),
                        3.0,
                        *color,
                    );
                }
                x += w;
            }
        }
    }

    /// "Period at a glance" card, like the reference payout card: label rows
    /// with right-aligned tabular values and small status dots.
    fn recap_glance(&mut self, ui: &mut Ui, width: f32) {
        let recap = self.cache.recap.clone();
        let period = self.cache.period.clone();
        let rating = recap
            .average_rating
            .map(|value| format!("{value:.1} / 5"))
            .unwrap_or_else(|| "—".into());
        let top_label = recap
            .games
            .first()
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| "—".into());
        let rows: Vec<(&str, String, String, Color32)> = vec![
            (
                "star",
                "Average rating".into(),
                rating,
                crate::ui_theme::colors().warn,
            ),
            (
                "clock-01",
                "Busiest".into(),
                recap
                    .busiest
                    .map(|(index, seconds)| {
                        period
                            .buckets
                            .get(index)
                            .map(|bucket| {
                                format!("{} · {}", bucket.label, fmt_duration(seconds, false))
                            })
                            .unwrap_or_else(|| fmt_duration(seconds, false))
                    })
                    .unwrap_or_else(|| "—".into()),
                muted_color(),
            ),
            ("game-controller-02", "Top game".into(), top_label, accent()),
        ];
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(180.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Period at a glance")
                        .font(display_font(14.0))
                        .color(text_color()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(ui, &period.label);
                });
            });
            ui.add_space(GAP_XS);
            ui.label(
                RichText::new("Real totals from the sessions in this period.")
                    .font(FontId::proportional(10.0))
                    .color(faint_color()),
            );
            ui.add_space(GAP_MD);
            for (index, (icon_name, label, value, dot)) in rows.iter().enumerate() {
                if index > 0 {
                    let y = ui.cursor().top();
                    ui.painter().line_segment(
                        [
                            egui::pos2(ui.cursor().left(), y),
                            egui::pos2(ui.cursor().right(), y),
                        ],
                        Stroke::new(1.0_f32, with_alpha(line(), 150)),
                    );
                    ui.add_space(GAP_XS + 2.0);
                }
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
                let painter = ui.painter();
                paint_icon(
                    ui,
                    Rect::from_center_size(
                        egui::pos2(rect.left() + 7.0, rect.center().y),
                        Vec2::splat(14.0),
                    ),
                    icon_name,
                    muted_color(),
                );
                painter.text(
                    egui::pos2(rect.left() + 22.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    label.clone(),
                    FontId::new(11.5, egui::FontFamily::Proportional),
                    muted_color(),
                );
                let value_font = mono_medium(10.0);
                let value_w = painter
                    .layout_no_wrap(value.clone(), value_font.clone(), text_color())
                    .size()
                    .x;
                painter.text(
                    egui::pos2(rect.right(), rect.center().y),
                    Align2::RIGHT_CENTER,
                    value,
                    value_font,
                    text_color(),
                );
                painter.circle_filled(
                    egui::pos2(rect.right() - value_w - 10.0, rect.center().y),
                    2.8,
                    *dot,
                );
            }
            ui.add_space(GAP_XS);
        });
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
                    .font(display_font(if width < 520.0 { 15.0 } else { 18.0 }))
                    .color(text_color()),
            );
            ui.add_space(GAP_SM);
            let dot = match (recap.change_percent, recap.previous_seconds) {
                (Some(percent), _) if percent >= 0 => crate::ui_theme::colors().good,
                (Some(_), _) => crate::ui_theme::colors().bad,
                _ => muted_color(),
            };
            status_chip(ui, &change, dot);
        });
        let tagged = match recap.tagged_sessions {
            0 => String::new(),
            1 => "1 tagged session".into(),
            n => format!("{n} tagged sessions"),
        };
        let rated = match recap.rated_count {
            0 => String::new(),
            1 => "1 rated session".into(),
            n => format!("{n} rated sessions"),
        };
        let basis = match (tagged.is_empty(), rated.is_empty()) {
            (false, false) => format!("Based on {tagged} and {rated}."),
            (false, true) => format!("Based on {tagged}."),
            (true, false) => format!("Based on {rated}."),
            (true, true) => String::new(),
        };
        if !basis.is_empty() {
            ui.add_space(GAP_XS);
            ui.label(
                RichText::new(basis)
                    .font(FontId::proportional(10.0))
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
                let (tile, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                ui.painter().rect(
                    tile,
                    14.0,
                    panel(),
                    Stroke::new(1.0_f32, line()),
                    StrokeKind::Inside,
                );
                paint_icon(
                    ui,
                    Rect::from_center_size(tile.center(), Vec2::splat(19.0)),
                    "game-controller-02",
                    muted_color(),
                );
                ui.add_space(GAP_SM);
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

    /// KPI strip: one wide card with hairline dividers (reference image 2).
    /// Play time carries a change note and a sparkline, like the web recap.
    fn recap_stats(&mut self, ui: &mut Ui, width: f32) {
        let recap = &self.cache.recap;
        let period = &self.cache.period;
        let (change_note, change_color) = match (recap.change_percent, recap.previous_seconds) {
            (Some(percent), previous) if previous > 0 && percent > 0 => (
                format!("+{percent}% vs {}", recap.previous_label),
                crate::ui_theme::colors().good,
            ),
            (Some(percent), previous) if previous > 0 && percent < 0 => (
                format!("{percent}% vs {}", recap.previous_label),
                crate::ui_theme::colors().bad,
            ),
            (Some(_), previous) if previous > 0 => {
                (format!("Same as {}", recap.previous_label), faint_color())
            }
            _ => (
                format!("No play time {}", recap.previous_label),
                faint_color(),
            ),
        };
        let stats: [(&str, &str, String, String, Color32, bool); 4] = [
            (
                "clock-01",
                "Play time",
                crate::recap::format_hours_big(recap.total_seconds),
                change_note,
                change_color,
                true,
            ),
            (
                "game-controller-02",
                "Games played",
                recap.games_played.to_string(),
                count_label(
                    recap.games_played,
                    "title in this period",
                    "titles in this period",
                ),
                faint_color(),
                false,
            ),
            (
                "checkmark-badge-01",
                "Finished",
                recap.finished.to_string(),
                "marked by you".into(),
                faint_color(),
                false,
            ),
            (
                "smile",
                "Mood tags",
                recap.tagged_sessions.to_string(),
                "tagged sessions".into(),
                faint_color(),
                false,
            ),
        ];
        let cols = recap_stat_columns(width);
        let rows = stats.len().div_ceil(cols);
        let strip_h = STAT_CARD_H * rows as f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, strip_h), Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let painter = ui.painter();
        painter.rect(
            rect,
            crate::ui_theme::CARD_RADIUS,
            panel(),
            Stroke::new(1.0_f32, line()),
            StrokeKind::Inside,
        );
        let cell_w = rect.width() / cols as f32;
        let cell_h = STAT_CARD_H;
        for (index, (icon_name, label, value, note, note_color, spark)) in stats.iter().enumerate()
        {
            let col = index % cols;
            let row = index / cols;
            let cell = Rect::from_min_size(
                egui::pos2(
                    rect.left() + cell_w * col as f32,
                    rect.top() + cell_h * row as f32,
                ),
                Vec2::new(cell_w, cell_h),
            );
            if col > 0 {
                painter.line_segment(
                    [
                        egui::pos2(cell.left(), cell.top() + 16.0),
                        egui::pos2(cell.left(), cell.bottom() - 16.0),
                    ],
                    Stroke::new(1.0_f32, with_alpha(line(), 190)),
                );
            }
            if row > 0 && col == 0 {
                painter.line_segment(
                    [
                        egui::pos2(rect.left() + 14.0, cell.top()),
                        egui::pos2(rect.right() - 14.0, cell.top()),
                    ],
                    Stroke::new(1.0_f32, with_alpha(line(), 190)),
                );
            }
            let pad = 16.0;
            let spark_w = if *spark { 58.0 } else { 0.0 };
            let label_font = FontId::new(10.5, egui::FontFamily::Proportional);
            let label_text = fit_text(
                ui,
                label,
                &label_font,
                (cell_w - pad * 2.0 - 22.0).max(30.0),
            );
            painter.text(
                egui::pos2(cell.left() + pad, cell.top() + 22.0),
                Align2::LEFT_CENTER,
                label_text,
                label_font,
                muted_color(),
            );
            paint_icon(
                ui,
                Rect::from_center_size(
                    egui::pos2(cell.right() - pad - 7.0, cell.top() + 22.0),
                    Vec2::splat(14.0),
                ),
                icon_name,
                faint_color(),
            );
            let value_font = display_font(28.0);
            let value_text = fit_text(
                ui,
                value,
                &value_font,
                (cell_w - pad * 2.0 - spark_w).max(30.0),
            );
            painter.text(
                egui::pos2(cell.left() + pad, cell.top() + 58.0),
                Align2::LEFT_CENTER,
                value_text,
                value_font,
                text_color(),
            );
            let note_font = FontId::new(10.0, egui::FontFamily::Proportional);
            let note_gap = if *spark { 10.0 } else { 0.0 };
            let note_text = fit_text(
                ui,
                note,
                &note_font,
                (cell_w - pad * 2.0 - spark_w - note_gap).max(30.0),
            );
            painter.text(
                egui::pos2(cell.left() + pad, cell.bottom() - 18.0),
                Align2::LEFT_CENTER,
                note_text,
                note_font,
                *note_color,
            );
            if *spark {
                let buckets = &period.buckets;
                let shown = &buckets[buckets.len().saturating_sub(14)..];
                let peak = shown.iter().map(|bucket| bucket.seconds).max().unwrap_or(0);
                if peak > 0 {
                    let spark_rect = Rect::from_min_max(
                        egui::pos2(cell.right() - pad - spark_w, cell.bottom() - 42.0),
                        egui::pos2(cell.right() - pad, cell.bottom() - 16.0),
                    );
                    let count = shown.len().max(1);
                    let step = spark_rect.width() / count as f32;
                    let bar_w = (step - 2.0).max(1.5);
                    for (bar_index, bucket) in shown.iter().enumerate() {
                        let fraction = (bucket.seconds.max(0) as f32 / peak as f32).clamp(0.0, 1.0);
                        let bar_h = if bucket.seconds > 0 {
                            (spark_rect.height() * fraction).max(3.0)
                        } else {
                            2.0
                        };
                        let x = spark_rect.left() + step * bar_index as f32;
                        let bar = Rect::from_min_max(
                            egui::pos2(x, spark_rect.bottom() - bar_h),
                            egui::pos2(x + bar_w, spark_rect.bottom()),
                        );
                        let color = if bucket.seconds == 0 {
                            with_alpha(muted_color(), 70)
                        } else if bar_index + 1 == shown.len() {
                            accent()
                        } else {
                            with_alpha(accent(), 150)
                        };
                        painter.rect_filled(bar, 1.5, color);
                    }
                }
            }
        }
    }

    /// Rhythm chart card on the left and ranked top games on the right.
    fn recap_charts(&mut self, ui: &mut Ui, width: f32) {
        let side_by_side = width >= 860.0;
        if side_by_side {
            let gap = GAP_LG;
            let left_w = ((width - gap) * 0.63).floor();
            let right_w = width - gap - left_w;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(left_w);
                        self.recap_bars(ui, left_w);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(right_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(right_w);
                        self.recap_top_games(ui, right_w);
                    },
                );
            });
        } else {
            self.recap_bars(ui, width);
            ui.add_space(GAP_LG);
            self.recap_top_games(ui, width);
        }
    }

    fn recap_bars(&mut self, ui: &mut Ui, width: f32) {
        let recap = self.cache.recap.clone();
        let buckets = self.cache.period.buckets.clone();
        let busiest = recap.busiest;
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Play time rhythm")
                        .font(display_font(14.0))
                        .color(text_color()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some((index, seconds)) = busiest {
                        if let Some(bucket) = buckets.get(index) {
                            status_chip(
                                ui,
                                &format!(
                                    "Peak · {} · {}",
                                    bucket.label,
                                    fmt_duration(seconds, false)
                                ),
                                accent(),
                            );
                        }
                    } else {
                        badge(ui, "No play time in this period");
                    }
                });
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new(match self.kind {
                    PeriodKind::Weekly => {
                        "Time played each day this week. Hover a point for its total."
                    }
                    PeriodKind::Monthly => {
                        "Time played each day this month. Hover a point for its total."
                    }
                    PeriodKind::Yearly => {
                        "Time played each month this year. Hover a point for its total."
                    }
                })
                .font(FontId::proportional(10.0))
                .color(faint_color()),
            );
            ui.add_space(GAP_SM);
            rhythm_chart(ui, &buckets, busiest);
        });
    }

    fn recap_top_games(&mut self, ui: &mut Ui, width: f32) {
        let games = self.cache.recap.games.clone();
        let total = self.cache.recap.total_seconds.max(1) as f32;
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Top games")
                        .font(display_font(14.0))
                        .color(text_color()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(ui, &count_label(games.len(), "title", "titles"));
                });
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new("Share of play time in this period.")
                    .font(FontId::proportional(10.0))
                    .color(faint_color()),
            );
            ui.add_space(GAP_MD);
            if games.is_empty() {
                ui.label(muted("No games in this period yet."));
                return;
            }
            let top = games
                .first()
                .map(|(_, seconds)| *seconds)
                .unwrap_or(1)
                .max(1) as f32;
            for (index, (name, seconds)) in games.iter().take(6).enumerate() {
                if index > 0 {
                    ui.add_space(GAP_SM);
                }
                let share = (*seconds as f32 / top).clamp(0.0, 1.0);
                let percent = ((*seconds as f32 / total) * 100.0).round() as i64;
                ranked_row(
                    ui,
                    name,
                    &fmt_duration(*seconds, false),
                    share,
                    index == 0,
                    &format!("{percent}% of play time"),
                );
            }
            if games.len() > 6 {
                ui.add_space(GAP_XS);
                ui.label(
                    RichText::new(format!(
                        "+{} more below in every game played",
                        games.len() - 6
                    ))
                    .font(FontId::proportional(9.5))
                    .color(faint_color()),
                );
            }
        });
    }

    fn recap_games(&mut self, ui: &mut Ui, width: f32) {
        let games = self.cache.recap.games.clone();
        let (cols, tile_w) = dense_layout(width - 32.0, games.len());
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Every game played")
                        .font(display_font(14.0))
                        .color(text_color()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(ui, &count_label(games.len(), "title", "titles"));
                });
            });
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
                        12.0,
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
                        egui::pos2(rect.left() + 8.0, rect.bottom() - 26.0),
                        Vec2::new(text_w + 14.0, 19.0),
                    );
                    ui.painter().rect_filled(pill, 9.5, with_alpha(bg(), 228));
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

    /// Ranked mood bars, like the reference "Why customers ask" card.
    fn recap_mood_panel(&mut self, ui: &mut Ui, width: f32, recap: &RecapSummary) {
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("How it felt")
                        .font(display_font(14.0))
                        .color(text_color()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(
                        ui,
                        &format!(
                            "{} tagged",
                            count_label(recap.tagged_sessions, "session", "sessions")
                        ),
                    );
                });
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new("Share of tagged sessions per mood. Multi-tag sessions count in each mood.")
                    .font(FontId::proportional(10.0))
                    .color(faint_color()),
            );
            ui.add_space(GAP_MD);
            if recap.tagged_sessions == 0 {
                ui.label(muted(
                    "No mood tags in this period yet. After a session, pick moods in its review to fill this chart.",
                ));
                ui.add_space(GAP_MD);
                return;
            }
            let max = recap
                .mood_percent
                .iter()
                .copied()
                .max()
                .unwrap_or(0)
                .max(1) as f32;
            for (index, (mood, percent)) in crate::recap::MOODS
                .iter()
                .zip(recap.mood_percent.iter())
                .enumerate()
            {
                if index > 0 {
                    ui.add_space(GAP_SM);
                }
                let label = format!(
                    "{}{}",
                    mood.chars().next().unwrap_or(' ').to_uppercase(),
                    &mood[mood.chars().next().map(|c| c.len_utf8()).unwrap_or(0)..]
                );
                ranked_row(
                    ui,
                    &label,
                    &format!("{percent}%"),
                    *percent as f32 / max,
                    index == 0 || *percent == recap.mood_percent.iter().copied().max().unwrap_or(0),
                    "",
                );
            }
            ui.add_space(GAP_MD);
        });
    }

    fn recap_star_panel(&mut self, ui: &mut Ui, width: f32, recap: &RecapSummary) {
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Five-star games")
                        .font(display_font(14.0))
                        .color(text_color()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(
                        ui,
                        &count_label(recap.five_star.len(), "title", "titles"),
                    );
                });
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new("Games with at least one 5-star session in this period.")
                    .font(FontId::proportional(10.0))
                    .color(faint_color()),
            );
            ui.add_space(GAP_MD);
            if recap.five_star.is_empty() {
                ui.label(muted(
                    "No five-star games in this period yet. Rate a session 5 out of 5 in its review to put the game here.",
                ));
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
                                    12.0,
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
