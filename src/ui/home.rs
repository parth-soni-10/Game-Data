use std::collections::HashMap;

use chrono::NaiveDate;

use super::posters::*;
use super::widgets::*;
use super::*;

/// The recap header stacks while the title and the full period controls do
/// not fit side by side, so the date range and Refresh stay whole.
pub(super) fn home_header_stacked(width: f32) -> bool {
    width < 720.0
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
/// Shorter KPI cell for short windows, so the first chart is whole above the fold.
pub(super) const STAT_CARD_COMPACT_H: f32 = 88.0;

/// Under this window content height the Recap page uses its compact spacing,
/// so the whole Play time rhythm card shows above the fold at 1280x800 and
/// 1600x900 windows.
pub(super) fn home_compact(content_height: f32) -> bool {
    content_height < 900.0
}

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
    crate::ui_theme::chart_series_style(index).0
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DayBar {
    pub day: NaiveDate,
    pub label: String,
    pub seconds: i64,
}

/// One bar per day for the last `days` days ending at `today`, from real
/// sessions. Time is clipped at local midnight, so a late session does not
/// spill into the next day.
pub(super) fn daily_bars(records: &[Session], today: NaiveDate, days: usize) -> Vec<DayBar> {
    let days = days.clamp(1, 366) as i64;
    let start = today - chrono::Duration::days(days - 1);
    (0..days)
        .map(|offset| {
            let day = start + chrono::Duration::days(offset);
            let seconds = records
                .iter()
                .map(|record| crate::aggregate::clipped_seconds(record, day, day))
                .sum::<i64>()
                .max(0);
            DayBar {
                day,
                label: day.format("%d %b").to_string(),
                seconds,
            }
        })
        .collect()
}

pub(super) const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Total playtime for each weekday (Monday first) across every local day a
/// session touches.
pub(super) fn weekday_bars(records: &[Session]) -> Vec<(&'static str, i64)> {
    use chrono::Datelike;
    let mut totals = [0i64; 7];
    for record in records {
        let (Some(start), Some(end)) = (
            crate::timeutil::parse_iso(&record.start),
            crate::timeutil::parse_iso(&record.end),
        ) else {
            continue;
        };
        let mut day = crate::timeutil::local_date(start);
        let last = crate::timeutil::local_date(end);
        let mut guard = 0;
        while day <= last && guard < 3700 {
            let index = day.weekday().num_days_from_monday() as usize;
            totals[index] += crate::aggregate::clipped_seconds(record, day, day).max(0);
            day += chrono::Duration::days(1);
            guard += 1;
        }
    }
    WEEKDAYS
        .iter()
        .enumerate()
        .map(|(index, name)| (*name, totals[index]))
        .collect()
}

/// Total playtime for each hour of the day (0..23). A session is spread over
/// the local clock hours it covers, so the total equals the session length.
pub(super) fn hour_bars(records: &[Session]) -> Vec<(String, i64)> {
    let mut totals = [0i64; 24];
    for record in records {
        let Some(start) = crate::timeutil::parse_iso(&record.start) else {
            continue;
        };
        let local = crate::timeutil::local_naive(start);
        let mut cursor = (chrono::Timelike::hour(&local) as i64) * 3600
            + (chrono::Timelike::minute(&local) as i64) * 60;
        let mut remaining = record.duration.max(0);
        let mut guard = 0;
        while remaining > 0 && guard < 24 * 40 {
            let hour = ((cursor / 3600).rem_euclid(24)) as usize;
            let take = remaining.min(3600 - cursor.rem_euclid(3600));
            totals[hour] += take;
            cursor += take;
            remaining -= take;
            guard += 1;
        }
    }
    (0..24)
        .map(|hour| (format!("{hour:02}"), totals[hour]))
        .collect()
}

/// Weekly goal progress: fraction 0..1, a short status line, and whether the
/// goal is met. A goal of 0 minutes means no goal.
pub(super) fn weekly_goal_progress(played_seconds: i64, goal_minutes: u64) -> (f32, String, bool) {
    let goal_seconds = goal_minutes.min(7 * 24 * 60) as i64 * 60;
    if goal_seconds <= 0 {
        return (0.0, String::new(), false);
    }
    let played = played_seconds.max(0);
    if played >= goal_seconds {
        return (1.0, "Weekly goal met".into(), true);
    }
    let pct = (played as f32 / goal_seconds as f32).clamp(0.0, 1.0);
    let left = (goal_seconds - played + 59) / 60;
    (pct, format!("{left} min left this week"), false)
}

/// True when the weekly goal is met and its quiet notice has not been shown
/// for this week (week key is the Monday date).
pub(super) fn weekly_goal_notice_due(
    played_seconds: i64,
    goal_minutes: u64,
    week_key: &str,
    last_notice_week: Option<&str>,
) -> bool {
    let goal_seconds = goal_minutes.min(7 * 24 * 60) as i64 * 60;
    goal_seconds > 0 && played_seconds >= goal_seconds && last_notice_week != Some(week_key)
}

/// One year of real play time: total seconds, session count and top games.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct YearSummary {
    pub year: i32,
    pub total_seconds: i64,
    pub sessions: usize,
    pub top_games: Vec<(String, i64)>,
}

