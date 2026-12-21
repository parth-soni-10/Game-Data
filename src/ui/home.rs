use super::posters::*;
use super::sessions::SessionPeriod;
use super::widgets::*;
use super::*;

/// The recap header stacks earlier than the old home page, so the period
/// controls and Refresh stay whole on smaller desktop windows.
pub(super) fn home_header_stacked(width: f32) -> bool {
    width < 620.0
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

/// Optional per-bucket series under a KPI value. None means the tile has no
/// time series behind it and stays a plain tile.
type KpiSpark<'a> = Option<&'a [i64]>;

/// Three KPI columns in one strip when there is room; a single stacked
/// column on narrow windows so every row stays symmetrical and readable.
pub(super) fn recap_stat_columns(width: f32) -> usize {
    if width >= 600.0 {
        3
    } else {
        1
    }
}

#[allow(dead_code)]
pub(super) fn recap_stat_card_width(width: f32) -> f32 {
    let cols = recap_stat_columns(width) as f32;
    ((width - GAP_MD * (cols - 1.0)) / cols).max(78.0)
}

/// Width left for a right-aligned value after the icon, label and status dot.
pub(super) fn glance_value_width(row_width: f32, label_width: f32) -> f32 {
    (row_width - 22.0 - label_width - GAP_MD - 16.0).max(40.0)
}

/// Change note for the hero chip and the Play time KPI, from real periods only.
fn recap_change_note(recap: &crate::recap::RecapSummary) -> (String, Color32) {
    match (recap.change_percent, recap.previous_seconds) {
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
    }
}

/// Share bar colours: top game in full accent, lower shares fade to the panel.
fn share_color(index: usize) -> Color32 {
    let accent = accent();
    match index {
        0 => accent,
        1 => crate::ui_theme::blend(accent, panel(), 0.30),
        2 => crate::ui_theme::blend(accent, panel(), 0.52),
        3 => crate::ui_theme::blend(accent, panel(), 0.70),
        _ => crate::ui_theme::blend(line(), text_color(), 0.18),
    }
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
                    ui.add_space(GAP_LG);
                    self.recap_empty(ui);
                    ui.add_space(suggest_scroll_clearance());
                    return;
                }
                self.recap_top(ui, content_w);
                ui.add_space(GAP_LG);
                self.recap_stats(ui, content_w);
                ui.add_space(GAP_LG);
                self.recap_charts(ui, content_w);
                ui.add_space(GAP_LG);
                self.recap_games(ui, content_w);
                ui.add_space(GAP_LG);
                ui.label(
                    RichText::new(
                        "Finished and average rating use only the entries you added. Nothing is filled in for you.",
                    )
                    .font(FontId::proportional(10.0))
                    .color(faint_color()),
                );
                ui.add_space(GAP_XL);
                ui.add_space(suggest_scroll_clearance());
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
        let wide = width >= 520.0;
        let height = if wide { 244.0 } else { 204.0 };
        let panel_rect = hero_panel(ui, Vec2::new(width, height)).rect;
        let painter = ui.painter_at(panel_rect);
        let pad = if wide { GAP_XL } else { GAP_LG };
        let content_w = (panel_rect.width() - pad * 2.0).max(120.0);
        let games = self.cache.recap.games.clone();
        let total_seconds = self.cache.recap.total_seconds;
        let top_game = games.first().map(|(name, _)| name.clone());

        // Banner art: cover the right side of the card and fade into the
        // background on its left, like the web recap banner.
        if wide {
            if let Some(game) = top_game {
                if let Some(texture) = self.artwork(ui.ctx(), &game) {
                    let art_rect = Rect::from_min_max(
                        egui::pos2(
                            panel_rect.left() + panel_rect.width() * 0.44,
                            panel_rect.top(),
                        ),
                        panel_rect.max,
                    );
                    let uv = crop_uv_focus(&texture, art_rect.width() / art_rect.height(), 0.30);
                    let corners = egui::CornerRadius {
                        nw: 0,
                        ne: crate::ui_theme::CARD_RADIUS as u8,
                        sw: 0,
                        se: crate::ui_theme::CARD_RADIUS as u8,
                    };
                    let tint = Color32::from_rgba_unmultiplied(
                        255,
                        255,
                        255,
                        if crate::ui_theme::is_light() {
                            140
                        } else {
                            135
                        },
                    );
                    painter.add(
                        egui::epaint::RectShape::filled(art_rect, corners, tint)
                            .with_texture(texture.id(), uv),
                    );
                    let base = crate::ui_theme::blend(
                        crate::ui_theme::colors().hero_b,
                        crate::ui_theme::colors().hero_a,
                        0.35,
                    );
                    let fade_start = 0.44;
                    let fade_end = 0.82;
                    let bands = 56;
                    let x0 = panel_rect.left() + crate::ui_theme::CARD_RADIUS;
                    let span = (panel_rect.left() + panel_rect.width() * fade_end - x0).max(1.0);
                    for band in 0..bands {
                        let t0 = band as f32 / bands as f32;
                        let t1 = (band + 1) as f32 / bands as f32;
                        let x = x0 + span * t0;
                        let next = x0 + span * t1;
                        let fraction = (x - panel_rect.left()) / panel_rect.width().max(1.0);
                        let alpha = if fraction <= fade_start {
                            255.0
                        } else {
                            let u =
                                ((fade_end - fraction) / (fade_end - fade_start)).clamp(0.0, 1.0);
                            255.0 * u
                        };
                        let a = alpha.round() as u8;
                        if a > 0 {
                            painter.rect_filled(
                                Rect::from_min_max(
                                    egui::pos2(x, panel_rect.top()),
                                    egui::pos2(next + 0.5, panel_rect.bottom()),
                                ),
                                0.0,
                                with_alpha(base, a),
                            );
                        }
                    }
                    let hatch_rect = Rect::from_min_max(
                        egui::pos2(
                            panel_rect.left() + panel_rect.width() * 0.55,
                            panel_rect.top() + 2.0,
                        ),
                        egui::pos2(panel_rect.right() - 2.0, panel_rect.bottom() - 2.0),
                    );
                    crate::ui_theme::paint_hatch(
                        &painter,
                        hatch_rect,
                        with_alpha(accent(), if crate::ui_theme::is_light() { 16 } else { 38 }),
                        8.0,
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
            mono_medium(10.0),
            accent(),
        );
        painter.text(
            panel_rect.left_top() + Vec2::new(pad, pad + 24.0),
            Align2::LEFT_TOP,
            format!("Played by {device}"),
            FontId::new(11.5, egui::FontFamily::Proportional),
            muted_color(),
        );

        // Share bar and legend for the top games, from real period values only.
        let mut parts: Vec<(String, i64, usize)> = games
            .iter()
            .take(4)
            .enumerate()
            .map(|(index, (name, seconds))| (name.clone(), *seconds, index))
            .collect();
        let rest: i64 = games.iter().skip(4).map(|(_, seconds)| *seconds).sum();
        if rest > 0 {
            parts.push(("Other games".into(), rest, 4));
        }
        let show_share = wide && total_seconds > 0 && !parts.is_empty();

        let legend_h = 14.0;
        let bar_h = 7.0;
        let bar_gap = 8.0;
        let bar_top = panel_rect.bottom() - pad - legend_h - bar_gap - bar_h;
        let legend_center = panel_rect.bottom() - pad - legend_h * 0.5;

        let mut total_bottom = panel_rect.bottom() - pad - 40.0;
        if show_share {
            let total = total_seconds.max(1) as f32;
            let track = Rect::from_min_size(
                egui::pos2(panel_rect.left() + pad, bar_top),
                Vec2::new(content_w, bar_h),
            );
            painter.rect_filled(track, bar_h * 0.5, with_alpha(line(), 170));
            let gap = 3.0;
            let available = (track.width() - gap * (parts.len() as f32 - 1.0)).max(20.0);
            let mut widths: Vec<f32> = parts
                .iter()
                .map(|(_, seconds, _)| (available * (*seconds as f32 / total)).max(5.0))
                .collect();
            let sum: f32 = widths.iter().sum();
            if sum > available {
                let scale = available / sum;
                for w in &mut widths {
                    *w *= scale;
                }
            }
            let mut x = track.left();
            for (index, part) in parts.iter().enumerate() {
                let w = widths[index];
                painter.rect_filled(
                    Rect::from_min_size(egui::pos2(x, bar_top), Vec2::new(w, bar_h)),
                    bar_h * 0.5,
                    share_color(part.2),
                );
                x += w + gap;
            }

            let name_font = FontId::new(11.0, egui::FontFamily::Proportional);
            let value_font = mono_medium(10.0);
            let dot_r = 3.0;
            let item_gap = 14.0;
            let value_texts: Vec<String> = parts
                .iter()
                .map(|(_, seconds, _)| {
                    format!("{}%", ((*seconds as f32 / total) * 100.0).round() as i64)
                })
                .collect();
            let fixed: f32 = value_texts
                .iter()
                .map(|value| {
                    dot_r * 2.0
                        + 5.0
                        + 4.0
                        + painter
                            .layout_no_wrap(value.clone(), value_font.clone(), muted_color())
                            .size()
                            .x
                })
                .sum();
            let names_room = (content_w - fixed - item_gap * (parts.len() as f32 - 1.0)).max(0.0);
            let max_name_w = (names_room / parts.len() as f32).max(24.0);
            let mut x = panel_rect.left() + pad;
            for (index, (name, _, _)) in parts.iter().enumerate() {
                let color = share_color(parts[index].2);
                painter.circle_filled(egui::pos2(x + dot_r, legend_center), dot_r, color);
                x += dot_r * 2.0 + 5.0;
                let name_text = fit_text(ui, name, &name_font, max_name_w);
                let name_w = painter
                    .layout_no_wrap(name_text.clone(), name_font.clone(), text_color())
                    .size()
                    .x;
                painter.text(
                    egui::pos2(x, legend_center),
                    Align2::LEFT_CENTER,
                    name_text,
                    name_font.clone(),
                    text_color(),
                );
                x += name_w + 4.0;
                let value_text = value_texts[index].clone();
                let value_w = painter
                    .layout_no_wrap(value_text.clone(), value_font.clone(), muted_color())
                    .size()
                    .x;
                painter.text(
                    egui::pos2(x, legend_center),
                    Align2::LEFT_CENTER,
                    value_text,
                    value_font.clone(),
                    muted_color(),
                );
                x += value_w + item_gap;
            }
            total_bottom = bar_top - 10.0;
        }

        // Change chip under the total, like the web recap.
        if wide && total_seconds > 0 {
            let (change_note, change_color) = recap_change_note(&self.cache.recap);
            let change_font = FontId::new(10.5, egui::FontFamily::Proportional);
            let note = fit_text(ui, &change_note, &change_font, (content_w - 20.0).max(40.0));
            let text_w = painter
                .layout_no_wrap(note.clone(), change_font.clone(), muted_color())
                .size()
                .x;
            let pill_h = 21.0;
            let pill_top = bar_top - 10.0 - pill_h;
            let pill = Rect::from_min_size(
                egui::pos2(panel_rect.left() + pad, pill_top),
                Vec2::new(text_w + 20.0, pill_h),
            );
            let neutral = change_color == faint_color();
            let border_color = with_alpha(if neutral { line() } else { change_color }, 170);
            let fill_color = with_alpha(
                if neutral { panel() } else { change_color },
                if neutral { 170 } else { 26 },
            );
            let text_color_pill = if neutral { muted_color() } else { change_color };
            painter.rect(
                pill,
                pill_h * 0.5,
                fill_color,
                Stroke::new(1.0_f32, border_color),
                StrokeKind::Inside,
            );
            painter.text(
                pill.center(),
                Align2::CENTER_CENTER,
                note,
                change_font,
                text_color_pill,
            );
            total_bottom = pill_top - 8.0;
        }

        let base_big_size = if wide { 56.0 } else { 42.0 };
        let total_text = fmt_duration(total_seconds, true);
        let base_bottom = if wide {
            total_bottom
        } else {
            panel_rect.bottom() - pad - 40.0
        };
        let measured = painter
            .layout_no_wrap(
                total_text.clone(),
                display_font(base_big_size),
                text_color(),
            )
            .size()
            .x;
        let big_size = if measured > content_w {
            (base_big_size * content_w / measured).max(22.0)
        } else {
            base_big_size
        };
        painter.text(
            egui::pos2(panel_rect.left() + pad, base_bottom),
            Align2::LEFT_BOTTOM,
            total_text,
            display_font(big_size),
            text_color(),
        );
        if !show_share {
            painter.text(
                panel_rect.left_bottom() + Vec2::new(pad, -pad - 12.0),
                Align2::LEFT_BOTTOM,
                self.cache.period.label.clone(),
                mono_medium(10.0),
                muted_color(),
            );
        }
        painter.rect_stroke(
            panel_rect,
            crate::ui_theme::CARD_RADIUS,
            Stroke::new(1.0_f32, with_alpha(line(), 200)),
            StrokeKind::Inside,
        );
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
                let label_font = FontId::new(11.5, egui::FontFamily::Proportional);
                let label_w = painter
                    .layout_no_wrap(label.clone(), label_font.clone(), muted_color())
                    .size()
                    .x;
                painter.text(
                    egui::pos2(rect.left() + 22.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    label.clone(),
                    label_font,
                    muted_color(),
                );
                let value_font = mono_medium(10.0);
                let value_text = fit_text(
                    ui,
                    value,
                    &value_font,
                    glance_value_width(rect.width(), label_w),
                );
                let value_w = painter
                    .layout_no_wrap(value_text.clone(), value_font.clone(), text_color())
                    .size()
                    .x;
                painter.text(
                    egui::pos2(rect.right(), rect.center().y),
                    Align2::RIGHT_CENTER,
                    value_text,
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

    fn recap_empty(&mut self, ui: &mut Ui) {
        let label = self.cache.period.label.clone();
        let kind = self.kind;
        let mut go_track = false;
        let mut add_game = false;
        let mut open_library = false;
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
                        PeriodKind::Weekly => "Play a tracked game, add a game in Library, or start a manual session on Track. Your week appears here as soon as a session ends.",
                        PeriodKind::Monthly => "Play a tracked game, add a game in Library, or start a manual session on Track. Your month appears here as soon as a session ends.",
                        PeriodKind::Yearly => "Play a tracked game, add a game in Library, or start a manual session on Track. Your year appears here as soon as a session ends.",
                    })
                    .font(FontId::proportional(11.0))
                    .color(muted_color()),
                );
                ui.add_space(GAP_MD);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                    if primary_button(ui, "Go to Track").clicked() {
                        go_track = true;
                    }
                    if secondary_button(ui, "Add game").clicked() {
                        add_game = true;
                    }
                    if secondary_button(ui, "Open Library").clicked() {
                        open_library = true;
                    }
                });
                ui.add_space(GAP_LG);
            });
        });
        if add_game {
            self.dialog = Some(Dialog::Track(TrackProcess::new(
                self.shared.config().game_folders,
            )));
        }
        if open_library {
            self.screen = Screen::Library;
        }
        if go_track {
            self.screen = Screen::Track;
        }
    }

    /// KPI strip: one wide card with hairline dividers (reference image 2).
    /// Play time carries a change note and a sparkline, like the web recap.
    fn recap_stats(&mut self, ui: &mut Ui, width: f32) {
        let recap = &self.cache.recap;
        let period = &self.cache.period;
        let (change_note, change_color) = recap_change_note(recap);
        let play_spark: Vec<i64> = period.buckets.iter().map(|bucket| bucket.seconds).collect();
        let games_spark: Vec<i64> = recap.games_buckets.clone();
        let stats: [(&str, &str, String, String, Color32, KpiSpark<'_>); 3] = [
            (
                "clock-01",
                "Play time",
                fmt_duration(recap.total_seconds, true),
                change_note,
                change_color,
                Some(play_spark.as_slice()),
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
                Some(games_spark.as_slice()),
            ),
            (
                "checkmark-badge-01",
                "Finished",
                recap.finished.to_string(),
                "marked by you".into(),
                faint_color(),
                None,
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
            let spark_w = if spark.is_some() { 62.0 } else { 0.0 };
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
            let base_value_size = 28.0;
            let value_available = (cell_w - pad * 2.0 - spark_w).max(30.0);
            let measured = painter
                .layout_no_wrap(value.clone(), display_font(base_value_size), text_color())
                .size()
                .x;
            let value_size = if measured > value_available {
                (base_value_size * value_available / measured).max(15.0)
            } else {
                base_value_size
            };
            painter.text(
                egui::pos2(cell.left() + pad, cell.top() + 58.0),
                Align2::LEFT_CENTER,
                value,
                display_font(value_size),
                text_color(),
            );
            let note_font = FontId::new(10.0, egui::FontFamily::Proportional);
            let note_gap = if spark.is_some() { 10.0 } else { 0.0 };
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
            if let Some(values) = spark {
                let shown = &values[values.len().saturating_sub(14)..];
                let peak = shown.iter().copied().max().unwrap_or(0);
                if peak > 0 && shown.len() >= 2 {
                    // Soft line sparkline from the real period buckets only.
                    let spark_rect = Rect::from_min_max(
                        egui::pos2(cell.right() - pad - spark_w, cell.bottom() - 44.0),
                        egui::pos2(cell.right() - pad, cell.bottom() - 14.0),
                    );
                    let count = shown.len();
                    let step = (spark_rect.width() - 4.0) / (count - 1) as f32;
                    let points: Vec<egui::Pos2> = shown
                        .iter()
                        .enumerate()
                        .map(|(index, value)| {
                            let x = spark_rect.left() + 2.0 + step * index as f32;
                            let ratio = ((*value).max(0) as f32 / peak as f32).clamp(0.0, 1.0);
                            let y = spark_rect.bottom() - 2.0 - ratio * (spark_rect.height() - 4.0);
                            egui::pos2(x, y)
                        })
                        .collect();
                    painter.add(egui::Shape::line(
                        points.clone(),
                        Stroke::new(
                            4.0_f32,
                            with_alpha(accent(), if crate::ui_theme::is_light() { 30 } else { 42 }),
                        ),
                    ));
                    painter.add(egui::Shape::line(
                        points.clone(),
                        Stroke::new(1.8_f32, accent()),
                    ));
                    if let Some(last) = points.last() {
                        painter.circle_filled(*last, 3.4, panel());
                        painter.circle_filled(*last, 2.2, accent());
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
                    .font(FontId::proportional(10.0))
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
                ui.horizontal_top(|ui| {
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
                let enabled = ui.is_enabled();
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        enabled,
                        format!("Open sessions for {game}"),
                    )
                });
                if ui.is_rect_visible(rect) {
                    match self.poster(ui.ctx(), game) {
                        Some(texture) => {
                            let uv = crop_uv(&texture, rect.width() / rect.height());
                            ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
                        }
                        None => {
                            let icon = self.icon_for_game(ui.ctx(), game, None, None);
                            placeholder_with_icon(ui, rect, game, poster_h, icon.as_ref());
                        }
                    }
                    let active = response.hovered() || response.has_focus();
                    ui.painter().rect_stroke(
                        rect,
                        12.0,
                        Stroke::new(1.0_f32, if active { accent() } else { line() }),
                        StrokeKind::Inside,
                    );
                    if response.has_focus() {
                        ui.painter().rect_stroke(
                            rect.expand(1.5),
                            13.5,
                            Stroke::new(1.4_f32, accent()),
                            StrokeKind::Outside,
                        );
                    }
                    let label = fmt_duration(seconds, false);
                    let font = mono_semibold(10.0);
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
                    self.search.clear();
                    self.session_game = Some(game.to_string());
                    self.session_period = SessionPeriod::All;
                    self.screen = Screen::Sessions;
                }
            },
        );
    }
}
