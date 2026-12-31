use std::collections::BTreeMap;

use chrono::Datelike;

use super::*;

#[derive(Clone)]
struct PlanUiState {
    baseline_game: String,
    baseline_hours: String,
    baseline_platform: usize,
    baseline_date: String,
    baseline_edit: Option<String>,
    backlog_game: String,
    backlog_hours: String,
    tag_game: String,
    tag_platform: usize,
    note_game: String,
    note_text: String,
    tonight_minutes: u32,
    tonight_playing: bool,
    review_game: String,
    review_stars: f32,
    review_verdict: String,
    review_notes: String,
    batch_input: String,
    watch_appid: String,
    manual_name: String,
    manual_platform: usize,
    manual_cover: String,
    finish_month: Option<(i32, u32)>,
    finish_dates: BTreeMap<String, String>,
    notice: String,
}

impl Default for PlanUiState {
    fn default() -> Self {
        Self {
            baseline_game: String::new(),
            baseline_hours: String::new(),
            baseline_platform: 0,
            baseline_date: String::new(),
            baseline_edit: None,
            backlog_game: String::new(),
            backlog_hours: String::new(),
            tag_game: String::new(),
            tag_platform: 0,
            note_game: String::new(),
            note_text: String::new(),
            tonight_minutes: 60,
            tonight_playing: false,
            review_game: String::new(),
            review_stars: 0.0,
            review_verdict: String::new(),
            review_notes: String::new(),
            batch_input: String::new(),
            watch_appid: String::new(),
            manual_name: String::new(),
            manual_platform: 0,
            manual_cover: String::new(),
            finish_month: None,
            finish_dates: BTreeMap::new(),
            notice: String::new(),
        }
    }
}

fn hours_text(seconds: i64) -> String {
    let hours = seconds.max(0) as f64 / 3600.0;
    if (hours - hours.round()).abs() < 0.005 {
        format!("{:.0}h", hours.round())
    } else {
        format!("{hours:.1}h")
    }
}

fn parse_hours(text: &str) -> Option<f64> {
    let value = text.trim().replace(',', ".");
    let hours = value.parse::<f64>().ok()?;
    (hours.is_finite() && hours > 0.0 && hours <= 1_000_000.0).then_some(hours)
}

fn backlog_label(status: &str) -> &'static str {
    match status {
        "playing" => "Playing",
        "on_hold" => "On hold",
        "finished" => "Beaten",
        "completed" => "Completed",
        "dropped" => "Dropped",
        _ => "Backlog",
    }
}

fn shift_plan_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let index = year * 12 + month.max(1) as i32 - 1 + delta;
    (index.div_euclid(12), (index.rem_euclid(12) + 1) as u32)
}

fn default_plan_month(
    today: chrono::NaiveDate,
    plans: &[crate::extras::FinishByPlan],
) -> (i32, u32) {
    let this_month = (today.year(), today.month());
    if plans.iter().any(|plan| {
        plan.finish_on
            .is_some_and(|date| (date.year(), date.month()) == this_month)
    }) {
        return this_month;
    }
    plans
        .iter()
        .filter_map(|plan| plan.finish_on)
        .min()
        .map(|date| (date.year(), date.month()))
        .unwrap_or(this_month)
}

fn finish_plan_summary(plan: &crate::extras::FinishByPlan, today: chrono::NaiveDate) -> String {
    if let Some(date) = plan.target_date {
        if plan.expected_hours <= 0.0 {
            return format!(
                "Finish by {}: add expected hours to see the weekly target",
                date.format("%d %b %Y")
            );
        }
        if plan.remaining_hours <= 0.0 {
            return format!(
                "Finish by {}: expected hours reached",
                date.format("%d %b %Y")
            );
        }
        if plan.past_target {
            let days = (today - date).num_days().max(0);
            return if days == 0 {
                format!("Due today: {:.1} h left", plan.remaining_hours)
            } else {
                format!(
                    "Finish-by date passed by {days} day(s): {:.1} h left",
                    plan.remaining_hours
                )
            };
        }
        if let Some(needed) = plan.required_hours_per_week {
            return format!(
                "Finish by {}: {:.1} h left, {:.1} h/week needed",
                date.format("%d %b %Y"),
                plan.remaining_hours,
                needed
            );
        }
    }
    if plan.hours_per_week > 0.0 {
        if plan.expected_hours <= 0.0 {
            return format!(
                "{:.1} h/week planned: add expected hours to project a finish date",
                plan.hours_per_week
            );
        }
        if plan.remaining_hours <= 0.0 {
            return format!(
                "{:.1} h/week planned: expected hours reached",
                plan.hours_per_week
            );
        }
        if let Some(date) = plan.finish_on {
            return format!(
                "Projected finish {} at {:.1} h/week ({:.1} h left)",
                date.format("%d %b %Y"),
                plan.hours_per_week,
                plan.remaining_hours
            );
        }
    }
    "Set a finish-by date or hours per week.".into()
}