pub(super) fn year_summary(records: &[Session], year: i32) -> YearSummary {
    let Some(start) = NaiveDate::from_ymd_opt(year, 1, 1) else {
        return YearSummary::default();
    };
    let Some(end) = NaiveDate::from_ymd_opt(year, 12, 31) else {
        return YearSummary::default();
    };
    let mut by_game: HashMap<String, i64> = HashMap::new();
    let mut total = 0i64;
    let mut sessions = 0usize;
    for record in records {
        let seconds = crate::aggregate::clipped_seconds(record, start, end).max(0);
        if seconds <= 0 {
            continue;
        }
        total += seconds;
        sessions += 1;
        *by_game.entry(record.game.clone()).or_default() += seconds;
    }
    let mut top_games: Vec<(String, i64)> = by_game.into_iter().collect();
    top_games.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    YearSummary {
        year,
        total_seconds: total,
        sessions,
        top_games,
    }
}

/// Real Steam store page for a game whose real Steam app id is known. No id,
/// or a non-numeric id, gives None so the tile stays plain and not clickable.
pub(super) fn game_store_url(appid: Option<&str>) -> Option<String> {
    let id = appid?.trim();
    if id.is_empty() || !id.chars().all(|ch| ch.is_ascii_digit()) || id == "0" {
        return None;
    }
    Some(format!("https://store.steampowered.com/app/{id}/"))
}

/// Start time for a hand-added past session: a local date and time turned into
/// a UTC ISO string.
pub(super) fn past_session_start(
    date_text: &str,
    hour: u32,
    minute: u32,
) -> Result<String, String> {
    let date = NaiveDate::parse_from_str(date_text.trim(), "%Y-%m-%d")
        .map_err(|_| "Use the date as YYYY-MM-DD.".to_string())?;
    if hour > 23 || minute > 59 {
        return Err("Use a real time of day.".to_string());
    }
    let naive = date
        .and_hms_opt(hour, minute, 0)
        .ok_or_else(|| "Use a real date and time.".to_string())?;
    crate::timeutil::local_to_utc(naive)
        .map(crate::timeutil::format_iso)
        .ok_or_else(|| "That local time does not exist. Pick another time.".to_string())
}

/// Length in seconds from the hours and minutes fields of the add-past-session
/// form. At least one minute and at most 24 hours.
pub(super) fn past_session_length(hours: &str, minutes: &str) -> Result<i64, String> {
    let hours: i64 = match hours.trim() {
        "" => 0,
        text => text
            .parse()
            .map_err(|_| "Hours must be a whole number.".to_string())?,
    };
    let minutes: i64 = match minutes.trim() {
        "" => 0,
        text => text
            .parse()
            .map_err(|_| "Minutes must be a whole number.".to_string())?,
    };
    if hours < 0 || !(0..60).contains(&minutes) {
        return Err("Use 0 to 59 for minutes.".to_string());
    }
    let total = hours * 3600 + minutes * 60;
    if total < 60 {
        return Err("Length must be at least 1 minute.".to_string());
    }
    if total > 24 * 3600 {
        return Err("Length must be 24 hours or less.".to_string());
    }
    Ok(total)
}

#[derive(Clone)]
struct PastSessionForm {
    open: bool,
    name: String,
    date: String,
    hours: String,
    minutes: String,
    error: String,
}

impl Default for PastSessionForm {
    fn default() -> Self {
        Self {
            open: false,
            name: String::new(),
            date: crate::timeutil::local_date(crate::timeutil::utcnow())
                .format("%Y-%m-%d")
                .to_string(),
            hours: String::new(),
            minutes: String::new(),
            error: String::new(),
        }
    }
}

/// Background redraw interval for the tray window. Low-memory tray mode wakes
/// the hidden window far less often and skips painting while hidden.
pub(super) fn hidden_repaint_interval(hidden: bool, low_memory: bool) -> Duration {
    if !hidden {
        Duration::from_millis(500)
    } else if low_memory {
        Duration::from_secs(30)
    } else {
        Duration::from_secs(2)
    }
}

/// Low-memory tray mode redraw interval test lives with the UI helpers.
#[cfg(test)]
mod low_memory_tray_tests {
    use super::hidden_repaint_interval;

