use super::sessions::session_range;
use super::widgets::*;
use super::*;

pub(super) const LEFT_OUT_LIMIT: usize = 200;

/// The web sign-in key is masked like the web login page. Dashes stay so the
/// key groups are easy to count; every other character is a bullet.
pub(super) fn mask_key(key: &str) -> String {
    key.chars()
        .map(|ch| if ch == '-' { '-' } else { '•' })
        .collect()
}

/// Opens the native JSON file picker. rfd sets up COM on the calling thread;
/// on Windows the picker gets its own thread so an apartment model already set
/// by the window loop cannot make the dialog return as an empty pick.
pub(super) fn pick_import_file() -> Option<std::path::PathBuf> {
    let open = || {
        rfd::FileDialog::new()
            .set_title("Import sessions from JSON")
            .add_filter("JSON", &["json"])
            .pick_file()
    };
    #[cfg(target_os = "windows")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("import-picker".into())
            .spawn(move || {
                let _ = tx.send(open());
            });
        if spawned.is_err() {
            return None;
        }
        rx.recv().ok().flatten()
    }
    #[cfg(not(target_os = "windows"))]
    {
        open()
    }
}

/// The real key handlers in `ui.rs`: dashboard, settings, sessions search,
/// library, reload local data and quit.
pub(super) const SHORTCUTS: [(&str, &str); 6] = [
    ("Ctrl+D", "Dashboard"),
    ("Ctrl+S", "Settings"),
    ("Ctrl+F", "Sessions and search"),
    ("Ctrl+L", "Library"),
    ("Ctrl+R", "Reload local data"),
    ("Ctrl+Q", "Quit"),
];

pub(super) fn card_heading(ui: &mut Ui, icon_name: &str, label: &str, meta: Option<&str>) {
    ui.horizontal(|ui| {
        section_icon(ui, icon_name, label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(meta) = meta {
                ui.label(
                    RichText::new(meta.to_uppercase())
                        .font(mono(10.0))
                        .color(faint_color()),
                );
            }
        });
    });
    ui.add_space(GAP_SM);
}

/// One settings row: label and note on the left, control on the right, with
/// the same height and rhythm in every card.
pub(super) fn setting_toggle(ui: &mut Ui, label: &str, note: &str, value: &mut bool) -> bool {
    let mut changed = false;
    let width = ui.available_width();
    let text_w = (width - 56.0).max(120.0);
    let row_h = if note.is_empty() { 32.0 } else { 44.0 };
    ui.horizontal(|ui| {
        ui.set_min_height(row_h);
        ui.allocate_ui_with_layout(
            Vec2::new(text_w, row_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(text_w);
                ui.add_space(if note.is_empty() { 7.0 } else { 3.0 });
                ui.add(
                    egui::Label::new(
                        RichText::new(label)
                            .font(FontId::proportional(12.0))
                            .color(text_color()),
                    )
                    .truncate(),
                );
                if !note.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(note)
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        )
                        .truncate(),
                    );
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if switch(ui, label, value).changed() {
                changed = true;
            }
        });
    });
    changed
}

/// Width of one of the two equal Settings columns.
pub(super) fn settings_column_width(available: f32) -> f32 {
    ((available - GAP_LG) / 2.0).max(240.0)
}

/// The username field shares its row with the Save button and must stay usable
/// in a narrow card, down to the single-column 640 px window.
pub(super) fn leaderboard_field_width(available: f32, button_w: f32) -> f32 {
    (available - button_w - GAP_SM).max(120.0)
}

impl GameHoursApp {
    // --------------------------------------------------------------- settings

