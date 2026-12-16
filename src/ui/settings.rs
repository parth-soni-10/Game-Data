use super::sessions::{session_range, text_action};
use super::widgets::*;
use super::*;

pub(super) const LEFT_OUT_LIMIT: usize = 200;

pub(super) fn card_heading(ui: &mut Ui, label: &str, meta: Option<&str>) {
    ui.horizontal(|ui| {
        section(ui, label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(meta) = meta {
                ui.label(
                    RichText::new(meta.to_uppercase())
                        .font(mono(7.5))
                        .color(faint_color()),
                );
            }
        });
    });
    ui.add_space(GAP_SM);
}

/// One settings row: label and note on the left, control on the right, same
/// height everywhere.
pub(super) fn setting_toggle(ui: &mut Ui, label: &str, note: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let width = ui.available_width();
        ui.allocate_ui_with_layout(
            Vec2::new((width - 56.0).max(120.0), 34.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.add_space(GAP_XS);
                let text_w = (width - 56.0).max(120.0);
                let label_font = fit_proportional_font(ui, label, text_w, 12.0, 10.0);
                ui.add(
                    egui::Label::new(RichText::new(label).font(label_font).color(text_color()))
                        .truncate(),
                );
                if !note.is_empty() {
                    let note_font = fit_proportional_font(ui, note, text_w, 10.5, 8.5);
                    ui.add(
                        egui::Label::new(RichText::new(note).font(note_font).color(muted_color()))
                            .truncate(),
                    );
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if switch(ui, value).changed() {
                changed = true;
            }
        });
    });
    changed
}

/// Shrink a proportional label until it fits. Used by the dense settings
/// rows, where a fixed row height must still show the whole note.
pub(super) fn fit_proportional_font(
    ui: &Ui,
    text: &str,
    width: f32,
    start: f32,
    min: f32,
) -> FontId {
    let mut size = start;
    while size > min {
        let font = FontId::proportional(size);
        let text_w = ui
            .painter()
            .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
            .size()
            .x;
        if text_w <= width {
            return font;
        }
        size -= 0.5;
    }
    FontId::proportional(min)
}

/// At 1280x800 the three Settings rows do not fit. Two stacked columns keep
/// every core card whole on the first screen. Phone and larger windows keep
/// the usual layout.
pub(super) fn settings_compact(width: f32, height: f32) -> bool {
    (700.0..1100.0).contains(&width) && (760.0..840.0).contains(&height)
}