    #[test]
    fn low_memory_tray_uses_a_slower_hidden_interval() {
        assert_eq!(
            hidden_repaint_interval(true, false).as_secs(),
            2,
            "normal hidden tray interval"
        );
        assert_eq!(
            hidden_repaint_interval(true, true).as_secs(),
            30,
            "low-memory hidden tray interval"
        );
        assert_eq!(
            hidden_repaint_interval(false, true).as_millis(),
            500,
            "visible window keeps its normal redraw"
        );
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
                let compact = home_compact(ui.ctx().content_rect().height());
                if compact {
                    ui.spacing_mut().item_spacing.y = 4.0;
                }
                self.page_header(
                    ui,
                    "RECAP",
                    "Your recap",
                    "Your play time, wrapped up from real sessions.",
                );
                ui.add_space(if compact { GAP_SM } else { GAP_LG });
                self.update_banner(ui);
                self.weekly_goal_notice();
                if !self.cache.recap.has_sessions {
                    self.recap_hero(ui, content_w, compact);
                    ui.add_space(GAP_LG);
                    self.daily_limit_card(ui, content_w);
                    self.weekly_goal_card(ui, content_w);
                    self.weekly_digest_card(ui, content_w);
                    self.past_session_card(ui, content_w);
                    self.recap_empty(ui);
                    return;
                }
                self.recap_top(ui, content_w, compact);
                ui.add_space(if compact { GAP_SM } else { GAP_LG });
                self.daily_limit_card(ui, content_w);
                self.weekly_goal_card(ui, content_w);
                self.weekly_digest_card(ui, content_w);
                self.recap_stats(ui, content_w, compact);
                ui.add_space(if compact { GAP_SM } else { GAP_LG });
                self.recap_charts(ui, content_w, compact);
                ui.add_space(GAP_LG);
                self.playtime_patterns(ui, content_w);
                ui.add_space(GAP_LG);
                self.year_review_card(ui, content_w);
                ui.add_space(GAP_LG);
                self.past_session_card(ui, content_w);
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
            });
    }

    /// Hero panel on the left, "Period at a glance" card on the right.
    fn recap_top(&mut self, ui: &mut Ui, width: f32, compact: bool) {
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
                        self.recap_hero(ui, hero_w, compact);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(side_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(side_w);
                        self.recap_glance(ui, side_w, compact);
                    },
                );
            });
        } else {
            self.recap_hero(ui, width, compact);
            ui.add_space(GAP_MD);
            self.recap_glance(ui, width, compact);
        }
    }

    fn recap_hero(&mut self, ui: &mut Ui, width: f32, compact: bool) {
        let wide = width >= 520.0;
        let height = if wide {
            if compact {
                190.0
            } else {
                244.0
            }
        } else {
            204.0
        };
        let panel_rect = hero_panel(ui, Vec2::new(width, height)).rect;
        let painter = ui.painter_at(panel_rect);
        let pad = if wide {
            if compact {
                GAP_LG
            } else {
                GAP_XL
            }
        } else {
            GAP_LG
        };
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
                crate::ui_theme::paint_chart_fill(
                    &painter,
                    Rect::from_min_size(egui::pos2(x, bar_top), Vec2::new(w, bar_h)),
                    bar_h * 0.5,
                    share_color(part.2),
                    part.2,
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

        let base_big_size = if wide {
            if compact {
                48.0
            } else {
                56.0
            }
        } else {
            42.0
        };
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
    fn recap_glance(&mut self, ui: &mut Ui, width: f32, compact: bool) {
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
                    ui.add_space(if compact { 2.0 } else { GAP_XS + 2.0 });
                }
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), if compact { 26.0 } else { 30.0 }),
                    Sense::hover(),
                );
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
    fn recap_stats(&mut self, ui: &mut Ui, width: f32, compact: bool) {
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
        let cell_h = if compact {
            STAT_CARD_COMPACT_H
        } else {
            STAT_CARD_H
        };
        let strip_h = cell_h * rows as f32;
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
        let label_top = if compact { 20.0 } else { 22.0 };
        let value_top = if compact { 51.0 } else { 58.0 };
        let note_bottom = if compact { 16.0 } else { 18.0 };
        let base_value_size = if compact { 24.0 } else { 28.0 };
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
                egui::pos2(cell.left() + pad, cell.top() + label_top),
                Align2::LEFT_CENTER,
                label_text,
                label_font,
                muted_color(),
            );
            paint_icon(
                ui,
                Rect::from_center_size(
                    egui::pos2(cell.right() - pad - 7.0, cell.top() + label_top),
                    Vec2::splat(14.0),
                ),
                icon_name,
                faint_color(),
            );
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
                egui::pos2(cell.left() + pad, cell.top() + value_top),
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
                egui::pos2(cell.left() + pad, cell.bottom() - note_bottom),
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
                        egui::pos2(
                            cell.right() - pad - spark_w,
                            cell.bottom() - if compact { 40.0 } else { 44.0 },
                        ),
                        egui::pos2(
                            cell.right() - pad,
                            cell.bottom() - if compact { 10.0 } else { 14.0 },
                        ),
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
                    let graph = crate::ui_theme::graph_color();
                    painter.add(egui::Shape::line(
                        points.clone(),
                        Stroke::new(
                            4.0_f32,
                            with_alpha(graph, if crate::ui_theme::is_light() { 30 } else { 42 }),
                        ),
                    ));
                    painter.add(egui::Shape::line(
                        points.clone(),
                        Stroke::new(1.8_f32, graph),
                    ));
                    if let Some(last) = points.last() {
                        painter.circle_filled(*last, 3.4, panel());
                        painter.circle_filled(*last, 2.2, graph);
                    }
                }
            }
        }
    }

    /// Rhythm chart card on the left and ranked top games on the right.
    fn recap_charts(&mut self, ui: &mut Ui, width: f32, compact: bool) {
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
                        self.recap_bars(ui, left_w, compact);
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
            self.recap_bars(ui, width, compact);
            ui.add_space(GAP_LG);
            self.recap_top_games(ui, width);
        }
    }

    fn recap_bars(&mut self, ui: &mut Ui, width: f32, compact: bool) {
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
            rhythm_chart(ui, &buckets, busiest, if compact { 170.0 } else { 232.0 });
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
                let meta = format!("{percent}% of play time");
                ranked_row(
                    ui,
                    name,
                    &fmt_duration(*seconds, false),
                    share,
                    index == 0,
                    &meta,
                );
                if let Some(url) = self.home_store_url(name) {
                    let button = quiet_button(ui, "Store page");
                    let clicked = button.clicked() || activated(ui, &button);
                    let response = button
                        .on_hover_text(format!("Open the store page for {name} in your browser"));
                    if clicked {
                        let _ = open::that(&url);
                    }
                    let _ = response;
                }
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
        let store_url = self.home_store_url(game);
        ui.allocate_ui_with_layout(
            Vec2::new(width, total_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(width);
                let clickable = store_url.is_some();
                let (rect, response) = ui.allocate_exact_size(
                    Vec2::new(width, poster_h),
                    if clickable {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                let enabled = ui.is_enabled();
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        if clickable {
                            egui::Role::Button
                        } else {
                            egui::Role::Image
                        },
                        enabled,
                        if clickable {
                            format!("Open the store page for {game} in your browser")
                        } else {
                            format!("{game}, {seconds} seconds played")
                        },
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
                    let active = clickable
                        && (response.hovered() || response.has_focus() || response.clicked());
                    if clickable && response.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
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
                    if clickable {
                        let open = "↗";
                        let open_w = ui
                            .painter()
                            .layout_no_wrap(open.into(), mono_semibold(11.0), text_color())
                            .size()
                            .x;
                        let tag = Rect::from_min_size(
                            egui::pos2(rect.right() - open_w - 18.0, rect.top() + 8.0),
                            Vec2::new(open_w + 10.0, 19.0),
                        );
                        ui.painter().rect_filled(tag, 9.5, with_alpha(bg(), 210));
                        ui.painter().text(
                            tag.center(),
                            Align2::CENTER_CENTER,
                            open,
                            mono_semibold(11.0),
                            text_color(),
                        );
                    }
                }
                ui.add_space(6.0);
                let title_font = poster_title_font(ui, game, width);
                ui.add(
                    egui::Label::new(RichText::new(game).font(title_font).color(text_color()))
                        .truncate(),
                );

                if let Some(url) = store_url {
                    let clicked = response.clicked() || activated(ui, &response);
                    let response = response
                        .on_hover_text(format!("Open the store page for {game} in your browser"));
                    if clicked {
                        let _ = open::that(&url);
                    }
                    let _ = response;
                }
            },
        );
    }

    /// Real Steam app id for a game, from its saved session or the tracker's
    /// known Steam list. None when no real app id is known, so the tile stays
    /// plain and not clickable.
    fn home_store_url(&self, game: &str) -> Option<String> {
        let by_name = self.shared.snapshot().steam_appids;
        for record in self.cache.all.iter().filter(|record| record.game == game) {
            if let Some(appid) = crate::covers::appid_for_record(record, &by_name) {
                if let Some(url) = game_store_url(Some(&appid)) {
                    return Some(url);
                }
            }
        }
        None
    }

    /// Show the quiet weekly goal notice once per week when the goal is met.
    fn weekly_goal_notice(&mut self) {
        let config = self.shared.config();
        let goal = config.weekly_goal_minutes;
        let week_key = self.cache.week.start.format("%Y-%m-%d").to_string();
        let played = self.cache.week.total_seconds;
        if weekly_goal_notice_due(played, goal, &week_key, config.goal_notice_week.as_deref()) {
            self.shared
                .update_config(|config| config.goal_notice_week = Some(week_key));
            self.notice = Some(format!(
                "Weekly playtime goal reached: {} of {} this week.",
                fmt_duration(played, false),
                fmt_duration(goal as i64 * 60, false)
            ));
        }
    }

    /// Small weekly goal progress bar. Hidden when no weekly goal is set.
    fn weekly_goal_card(&mut self, ui: &mut Ui, width: f32) {
        let config = self.shared.config();
        let goal = config.weekly_goal_minutes;
        if goal == 0 {
            return;
        }
        let played = self.cache.week.total_seconds;
        let (pct, status, met) = weekly_goal_progress(played, goal);
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(180.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Weekly goal")
                        .font(display_font(14.0))
                        .color(text_color()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(ui, if met { "Goal met" } else { &status });
                });
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new(format!(
                    "{} of {} this week.",
                    fmt_duration(played, false),
                    fmt_duration(goal as i64 * 60, false)
                ))
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_SM);
            goal_progress_bar(ui, pct, met);
            if !met && !status.is_empty() {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(status)
                        .font(FontId::proportional(10.0))
                        .color(faint_color()),
                );
            }
            ui.add_space(2.0);
        });
        ui.add_space(GAP_LG);
    }

    /// Daily bars for the last 7 or 30 days plus weekday and hour breakdowns.
    fn playtime_patterns(&mut self, ui: &mut Ui, width: f32) {
        let records = self.cache.all.clone();
        let today = self.cache.date;
        let days_id = egui::Id::unique("home-daily-days");
        let mut days = ui
            .ctx()
            .data(|data| data.get_temp::<usize>(days_id))
            .unwrap_or(7);
        if days != 7 && days != 30 {
            days = 7;
        }
        let weekdays = weekday_bars(&records);
        let hours = hour_bars(&records);
        let side_by_side = width >= 760.0;
        let daily_card = |ui: &mut Ui, width: f32, days: &mut usize| {
            let bars = daily_bars(&records, today, *days);
            card_frame().show(ui, |ui| {
                ui.set_width((width - 32.0).max(200.0));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Daily play time")
                            .font(display_font(14.0))
                            .color(text_color()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if quiet_button(ui, "30 days").clicked() {
                            *days = 30;
                        }
                        if *days == 30 {
                            badge(ui, "30 days");
                        }
                        if quiet_button(ui, "7 days").clicked() {
                            *days = 7;
                        }
                    });
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new(format!(
                        "Time played each day over the last {} days. Hover a bar for its total.",
                        *days
                    ))
                    .font(FontId::proportional(10.0))
                    .color(faint_color()),
                );
                ui.add_space(GAP_SM);
                day_bar_chart(ui, &bars, *days <= 7);
            });
        };
        if side_by_side {
            let gap = GAP_LG;
            let left_w = ((width - gap) * 0.58).floor();
            let right_w = width - gap - left_w;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(left_w);
                        daily_card(ui, left_w, &mut days);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(right_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(right_w);
                        when_you_play_card(ui, right_w, &weekdays, &hours);
                    },
                );
            });
        } else {
            daily_card(ui, width, &mut days);
            ui.add_space(GAP_LG);
            when_you_play_card(ui, width, &weekdays, &hours);
        }
        ui.ctx().data_mut(|data| data.insert_temp(days_id, days));
    }

    /// "Year in review" card with real totals, session count and top games for
    /// the current year.
    fn year_review_card(&mut self, ui: &mut Ui, width: f32) {
        let year: i32 = self
            .cache
            .date
            .format("%Y")
            .to_string()
            .parse()
            .unwrap_or(2026);
        let summary = year_summary(&self.cache.all, year);
        let mut open_wrapped = false;
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{year} in review"))
                        .font(display_font(14.0))
                        .color(text_color()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(
                        ui,
                        &format!("{} total", fmt_duration(summary.total_seconds, false)),
                    );
                });
            });
            ui.add_space(GAP_SM);
            if summary.total_seconds <= 0 {
                ui.label(muted(format!("No play time in {year} yet.")));
                return;
            }
            ui.label(
                RichText::new(format!(
                    "{} across {} in {year}.",
                    fmt_duration(summary.total_seconds, false),
                    count_label(summary.sessions, "session", "sessions"),
                ))
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_SM);
            if !summary.top_games.is_empty() {
                section_icon(ui, "game-controller-02", "Top games this year");
                ui.add_space(GAP_XS);
                let top = summary
                    .top_games
                    .first()
                    .map(|(_, seconds)| (*seconds).max(1))
                    .unwrap_or(1) as f32;
                for (index, (name, seconds)) in summary.top_games.iter().take(3).enumerate() {
                    if index > 0 {
                        ui.add_space(GAP_XS);
                    }
                    ranked_row(
                        ui,
                        name,
                        &fmt_duration(*seconds, false),
                        (*seconds as f32 / top).clamp(0.0, 1.0),
                        index == 0,
                        "",
                    );
                }
            }
            ui.add_space(GAP_SM);
            if secondary_icon_button(ui, "play-circle", "Open wrapped").clicked() {
                open_wrapped = true;
            }
        });
        if open_wrapped {
            self.wrapped_open();
        }
    }

    /// Daily summary of today's play limit with the live countdown and an
    /// optional reason when the user goes past the limit.
    fn daily_limit_card(&mut self, ui: &mut Ui, width: f32) {
        let today = local_date(utcnow());
        let config = self.shared.config();
        let played = self.shared.today_playtime_seconds(today);
        let reason = crate::alerts::limit_reason(&self.shared, today);
        let Some(summary) = crate::alerts::limit_summary(&config, today, played, &reason) else {
            return;
        };
        let input_id = ui.make_persistent_id("daily-limit-reason-input");
        let mut input = ui.data(|data| data.get_temp::<String>(input_id).unwrap_or_default());
        let mut save_reason = false;
        ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = GAP_XS;
                section_icon(ui, "timer-02", "Daily summary · play limit");
                let status = if summary.reached {
                    format!(
                        "Daily play limit reached: {} of {} today.",
                        fmt_duration(summary.played_seconds, false),
                        fmt_duration(summary.limit_seconds, false)
                    )
                } else {
                    format!(
                        "{} of {} today - {} left. {} limit: {}.",
                        fmt_duration(summary.played_seconds, false),
                        fmt_duration(summary.limit_seconds, false),
                        fmt_duration(summary.remaining_seconds, false),
                        crate::alerts::weekday_name(today),
                        fmt_duration(summary.limit_seconds, false)
                    )
                };
                ui.add(
                    egui::Label::new(RichText::new(status).font(FontId::proportional(11.5)).color(text_color()))
                        .wrap(),
                );
                if summary.reached && summary.reason.is_empty() {
                    ui.label(
                        RichText::new("Going past the limit? Add an optional reason for today; it stays on this PC.")
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                    ui.horizontal(|ui| {
                        text_field(
                            ui,
                            "daily-limit-reason",
                            &mut input,
                            "Optional reason for extra time",
                            260.0,
                            CONTROL_H,
                        );
                        if secondary_button(ui, "Save reason").clicked() {
                            save_reason = true;
                        }
                    });
                } else if !summary.reason.is_empty() {
                    ui.label(
                        RichText::new(format!("Reason for extra time: {}", summary.reason))
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                }
            });
        });
        if save_reason {
            let saved = input.trim().to_string();
            crate::alerts::set_limit_reason(&self.shared, today, &saved);
            input.clear();
        }
        ui.data_mut(|data| data.insert_temp(input_id, input));
        ui.add_space(GAP_LG);
    }

    /// Small form to add a past session by hand: date, game name and length.
    fn weekly_digest_card(&mut self, ui: &mut Ui, width: f32) {
        let today = local_date(utcnow());
        let digest = crate::digest::weekly_digest(&self.cache.all, today);
        ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = GAP_XS;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                    ui.label(
                        RichText::new("This week's digest")
                            .font(display_font(13.0))
                            .color(text_color()),
                    );
                    ui.label(
                        RichText::new(format!("{} to {}", digest.start, digest.end))
                            .font(mono(8.5))
                            .color(faint_color()),
                    );
                });
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{} across {} session{} on {} day{}; top game: {}; streak: {} day{}",
                            fmt_duration(digest.seconds, true),
                            digest.sessions,
                            if digest.sessions == 1 { "" } else { "s" },
                            digest.days_played,
                            if digest.days_played == 1 { "" } else { "s" },
                            digest
                                .top_game
                                .as_ref()
                                .map(|(game, _)| game.as_str())
                                .unwrap_or("-"),
                            digest.streak_days,
                            if digest.streak_days == 1 { "" } else { "s" },
                        ))
                        .font(FontId::proportional(11.0))
                        .color(text_color()),
                    )
                    .wrap(),
                );
                ui.label(
                    RichText::new(&digest.insight)
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
            });
        });
        ui.add_space(GAP_LG);
    }

    fn past_session_card(&mut self, ui: &mut Ui, width: f32) {
        let id = egui::Id::unique("home-past-session-form");
        let mut form = ui
            .ctx()
            .data(|data| data.get_temp::<PastSessionForm>(id))
            .unwrap_or_default();
        let mut submit = false;
        let mut toggle = false;
        card_frame().show(ui, |ui| {
            ui.set_width((width - 32.0).max(200.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Add a past session")
                        .font(display_font(14.0))
                        .color(text_color()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = if form.open { "Close" } else { "Add session" };
                    if quiet_button(ui, label).clicked() {
                        toggle = true;
                    }
                });
            });
            if !form.open {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(
                        "Add a session you played before Game Hours tracked it. Real time only.",
                    )
                    .font(FontId::proportional(10.0))
                    .color(faint_color()),
                );
                return;
            }
            ui.add_space(GAP_SM);
            let small_w = (ui.available_width() * 0.16).clamp(56.0, 76.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = GAP_SM;
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Game")
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                    text_field(
                        ui,
                        "past-game",
                        &mut form.name,
                        "e.g. Hades II",
                        190.0,
                        CONTROL_H,
                    );
                });
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Date")
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                    text_field(
                        ui,
                        "past-date",
                        &mut form.date,
                        "YYYY-MM-DD",
                        124.0,
                        CONTROL_H,
                    );
                });
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Hours")
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                    text_field(ui, "past-hours", &mut form.hours, "0", small_w, CONTROL_H);
                });
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Minutes")
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                    text_field(
                        ui,
                        "past-minutes",
                        &mut form.minutes,
                        "30",
                        small_w,
                        CONTROL_H,
                    );
                });
            });
            if !form.error.is_empty() {
                ui.add_space(GAP_XS);
                ui.label(
                    RichText::new(&form.error)
                        .font(FontId::proportional(10.5))
                        .color(crate::ui_theme::bad()),
                );
            }
            ui.add_space(GAP_SM);
            ui.horizontal(|ui| {
                if primary_button(ui, "Save past session").clicked() {
                    submit = true;
                }
                if secondary_button(ui, "Cancel").clicked() {
                    toggle = true;
                }
            });
        });
        if toggle {
            form.open = !form.open;
            form.error.clear();
        }
        if submit {
            let result = past_session_length(&form.hours, &form.minutes).and_then(|seconds| {
                let start = past_session_start(&form.date, 12, 0)?;
                self.shared.add_past_session(&form.name, &start, seconds)
            });
            match result {
                Ok(_) => {
                    let name = form.name.trim().to_string();
                    form = PastSessionForm {
                        open: false,
                        ..PastSessionForm::default()
                    };
                    self.notice = Some(format!("Added a past session for {name}."));
                }
                Err(err) => form.error = err,
            }
        }
        ui.ctx().data_mut(|data| data.insert_temp(id, form));
        ui.add_space(GAP_LG);
    }
}