    pub(super) fn settings(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let content = ui.ctx().content_rect();
                let settings_w = page_content_width(content.width());
                ui.set_width(settings_w);
                self.page_header(
                    ui,
                    "SETTINGS",
                    "Preferences",
                    "Detection, appearance and data. Hours also sync to your private dashboard key.",
                );
                ui.add_space(GAP_SM);
                self.update_banner(ui);
                let left = [
                    Self::appearance_card as fn(&mut Self, &mut Ui),
                    Self::system_card,
                    Self::shortcuts_card,
                    Self::detection_card,
                    Self::advanced_detection_card,
                    Self::tracking_card,
                    Self::ignored_apps_card,
                    Self::left_out_card,
                ];
                let right = [
                    Self::stores_card as fn(&mut Self, &mut Ui),
                    Self::titles_card,
                    Self::updates_card,
                    Self::data_card,
                    Self::account_card,
                    Self::leaderboard_card,
                    Self::conflicts_card,
                ];
                if settings_w >= 720.0 {
                    // Two independent column flows. Each card takes only the
                    // height it needs, so a tall card never leaves a blank
                    // block under the card beside it.
                    let column = settings_column_width(settings_w);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for (index, cards) in [&left[..], &right[..]].into_iter().enumerate() {
                            if index > 0 {
                                ui.add_space(GAP_LG);
                            }
                            ui.allocate_ui_with_layout(
                                Vec2::new(column, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(column);
                                    ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, 0.0);
                                    for (position, card) in cards.iter().enumerate() {
                                        if position > 0 {
                                            ui.add_space(GAP_LG);
                                        }
                                        card(self, ui);
                                    }
                                },
                            );
                        }
                    });
                } else {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (position, card) in left.iter().chain(right.iter()).enumerate() {
                        if position > 0 {
                            ui.add_space(GAP_MD);
                        }
                        card(self, ui);
                    }
                }
                ui.add_space(GAP_XL);
            });
    }

    fn appearance_card(&mut self, ui: &mut Ui) {
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "paint-board", "Appearance", Some("Theme"));
            let current = self.shared.config().theme_mode;
            if let Some(value) = crate::ui_theme::segmented(
                ui,
                &current,
                &[("system", "System"), ("dark", "Dark"), ("light", "Light")],
            ) {
                self.shared
                    .update_config(|config| config.theme_mode = value.clone());
                self.status_message = format!(
                    "Theme set to {}",
                    match value.as_str() {
                        "dark" => "dark",
                        "light" => "light",
                        _ => "system default",
                    }
                );
            }
            ui.add_space(GAP_MD);
            ui.label(
                RichText::new(
                    "Dark is the default. System follows your Windows light/dark setting.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
        });
    }

    fn system_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "notification-01", "System & alerts", Some("Windows"));
            let mut startup = crate::autostart::is_enabled();
            if !crate::autostart::supported() {
                startup = false;
            }
            if setting_toggle(
                ui,
                "Start with Windows",
                "Launch Game Hours when you sign in.",
                &mut startup,
            ) {
                let changed = crate::autostart::set_enabled(startup);
                self.status_message = if !changed {
                    "Start with Windows could not be changed".into()
                } else if startup {
                    if crate::autostart::temporary_location() {
                        "Start with Windows is on — move the exe to a permanent folder".into()
                    } else {
                        "Start with Windows is on".into()
                    }
                } else {
                    "Start with Windows is off".into()
                };
            }
            let mut minimized = config.enabled(Setting::StartMinimized);
            if setting_toggle(
                ui,
                "Start minimized",
                "Boot straight to the tray instead of the window.",
                &mut minimized,
            ) {
                self.shared
                    .update_config(|config| config.set_enabled(Setting::StartMinimized, minimized));
                self.status_message = if minimized {
                    "Start minimized is on".into()
                } else {
                    "Start minimized is off".into()
                };
            }
            let mut notifications = config.enabled(Setting::Notifications);
            if setting_toggle(
                ui,
                "Session notifications",
                "Show a Windows notification when a session starts or ends.",
                &mut notifications,
            ) {
                self.shared.update_config(|config| {
                    config.set_enabled(Setting::Notifications, notifications)
                });
                self.status_message = if notifications {
                    "Session notifications are on".into()
                } else {
                    "Session notifications are off".into()
                };
            }
            let saved_goal = config.daily_goal_minutes;
            let mut goal = saved_goal > 0;
            let mut goal_dirty = false;
            if setting_toggle(
                ui,
                "Daily playtime goal",
                "Show today's progress toward your goal in the week card and web dashboard.",
                &mut goal,
            ) {
                self.shared
                    .update_config(|config| config.daily_goal_minutes = if goal { 120 } else { 0 });
                goal_dirty = true;
                self.status_message = if goal {
                    "Daily goal is 2 hours".into()
                } else {
                    "Daily goal is off".into()
                };
            }
            if goal {
                let mut minutes = if saved_goal > 0 {
                    saved_goal.clamp(15, 1440)
                } else {
                    120
                };
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Minutes per day")
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                    let changed = ui
                        .add(
                            egui::DragValue::new(&mut minutes)
                                .range(15..=1440)
                                .speed(5)
                                .suffix(" min"),
                        )
                        .changed();
                    if changed {
                        self.shared
                            .update_config(|config| config.daily_goal_minutes = minutes);
                        goal_dirty = true;
                        self.status_message =
                            format!("Daily goal is {}", fmt_duration(minutes as i64 * 60, false));
                    }
                });
            }
            if goal_dirty {
                self.shared.upload.request_sync();
            }
        });
    }

    fn shortcuts_card(&mut self, ui: &mut Ui) {
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "settings-02", "Keyboard shortcuts", Some("Keys"));
            ui.label(
                RichText::new("Use these keys while the Game Hours window is open.")
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
            ui.add_space(GAP_SM);
            for (keys, action) in SHORTCUTS {
                kv_row(
                    ui,
                    26.0,
                    keys,
                    mono_semibold(10.0),
                    accent(),
                    action,
                    FontId::proportional(11.0),
                    text_color(),
                );
            }
        });
    }

    fn detection_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "radar-01", "Detection", Some("Core"));
            let mut all_games = config.enabled(Setting::DetectAllGames);
            if setting_toggle(
                ui,
                "Universal detection",
                "Find running games by process and window signatures, including repacks.",
                &mut all_games,
            ) {
                self.shared
                    .update_config(|config| config.set_enabled(Setting::DetectAllGames, all_games));
                self.status_message = if all_games {
                    "Universal detection is on".into()
                } else {
                    "Universal detection is off".into()
                };
            }
            let mut steam = config.enabled(Setting::DetectSteam);
            if setting_toggle(
                ui,
                "Steam library scan",
                "Add installed Steam and library-folder games automatically.",
                &mut steam,
            ) {
                self.shared.set_detect_steam(steam);
                self.status_message = if steam {
                    "Steam detection is on".into()
                } else {
                    "Steam detection is off".into()
                };
            }
        });
    }

    /// The scan switches. They live in their own card below the first screen,
    /// so the core settings fit a 720-tall window without a cut card.
    fn advanced_detection_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "radar-02", "Advanced detection", Some("Scan"));
            let mut aggressive = config.enabled(Setting::AggressiveDetection);
            if setting_toggle(
                ui,
                "Aggressive fallback",
                "Catch small, 2D and unusual games. Switch a false find off in Library.",
                &mut aggressive,
            ) {
                self.shared.update_config(|config| {
                    config.set_enabled(Setting::AggressiveDetection, aggressive)
                });
                self.status_message = if aggressive {
                    "Aggressive detection is on".into()
                } else {
                    "Aggressive detection is off".into()
                };
            }
            let mut all_disks = config.enabled(Setting::ScanAllDisks);
            if setting_toggle(
                ui,
                "Scan every disk",
                "Look for plain game folders on each fixed disk during a library scan.",
                &mut all_disks,
            ) {
                self.shared
                    .update_config(|config| config.set_enabled(Setting::ScanAllDisks, all_disks));
                self.status_message = if all_disks {
                    "Disk scan is on — rescan the library".into()
                } else {
                    "Disk scan is off — rescan the library".into()
                };
            }
        });
    }

    /// What counts as playing time. A short pair card next to the scan card.
    fn tracking_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "timer-02", "Tracking", Some("Time"));
            let mut focus_only = config.enabled(Setting::CountOnlyFocused);
            if setting_toggle(
                ui,
                "Focus-only tracking",
                "Count a session only while the game is the foreground window.",
                &mut focus_only,
            ) {
                self.shared.update_config(|config| {
                    config.set_enabled(Setting::CountOnlyFocused, focus_only)
                });
                self.status_message = if focus_only {
                    "Focus-only tracking is on".into()
                } else {
                    "Focus-only tracking is off".into()
                };
            }
            let mut idle_pause = config.idle_pause_seconds > 0;
            if setting_toggle(
                ui,
                "Pause when idle",
                "Stop counting after 5 minutes without keyboard or mouse input.",
                &mut idle_pause,
            ) {
                self.shared.update_config(|config| {
                    config.idle_pause_seconds = if idle_pause { 300 } else { 0 }
                });
                self.status_message = if idle_pause {
                    "Idle pause is on".into()
                } else {
                    "Idle pause is off".into()
                };
            }
        });
    }

    fn stores_card(&mut self, ui: &mut Ui) {
        let mut disabled = self.shared.config().disabled_stores;
        let mut changed = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "store-01", "Stores", Some("Charts"));
            ui.label(
                RichText::new(
                    "Turn a store off to stop tracking it and keep its sessions out of the charts.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                for store in crate::stores::ALL {
                    let included = !disabled.iter().any(|item| item.eq_ignore_ascii_case(store));
                    if store_chip(ui, store, included).changed() {
                        changed = true;
                        if included {
                            disabled.push(store.to_string());
                        } else {
                            disabled.retain(|item| !item.eq_ignore_ascii_case(store));
                        }
                    }
                }
            });
        });
        if changed {
            self.shared
                .update_config(|config| config.disabled_stores = disabled);
            self.shared.upload.request_sync();
            self.status_message = "Store filters updated — charts refresh immediately".into();
        }
    }

    fn titles_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        let mut titles = self
            .cache
            .all
            .iter()
            .map(|session| session.game.clone())
            .collect::<Vec<_>>();
        for game in self.shared.scan_snapshot().results {
            if !crate::nongames::is_non_game_title(&game.name) {
                titles.push(game.name);
            }
        }
        titles.sort_by_key(|title| title.to_lowercase());
        titles.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        titles.sort_by_key(|title| !config.is_hidden_title(title));
        titles.retain(|title| !crate::nongames::is_non_game_title(title));
        let total = titles.len();
        let mut change: Option<(String, bool)> = None;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "list-view", "Titles", Some("Hide / show"));
            ui.label(
                RichText::new(
                    "Switch a title off to hide it and stop tracking it. Its sessions are kept.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            const PREVIEW: usize = 5;
            if titles.is_empty() {
                ui.label(mono_label("NO TITLES YET", 10.0));
            } else {
                let shown = if self.titles_all {
                    total.min(60)
                } else {
                    total.min(PREVIEW)
                };
                for title in titles.iter().take(shown) {
                    let mut enabled = !config.is_hidden_title(title);
                    if setting_toggle(ui, title, "", &mut enabled) {
                        change = Some((title.clone(), !enabled));
                    }
                }
                if total > PREVIEW {
                    ui.add_space(GAP_SM);
                    let label = if self.titles_all {
                        "Show less".to_string()
                    } else {
                        format!("Show all {total}")
                    };
                    if secondary_button(ui, &label).clicked() {
                        self.titles_all = !self.titles_all;
                    }
                }
                if self.titles_all && total > 60 {
                    ui.add_space(GAP_SM);
                    ui.label(mono_label(format!("SHOWING 60 OF {total}"), 10.0));
                }
            }
        });
        if let Some((title, hidden)) = change {
            self.shared
                .update_config(|config| config.set_title_hidden(&title, hidden));
            self.shared.upload.request_sync();
            self.status_message = format!(
                "{} is now {}",
                title,
                if hidden { "hidden" } else { "shown" }
            );
        }
    }

    /// The programs the rule refused, with the reason. This sits below the
    /// other settings and grows with its content, so the page stays one scroll.
    fn left_out_card(&mut self, ui: &mut Ui) {
        let skipped = crate::nongames::skipped();
        let groups = crate::nongames::grouped_skipped(&skipped);
        if !self.left_out_seeded && !skipped.is_empty() {
            if let Some((index, _)) = groups
                .iter()
                .enumerate()
                .find(|(_, (_, rows))| !rows.is_empty())
            {
                self.left_out_open[index] = true;
            }
            self.left_out_seeded = true;
        }
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "filter",
                "Left out",
                Some(&format!("{} programs", skipped.len())),
            );
            ui.label(
                RichText::new(
                    "These programs are not games, so no list can show them. Each group is one rule reason; open a group to read its rows.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            if skipped.is_empty() {
                ui.label(mono_label("NONE SEEN YET", 10.0));
                return;
            }

            let total = skipped.len();
            if total > LEFT_OUT_LIMIT {
                ui.horizontal(|ui| {
                    if self.left_out_all {
                        ui.label(mono_label(format!("SHOWING ALL {total}"), 10.0));
                        if secondary_button(ui, "Show less").clicked() {
                            self.left_out_all = false;
                        }
                    } else {
                        ui.label(mono_label(
                            format!("SHOWING THE FIRST {LEFT_OUT_LIMIT} OF {total}"),
                            7.5,
                        ));
                        if secondary_button(ui, "Show all").clicked() {
                            self.left_out_all = true;
                            self.left_out_open = [true; 5];
                        }
                    }
                });
                ui.add_space(GAP_XS);
            }

            let mut remaining = if self.left_out_all {
                usize::MAX
            } else {
                LEFT_OUT_LIMIT
            };
            for (index, (group, rows)) in groups.iter().enumerate() {
                let open = self.left_out_open[index];
                let marker = if open { "-" } else { "+" };
                let header = format!("{marker}  {}", group.label());
                let meta = count_label(rows.len(), "program", "programs");
                if crate::ui_theme::choice_row(ui, open, &header, &meta, 36.0).changed() {
                    self.left_out_open[index] = !open;
                }
                if open {
                    let take = rows.len().min(remaining);
                    for item in crate::nongames::rows_newest_first(rows).take(take) {
                        kv_row(
                            ui,
                            24.0,
                            &item.name,
                            FontId::proportional(11.0),
                            text_color(),
                            item.reason,
                            FontId::proportional(10.0),
                            muted_color(),
                        );
                    }
                    remaining = remaining.saturating_sub(take);
                    if take < rows.len() {
                        let note = if take == 0 {
                            format!("NOT SHOWN: THE {LEFT_OUT_LIMIT}-ROW LIMIT IS REACHED")
                        } else {
                            format!("SHOWING {take} OF {} IN THIS GROUP", rows.len())
                        };
                        ui.label(mono_label(note, 10.0));
                    }
                }
                ui.add_space(GAP_XS);
            }
        });
    }

    /// The apps marked "This is not a game", with a one-click Undo. This is
    /// the only new place in the app apart from the button on each app row.
    fn ignored_apps_card(&mut self, ui: &mut Ui) {
        let rules = self.shared.config().active_ignored_apps();
        let mut undo: Option<crate::apprules::AppRule> = None;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "eye-off",
                "Ignored apps",
                Some(&format!("{} apps", rules.len())),
            );
            ui.label(
                RichText::new(
                    "Apps marked not a game. They stay out of the library, search and totals until you undo.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            if rules.is_empty() {
                ui.label(mono_label("NO IGNORED APPS YET", 10.0));
                return;
            }
            for rule in &rules {
                let note = if !rule.path.is_empty() {
                    format!("{} · {}", rule.exe, rule.path)
                } else {
                    rule.exe.clone()
                };
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 64.0).max(120.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, 34.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&rule.name)
                                        .font(FontId::proportional(11.5))
                                        .color(text_color()),
                                )
                                .truncate(),
                            );
                            if !note.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(truncate(&note, 88))
                                            .font(mono(10.0))
                                            .color(faint_color()),
                                    )
                                    .truncate(),
                                );
                            }
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let undo_label = format!("Undo {}", rule.name);
                        let enabled = ui.is_enabled();
                        let response = quiet_button(ui, "Undo");
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, enabled, &undo_label)
                        });
                        if response.clicked() {
                            undo = Some(rule.clone());
                        }
                    });
                });
            }
        });
        if let Some(rule) = undo {
            self.shared.undo_app_rule(&rule);
            self.status_message = format!("{} is back in the library", rule.name);
        }
    }

    fn data_card(&mut self, ui: &mut Ui) {
        let mut pick_import = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "database", "Data & maintenance", Some("Local ledger"));
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    let path_w = (ui.available_width()
                        - pill_button_width(ui, Some("folder-01"), "Open folder")
                        - GAP_MD)
                        .max(80.0);
                    ui.set_max_width(path_w);
                    ui.label(mono_label("STORAGE", 10.0));
                    ui.add_space(GAP_XS);
                    ui.add(
                        egui::Label::new(
                            RichText::new(truncate(
                                &self.shared.paths.root.display().to_string(),
                                72,
                            ))
                            .font(mono(10.0))
                            .color(text_color()),
                        )
                        .truncate(),
                    );
                    ui.add_space(GAP_XS);
                    ui.label(
                        RichText::new(format!(
                            "{} stored · {} games watched",
                            count_label(self.cache.all.len(), "session", "sessions"),
                            self.shared.tracked_games().len()
                        ))
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                    );
                    if let Ok(text) = std::fs::read_to_string(
                        self.shared.paths.root.join("non-games-removed.txt"),
                    ) {
                        if let Some(first) = text.lines().next() {
                            ui.label(
                                RichText::new(first)
                                    .font(FontId::proportional(10.5))
                                    .color(muted_color()),
                            );
                        }
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_icon_button(ui, "folder-01", "Open folder").clicked() {
                        self.shared.open_data_folder();
                    }
                });
            });
            ui.add_space(GAP_MD);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                if secondary_icon_button(ui, "radar-01", "Scan for games").clicked() {
                    self.screen = Screen::Library;
                }
                if secondary_icon_button(ui, "trash", "Remove game").clicked() {
                    self.dialog = Some(Dialog::Remove(RemoveGames::new()));
                }
                if secondary_icon_button(ui, "add-01", "Add game").clicked() {
                    self.dialog = Some(Dialog::Track(TrackProcess::new(
                        self.shared.config().game_folders,
                    )));
                }
            });
            ui.add_space(GAP_SM);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                let root = self.shared.paths.root.clone();
                let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
                if secondary_icon_button(ui, "download-01", "Export JSON").clicked() {
                    let path = root.join(format!("sessions-export-{stamp}.json"));
                    self.status_message = match self.shared.sessions.export_json(&path) {
                        Ok(()) => format!("Exported to {}", path.display()),
                        Err(err) => format!("Export failed: {err}"),
                    };
                }
                if secondary_icon_button(ui, "download-01", "Export CSV").clicked() {
                    let path = root.join(format!("sessions-export-{stamp}.csv"));
                    self.status_message = match self.shared.sessions.export_csv(&path) {
                        Ok(()) => format!("Exported to {}", path.display()),
                        Err(err) => format!("Export failed: {err}"),
                    };
                }
                if secondary_icon_button(ui, "database", "Restore backup…").clicked() {
                    self.dialog = Some(Dialog::Restore(RestoreBackupDialog::new(
                        self.shared.list_backups(),
                    )));
                }
                if secondary_icon_button(ui, "upload-01", "Import JSON…").clicked() {
                    pick_import = true;
                }
                if secondary_icon_button(ui, "upload-01", "Use import.json").clicked() {
                    let source = root.join("import.json");
                    if !source.exists() {
                        self.status_message =
                            "No import.json in the data folder — use Import JSON… to choose a file"
                                .into();
                    } else {
                        match self.shared.sessions.import_json(&source) {
                            Ok(result) => {
                                let done = root.join(format!("import.done-{stamp}.json"));
                                let _ = std::fs::rename(&source, &done);
                                let summary = result.summary("import.json");
                                self.shared.bump();
                                self.rebuild();
                                self.shared.sync.request_push();
                                self.status_message = summary;
                                self.dialog = Some(Dialog::ImportResult(ImportResultDialog::new(
                                    result,
                                    "import.json",
                                )));
                            }
                            Err(err) => {
                                self.status_message = format!("Import failed (import.json): {err}")
                            }
                        }
                    }
                }
            });
            ui.add_space(GAP_MD);
            ui.label(
                RichText::new("sessions.json  ·  games.json  ·  config.json")
                    .font(mono(10.0))
                    .color(faint_color()),
            );
        });
        if pick_import {
            match pick_import_file() {
                Some(path) => self.import_sessions_from(&path),
                None => self.status_message = "Import cancelled — no file chosen".into(),
            }
        }
    }

    fn import_sessions_from(&mut self, path: &std::path::Path) {
        let name = path
            .file_name()
            .and_then(|part| part.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| path.display().to_string());
        match self.shared.sessions.import_json(path) {
            Ok(result) => {
                let summary = result.summary(&name);
                self.shared.bump();
                self.rebuild();
                self.shared.sync.request_push();
                self.status_message = summary;
                self.dialog = Some(Dialog::ImportResult(ImportResultDialog::new(result, name)));
            }
            Err(err) => self.status_message = format!("Import failed ({name}): {err}"),
        }
    }

    /// The account key for the web dashboard, with copy and QR actions.
    fn account_card(&mut self, ui: &mut Ui) {
        let key = self.shared.upload.key().to_string();
        let busy = self.shared.account_busy();
        let mut copy = false;
        let mut show_qr = false;
        let mut reset_key = false;
        let mut toggle_key = false;
        let shown_key = if self.key_hidden {
            mask_key(&key)
        } else {
            key.clone()
        };
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "key-01", "Web sign-in", Some("Phone"));
            ui.label(
                RichText::new(
                    "Use this key on gamehours.pages.dev, or scan the QR code to sign in on your phone.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            ui.add(
                egui::Label::new(
                    RichText::new(&shown_key)
                        .font(mono_semibold(13.0))
                        .color(text_color()),
                )
                .selectable(true),
            );
            ui.add_space(GAP_MD);
            ui.horizontal_wrapped(|ui| {
                if primary_icon_button(ui, "key-01", "Copy key").clicked() {
                    copy = true;
                }
                if secondary_icon_button(
                    ui,
                    "eye-off",
                    if self.key_hidden { "Show key" } else { "Hide key" },
                )
                .clicked()
                {
                    toggle_key = true;
                }
                if secondary_icon_button(ui, "qr-code-01", "Show QR").clicked() {
                    show_qr = true;
                }
                let clicked = ui
                    .add_enabled_ui(!busy, |ui| {
                        secondary_icon_button(ui, "alert-circle", "Reset key…")
                    })
                    .inner
                    .clicked();
                if clicked {
                    reset_key = true;
                }
            });
            if busy {
                ui.add_space(GAP_XS);
                ui.label(
                    RichText::new("Resetting the web key…")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
            }
        });
        if copy {
            self.status_message = copy_key_with(&key, copy_key_to_clipboard);
        }
        if toggle_key {
            self.key_hidden = !self.key_hidden;
        }
        if show_qr {
            self.dialog = Some(Dialog::KeyQr(KeyQrDialog::new(&key)));
        }
        if reset_key {
            self.dialog = Some(Dialog::KeyReset(KeyResetDialog::new()));
        }
    }

    /// Leaderboard opt-in and username. The opt-in is off by default and its
    /// state lives on the account in Supabase, so every device agrees.
    fn leaderboard_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        let busy = self.shared.account_busy();
        let (board, board_status) = self.shared.leaderboard_snapshot();
        let mut save_username = false;
        let mut toggle_opt_in: Option<bool> = None;
        let mut username_edited = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "chart-02", "Leaderboard", Some("Public"));
            ui.label(
                RichText::new(
                    "Top games and players by total play time, all time. Off by default.",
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
                RichText::new("One name per account. 3–20 letters, numbers or underscore; not case-sensitive.")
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
            ui.add_space(GAP_MD);
            ui.label(mono_label("TOP GAMES · ALL TIME", 10.0).color(faint_color()));
            match &board {
                Some(data) if !data.games.is_empty() => {
                    for entry in data.games.iter().take(5) {
                        kv_row(
                            ui,
                            24.0,
                            &format!("{}.", entry.rank),
                            mono(10.0),
                            faint_color(),
                            &format!("{}  ·  {}", entry.name, fmt_duration(entry.seconds, false)),
                            FontId::proportional(11.0),
                            text_color(),
                        );
                    }
                }
                Some(_) => {
                    ui.label(
                        RichText::new("No play time on the leaderboard yet.")
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                }
                None => {
                    ui.label(
                        RichText::new(if board_status.is_empty() {
                            "Loading the leaderboard…".to_string()
                        } else {
                            board_status.clone()
                        })
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                    );
                }
            }
            ui.add_space(GAP_SM);
            ui.label(mono_label("TOP PLAYERS · ALL TIME", 10.0).color(faint_color()));
            match &board {
                Some(data) if !data.players.is_empty() => {
                    for entry in data.players.iter().take(5) {
                        kv_row(
                            ui,
                            24.0,
                            &format!("{}.", entry.rank),
                            mono(10.0),
                            faint_color(),
                            &format!("{}  ·  {}", entry.name, fmt_duration(entry.seconds, false)),
                            FontId::proportional(11.0),
                            text_color(),
                        );
                    }
                }
                Some(_) => {
                    ui.label(
                        RichText::new("No opted-in players yet.")
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                }
                None => {}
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

    fn conflicts_card(&mut self, ui: &mut Ui) {
        let conflicts = self.shared.conflicts();
        if conflicts.is_empty() {
            return;
        }
        let mut action: Option<(String, bool)> = None;
        let mut resolve_all: Option<bool> = None;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "alert-circle",
                "Sync conflicts",
                Some(&format!("{} pending", conflicts.len())),
            );
            let intro = if conflicts.len() == 1 {
                "This session was edited differently on two devices. Nothing was pushed yet — pick a version to resume sync."
            } else {
                "These sessions were edited differently on two devices. Nothing was pushed yet — pick a version for each to resume sync."
            };
            ui.label(
                RichText::new(intro)
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            for conflict in &conflicts {
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(&conflict.local.game)
                            .font(display_font(13.0))
                            .color(text_color()),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Mine: {} · {} · {}",
                            session_range(&conflict.local),
                            fmt_duration(conflict.local.duration, false),
                            if conflict.local.deleted { "deleted" } else { "kept" }
                        ))
                        .font(mono(10.0))
                        .color(muted_color()),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Theirs: {} · {} · {}",
                            session_range(&conflict.remote),
                            fmt_duration(conflict.remote.duration, false),
                            if conflict.remote.deleted { "deleted" } else { "kept" }
                        ))
                        .font(mono(10.0))
                        .color(muted_color()),
                    );
                    ui.add_space(GAP_SM);
                    ui.horizontal(|ui| {
                        if quiet_button(ui, "Keep mine").clicked() {
                            action = Some((conflict.id.clone(), false));
                        }
                        if primary_button(ui, "Use theirs").clicked() {
                            action = Some((conflict.id.clone(), true));
                        }
                    });
                });
                ui.add_space(GAP_SM);
            }
            ui.horizontal(|ui| {
                if quiet_button(ui, "Keep all mine").clicked() {
                    resolve_all = Some(false);
                }
                if primary_button(ui, "Use all theirs").clicked() {
                    resolve_all = Some(true);
                }
            });
        });
        if let Some((id, use_remote)) = action {
            if self.shared.resolve_conflict(&id, use_remote) {
                self.status_message = if use_remote {
                    "Kept the other device's version".into()
                } else {
                    "Kept this device's version".into()
                };
            }
        }
        if let Some(use_remote) = resolve_all {
            let count = self.shared.resolve_all_conflicts(use_remote);
            if count > 0 {
                self.status_message =
                    format!("Resolved {}", count_label(count, "conflict", "conflicts"));
            }
        }
    }

    fn updates_card(&mut self, ui: &mut Ui) {
        let status = self.shared.update_status();
        let checking = status.starts_with("Checking for updates");
        let info = self.shared.update_info();
        let auto_note = info
            .as_ref()
            .map(|info| self.shared.update_auto_note(info, utcnow()));
        let mut check_now = false;
        let mut update_now = false;
        let mut notes = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "system-update-01", "Updates", Some("GitHub"));
            ui.label(
                RichText::new(&status)
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
            if let (Some(info), Some(note)) = (&info, &auto_note) {
                ui.label(
                    RichText::new(format!("Update {} is ready. {note}", info.version))
                        .font(FontId::proportional(10.5))
                        .color(text_color()),
                );
            }
            ui.add_space(GAP_MD);
            ui.horizontal_wrapped(|ui| {
                let clicked = ui
                    .add_enabled_ui(!checking, |ui| {
                        secondary_icon_button(
                            ui,
                            "refresh-01",
                            if checking { "Checking…" } else { "Check now" },
                        )
                    })
                    .inner
                    .clicked();
                if clicked {
                    check_now = true;
                }
                if info.is_some() {
                    if primary_icon_button(ui, "download-04", "Update now").clicked() {
                        update_now = true;
                    }
                    if quiet_button(ui, "Release notes").clicked() {
                        notes = true;
                    }
                }
            });
        });
        if check_now {
            self.shared.check_updates();
        }
        if update_now {
            if let Some(info) = info {
                self.dialog = Some(Dialog::Update(UpdateConfirmDialog::new(info.version)));
            }
        }
        if notes {
            if let Err(err) = self.shared.open_release_notes() {
                self.status_message = err;
            }
        }
    }
}