/// Width of one of the two equal Settings columns.
pub(super) fn settings_column_width(available: f32) -> f32 {
    ((available - GAP_LG) / 2.0).max(240.0)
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
                let fold = ui.clip_rect().bottom();
                ui.set_width(settings_w);
                self.page_header(
                    ui,
                    "SETTINGS",
                    "Preferences",
                    "Detection, appearance and data. Hours also sync to your private dashboard key.",
                );
                ui.add_space(GAP_SM);
                if settings_w >= 720.0 {
                    if settings_compact(settings_w, content.height()) {
                        self.settings_compact_columns(ui);
                        // Start the next row below the first screen, so no
                        // card is cut at the fold.
                        let next_top = ui.cursor().min.y + GAP_LG;
                        let extra = (fold - next_top).max(0.0);
                        ui.add_space(extra);
                    } else {
                        // On a short window, put Titles in the first row. It then
                        // ends above the fold instead of being cut under System.
                        let short_page = content.height() < 720.0;
                        if short_page {
                            self.settings_pair(ui, Self::appearance_card, Self::titles_card);
                            self.settings_pair(ui, Self::stores_card, Self::system_card);
                        } else {
                            self.settings_pair(ui, Self::appearance_card, Self::stores_card);
                            self.settings_pair(ui, Self::system_card, Self::titles_card);
                        }
                        // The pair leaves extra space below the taller card.
                        // Pull the next row back so it starts 8 px below it, not
                        // 39 px. A blank strip at the first screen is worse than a
                        // row that continues below the fold.
                        ui.add_space(-31.0);
                        self.settings_pair(ui, Self::detection_card, Self::updates_card);
                    }
                } else {
                    // Titles sits high in the single-column view, so it is not
                    // left at the bottom edge behind the taller System card.
                    for card in [
                        Self::appearance_card as fn(&mut Self, &mut Ui),
                        Self::titles_card,
                        Self::stores_card,
                        Self::system_card,
                        Self::detection_card,
                        Self::advanced_detection_card,
                        Self::tracking_card,
                        Self::updates_card,
                    ] {
                        card(self, ui);
                        ui.add_space(GAP_MD);
                    }
                }
                ui.add_space(GAP_LG);
                if settings_w >= 720.0 {
                    self.settings_pair(ui, Self::advanced_detection_card, Self::tracking_card);
                }
                ui.add_space(GAP_LG);
                self.ignored_apps_card(ui);
                ui.add_space(GAP_LG);
                self.data_card(ui);
                ui.add_space(GAP_LG);
                self.account_card(ui);
                ui.add_space(GAP_LG);
                self.left_out_card(ui);
                ui.add_space(GAP_LG);
                self.conflicts_card(ui);
                ui.add_space(GAP_XL);
            });
    }

    /// The compact first screen: four cards stacked on the left and two on the
    /// right. Stacked cards keep a 4 px gap, and the row ends after the last
    /// card, so every card is whole at 1280x800.
    fn settings_compact_columns(&mut self, ui: &mut Ui) {
        let gap = GAP_LG;
        let column = settings_column_width(ui.available_width());
        let left: &[fn(&mut Self, &mut Ui)] = &[
            Self::appearance_card,
            Self::stores_card,
            Self::detection_card,
            Self::updates_card,
        ];
        let right: &[fn(&mut Self, &mut Ui)] = &[Self::system_card, Self::titles_card];
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (index, cards) in [left, right].into_iter().enumerate() {
                if index > 0 {
                    ui.add_space(gap);
                }
                ui.allocate_ui_with_layout(
                    Vec2::new(column, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(column);
                        for (position, card) in cards.iter().enumerate() {
                            card(self, ui);
                            if position + 1 < cards.len() {
                                // Four px between stacked cards; the default
                                // item spacing would leave eight.
                                ui.add_space(-GAP_XS);
                            }
                        }
                        ui.add_space(-GAP_SM);
                    },
                );
            }
        });
    }

    /// Two cards in one row. Both start on the same line, and the next row
    /// starts below the taller card, so no card is half a step out of place.
    fn settings_pair(
        &mut self,
        ui: &mut Ui,
        left: fn(&mut Self, &mut Ui),
        right: fn(&mut Self, &mut Ui),
    ) {
        let gap = GAP_LG;
        let column = settings_column_width(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                Vec2::new(column, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(column);
                    left(self, ui);
                },
            );
            ui.add_space(gap);
            ui.allocate_ui_with_layout(
                Vec2::new(column, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(column);
                    right(self, ui);
                },
            );
        });
        ui.add_space(GAP_SM);
    }

    fn appearance_card(&mut self, ui: &mut Ui) {
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "Appearance", Some("Theme"));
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
            card_heading(ui, "System & alerts", Some("Windows"));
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
            let mut goal = config.daily_goal_minutes > 0;
            if setting_toggle(
                ui,
                "Daily playtime goal",
                "Track a 2-hour daily goal in the week card.",
                &mut goal,
            ) {
                self.shared
                    .update_config(|config| config.daily_goal_minutes = if goal { 120 } else { 0 });
                self.status_message = if goal {
                    "Daily goal is 2 hours".into()
                } else {
                    "Daily goal is off".into()
                };
            }
        });
    }

    fn detection_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "Detection", Some("Core"));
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
            card_heading(ui, "Advanced detection", Some("Scan"));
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
            card_heading(ui, "Tracking", Some("Time"));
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
            card_heading(ui, "Stores", Some("Charts"));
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
                    if store_chip(ui, store, included).clicked() {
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
            card_heading(ui, "Titles", Some("Hide / show"));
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
                ui.label(mono_label("NO TITLES YET", 8.0));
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
                    if quiet_button(ui, &label).clicked() {
                        self.titles_all = !self.titles_all;
                    }
                }
                if self.titles_all && total > 60 {
                    ui.add_space(GAP_SM);
                    ui.label(mono_label(format!("SHOWING 60 OF {total}"), 7.5));
                }
            }
        });
        if let Some((title, hidden)) = change {
            self.shared
                .update_config(|config| config.set_title_hidden(&title, hidden));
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
            card_heading(ui, "Left out", Some(&format!("{} programs", skipped.len())));
            ui.label(
                RichText::new(
                    "These programs are not games, so no list can show them. Each group is one rule reason; open a group to read its rows.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            if skipped.is_empty() {
                ui.label(mono_label("NONE SEEN YET", 8.0));
                return;
            }

            let total = skipped.len();
            if total > LEFT_OUT_LIMIT {
                ui.horizontal(|ui| {
                    if self.left_out_all {
                        ui.label(mono_label(format!("SHOWING ALL {total}"), 7.5));
                        if quiet_button(ui, "Show less").clicked() {
                            self.left_out_all = false;
                        }
                    } else {
                        ui.label(mono_label(
                            format!("SHOWING THE FIRST {LEFT_OUT_LIMIT} OF {total}"),
                            7.5,
                        ));
                        if quiet_button(ui, "Show all").clicked() {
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
                let header = format!("{marker}  {}  ·  {}", group.label(), rows.len());
                if ui.selectable_label(open, header).clicked() {
                    self.left_out_open[index] = !open;
                }
                if open {
                    let take = rows.len().min(remaining);
                    for item in crate::nongames::rows_newest_first(rows).take(take) {
                        kv_row(
                            ui,
                            22.0,
                            &item.name,
                            FontId::proportional(10.5),
                            muted_color(),
                            item.reason,
                            FontId::proportional(9.5),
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
                        ui.label(mono_label(note, 7.5));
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
            card_heading(ui, "Ignored apps", Some(&format!("{} apps", rules.len())));
            ui.label(
                RichText::new(
                    "Apps marked not a game. They stay out of the library, search and totals until you undo.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            if rules.is_empty() {
                ui.label(mono_label("NO IGNORED APPS YET", 8.0));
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
                                            .font(mono(8.0))
                                            .color(faint_color()),
                                    )
                                    .truncate(),
                                );
                            }
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if text_action(ui, "UNDO", accent()) {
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
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "Data & maintenance", Some("Local ledger"));
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(mono_label("STORAGE", 7.0));
                    ui.add_space(GAP_XS);
                    ui.label(
                        RichText::new(truncate(&self.shared.paths.root.display().to_string(), 72))
                            .font(mono(9.0))
                            .color(text_color()),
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
                    if primary_button(ui, "Open folder").clicked() {
                        self.shared.open_data_folder();
                    }
                });
            });
            ui.add_space(GAP_MD);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                if quiet_button(ui, "Scan for games").clicked() {
                    self.screen = Screen::Library;
                }
                if quiet_button(ui, "Remove game").clicked() {
                    self.dialog = Some(Dialog::Remove(RemoveGames::new()));
                }
                if quiet_button(ui, "Add game").clicked() {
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
                if quiet_button(ui, "Export JSON").clicked() {
                    let path = root.join(format!("sessions-export-{stamp}.json"));
                    self.status_message = match self.shared.sessions.export_json(&path) {
                        Ok(()) => format!("Exported to {}", path.display()),
                        Err(err) => format!("Export failed: {err}"),
                    };
                }
                if quiet_button(ui, "Export CSV").clicked() {
                    let path = root.join(format!("sessions-export-{stamp}.csv"));
                    self.status_message = match self.shared.sessions.export_csv(&path) {
                        Ok(()) => format!("Exported to {}", path.display()),
                        Err(err) => format!("Export failed: {err}"),
                    };
                }
                if quiet_button(ui, "Import JSON").clicked() {
                    let source = root.join("import.json");
                    if !source.exists() {
                        self.status_message = "Put an import.json in the data folder first".into();
                    } else {
                        match self.shared.sessions.import_json(&source) {
                            Ok(count) => {
                                let done = root.join(format!("import.done-{stamp}.json"));
                                let _ = std::fs::rename(&source, &done);
                                self.shared.bump();
                                self.rebuild();
                                self.shared.sync.request_push();
                                self.status_message =
                                    format!("Imported {count} session(s) from import.json");
                            }
                            Err(err) => self.status_message = format!("Import failed: {err}"),
                        }
                    }
                }
            });
            ui.add_space(GAP_MD);
            ui.label(
                RichText::new("sessions.json  ·  games.json  ·  config.json")
                    .font(mono(8.0))
                    .color(faint_color()),
            );
        });
    }

    /// The account key for the web dashboard, with copy and QR actions.
    fn account_card(&mut self, ui: &mut Ui) {
        let key = self.shared.upload.key().to_string();
        let mut copy = false;
        let mut show_qr = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "Web sign-in", Some("Phone"));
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
                    RichText::new(&key)
                        .font(mono_semibold(13.0))
                        .color(text_color()),
                )
                .selectable(true),
            );
            ui.add_space(GAP_MD);
            ui.horizontal(|ui| {
                if primary_button(ui, "Copy key").clicked() {
                    copy = true;
                }
                if quiet_button(ui, "Show QR").clicked() {
                    show_qr = true;
                }
            });
        });
        if copy {
            self.status_message = copy_key_with(&key, copy_key_to_clipboard);
        }
        if show_qr {
            self.dialog = Some(Dialog::KeyQr(KeyQrDialog::new(&key)));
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
                "Sync conflicts",
                Some(&format!("{} pending", conflicts.len())),
            );
            ui.label(
                RichText::new(
                    "This session was edited differently on two devices. Nothing was pushed yet — pick a version to resume sync.",
                )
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
                        .font(mono(9.0))
                        .color(muted_color()),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Theirs: {} · {} · {}",
                            session_range(&conflict.remote),
                            fmt_duration(conflict.remote.duration, false),
                            if conflict.remote.deleted { "deleted" } else { "kept" }
                        ))
                        .font(mono(9.0))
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
                self.status_message = format!("Resolved {count} conflict(s)");
            }
        }
    }

    fn updates_card(&mut self, ui: &mut Ui) {
        let status = self.shared.update_status();
        let info = self.shared.update_info();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "Updates", Some("GitHub"));
            ui.label(
                RichText::new(status)
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            ui.horizontal(|ui| {
                if quiet_button(ui, "Check now").clicked() {
                    self.shared.check_updates();
                }
                if let Some(info) = &info {
                    if primary_button(ui, format!("Install {}", info.version)).clicked() {
                        match self.shared.install_update() {
                            Ok(()) => {
                                self.shared.shutdown(Duration::from_millis(500));
                                std::process::exit(0);
                            }
                            Err(err) => self.status_message = err,
                        }
                    }
                }
            });
        });
    }
}