fn day_bar_chart(ui: &mut Ui, bars: &[DayBar], label_each: bool) {
    let height = 112.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let total: i64 = bars.iter().map(|bar| bar.seconds.max(0)).sum();
    let summary = format!(
        "Daily play time over {} days. Total {}.",
        bars.len(),
        fmt_duration(total, false)
    );
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), &summary));
    if bars.is_empty() || !ui.is_rect_visible(rect) {
        return;
    }
    let count = bars.len().max(1);
    let max = bars.iter().map(|bar| bar.seconds).max().unwrap_or(0).max(1) as f32;
    let label_h = 16.0;
    let top_pad = 14.0;
    let plot = Rect::from_min_max(
        egui::pos2(rect.left(), rect.top() + top_pad),
        egui::pos2(rect.right(), rect.bottom() - label_h),
    );
    let gap = if count > 14 { 1.5 } else { 4.0 };
    let width = ((plot.width() - gap * (count as f32 - 1.0)) / count as f32).max(1.0);
    let hover = response.hover_pos();
    let mut hovered: Option<usize> = None;
    for (index, bar) in bars.iter().enumerate() {
        let x = plot.left() + index as f32 * (width + gap);
        if let Some(pos) = hover {
            if pos.x >= x
                && pos.x <= x + width + gap
                && pos.y >= rect.top()
                && pos.y <= rect.bottom()
            {
                hovered = Some(index);
            }
        }
        let filled = if bar.seconds > 0 {
            ((bar.seconds as f32 / max) * plot.height()).max(2.0)
        } else {
            0.0
        };
        ui.painter().rect_filled(
            Rect::from_min_size(egui::pos2(x, plot.top()), Vec2::new(width, plot.height())),
            2.0,
            with_alpha(line(), 60),
        );
        if filled > 0.0 {
            let fill = Rect::from_min_max(
                egui::pos2(x, plot.bottom() - filled),
                egui::pos2(x + width, plot.bottom()),
            );
            let color = if hovered == Some(index) {
                text_color()
            } else {
                crate::ui_theme::graph_color()
            };
            crate::ui_theme::paint_chart_fill(ui.painter(), fill, 2.0, color, 0);
        }
        if label_each || index == 0 || index + 1 == count || index % 5 == 4 {
            let label = if count > 14 {
                bar.day.format("%d").to_string()
            } else {
                bar.day.format("%a").to_string()
            };
            ui.painter().text(
                egui::pos2(x + width / 2.0, rect.bottom() - 7.0),
                Align2::CENTER_CENTER,
                label,
                mono(8.5),
                faint_color(),
            );
        }
    }
    let label = match hovered.and_then(|index| bars.get(index)) {
        Some(bar) => format!("{} · {}", bar.label, fmt_duration(bar.seconds, false)),
        None => format!("Peak day {}", fmt_duration(max as i64, false)),
    };
    ui.painter().text(
        egui::pos2(rect.right(), rect.top() + 5.0),
        Align2::RIGHT_CENTER,
        label,
        mono(9.0),
        muted_color(),
    );
}