impl GameHoursApp {
    /// Plan & history: past hours apart from tracked sessions, platforms,
    /// backlog, yearly goal, milestones and notes/counters.
    pub(super) fn plan(&mut self, ui: &mut Ui) {
        let shared = self.shared.clone();
        let sessions = self.cache.all.clone();
        let config = shared.config();
        let extras = shared.extras_snapshot();
        let lengths = crate::lengths::load_cache(&shared.paths.root);
        let today = local_date(utcnow());
        let state_id = ui.make_persistent_id("plan-ui-state");
        let mut state = ui
            .data(|data| data.get_temp::<PlanUiState>(state_id))
            .unwrap_or_default();

        let content_w = page_content_width(ui.ctx().content_rect().width());
        self.page_header(
            ui,
            "PLAN",
            "Plan & history",
            "Imported past hours, platform tags, backlog, goals and milestones. Everything here comes from your own data and stays on this PC.",
        );
        ui.add_space(GAP_LG);

        let mut import_steam = false;
        let mut save_baseline = false;
        let mut edit_baseline: Option<crate::extras::Baseline> = None;
        let mut remove_baseline: Option<String> = None;
        let mut add_backlog = false;
        let mut add_batch = false;
        let mut add_watch = false;
        let mut remove_watch: Option<String> = None;
        let mut add_manual = false;
        let mut remove_manual: Option<String> = None;
        let mut remove_backlog: Option<String> = None;
        let mut change_status: Option<(String, String)> = None;
        let mut change_hours: Option<(String, f64)> = None;
        let mut set_finish_date: Option<(String, String)> = None;
        let mut change_hours_per_week: Option<(String, f64)> = None;
        let mut clear_finish_plan: Option<String> = None;
        let mut change_length_style: Option<(String, String)> = None;
        let mut save_goal: Option<u32> = None;
        let mut save_tag = false;
        let mut remove_tags: Option<(String, String)> = None;
        let mut save_note = false;
        let mut edit_note: Option<(String, String)> = None;
        let mut clear_note: Option<String> = None;
        let mut save_review = false;
        let mut remove_review: Option<String> = None;
        let mut set_price: Option<(String, Option<f64>)> = None;

        egui::ScrollArea::vertical()
            .id_salt("plan-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(content_w);
                ui.spacing_mut().item_spacing.y = 0.0;

                if !state.notice.is_empty() {
                    card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(&state.notice)
                                .font(FontId::proportional(11.0))
                                .color(muted_color()),
                        );
                    });
                    ui.add_space(GAP_MD);
                }

                // ------------------------------------------------ past hours
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "download-04", "Past hours");
                    ui.add_space(GAP_XS);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Hours you already had before Game Hours. They are stored in extras.json, apart from tracked sessions, and never enter your tracked totals or the web upload.",
                            )
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                        )
                        .wrap(),
                    );
                    ui.add_space(GAP_SM);
                    let tracked_total: i64 = sessions
                        .iter()
                        .filter(|session| !session.deleted)
                        .map(|session| session.duration.max(0))
                        .sum();
                    ui.label(
                        RichText::new(format!(
                            "Tracked sessions: {} · Before Game Hours: {} · Shown apart",
                            hours_text(tracked_total),
                            hours_text(extras.baseline_total())
                        ))
                        .font(mono(10.5))
                        .color(text_color()),
                    );
                    ui.add_space(GAP_SM);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                        if primary_icon_button(ui, "download-04", "Import Steam local files").clicked()
                        {
                            import_steam = true;
                        }
                        ui.label(
                            RichText::new("Epic and GOG local files carry no play time, so they are not imported.")
                                .font(FontId::proportional(10.0))
                                .color(faint_color()),
                        );
                    });
                    ui.add_space(GAP_MD);
                    let field_w = ((ui.available_width() - GAP_SM * 4.0 - 80.0) / 4.0).max(90.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                        text_field(
                            ui,
                            "plan-baseline-game",
                            &mut state.baseline_game,
                            "Game name",
                            field_w,
                            CONTROL_H,
                        );
                        text_field(
                            ui,
                            "plan-baseline-hours",
                            &mut state.baseline_hours,
                            "Hours, e.g. 12.5",
                            field_w,
                            CONTROL_H,
                        );
                        text_field(
                            ui,
                            "plan-baseline-date",
                            &mut state.baseline_date,
                            "Date (YYYY-MM-DD)",
                            field_w,
                            CONTROL_H,
                        );
                        let platform = crate::extras::PLATFORMS
                            [state.baseline_platform % crate::extras::PLATFORMS.len()];
                        if secondary_button(ui, platform).clicked() {
                            state.baseline_platform =
                                (state.baseline_platform + 1) % crate::extras::PLATFORMS.len();
                        }
                        let label = if state.baseline_edit.is_some() {
                            "Save changes"
                        } else {
                            "Add old hours"
                        };
                        if secondary_button(ui, label).clicked() {
                            save_baseline = true;
                        }
                        if state.baseline_edit.is_some() && secondary_button(ui, "Cancel").clicked() {
                            state.baseline_edit = None;
                            state.baseline_game.clear();
                            state.baseline_hours.clear();
                            state.baseline_date.clear();
                        }
                    });
                    if !extras.baselines.is_empty() {
                        ui.add_space(GAP_MD);
                        for row in &extras.baselines {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} · {} · {}",
                                        row.game,
                                        row.platform,
                                        row.before_game_label(),
                                        row.source_label()
                                    ))
                                    .font(FontId::proportional(11.0))
                                    .color(text_color()),
                                );
                                if secondary_button(ui, "Edit").clicked() {
                                    edit_baseline = Some(row.clone());
                                }
                                if secondary_icon_button(ui, "trash", "Remove").clicked() {
                                    remove_baseline = Some(row.id.clone());
                                }
                            });
                        }
                    }
                    ui.add_space(GAP_SM);
                });
                ui.add_space(GAP_MD);

                // ---------------------------------------------------- backlog
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "checkmark-badge-01", "Backlog & yearly goal");
                    ui.add_space(GAP_XS);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Set a status and expected length. The finish date uses your own real pace over the last 28 days, and stays blank when there is not enough data. Add a finish-by date or hours per week below to plan in the finish-by calendar; projected dates move as real tracked play reduces what is left.",
                            )
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                        )
                        .wrap(),
                    );
                    ui.add_space(GAP_SM);
                    let field_w = ((ui.available_width() - GAP_SM * 2.0 - 90.0) / 2.0).max(100.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                        text_field(
                            ui,
                            "plan-backlog-game",
                            &mut state.backlog_game,
                            "Game name",
                            field_w,
                            CONTROL_H,
                        );
                        text_field(
                            ui,
                            "plan-backlog-hours",
                            &mut state.backlog_hours,
                            "Expected hours (optional)",
                            field_w,
                            CONTROL_H,
                        );
                        if secondary_button(ui, "Add to backlog").clicked() {
                            add_backlog = true;
                        }
                    });
                    ui.add_space(GAP_SM);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                        text_field(
                            ui,
                            "plan-batch-games",
                            &mut state.batch_input,
                            "Paste game names (one per line or comma separated)",
                            (ui.available_width() - 160.0).max(140.0),
                            CONTROL_H,
                        );
                        let names = crate::extras::batch_game_names(&state.batch_input);
                        if secondary_button(ui, &format!("Preview & add {} game(s)", names.len())).clicked() {
                            add_batch = true;
                        }
                    });
                    let preview = crate::extras::batch_game_names(&state.batch_input);
                    if !preview.is_empty() {
                        let existing = preview
                            .iter()
                            .filter(|name| extras.has_backlog(name))
                            .count();
                        ui.label(mono_label(
                            format!("MATCH PREVIEW: {} NEW · {} ALREADY ON YOUR BACKLOG", preview.len() - existing, existing),
                            8.0,
                        ));
                    }
                    let pace = crate::extras::recent_pace_seconds_per_day(&sessions, today, 28);
                    let summaries: BTreeMap<String, crate::extras::GameSummary> =
                        crate::extras::game_summaries(&sessions, &extras)
                            .into_iter()
                            .map(|row| (row.game.to_lowercase(), row))
                            .collect();
                    let finish_plans = crate::extras::finish_by_plan(&extras, &sessions, today);
                    if extras.backlog.is_empty() {
                        ui.add_space(GAP_SM);
                        ui.label(
                            RichText::new("No backlog games yet.")
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        );
                    } else {
                        ui.add_space(GAP_SM);
                        for (key, entry) in &extras.backlog {
                            let tracked = summaries
                                .get(key)
                                .map(|row| row.tracked_seconds)
                                .unwrap_or(0);
                            let estimate = crate::extras::estimate_finish(
                                tracked,
                                entry.expected_hours,
                                &sessions,
                                today,
                            );
                            let estimate_text = match estimate {
                                Some(date) => format!("Recent pace estimate: {}", date.format("%d %b %Y")),
                                None if crate::extras::is_finished_status(&entry.status) => backlog_label(&entry.status).to_string(),
                                None if entry.expected_hours <= 0.0 => {
                                    "No expected length yet".to_string()
                                }
                                None if pace <= 0.0 => {
                                    "Not enough recent play time to estimate".to_string()
                                }
                                None => "Estimate not available".to_string(),
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                                ui.label(
                                    RichText::new(key)
                                        .font(FontId::proportional(11.5))
                                        .color(text_color()),
                                );
                                let mut status = entry.status.clone();
                                egui::ComboBox::from_id_salt(("plan-status", key))
                                    .selected_text(backlog_label(&status))
                                    .show_ui(ui, |ui| {
                                        for option in crate::extras::BACKLOG_STATUSES {
                                            if ui
                                                .selectable_value(
                                                    &mut status,
                                                    option.to_string(),
                                                    backlog_label(option),
                                                )
                                                .clicked()
                                            {
                                                change_status = Some((key.clone(), option.into()));
                                            }
                                        }
                                    });
                                let mut hours = entry.expected_hours;
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut hours)
                                            .range(0.0..=10_000.0)
                                            .speed(0.5)
                                            .suffix(" h"),
                                    )
                                    .changed()
                                {
                                    change_hours = Some((key.clone(), hours));
                                }
                                if let Some(length) = crate::lengths::lookup_length(&lengths, key) {
                                    let selected = extras.length_style(key);
                                    let mut style = selected;
                                    egui::ComboBox::from_id_salt(("plan-length-style", key))
                                        .selected_text(style.label())
                                        .show_ui(ui, |ui| {
                                            for option in crate::lengths::LengthStyle::ALL {
                                                if ui
                                                    .selectable_value(&mut style, option, option.label())
                                                    .clicked()
                                                {
                                                    change_length_style = Some((
                                                        key.clone(),
                                                        option.key().to_string(),
                                                    ));
                                                }
                                            }
                                        });
                                    ui.label(
                                        RichText::new(length.style_summary(selected))
                                            .font(mono(8.5))
                                            .color(muted_color()),
                                    );
                                }
                                let mut meta = format!(
                                "{} tracked · {}",
                                hours_text(tracked),
                                estimate_text
                            );
                            if let Some(date) = &entry.started_on {
                                meta.push_str(&format!(" · started {date}"));
                            }
                            if let Some(date) = &entry.finished_on {
                                meta.push_str(&format!(" · finished {date}"));
                            }
                            ui.label(
                                RichText::new(meta)
                                    .font(mono(10.0))
                                    .color(muted_color()),
                            );
                                if secondary_icon_button(ui, "trash", "Remove from backlog").clicked() {
                                    remove_backlog = Some(key.clone());
                                }
                            });
                            if matches!(entry.status.as_str(), "backlog" | "playing" | "on_hold") {
                                if let Some(plan) = finish_plans.iter().find(|plan| plan.game == *key) {
                                    let mut date_value = state
                                        .finish_dates
                                        .get(key)
                                        .cloned()
                                        .unwrap_or_else(|| {
                                            plan.target_date
                                                .map(|date| date.format("%Y-%m-%d").to_string())
                                                .unwrap_or_default()
                                        });
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                                        let date_response = text_field(
                                            ui,
                                            &format!("plan-finish-date-{key}"),
                                            &mut date_value,
                                            "Finish by (YYYY-MM-DD)",
                                            168.0,
                                            CONTROL_H,
                                        );
                                        date_response.widget_info(|| {
                                            egui::WidgetInfo::labeled(
                                                egui::Role::TextInput,
                                                ui.is_enabled(),
                                                format!("Finish-by date for {key} (YYYY-MM-DD)"),
                                            )
                                        });
                                        if secondary_button(ui, "Set finish date").clicked() {
                                            set_finish_date = Some((
                                                key.clone(),
                                                date_value.trim().to_string(),
                                            ));
                                        }
                                        let mut weekly = plan.hours_per_week;
                                        let weekly_response = ui.add(
                                            egui::DragValue::new(&mut weekly)
                                                .range(0.0..=168.0)
                                                .speed(0.5)
                                                .fixed_decimals(1)
                                                .suffix(" h/week (0 off)"),
                                        );
                                        weekly_response.widget_info(|| {
                                            egui::WidgetInfo::labeled(
                                                egui::Role::Slider,
                                                ui.is_enabled(),
                                                format!("Hours per week for {key}"),
                                            )
                                        });
                                        if weekly_response.changed() {
                                            change_hours_per_week =
                                                Some((key.clone(), weekly));
                                        }
                                        if (plan.target_date.is_some() || plan.hours_per_week > 0.0)
                                            && secondary_button(ui, "Clear finish-by").clicked()
                                        {
                                            clear_finish_plan = Some(key.clone());
                                        }
                                    });
                                    state.finish_dates.insert(key.clone(), date_value);
                                    if plan.target_date.is_some() || plan.hours_per_week > 0.0 {
                                        ui.label(
                                            RichText::new(finish_plan_summary(plan, today))
                                                .font(mono(9.0))
                                                .color(muted_color()),
                                        );
                                    }
                                }
                            }
                        }
                    }
                    ui.add_space(GAP_MD);
                    section_icon(ui, "calendar-03", "Finish-by calendar");
                    ui.add_space(GAP_XS);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Shows each queued game on its finish-by date, or its projected date from planned hours per week. Dates use remaining hours after real tracked sessions, so playing moves them earlier. A missing expected length is shown plainly, never guessed.",
                            )
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                        )
                        .wrap(),
                    );
                    let mut planned_by_day: BTreeMap<chrono::NaiveDate, Vec<String>> =
                        BTreeMap::new();
                    for plan in &finish_plans {
                        if let Some(date) = plan.finish_on {
                            planned_by_day
                                .entry(date)
                                .or_default()
                                .push(plan.game.clone());
                        }
                    }
                    let this_month = (today.year(), today.month());
                    let (year, month) = state
                        .finish_month
                        .unwrap_or_else(|| default_plan_month(today, &finish_plans));
                    ui.add_space(GAP_SM);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                        if secondary_button(ui, "Previous month").clicked() {
                            state.finish_month = Some(shift_plan_month(year, month, -1));
                        }
                        let month_label = chrono::NaiveDate::from_ymd_opt(year, month, 1)
                            .map(|date| date.format("%B %Y").to_string())
                            .unwrap_or_else(|| format!("{year:04}-{month:02}"));
                        ui.label(
                            RichText::new(month_label)
                                .font(FontId::proportional(12.5))
                                .color(text_color()),
                        );
                        if secondary_button(ui, "Next month").clicked() {
                            state.finish_month = Some(shift_plan_month(year, month, 1));
                        }
                        if (year, month) != this_month
                            && secondary_button(ui, "This month").clicked()
                        {
                            state.finish_month = Some(this_month);
                        }
                    });
                    let cell_w = ((ui.available_width() - GAP_XS * 6.0) / 7.0).max(32.0);
                    let name_chars = ((cell_w / 6.5).floor() as usize).clamp(3, 18);
                    ui.add_space(GAP_XS);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP_XS;
                        for label in ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"] {
                            ui.allocate_ui_with_layout(
                                Vec2::new(cell_w, 16.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(label)
                                                .font(mono_medium(8.0))
                                                .color(muted_color()),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                        }
                    });
                    let grid = crate::extras::month_grid(year, month);
                    let mut visible_dates = 0usize;
                    for week in &grid {
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = GAP_XS;
                            for slot in week {
                                let Some(day) = slot else {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(cell_w, 58.0),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |_ui| {},
                                    );
                                    continue;
                                };
                                let games = planned_by_day.get(day);
                                if games.is_some() {
                                    visible_dates += 1;
                                }
                                let is_today = *day == today;
                                let fill = if is_today {
                                    crate::ui_theme::accent_soft()
                                } else {
                                    crate::ui_theme::panel_soft()
                                };
                                let border = if is_today {
                                    crate::ui_theme::accent()
                                } else {
                                    crate::ui_theme::line()
                                };
                                ui.allocate_ui_with_layout(
                                    Vec2::new(cell_w, 58.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_min_size(Vec2::new(cell_w, 58.0));
                                        egui::Frame::NONE
                                            .fill(fill)
                                            .stroke(egui::Stroke::new(1.0_f32, border))
                                            .corner_radius(6.0)
                                            .inner_margin(egui::Margin::same(4))
                                            .show(ui, |ui| {
                                                ui.set_width((cell_w - 10.0).max(8.0));
                                                ui.set_min_height(48.0);
                                                ui.spacing_mut().item_spacing.y = 1.0;
                                                ui.label(
                                                    RichText::new(day.day().to_string())
                                                        .font(mono_medium(9.0))
                                                        .color(if is_today {
                                                            crate::ui_theme::accent()
                                                        } else {
                                                            text_color()
                                                        }),
                                                );
                                                if let Some(games) = games {
                                                    for game in games.iter().take(2) {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(truncate(
                                                                    game,
                                                                    name_chars,
                                                                ))
                                                                .font(FontId::proportional(8.5))
                                                                .color(text_color()),
                                                            )
                                                            .truncate(),
                                                        );
                                                    }
                                                    if games.len() > 2 {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(format!(
                                                                    "+{} more",
                                                                    games.len() - 2
                                                                ))
                                                                .font(mono(7.5))
                                                                .color(muted_color()),
                                                            )
                                                            .truncate(),
                                                        );
                                                    }
                                                }
                                            });
                                    },
                                );
                            }
                        });
                    }
                    ui.add_space(GAP_XS);
                    if finish_plans.iter().all(|plan| plan.finish_on.is_none()) {
                        ui.label(
                            RichText::new(
                                "No finish-by dates yet. Add expected hours, then set a finish-by date or hours per week on a backlog row.",
                            )
                            .font(FontId::proportional(10.0))
                            .color(muted_color()),
                        );
                    } else if visible_dates == 0 {
                        ui.label(
                            RichText::new(
                                "No finish-by dates in this month. Use Previous month, Next month or This month.",
                            )
                            .font(FontId::proportional(10.0))
                            .color(muted_color()),
                        );
                    } else {
                        ui.label(
                            RichText::new(format!(
                                "{} finish-by date(s) in this month.",
                                visible_dates
                            ))
                            .font(mono(9.0))
                            .color(muted_color()),
                        );
                    }
                    ui.add_space(GAP_MD);
                    let finished =
                        crate::extras::finished_games_in_year(&extras, &sessions, today.year());
                    let mut goal = extras.yearly_goal;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                        ui.label(
                            RichText::new(format!("Games to finish in {}", today.year()))
                                .font(FontId::proportional(11.0))
                                .color(text_color()),
                        );
                        if ui
                            .add(egui::DragValue::new(&mut goal).range(0..=100).speed(1))
                            .changed()
                        {
                            save_goal = Some(goal);
                        }
                        let progress = if extras.yearly_goal == 0 {
                            format!(
                                "No goal set · {} finished so far",
                                finished.len()
                            )
                        } else {
                            format!(
                                "{} of {} finished",
                                finished.len(),
                                extras.yearly_goal
                            )
                        };
                        ui.label(
                            RichText::new(progress)
                                .font(mono(10.0))
                                .color(muted_color()),
                        );
                    });
                    ui.add_space(GAP_SM);
                });
                ui.add_space(GAP_MD);

                // ------------------------------------------------ release watch
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "calendar-03", "Release watch");
                    ui.add_space(GAP_XS);
                    ui.add(
                        egui::Label::new(
                            RichText::new("Unreleased games with real Steam release dates. No date is invented; the calendar export only writes entries with a full date.")
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        )
                        .wrap(),
                    );
                    ui.add_space(GAP_SM);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                        text_field(ui, "watch-appid", &mut state.watch_appid, "Steam app id, e.g. 1145360", 160.0, CONTROL_H);
                        if secondary_button(ui, "Check release date").clicked() {
                            add_watch = true;
                        }
                        if !extras.watchlist.is_empty() && secondary_button(ui, "Export calendar (.ics)").clicked() {
                            let ics = crate::watchlist::calendar_ics(&extras.watchlist);
                            let path = shared.paths.root.join("watchlist.ics");
                            state.notice = match std::fs::write(&path, ics) {
                                Ok(()) => format!("Release calendar saved to {}", path.display()),
                                Err(err) => format!("Could not save the release calendar: {err}"),
                            };
                        }
                    });
                    for entry in &extras.watchlist {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                            ui.label(
                                RichText::new(format!("{} - {}", entry.name, entry.release_date))
                                    .font(FontId::proportional(11.0))
                                    .color(text_color()),
                            );
                            ui.label(
                                RichText::new(format!("app {} - fetched {}", entry.appid, entry.fetched_at))
                                    .font(mono(8.5))
                                    .color(faint_color()),
                            );
                            if secondary_icon_button(ui, "trash", "Remove from release watch").clicked() {
                                remove_watch = Some(entry.appid.clone());
                            }
                        });
                    }
                    ui.add_space(GAP_SM);
                });
                ui.add_space(GAP_MD);

                // ------------------------------------------------ manual entries
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "book-02", "Manual entries");
                    ui.add_space(GAP_XS);
                    ui.add(
                        egui::Label::new(
                            RichText::new("Retro, demos, Japanese versions, itch games or discs: add a name, platform and optional cover image path. The cover is cropped and kept in covers/.")
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        )
                        .wrap(),
                    );
                    ui.add_space(GAP_SM);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                        text_field(ui, "manual-game-name", &mut state.manual_name, "Game name", 150.0, CONTROL_H);
                        let platform = crate::extras::PLATFORMS
                            [state.manual_platform % crate::extras::PLATFORMS.len()];
                        if secondary_button(ui, platform).clicked() {
                            state.manual_platform =
                                (state.manual_platform + 1) % crate::extras::PLATFORMS.len();
                        }
                        text_field(ui, "manual-game-cover", &mut state.manual_cover, "Cover image path (optional)", 220.0, CONTROL_H);
                        if secondary_button(ui, "Add manual entry").clicked() {
                            add_manual = true;
                        }
                    });
                    for game in &extras.manual_games {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                            let cover = if game.cover.is_empty() {
                                "no cover".to_string()
                            } else {
                                game.cover.clone()
                            };
                            ui.label(
                                RichText::new(format!("{} - {} - {}", game.name, game.platform, cover))
                                    .font(FontId::proportional(10.5))
                                    .color(text_color()),
                            );
                            if secondary_icon_button(ui, "trash", "Remove manual entry").clicked() {
                                remove_manual = Some(game.name.clone());
                            }
                        });
                    }
                    ui.add_space(GAP_SM);
                });
                ui.add_space(GAP_MD);

                // ------------------------------------------- what to play tonight
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "checkmark-badge-01", "What to play tonight");
                    ui.add_space(GAP_XS);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Pick from your own backlog by the time you have. Lengths come from real Plan expected hours or a cached HowLongToBeat lookup; an unchecked length is marked, never guessed.",
                            )
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                        )
                        .wrap(),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                        for (minutes, label) in [
                            (30u32, "30 min"),
                            (60, "1 h"),
                            (120, "2 h"),
                            (180, "3 h+"),
                        ] {
                            ui.selectable_value(&mut state.tonight_minutes, minutes, label);
                        }
                        ui.checkbox(&mut state.tonight_playing, "Include playing");
                    });
                    let picks = crate::extras::what_to_play_tonight(
                        &extras,
                        &sessions,
                        &lengths,
                        state.tonight_minutes,
                        state.tonight_playing,
                    );
                    if picks.is_empty() {
                        ui.label(
                            RichText::new(
                                "No backlog game fits that time with a known length yet. Add expected hours on a backlog row or look up its length in Settings.",
                            )
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                        );
                    } else {
                        for pick in picks.iter().take(5) {
                            let detail = if pick.known {
                                format!(
                                    "{} - {:.1} h left of {:.1} h ({})",
                                    backlog_label(&pick.status),
                                    pick.remaining_hours,
                                    pick.length_hours,
                                    pick.length_source
                                )
                            } else {
                                format!(
                                    "{} - {} ({}); not counted as a fit",
                                    backlog_label(&pick.status),
                                    pick.length_source,
                                    "length unknown"
                                )
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                                ui.label(
                                    RichText::new(&pick.game)
                                        .font(FontId::proportional(11.5))
                                        .color(text_color()),
                                );
                                ui.label(
                                    RichText::new(detail)
                                        .font(mono(9.0))
                                        .color(muted_color()),
                                );
                            });
                        }
                        if picks.len() > 5 {
                            ui.label(
                                RichText::new(format!("+ {} more fit", picks.len() - 5))
                                    .font(mono(8.5))
                                    .color(faint_color()),
                            );
                        }
                    }
                });
                ui.add_space(GAP_MD);

                // --------------------------------------------- backlog burn rate
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "checkmark-badge-01", "Backlog burn rate");
                    ui.add_space(GAP_XS);
                    let burn = crate::extras::backlog_burn_rate(&extras, &sessions, today);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&burn.line)
                                .font(FontId::proportional(10.5))
                                .color(text_color()),
                        )
                        .wrap(),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Last 6 months: {:.1} h beaten, {:.1} h added; net {:.1} h/month; {:.1} h left with a known length",
                            burn.finished_hours,
                            burn.added_hours,
                            burn.net_hours_per_month,
                            burn.remaining_hours
                        ))
                        .font(mono(9.0))
                        .color(muted_color()),
                    );
                    for row in burn.months.iter().rev().take(6) {
                        ui.label(
                            RichText::new(format!(
                                "{}  beaten {:.1} h  |  added {:.1} h",
                                row.month, row.finished_hours, row.added_hours
                            ))
                            .font(mono(9.0))
                            .color(faint_color()),
                        );
                    }
                    if let Some(date) = burn.clear_on {
                        ui.label(
                            RichText::new(format!("Clear date: {}", date.format("%d %b %Y")))
                                .font(mono(9.5))
                                .color(muted_color()),
                        );
                    }
                });
                ui.add_space(GAP_MD);

                // -------------------------------------------------- unplayed audit
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "trash", "Unplayed audit");
                    ui.add_space(GAP_XS);
                    let cache = shared.import_cache();
                    let mut library_rows = cache.games;
                    for game in shared.scan_snapshot().results {
                        if !game.name.trim().is_empty() {
                            library_rows.push(crate::imports::StoreGame {
                                appid: game.appid.unwrap_or_default(),
                                name: game.name,
                                hours: None,
                                hours_last_two_weeks: None,
                            });
                        }
                    }
                    let audit = crate::unplayed::audit(
                        &library_rows,
                        &sessions,
                        &extras.game_prices,
                        &extras,
                        &lengths,
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{} never-launched game(s) - {:.1} h known waiting - ${:.2} in entered prices",
                                audit.games.len(),
                                audit.known_hours,
                                audit.money
                            ))
                            .font(FontId::proportional(11.0))
                            .color(text_color()),
                        )
                        .wrap(),
                    );
                    if !audit.games.is_empty() {
                        egui::ScrollArea::vertical()
                            .id_salt("unplayed-audit-list")
                            .max_height(220.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for row in &audit.games {
                                    let app = if row.appid.trim().is_empty() {
                                        String::new()
                                    } else {
                                        format!(" (app {})", row.appid)
                                    };
                                    let hours = match row.known_hours {
                                        Some(value) => format!("{value:.1} h waiting"),
                                        None => "hours not known".into(),
                                    };
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing =
                                            Vec2::new(GAP_SM, GAP_XS);
                                        ui.label(
                                            RichText::new(format!(
                                                "{}{} - {}",
                                                row.name, app, hours
                                            ))
                                            .font(mono(9.0))
                                            .color(muted_color()),
                                        );
                                        let mut price = row.price.unwrap_or(0.0);
                                        let label = format!("Price paid for {}", row.name);
                                        let response = ui.add(
                                            egui::DragValue::new(&mut price)
                                                .range(0.0..=99_999.0)
                                                .speed(1.0)
                                                .fixed_decimals(2)
                                                .prefix("$")
                                                .suffix(" paid"),
                                        );
                                        response.widget_info(|| {
                                            egui::WidgetInfo::labeled(
                                                egui::Role::Slider,
                                                ui.is_enabled(),
                                                &label,
                                            )
                                        });
                                        if response.changed() {
                                            set_price = Some((
                                                row.name.clone(),
                                                crate::extras::parse_price_value(price),
                                            ));
                                        }
                                    });
                                }
                            });
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(&audit.note)
                                .font(FontId::proportional(10.0))
                                .color(muted_color()),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(GAP_MD);

                // -------------------------------------------------- discoveries
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "sparkles", "Discoveries");
                    ui.add_space(GAP_XS);
                    let details = crate::details::load_cache(&shared.paths.root);
                    let found = crate::discoveries::discoveries(&sessions, &details, today);
                    if found.returning.is_none() && found.comfort.is_none() && found.genre.is_none()
                    {
                        ui.label(
                            RichText::new(
                                "No discoveries yet. They appear from real local history: a game you returned to after months, a comfort game played in three or more sessions, or a recent favourite genre from cached IGDB/Steam details.",
                            )
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                        );
                    }
                    if let Some(row) = &found.returning {
                        ui.label(
                            RichText::new(format!(
                                "Returning: {} after {} days, back on {}",
                                row.game, row.gap_days, row.returned_on
                            ))
                            .font(mono(9.5))
                            .color(text_color()),
                        );
                    }
                    if let Some(row) = &found.comfort {
                        ui.label(
                            RichText::new(format!(
                                "Comfort game: {} - {} sessions, {:.1} h",
                                row.game, row.sessions, row.hours
                            ))
                            .font(mono(9.5))
                            .color(text_color()),
                        );
                    }
                    if let Some(row) = &found.genre {
                        let source = if details.values().any(|item| !item.genres.is_empty()) {
                            "cached game details"
                        } else {
                            "no cached genre data"
                        };
                        ui.label(
                            RichText::new(format!(
                                "Favourite genre in the last 90 days: {} - {:.1} h, {}% of attributed play ({})",
                                row.genre, row.hours, row.share_percent, source
                            ))
                            .font(mono(9.5))
                            .color(muted_color()),
                        );
                    }
                });
                ui.add_space(GAP_MD);

                // -------------------------------------------------- milestones
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "fire", "Milestones");
                    ui.add_space(GAP_XS);
                    let earned = crate::extras::milestones(&sessions, today);
                    if earned.is_empty() {
                        ui.label(
                            RichText::new(
                                "No milestones yet. They come only from real sessions, finished games and full years.",
                            )
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                        );
                    } else {
                        for item in earned.iter().take(12) {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, 2.0);
                                ui.label(
                                    RichText::new(&item.earned_on)
                                        .font(mono(10.0))
                                        .color(accent()),
                                );
                                ui.label(
                                    RichText::new(&item.title)
                                        .font(FontId::proportional(11.0))
                                        .color(text_color()),
                                );
                                ui.label(
                                    RichText::new(&item.detail)
                                        .font(FontId::proportional(10.0))
                                        .color(muted_color()),
                                );
                            });
                        }
                    }
                    ui.add_space(GAP_SM);
                });
                ui.add_space(GAP_MD);

                // ------------------------------------------ ratings & verdicts
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "star", "Ratings & verdicts");
                    ui.add_space(GAP_XS);
                    let field_w = ((ui.available_width() - GAP_SM * 3.0) / 3.0).max(90.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                        text_field(ui, "review-game", &mut state.review_game, "Game name", field_w, CONTROL_H);
                        ui.add(
                            egui::DragValue::new(&mut state.review_stars)
                                .range(0.0..=5.0)
                                .speed(0.5)
                                .prefix("")
                                .suffix(" / 5 stars"),
                        );
                        if secondary_button(ui, "Save review").clicked() {
                            save_review = true;
                        }
                    });
                    text_field(ui, "review-verdict", &mut state.review_verdict, "One-line verdict", ui.available_width(), CONTROL_H);
                    text_field(ui, "review-notes", &mut state.review_notes, "Notes", ui.available_width(), CONTROL_H);
                    let mut reviews: Vec<(String, crate::extras::GameReview)> = extras
                        .game_reviews
                        .iter()
                        .map(|(key, review)| (key.clone(), review.clone()))
                        .collect();
                    reviews.sort_by(|a, b| a.0.cmp(&b.0));
                    if !reviews.is_empty() {
                        ui.add_space(GAP_SM);
                        for (key, review) in reviews {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                                let stars = review.stars_label();
                                let mut line = format!("{key}: {stars}");
                                if !review.verdict.is_empty() {
                                    line.push_str(&format!(" - {}", review.verdict));
                                }
                                if !review.notes.is_empty() {
                                    line.push_str(&format!(" ({})", review.notes));
                                }
                                ui.label(RichText::new(line).font(FontId::proportional(10.5)).color(text_color()));
                                if secondary_icon_button(ui, "trash", "Remove review").clicked() {
                                    remove_review = Some(key.clone());
                                }
                            });
                        }
                    }
                    ui.add_space(GAP_SM);
                });
                ui.add_space(GAP_MD);

                // ------------------------------------------ sources & heatmap
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "chart-02", "Sources & play rhythm heatmap");
                    ui.add_space(GAP_XS);
                    let summaries = crate::extras::game_summaries(&sessions, &extras);
                    for row in summaries.iter().take(6) {
                        for line in extras.source_rows(&row.game, row.tracked_seconds) {
                            ui.label(
                                RichText::new(format!("{} · {}", row.game, line))
                                    .font(mono(9.0))
                                    .color(muted_color()),
                            );
                        }
                    }
                    let grid = crate::heatmap::weekday_hour_heatmap(&sessions);
                    let days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
                    for (index, day) in days.iter().enumerate() {
                        let hours: Vec<String> = grid[index]
                            .iter()
                            .enumerate()
                            .filter(|(_, seconds)| **seconds > 0)
                            .map(|(hour, seconds)| format!("{hour:02}:{}", seconds / 60))
                            .collect();
                        let text = if hours.is_empty() {
                            format!("{day}: no play")
                        } else {
                            format!("{day}: {}", hours.join(" "))
                        };
                        ui.label(RichText::new(text).font(mono(8.5)).color(muted_color()));
                    }
                    ui.label(
                        RichText::new("Heatmap cells are local weekday and hour with minutes played; empty hours are hidden.")
                            .font(FontId::proportional(9.5))
                            .color(faint_color()),
                    );
                    ui.add_space(GAP_SM);
                });
                ui.add_space(GAP_MD);

                // ------------------------------------------------ per game rows
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "library", "Per game, apart");
                    ui.add_space(GAP_XS);
                    let summaries = crate::extras::game_summaries(&sessions, &extras);
                    if summaries.is_empty() {
                        ui.label(
                            RichText::new("No tracked or imported games yet.")
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        );
                    } else {
                        for row in summaries {
                            let mut meta = format!(
                                "Tracked {} · Before Game Hours {} · Total {}",
                                hours_text(row.tracked_seconds),
                                hours_text(row.imported_seconds),
                                hours_text(row.total_seconds)
                            );
                            if !row.platforms.is_empty() {
                                meta.push_str(&format!(" · {}", row.platforms.join(", ")));
                            }
                            if row.deaths > 0 || row.bosses > 0 {
                                meta.push_str(&format!(
                                    " · Deaths {} · Bosses {}",
                                    row.deaths, row.bosses
                                ));
                            }
                            if let Some(review) = extras.game_review(&row.game) {
                                if !review.verdict.is_empty() {
                                    meta.push_str(&format!(" · {}", review.verdict));
                                }
                                if review.half_stars > 0 {
                                    meta.push_str(&format!(" · {}", review.stars_label()));
                                }
                            }
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, 2.0);
                                ui.label(
                                    RichText::new(&row.game)
                                        .font(FontId::proportional(11.0))
                                        .color(text_color()),
                                );
                                ui.label(
                                    RichText::new(meta)
                                        .font(mono(10.0))
                                        .color(muted_color()),
                                );
                            });
                        }
                    }
                    ui.add_space(GAP_SM);
                });
                ui.add_space(GAP_MD);

                // ---------------------------------------------- notes & platforms
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = GAP_XS;
                    section_icon(ui, "edit-02", "Notes & platform tags");
                    ui.add_space(GAP_XS);
                    let field_w = ((ui.available_width() - GAP_SM * 3.0 - 150.0) / 2.0).max(100.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                        text_field(
                            ui,
                            "plan-tag-game",
                            &mut state.tag_game,
                            "Game name",
                            field_w,
                            CONTROL_H,
                        );
                        let platform = crate::extras::PLATFORMS
                            [state.tag_platform % crate::extras::PLATFORMS.len()];
                        if secondary_button(ui, platform).clicked() {
                            state.tag_platform =
                                (state.tag_platform + 1) % crate::extras::PLATFORMS.len();
                        }
                        if secondary_button(ui, "Add platform tag").clicked() {
                            save_tag = true;
                        }
                    });
                    ui.add_space(GAP_SM);
                    let field_w = ((ui.available_width() - GAP_SM - 90.0) / 2.0).max(100.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                        text_field(
                            ui,
                            "plan-note-game",
                            &mut state.note_game,
                            "Game name",
                            field_w,
                            CONTROL_H,
                        );
                        text_field(
                            ui,
                            "plan-note-text",
                            &mut state.note_text,
                            "Short note for this game",
                            field_w,
                            CONTROL_H,
                        );
                        if secondary_button(ui, "Save note").clicked() {
                            save_note = true;
                        }
                    });
                    let mut notes: Vec<(String, String)> = config
                        .game_notes
                        .iter()
                        .map(|(key, note)| (key.clone(), note.clone()))
                        .collect();
                    notes.sort();
                    if !notes.is_empty() {
                        ui.add_space(GAP_SM);
                        for (key, note) in notes {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                                ui.label(
                                    RichText::new(format!("{key}: {note}"))
                                        .font(FontId::proportional(10.5))
                                        .color(text_color()),
                                );
                                if secondary_button(ui, "Edit").clicked() {
                                    edit_note = Some((key.clone(), note.clone()));
                                }
                                if secondary_icon_button(ui, "trash", "Clear note").clicked() {
                                    clear_note = Some(key.clone());
                                }
                            });
                        }
                    }
                    if !extras.tags.is_empty() {
                        ui.add_space(GAP_SM);
                        for (key, tags) in &extras.tags {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                                for tag in tags {
                                    ui.label(
                                        RichText::new(format!("{key} · {tag}"))
                                            .font(mono(10.0))
                                            .color(muted_color()),
                                    );
                                    if secondary_icon_button(ui, "trash", "Remove tag").clicked() {
                                        remove_tags = Some((key.clone(), tag.clone()));
                                    }
                                }
                            });
                        }
                    }
                    ui.add_space(GAP_SM);
                });
                ui.add_space(GAP_XL);
            });

        // ------------------------------------------------------- apply actions
        if save_review {
            let game = state.review_game.trim().to_string();
            let stars = (state.review_stars.clamp(0.0, 5.0) * 2.0).round() as u8;
            if !game.is_empty() {
                shared.update_extras(|extras| {
                    extras.set_game_review(
                        &game,
                        stars,
                        &state.review_verdict,
                        &state.review_notes,
                    );
                });
                state.notice = format!("Saved the review for {}.", game.trim());
                state.review_game.clear();
                state.review_stars = 0.0;
                state.review_verdict.clear();
                state.review_notes.clear();
            } else {
                state.notice = "Enter a game name for the review.".into();
            }
        }
        if let Some(game) = remove_review {
            shared.update_extras(|extras| {
                extras.remove_game_review(&game);
            });
            state.notice = format!("Removed the review for {game}.");
        }
        let now = crate::timeutil::format_iso(utcnow());
        if import_steam {
            match crate::extras::scan_steam_imports() {
                Ok(rows) => {
                    let count = rows.len();
                    let mut changed = 0;
                    shared.update_extras(|extras| {
                        changed = crate::extras::apply_import(extras, &rows, &now);
                    });
                    state.notice = format!(
                        "Steam: read {count} game(s) with play time, {changed} row(s) added or updated. Re-importing replaces the same rows, so hours are never doubled."
                    );
                }
                Err(err) => state.notice = err,
            }
        }
        if save_baseline {
            let game = state.baseline_game.trim().to_string();
            let hours = parse_hours(&state.baseline_hours);
            let date = state.baseline_date.trim().to_string();
            if game.is_empty() {
                state.notice = "Type a game name for the old hours.".into();
            } else if !crate::extras::valid_before_date(&date) {
                state.notice =
                    "Enter the date those hours are from as YYYY-MM-DD, for example 2013-11-15."
                        .into();
            } else if let Some(hours) = hours {
                let platform = crate::extras::PLATFORMS
                    [state.baseline_platform % crate::extras::PLATFORMS.len()]
                .to_string();
                let id = state.baseline_edit.clone().unwrap_or_default();
                fallback_baseline(&shared, &mut state, id, game, platform, date, hours, &now);
            } else {
                state.notice = "Enter a positive number of hours, for example 12.5.".into();
            }
        }
        if let Some(row) = edit_baseline {
            state.baseline_edit = Some(row.id.clone());
            state.baseline_game = row.game.clone();
            state.baseline_hours = format!("{:.2}", row.hours());
            state.baseline_date = row.played_on.clone();
            if let Some(index) = crate::extras::PLATFORMS
                .iter()
                .position(|item| item.eq_ignore_ascii_case(&row.platform))
            {
                state.baseline_platform = index;
            }
            state.notice = format!(
                "Editing {} ({}). Change the value and save.",
                row.game, row.platform
            );
        }
        if let Some(id) = remove_baseline {
            shared.update_extras(|extras| {
                extras.remove_baseline(&id);
            });
            if state.baseline_edit.as_deref() == Some(id.as_str()) {
                state.baseline_edit = None;
            }
            state.notice = "Imported past hours removed.".into();
        }
        if add_backlog {
            let game = state.backlog_game.trim().to_string();
            if game.is_empty() {
                state.notice = "Type a game name for the backlog.".into();
            } else if shared.extras_snapshot().has_backlog(&game) {
                state.notice = format!("{game} is already on your backlog.");
            } else {
                let expected = parse_hours(&state.backlog_hours).unwrap_or(0.0);
                shared.update_extras(|extras| {
                    extras.add_backlog(&game, expected, today);
                });
                state.backlog_game.clear();
                state.backlog_hours.clear();
                state.notice = "Backlog game saved.".into();
            }
        }
        if add_watch {
            let appid = state.watch_appid.trim().to_string();
            match crate::watchlist::fetch_steam_release(&appid) {
                Ok(entry) => {
                    let label = format!("{} - {}", entry.name, entry.release_date);
                    shared.update_extras(|extras| {
                        extras.add_watch_entry(entry);
                    });
                    state.watch_appid.clear();
                    state.notice = format!("Release watch: {label}");
                }
                Err(err) => state.notice = err,
            }
        }
        if let Some(appid) = remove_watch {
            shared.update_extras(|extras| {
                extras.remove_watch_entry(&appid);
            });
            state.notice = "Removed from release watch.".into();
        }
        if add_manual {
            let name = state.manual_name.trim().to_string();
            let platform =
                crate::extras::PLATFORMS[state.manual_platform % crate::extras::PLATFORMS.len()];
            let cover_path = state.manual_cover.trim().to_string();
            if name.is_empty() {
                state.notice = "Enter a game name for the manual entry.".into();
            } else {
                let mut cover_note = String::new();
                if !cover_path.is_empty() {
                    match crate::posters::save_custom_poster(
                        &shared.paths.root,
                        &name,
                        std::path::Path::new(&cover_path),
                    ) {
                        Ok(choice) => {
                            if let Err(err) = shared.set_poster_choice(&name, choice) {
                                cover_note = format!(" Cover not saved: {err}");
                            } else {
                                cover_note = " Cover saved.".into();
                            }
                        }
                        Err(err) => cover_note = format!(" Cover not saved: {err}"),
                    }
                }
                let mut added = false;
                shared.update_extras(|extras| {
                    added = extras
                        .add_manual_game(&name, platform, &cover_path, today)
                        .is_ok();
                });
                if added {
                    state.manual_name.clear();
                    state.manual_cover.clear();
                    state.notice =
                        format!("Saved manual entry for {name} ({platform}).{cover_note}");
                } else {
                    state.notice = "Enter a game name for the manual entry.".into();
                }
            }
        }
        if let Some(name) = remove_manual {
            shared.update_extras(|extras| {
                extras.remove_manual_game(&name);
            });
            state.notice = format!("Removed manual entry {name}.");
        }
        if add_batch {
            let input = state.batch_input.clone();
            if crate::extras::batch_game_names(&input).is_empty() {
                state.notice = "Paste at least one game name.".into();
            } else {
                let mut added = 0usize;
                let mut already = Vec::new();
                shared.update_extras(|extras| {
                    let (count, skipped) = extras.add_batch_backlog(&input, today);
                    added = count;
                    already = skipped;
                });
                state.batch_input.clear();
                state.notice = if already.is_empty() {
                    format!("Added {added} game(s) to the backlog.")
                } else {
                    format!(
                        "Added {added} game(s). Already on your backlog: {}.",
                        already.join(", ")
                    )
                };
            }
        }
        if let Some(game) = remove_backlog {
            shared.update_extras(|extras| {
                extras.remove_backlog(&game);
            });
            state.finish_dates.remove(&game);
            state.notice = "Backlog game removed.".into();
        }
        if let Some((game, status)) = change_status {
            shared.update_extras(|extras| {
                extras.set_backlog_status(&game, &status, today);
            });
        }
        if let Some((game, hours)) = change_hours {
            shared.update_extras(|extras| extras.set_backlog_hours(&game, hours));
        }
        if let Some((game, date)) = set_finish_date {
            let trimmed = date.trim();
            if trimmed.is_empty() {
                shared.update_extras(|extras| {
                    extras.set_backlog_target_date(&game, "");
                });
                state.finish_dates.remove(&game);
                state.notice = format!("{game}: finish-by date cleared.");
            } else {
                match chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
                    Err(_) => {
                        state.notice =
                            "Enter the finish-by date as YYYY-MM-DD, for example 2027-03-31."
                                .into();
                    }
                    Ok(parsed) if parsed < today => {
                        state.notice = "Choose today or a later date for finish-by.".into();
                    }
                    Ok(parsed) => {
                        let normalized = parsed.format("%Y-%m-%d").to_string();
                        shared.update_extras(|extras| {
                            extras.set_backlog_target_date(&game, &normalized);
                        });
                        state.finish_dates.insert(game.clone(), normalized.clone());
                        state.notice =
                            format!("{game}: finish by {normalized}. Weekly hours cleared.");
                    }
                }
            }
        }
        if let Some((game, hours)) = change_hours_per_week {
            let hours = if hours.is_finite() {
                hours.clamp(0.0, 168.0)
            } else {
                0.0
            };
            shared.update_extras(|extras| {
                extras.set_backlog_hours_per_week(&game, hours);
            });
            state.finish_dates.remove(&game);
            state.notice = if hours > 0.0 {
                format!(
                    "{game}: {} per week planned. Finish-by date cleared.",
                    hours_text((hours * 3600.0).round() as i64)
                )
            } else {
                format!("{game}: weekly finish-by plan cleared.")
            };
        }
        if let Some(game) = clear_finish_plan {
            shared.update_extras(|extras| {
                extras.clear_backlog_finish_plan(&game);
            });
            state.finish_dates.remove(&game);
            state.notice = format!("{game}: finish-by plan cleared.");
        }
        if let Some((game, price)) = set_price {
            shared.update_extras(|extras| {
                extras.set_game_price(&game, price);
            });
        }
        if let Some((game, style)) = change_length_style {
            let label = crate::lengths::LengthStyle::from_key(&style)
                .map(|value| value.label())
                .unwrap_or("Length style");
            shared.update_extras(|extras| {
                extras.set_length_style(&game, &style);
            });
            state.notice = format!("{game}: {label} chosen for its HowLongToBeat length.");
        }
        if let Some(goal) = save_goal {
            shared.update_extras(|extras| extras.yearly_goal = goal);
        }
        if save_tag {
            let game = state.tag_game.trim().to_string();
            if game.is_empty() {
                state.notice = "Type a game name for the platform tag.".into();
            } else {
                let platform = crate::extras::PLATFORMS
                    [state.tag_platform % crate::extras::PLATFORMS.len()]
                .to_string();
                shared.update_extras(|extras| {
                    extras.set_tag(&game, &platform);
                });
                state.notice = format!("Platform tag {platform} saved for {game}.");
            }
        }
        if let Some((game, tag)) = remove_tags {
            shared.update_extras(|extras| {
                extras.remove_tag(&game, &tag);
            });
        }
        if save_note {
            let game = state.note_game.trim().to_string();
            if game.is_empty() {
                state.notice = "Type a game name for the note.".into();
            } else {
                let note = state.note_text.clone();
                shared.update_config(|config| {
                    config.set_game_note(&game, &note);
                });
                state.notice = "Game note saved.".into();
            }
        }
        if let Some((key, note)) = edit_note {
            state.note_game = key;
            state.note_text = note;
        }
        if let Some(key) = clear_note {
            shared.update_config(|config| {
                config.set_game_note(&key, "");
            });
            state.notice = "Game note cleared.".into();
        }
        ui.data_mut(|data| data.insert_temp(state_id, state));
    }
}