fn when_you_play_card(
    ui: &mut Ui,
    width: f32,
    weekdays: &[(&'static str, i64)],
    hours: &[(String, i64)],
) {
    card_frame().show(ui, |ui| {
        ui.set_width((width - 32.0).max(200.0));
        ui.label(
            RichText::new("When you play")
                .font(display_font(14.0))
                .color(text_color()),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new("Play time by weekday and by hour of the day, all time.")
                .font(FontId::proportional(10.0))
                .color(faint_color()),
        );
        ui.add_space(GAP_SM);
        let max = weekdays
            .iter()
            .map(|(_, seconds)| *seconds)
            .max()
            .unwrap_or(0)
            .max(1) as f32;
        for (name, seconds) in weekdays {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
            let painter = ui.painter();
            painter.text(
                egui::pos2(rect.left(), rect.center().y),
                Align2::LEFT_CENTER,
                *name,
                mono(9.0),
                muted_color(),
            );
            let track = Rect::from_min_max(
                egui::pos2(rect.left() + 30.0, rect.center().y - 3.0),
                egui::pos2(rect.right() - 48.0, rect.center().y + 3.0),
            );
            painter.rect_filled(track, 3.0, with_alpha(line(), 90));
            if *seconds > 0 {
                let w = (track.width() * (*seconds as f32 / max)).max(3.0);
                painter.rect_filled(
                    Rect::from_min_size(track.min, Vec2::new(w, track.height())),
                    3.0,
                    crate::ui_theme::graph_color(),
                );
            }
            painter.text(
                egui::pos2(rect.right(), rect.center().y),
                Align2::RIGHT_CENTER,
                fmt_duration(*seconds, false),
                mono(8.5),
                muted_color(),
            );
        }
        ui.add_space(GAP_SM);
        let hour_max = hours
            .iter()
            .map(|(_, seconds)| *seconds)
            .max()
            .unwrap_or(0)
            .max(1) as f32;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::hover());
        let peak = hours
            .iter()
            .max_by_key(|(_, seconds)| *seconds)
            .filter(|(_, seconds)| *seconds > 0)
            .map(|(hour, seconds)| format!("Peak {hour}:00 · {}", fmt_duration(*seconds, false)))
            .unwrap_or_else(|| "No play time by hour yet".into());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Image,
                ui.is_enabled(),
                format!("Play time by hour of the day. {peak}"),
            )
        });
        if ui.is_rect_visible(rect) && hours.len() == 24 {
            let base_y = rect.bottom() - 12.0;
            let plot_h = (rect.height() - 14.0).max(8.0);
            let gap = 2.0;
            let w = ((rect.width() - gap * 23.0) / 24.0).max(1.0);
            for (index, (_, seconds)) in hours.iter().enumerate() {
                let x = rect.left() + index as f32 * (w + gap);
                let h = if *seconds > 0 {
                    ((*seconds as f32 / hour_max) * plot_h).max(2.0)
                } else {
                    0.0
                };
                if h > 0.0 {
                    ui.painter().rect_filled(
                        Rect::from_min_max(egui::pos2(x, base_y - h), egui::pos2(x + w, base_y)),
                        1.5,
                        if *seconds == hour_max as i64 {
                            text_color()
                        } else {
                            crate::ui_theme::graph_color()
                        },
                    );
                }
                if index % 6 == 0 {
                    ui.painter().text(
                        egui::pos2(x + w / 2.0, rect.bottom() - 5.0),
                        Align2::CENTER_CENTER,
                        format!("{index:02}"),
                        mono(8.0),
                        faint_color(),
                    );
                }
            }
        }
        ui.add_space(2.0);
        ui.label(
            RichText::new(peak)
                .font(FontId::proportional(10.0))
                .color(faint_color()),
        );
    });
}

#[cfg(test)]
mod home_tests {
    use super::*;

    fn session(id: &str, game: &str, start: &str, seconds: i64) -> Session {
        let start_dt = crate::timeutil::parse_iso(start).expect("start");
        let end_dt = start_dt + chrono::Duration::seconds(seconds);
        Session {
            id: id.into(),
            game: game.into(),
            start: crate::timeutil::format_iso(start_dt),
            end: crate::timeutil::format_iso(end_dt),
            duration: seconds,
            deleted: false,
            extra: serde_json::Map::new(),
        }
    }

    #[test]
    fn daily_bars_cover_the_last_days_and_clip_at_local_midnight() {
        let records = vec![
            session("a", "A", "2026-12-20T09:00:00Z", 3600),
            session("b", "A", "2026-12-22T09:00:00Z", 1800),
            session("c", "B", "2026-12-22T10:00:00Z", 1200),
        ];
        let today = crate::timeutil::local_date(
            crate::timeutil::parse_iso("2026-12-23T12:00:00Z").unwrap(),
        );
        let bars = daily_bars(&records, today, 7);
        assert_eq!(bars.len(), 7);
        assert_eq!(bars.last().unwrap().day, today);
        let total: i64 = bars.iter().map(|bar| bar.seconds).sum();
        assert_eq!(total, 6600);
        assert_eq!(bars.iter().filter(|bar| bar.seconds > 0).count(), 2);
        let bars30 = daily_bars(&records, today, 30);
        assert_eq!(bars30.len(), 30);
        assert_eq!(bars30.iter().map(|bar| bar.seconds).sum::<i64>(), 6600);
    }