#[allow(clippy::too_many_arguments)]
fn fallback_baseline(
    shared: &std::sync::Arc<crate::shared::Shared>,
    state: &mut PlanUiState,
    id: String,
    game: String,
    platform: String,
    date: String,
    hours: f64,
    now: &str,
) {
    shared.update_extras(|extras| {
        extras.upsert_baseline(
            crate::extras::Baseline {
                id,
                game: game.clone(),
                platform: platform.clone(),
                seconds: (hours * 3600.0).round() as i64,
                source: "manual".into(),
                added: String::new(),
                played_on: date.clone(),
            },
            now,
        );
    });
    state.notice = format!(
        "Saved {:.2}h before Game Hours for {game} ({platform}, {date}).",
        hours
    );
    state.baseline_edit = None;
    state.baseline_game.clear();
    state.baseline_hours.clear();
    state.baseline_date.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn past_hours_input_needs_a_real_positive_number() {
        assert_eq!(parse_hours(" 12.5 "), Some(12.5));
        assert_eq!(parse_hours("3,5"), Some(3.5));
        assert_eq!(parse_hours("0"), None);
        assert_eq!(parse_hours("-4"), None);
        assert_eq!(parse_hours("abc"), None);
        assert_eq!(parse_hours(""), None);
    }

    #[test]
    fn past_hours_are_shown_as_plain_hours() {
        assert_eq!(hours_text(0), "0h");
        assert_eq!(hours_text(7200), "2h");
        assert_eq!(hours_text(5400), "1.5h");
    }

    #[test]
    fn backlog_status_labels_are_readable() {
        assert_eq!(backlog_label("backlog"), "Backlog");
        assert_eq!(backlog_label("playing"), "Playing");
        assert_eq!(backlog_label("finished"), "Beaten");
        assert_eq!(backlog_label("on_hold"), "On hold");
        assert_eq!(backlog_label("completed"), "Completed");
        assert_eq!(backlog_label("dropped"), "Dropped");
    }

    #[test]
    fn tonight_picks_fit_real_lengths_and_mark_unknown_lengths() {
        let mut extras = crate::extras::Extras::default();
        extras.add_backlog(
            "Short Game",
            0.0,
            chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap(),
        );
        extras.add_backlog(
            "Long Game",
            4.0,
            chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap(),
        );
        extras.add_backlog(
            "Mystery Game",
            0.0,
            chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap(),
        );
        let mut lengths = BTreeMap::new();
        lengths.insert(
            crate::lengths::normalize_name("Short Game"),
            crate::lengths::GameLength {
                game: "Short Game".into(),
                hltb_id: None,
                main_seconds: Some(1800),
                extra_seconds: None,
                completionist_seconds: None,
                main_count: Some(12),
                extra_count: None,
                completionist_count: None,
                source: "HowLongToBeat".into(),
                fetched_at: "2026-12-27".into(),
            },
        );
        let picks = crate::extras::what_to_play_tonight(&extras, &[], &lengths, 60, false);
        assert_eq!(picks.len(), 2, "{picks:?}");
        assert_eq!(picks[0].game, "short game");
        assert_eq!(picks[0].length_source, "HowLongToBeat Main story");
        assert!(picks[0].fits);
        assert_eq!(picks[1].game, "mystery game");
        assert!(!picks[1].known);
        assert!(!picks[1].fits);
        let three_hours = crate::extras::what_to_play_tonight(&extras, &[], &lengths, 180, false);
        assert!(three_hours
            .iter()
            .any(|pick| pick.game == "long game" && pick.fits));
    }

    #[test]
    fn chosen_length_style_changes_the_tonight_length_and_keeps_real_poll_counts() {
        let mut extras = crate::extras::Extras::default();
        extras.add_backlog(
            "Hades",
            0.0,
            chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap(),
        );
        assert!(extras.set_length_style("Hades", "main_plus"));
        assert_eq!(
            extras.length_style("HADES"),
            crate::lengths::LengthStyle::MainPlusExtras
        );
        assert!(!extras.set_length_style("Hades", "invented"));
        assert!(!extras.set_length_style("  ", "main"));
        let mut lengths = BTreeMap::new();
        let length = crate::lengths::GameLength {
            game: "Hades".into(),
            hltb_id: Some(62941),
            main_seconds: Some(85054),
            extra_seconds: Some(175351),
            completionist_seconds: Some(342921),
            main_count: Some(2316),
            extra_count: Some(5663),
            completionist_count: Some(1939),
            source: "HowLongToBeat".into(),
            fetched_at: "2026-12-27".into(),
        };
        assert_eq!(
            length.style_summary(crate::lengths::LengthStyle::MainPlusExtras),
            "Main + extras: 48 h 43 m - 5,663 polls"
        );
        lengths.insert(crate::lengths::normalize_name("Hades"), length);
        let picks = crate::extras::what_to_play_tonight(&extras, &[], &lengths, 120, false);
        assert!(picks.is_empty(), "main + extras does not fit in two hours");
        let long = crate::extras::what_to_play_tonight(&extras, &[], &lengths, 180, true);
        assert_eq!(long.len(), 1);
        assert_eq!(long[0].length_source, "HowLongToBeat Main + extras");
        assert!(long[0].length_hours > 48.0);
        let json = serde_json::to_string(&extras).unwrap();
        let loaded: crate::extras::Extras = serde_json::from_str(&json).unwrap();
        assert_eq!(
            loaded.stored_length_style("hades"),
            Some(crate::lengths::LengthStyle::MainPlusExtras)
        );
        assert!(extras.remove_length_style("Hades"));
        assert_eq!(extras.stored_length_style("Hades"), None);
    }

    #[test]
    fn finish_by_helpers_format_plan_summaries_and_calendar_months() {
        use crate::extras::FinishByPlan;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let target = chrono::NaiveDate::from_ymd_opt(2027, 1, 28).unwrap();
        let base = FinishByPlan {
            game: "skyrim".into(),
            status: "backlog".into(),
            tracked_seconds: 0,
            expected_hours: 20.0,
            remaining_hours: 20.0,
            target_date: Some(target),
            hours_per_week: 0.0,
            finish_on: Some(target),
            required_hours_per_week: Some(5.0),
            past_target: false,
        };
        assert_eq!(
            finish_plan_summary(&base, today),
            "Finish by 28 Jan 2027: 20.0 h left, 5.0 h/week needed"
        );

        let mut weekly = base.clone();
        weekly.target_date = None;
        weekly.finish_on = Some(chrono::NaiveDate::from_ymd_opt(2027, 1, 14).unwrap());
        weekly.hours_per_week = 5.0;
        weekly.required_hours_per_week = None;
        assert_eq!(
            finish_plan_summary(&weekly, today),
            "Projected finish 14 Jan 2027 at 5.0 h/week (20.0 h left)"
        );

        let mut missing = base.clone();
        missing.expected_hours = 0.0;
        missing.required_hours_per_week = None;
        assert!(finish_plan_summary(&missing, today).contains("add expected hours"));

        let mut passed = base.clone();
        passed.target_date = Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 20).unwrap());
        passed.finish_on = passed.target_date;
        passed.required_hours_per_week = None;
        passed.past_target = true;
        assert_eq!(
            finish_plan_summary(&passed, today),
            "Finish-by date passed by 11 day(s): 20.0 h left"
        );

        let mut due = passed.clone();
        due.target_date = Some(today);
        due.finish_on = Some(today);
        assert_eq!(finish_plan_summary(&due, today), "Due today: 20.0 h left");

        let mut reached = base.clone();
        reached.remaining_hours = 0.0;
        reached.required_hours_per_week = None;
        assert!(finish_plan_summary(&reached, today).contains("expected hours reached"));

        assert_eq!(default_plan_month(today, &[]), (2026, 12));
        assert_eq!(
            default_plan_month(today, std::slice::from_ref(&base)),
            (2027, 1)
        );
        let mut this_month = base.clone();
        this_month.finish_on = Some(today);
        assert_eq!(default_plan_month(today, &[base, this_month]), (2026, 12));

        assert_eq!(shift_plan_month(2026, 12, 1), (2027, 1));
        assert_eq!(shift_plan_month(2026, 1, -1), (2025, 12));
        assert_eq!(shift_plan_month(2026, 12, 13), (2028, 1));
        assert_eq!(shift_plan_month(2026, 1, -13), (2024, 12));
    }
}