    #[test]
    fn weekday_and_hour_bars_keep_the_real_total() {
        let records = vec![
            session("a", "A", "2026-12-21T09:00:00Z", 3600),
            session("b", "A", "2026-12-21T10:00:00Z", 5400),
        ];
        let weekdays = weekday_bars(&records);
        assert_eq!(weekdays.len(), 7);
        assert_eq!(weekdays.iter().map(|(_, s)| *s).sum::<i64>(), 9000);
        // 21 Dec 2026 is a Monday.
        assert_eq!(weekdays[0].0, "Mon");
        assert_eq!(weekdays[0].1, 9000);
        let hours = hour_bars(&records);
        assert_eq!(hours.len(), 24);
        assert_eq!(hours.iter().map(|(_, s)| *s).sum::<i64>(), 9000);
    }

    #[test]
    fn weekly_goal_progress_and_one_notice_per_week() {
        let (pct, status, met) = weekly_goal_progress(1800, 60);
        assert!((pct - 0.5).abs() < 0.001);
        assert!(!met);
        assert!(status.contains("30 min left"), "{status}");
        let (pct, status, met) = weekly_goal_progress(3600, 60);
        assert_eq!(pct, 1.0);
        assert!(met);
        assert_eq!(status, "Weekly goal met");
        assert_eq!(weekly_goal_progress(3600, 0), (0.0, String::new(), false));
        assert!(weekly_goal_notice_due(3600, 60, "2026-12-21", None));
        assert!(!weekly_goal_notice_due(
            3600,
            60,
            "2026-12-21",
            Some("2026-12-21")
        ));
        assert!(weekly_goal_notice_due(
            3600,
            60,
            "2026-12-28",
            Some("2026-12-21")
        ));
        assert!(!weekly_goal_notice_due(1800, 60, "2026-12-21", None));
        assert!(!weekly_goal_notice_due(3600, 0, "2026-12-21", None));
    }

    #[test]
    fn year_summary_counts_only_that_year_and_ranks_games() {
        let records = vec![
            session("a", "Hades II", "2025-12-31T23:30:00Z", 3600),
            session("b", "Celeste", "2026-03-01T10:00:00Z", 1800),
            session("c", "Hades II", "2026-04-01T10:00:00Z", 5400),
        ];
        let summary = year_summary(&records, 2026);
        assert_eq!(summary.year, 2026);
        assert_eq!(summary.top_games.len(), 2);
        assert_eq!(summary.top_games[0].0, "Hades II");
        assert_eq!(
            summary.total_seconds,
            summary.top_games.iter().map(|(_, s)| *s).sum::<i64>()
        );
        assert!(summary.sessions >= 2);
        let empty = year_summary(&records, 2024);
        assert_eq!(empty.total_seconds, 0);
        assert!(empty.top_games.is_empty());
    }

    #[test]
    fn store_url_needs_a_real_numeric_steam_app_id() {
        assert_eq!(
            game_store_url(Some("1245620")),
            Some("https://store.steampowered.com/app/1245620/".into())
        );
        assert_eq!(
            game_store_url(Some(" 730 ")),
            Some("https://store.steampowered.com/app/730/".into())
        );
        assert!(game_store_url(None).is_none());
        assert!(game_store_url(Some("")).is_none());
        assert!(game_store_url(Some("0")).is_none());
        assert!(game_store_url(Some("abc")).is_none());
        assert!(game_store_url(Some("dir:steam")).is_none());
    }

    #[test]
    fn past_session_form_checks_date_length_and_start() {
        assert_eq!(past_session_length("1", "30").unwrap(), 5400);
        assert_eq!(past_session_length("", "45").unwrap(), 2700);
        assert!(past_session_length("", "0").is_err());
        assert!(past_session_length("abc", "").is_err());
        assert!(past_session_length("0", "60").is_err());
        assert!(past_session_length("25", "").is_err());
        let start = past_session_start("2026-12-20", 12, 0).expect("start");
        assert!(crate::timeutil::parse_iso(&start).is_some());
        assert!(past_session_start("20-12-2026", 12, 0).is_err());
        assert!(past_session_start("2026-12-20", 24, 0).is_err());
    }
}
