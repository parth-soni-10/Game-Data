use self::home::*;
use self::leaderboard::*;
use self::library::*;
use self::posters::*;
use self::sessions::*;
use self::settings::*;
use self::track::*;
use self::widgets::*;
use super::copy_key_with;
use super::*;
use crate::aggregate::{period_bounds, Bucket, PeriodKind};
use crate::timeutil::{format_iso, local_midnight};
use crate::ui_theme::equal_button_width;

#[test]
fn tray_open_commands_maximize_even_when_the_saved_window_is_normal() {
    let saved = crate::window_state::WindowState {
        width: 900.0,
        height: 700.0,
        x: Some(120.0),
        y: Some(80.0),
        maximized: false,
    };
    let ctx = egui::Context::default();
    send_show_window_commands(&ctx, crate::window_state::tray_open(saved));
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            Vec2::new(800.0, 600.0),
        )),
        ..Default::default()
    };
    let out = ctx.run_ui(input, |_| {});
    let commands = out
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|viewport| viewport.commands.clone())
        .unwrap_or_default();
    out.drop_without_applying_deltas();
    assert!(commands.contains(&egui::ViewportCommand::Visible(true)));
    assert!(commands.contains(&egui::ViewportCommand::Minimized(false)));
    assert!(commands.contains(&egui::ViewportCommand::Maximized(true)));
    assert!(commands.contains(&egui::ViewportCommand::Focus));
    assert!(
        !commands.iter().any(|command| matches!(
            command,
            egui::ViewportCommand::InnerSize(_) | egui::ViewportCommand::OuterPosition(_)
        )),
        "tray open must not restore the saved size: {commands:?}"
    );
    assert_eq!(crate::window_state::tray_open(saved).size(), saved.size());

    // A non-tray restore still sends the saved size and position.
    let ctx = egui::Context::default();
    send_show_window_commands(&ctx, saved);
    let out = ctx.run_ui(egui::RawInput::default(), |_| {});
    let commands = out
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|viewport| viewport.commands.clone())
        .unwrap_or_default();
    out.drop_without_applying_deltas();
    assert!(commands.contains(&egui::ViewportCommand::Maximized(false)));
    assert!(commands.contains(&egui::ViewportCommand::InnerSize(saved.size())));
    assert!(commands.contains(&egui::ViewportCommand::OuterPosition(
        saved.position().expect("saved position")
    )));
}

#[test]
fn shortcuts_work_on_every_screen_and_wait_only_for_a_dialog() {
    assert!(shortcuts_allowed(false, false));
    assert!(shortcuts_allowed(false, true));
    assert!(!shortcuts_allowed(true, false));
    assert!(!shortcuts_allowed(true, true));
}

#[test]
fn egui_builtin_ctrl_q_close_shortcut_is_disabled() {
    let ctx = egui::Context::default();
    assert!(
        !ctx.options(|options| options.quit_shortcuts.is_empty()),
        "egui starts with a built-in quit shortcut"
    );
    disable_builtin_quit_shortcut(&ctx);
    assert!(
        ctx.options(|options| options.quit_shortcuts.is_empty()),
        "Ctrl+Q must reach the app quit path, not egui's close command"
    );
}

#[test]
fn quit_request_exits_while_close_button_hides_to_tray() {
    assert_eq!(
        close_request_action(true, true),
        CloseRequestAction::Quit,
        "Ctrl+Q or Quit must exit even when a tray icon exists"
    );
    assert_eq!(
        close_request_action(true, false),
        CloseRequestAction::Quit,
        "an explicit Quit must exit without a tray too"
    );
    assert_eq!(
        close_request_action(false, true),
        CloseRequestAction::HideToTray,
        "the close button keeps hiding to the tray"
    );
    assert_eq!(
        close_request_action(false, false),
        CloseRequestAction::QuitWithoutTray,
        "the close button exits when no tray exists"
    );
}

#[test]
fn web_sign_in_key_is_masked_by_default_and_copy_keeps_the_real_key() {
    assert_eq!(mask_key("8wn5-q9e2-rtx9-x53k"), "••••-••••-••••-••••");
    assert_eq!(mask_key(""), "");
    let masked = mask_key("secretkeyvalue");
    assert!(
        !masked.chars().any(|ch| ch.is_ascii_alphanumeric()),
        "{masked}"
    );
    let mut copied = String::new();
    let result = copy_key_with("8wn5-q9e2-rtx9-x53k", |text| {
        copied = text.to_string();
        Ok(())
    });
    assert_eq!(result, Ok(()));
    assert_eq!(copied, "8wn5-q9e2-rtx9-x53k");
}

#[test]
fn escape_clears_search_only_without_a_dialog() {
    assert!(escape_clears_search(false, "hades"));
    assert!(!escape_clears_search(false, ""));
    assert!(!escape_clears_search(true, "hades"));
}

#[test]
fn glance_value_width_reserves_label_space() {
    assert_eq!(
        glance_value_width(260.0, 80.0),
        (260.0 - 22.0 - 80.0 - GAP_MD - 16.0).max(40.0)
    );
    assert_eq!(glance_value_width(50.0, 80.0), 40.0);
}

#[test]
fn chart_summaries_name_the_peak_and_total() {
    let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 19).expect("date");
    let buckets = vec![
        Bucket {
            day,
            label: "Mon".into(),
            seconds: 1_800,
        },
        Bucket {
            day,
            label: "Tue".into(),
            seconds: 3_600,
        },
    ];
    let week = mini_bars_summary(&buckets);
    assert!(week.contains("Busiest Tue"), "{week}");
    assert!(week.contains("Total"), "{week}");
    let rhythm = rhythm_summary(&buckets, Some((1, 3_600)));
    assert!(rhythm.contains("Peak Tue"), "{rhythm}");
    assert!(rhythm.contains("Total"), "{rhythm}");
    let empty = vec![Bucket {
        day,
        label: "Mon".into(),
        seconds: 0,
    }];
    assert!(mini_bars_summary(&empty).contains("No sessions yet"));
    assert!(rhythm_summary(&empty, None).contains("No play time in this period"));
}

#[test]
fn track_review_details_use_local_session_range() {
    let session = filter_session(
        "review",
        "Hades II",
        "Steam",
        parse_iso("2026-12-19T10:00:00Z").expect("time"),
        45,
    );
    let details = track_review_details(&session);
    assert!(details.starts_with(&session_range(&session)), "{details}");
    assert!(details.contains("45m"), "{details}");
}

#[test]
fn copy_key_reports_failure_and_asks_to_try_again() {
    let failed = copy_key_with("key-123", |_| Err("clipboard busy".into()));
    assert_eq!(failed.unwrap_err(), "Copy failed — try again");
    let mut copied = String::new();
    let ok = copy_key_with("key-123", |text| {
        copied = text.to_string();
        Ok(())
    });
    assert_eq!(ok, Ok(()));
    assert_eq!(copied, "key-123");
}

#[test]
fn cover_texture_loads_cached_jpeg() {
    let dir = std::env::temp_dir().join(format!("gh-covers-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(dir.join("covers")).expect("temp dir");
    let img = image::RgbaImage::from_pixel(4, 2, image::Rgba([200, 30, 30, 255]));
    let mut bytes = Vec::new();
    {
        let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut bytes);
        encoder.encode_image(&img).expect("encode jpeg");
    }
    std::fs::write(dir.join("covers/730.jpg"), &bytes).expect("write cover");
    let ctx = egui::Context::default();
    let mut covers = CoverCache::default();
    let texture = cover_texture(&ctx, &mut covers, &dir, "730");
    assert!(texture.is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn count_labels_use_the_singular_at_one() {
    assert_eq!(count_label(1, "SESSION", "SESSIONS"), "1 SESSION");
    assert_eq!(count_label(1, "title", "titles"), "1 title");
    assert_eq!(count_label(0, "SESSION", "SESSIONS"), "0 SESSIONS");
    assert_eq!(count_label(2, "title", "titles"), "2 titles");
}

#[test]
fn settings_shortcuts_match_the_real_key_handlers() {
    assert_eq!(
        SHORTCUTS,
        [
            ("Ctrl+D", "Dashboard"),
            ("Ctrl+S", "Settings"),
            ("Ctrl+F", "Sessions and search"),
            ("Ctrl+L", "Library"),
            ("Ctrl+R", "Reload local data"),
            ("Ctrl+Q", "Quit"),
        ]
    );
}

#[test]
fn sidebar_key_state_shows_the_real_key_state() {
    let (title, linked) = sidebar_key_state(true);
    let (title_off, missing) = sidebar_key_state(false);
    assert_eq!(title, "Account key");
    assert_eq!(title_off, "Account key");
    assert_eq!(linked, "Linked to web dashboard");
    assert_eq!(missing, "No key yet — check Settings");
    assert_ne!(linked, missing);
}

#[test]
fn sidebar_lists_leaderboard_right_below_recap() {
    let recap_labels: Vec<&str> = RECAP_NAV.iter().map(|(_, label, _)| *label).collect();
    assert_eq!(
        recap_labels,
        ["Recap", "Leaderboard", "Wrapped", "Track", "Sessions"]
    );
    assert_eq!(RECAP_NAV[0].0, Screen::Home);
    assert_eq!(RECAP_NAV[1].0, Screen::Leaderboard);
    assert_eq!(RECAP_NAV[2].0, Screen::Wrapped);
    let library_labels: Vec<&str> = LIBRARY_NAV.iter().map(|(_, label, _)| *label).collect();
    assert_eq!(library_labels, ["Library", "Plan", "Settings"]);
    let mut screens: Vec<Screen> = RECAP_NAV
        .iter()
        .chain(LIBRARY_NAV.iter())
        .map(|(screen, _, _)| *screen)
        .collect();
    screens.sort_by_key(|screen| *screen as u8);
    screens.dedup();
    assert_eq!(screens.len(), 8, "every sidebar page is listed once");
    assert_eq!(super::TRACKED_APPS_LABEL, "Tracked apps");
}

#[test]
fn leaderboard_lists_fit_side_by_side_at_1280_and_stack_at_640() {
    let wide = page_content_width(1280.0);
    assert!(wide >= LEADERBOARD_COLUMNS_MIN);
    let column = ((wide - GAP_LG) / 2.0).floor();
    assert!(column >= 340.0, "leaderboard column too narrow: {column}");
    assert!(column * 2.0 + GAP_LG <= wide);
    let narrow = page_content_width(640.0);
    assert!(
        narrow < LEADERBOARD_COLUMNS_MIN,
        "640 window stacks the leaderboard lists"
    );
}

fn pill_luminance(color: Color32) -> f32 {
    let channel = |value: u8| {
        let c = value as f32 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

fn pill_contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (pill_luminance(a), pill_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[test]
fn tracking_now_pill_fits_the_page_and_keeps_today_time_at_every_width() {
    assert_eq!(TRACKING_PILL_RADIUS * 2.0, TRACKING_PILL_H);
    let normal = "Counter-Strike 2 6m · 6m today";
    let long = "The Legend of Heroes: Trails in the Sky the 3rd 12h 34m · 14h 20m today";
    assert_eq!(
        split_tracking_line(normal),
        ("Counter-Strike 2 6m", " · 6m today")
    );
    assert_eq!(
        split_tracking_line("Tracking paused"),
        ("Tracking paused", "")
    );
    for (mode, light) in [("light", true), ("dark", false)] {
        let palette = crate::ui_theme::palette_for(light, false);
        let (fill, border) = tracking_pill_colors_for(light, palette);
        assert_ne!(fill, palette.bg, "{mode}: pill fill blends into the page");
        assert_ne!(border, fill, "{mode}: pill border is invisible");
        assert!(
            pill_contrast(tracking_pill_label_color_for(light, palette), fill) >= 4.5,
            "{mode}: tracking label has weak contrast on the pill"
        );
        assert!(
            pill_contrast(palette.text, fill) >= 4.5,
            "{mode}: game line has weak contrast on the pill"
        );
    }
    let ctx = egui::Context::default();
    crate::ui_theme::apply_theme(&ctx, "dark", false);
    for window in [642.0_f32 / 1.15, 770.0 / 1.15, 768.0, 1280.0] {
        let content = page_content_width(window);
        let (texts, rects) = render_shapes(&ctx, content, |ui| {
            let _ = tracking_now_pill(ui, normal);
        });
        let pill = rects
            .iter()
            .copied()
            .find(|rect| (rect.height() - TRACKING_PILL_H).abs() <= 0.75)
            .expect("tracking pill background was not painted");
        assert!(
            pill.left() >= -0.5 && pill.right() <= content + 0.5,
            "{window}: pill {pill:?} leaves the page width {content}"
        );
        assert!(
            pill.width() > TRACKING_PILL_H * 2.0,
            "{window}: pill {pill:?} has no room for round ends"
        );
        let label = texts
            .iter()
            .find(|(text, _, _)| text == "TRACKING NOW")
            .expect("tracking label missing");
        let body = texts
            .iter()
            .find(|(text, _, _)| text.ends_with(" · 6m today"))
            .expect("today total missing from the tracking line");
        if content >= 320.0 {
            assert_eq!(body.0, normal, "{window}: full tracking line fits");
        }
        for (text, rect, clip) in [label, body] {
            assert!(
                rect_inside(*rect, pill, 0.75),
                "{window}: {text:?} sits outside the pill {pill:?} at {rect:?}"
            );
            assert!(
                rect_inside(*rect, *clip, 0.75),
                "{window}: {text:?} is clipped at {rect:?} / {clip:?}"
            );
        }

        let (long_texts, long_rects) = render_shapes(&ctx, content, |ui| {
            let _ = tracking_now_pill(ui, long);
        });
        let long_pill = long_rects
            .iter()
            .copied()
            .find(|rect| (rect.height() - TRACKING_PILL_H).abs() <= 0.75)
            .expect("long tracking pill background was not painted");
        assert!(
            long_pill.left() >= -0.5 && long_pill.right() <= content + 0.5,
            "{window}: long pill {long_pill:?} leaves the page width {content}"
        );
        let long_body = long_texts
            .iter()
            .find(|(text, _, _)| text.contains("today"))
            .expect("today total missing from long tracking line");
        assert!(
            long_body.0.ends_with(" · 14h 20m today"),
            "{window}: today total was truncated: {:?}",
            long_body.0
        );
        if content < 900.0 {
            assert!(
                long_body.0.contains('…'),
                "{window}: long game name did not shorten: {:?}",
                long_body.0
            );
        }
        assert!(
            rect_inside(long_body.1, long_pill, 0.75),
            "{window}: long body {:?} leaves pill {long_pill:?}",
            long_body.1
        );
        assert!(
            rect_inside(long_body.1, long_body.2, 0.75),
            "{window}: long body {:?} is clipped by {:?}",
            long_body.1,
            long_body.2
        );
    }

    let (texts, _) = render_shapes(&ctx, page_content_width(642.0 / 1.15), |ui| {
        let _ = tracking_now_pill(ui, "Tracking paused");
    });
    assert!(
        texts.iter().any(|(text, _, _)| text == "Tracking paused"),
        "paused tracking text must stay whole"
    );
}

#[test]
fn suggest_pill_keeps_the_website_size_and_sits_bottom_right() {
    let size = suggest_pill_size(55.0);
    assert_eq!(size.y, SUGGEST_PILL_H);
    assert_eq!(size.y, 36.0);
    assert_eq!(size.x, (55.0 + SUGGEST_PILL_PAD * 2.0 + 2.0).ceil());
    let offset = suggest_pill_offset();
    assert_eq!(offset[0], -GAP_MD);
    assert_eq!(offset[1], -GAP_MD, "pill sits near the bottom edge");
    let toast = suggest_toast_offset();
    assert!(toast[1] < offset[1], "toast sits above the pill");
}

#[test]
fn suggest_pill_sits_below_the_main_scroll_viewport_at_every_size() {
    for (width, height) in [(640.0_f32, 600.0_f32), (1264.0, 761.0), (1904.0, 1041.0)] {
        let window = Vec2::new(width, height);
        let pill = Rect::from_min_size(
            egui::pos2(
                window.x - GAP_MD - suggest_pill_size(55.0).x,
                window.y - GAP_MD - SUGGEST_PILL_H,
            ),
            suggest_pill_size(55.0),
        );
        // Every main page ends its scroll viewport above the reserved band,
        // so the pill never covers a card at any scroll position.
        let viewport_bottom = window.y - main_bottom_inset();
        assert!(
            viewport_bottom <= pill.top() - GAP_SM + 0.01,
            "at {width}x{height} the viewport ends at {viewport_bottom} but the pill top is {}",
            pill.top()
        );
        assert!(
            rect_inside(pill, Rect::from_min_size(egui::pos2(0.0, 0.0), window), 0.5),
            "the pill stays inside the window at {width}x{height}"
        );
    }
    let screen = Vec2::new(1264.0, 761.0);
    let ctx = egui::Context::default();
    crate::ui_theme::apply_theme(&ctx, "dark", false);
    let mut viewport = Rect::NOTHING;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::pos2(0.0, 0.0), screen)),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            sidebar_panel(ui, |_| {});
            main_panel(ui, |ui| {
                viewport = ui.available_rect_before_wrap();
            });
        });
        output.drop_without_applying_deltas();
    }
    let pill_top = screen.y - GAP_MD - SUGGEST_PILL_H;
    assert!(
        viewport.bottom() <= pill_top - GAP_SM + 0.5,
        "main content ends at {} but the pill top is {pill_top}",
        viewport.bottom()
    );
}

#[test]
fn suggest_dialog_starts_neither_sent_nor_closed() {
    let dialog = Dialog::Suggest(SuggestDialog::new(false));
    assert!(!dialog.suggest_sent());
    assert!(!dialog.suggest_form_closed());
}

#[test]
fn settings_use_two_columns_on_normal_windows_and_one_on_narrow_windows() {
    for (window, columns) in [
        (640.0, 1),
        (1024.0, 1),
        (1280.0, 2),
        (1320.0, 2),
        (1920.0, 2),
    ] {
        let page = page_content_width(window);
        assert!(page >= 240.0, "window {window} leaves room for a card");
        assert_eq!(settings_columns(page), columns, "window {window}");
        let card = settings_card_width(page);
        if columns == 2 {
            assert!(card >= 240.0, "card too narrow at {window}: {card}");
            assert!(
                card * 2.0 + SETTINGS_COLUMN_GAP <= page + 0.5,
                "two cards and the gap overflow at {window}: {card}*2 + {SETTINGS_COLUMN_GAP} > {page}"
            );
        } else {
            assert_eq!(card, page, "one column fills the page at {window}");
        }
    }
    let source = include_str!("settings.rs");
    assert!(
        source.contains("horizontal_top"),
        "Settings uses two columns on a normal window"
    );
    assert!(source.contains("settings_columns(settings_w) == 2"));
}

#[test]
fn pause_block_has_one_heading_a_chip_and_equal_buttons() {
    assert_eq!(pause_state_label(false), "Not paused");
    assert_eq!(pause_state_label(true), "Paused");
    let width_640 = page_content_width(640.0) - 32.0;
    let each = equal_button_width(width_640, 2);
    assert_eq!(each, equal_button_width(width_640, 2));
    assert!(
        each * 2.0 + GAP_SM <= width_640 + 0.5,
        "two buttons fit at 640x600"
    );
    let source = include_str!("settings.rs");
    assert!(!source.contains("Pause tracking ·"));
    assert!(source.contains("\"Pause tracking\""));
    assert!(source.contains("keep_clear"));
    assert!(source.contains("equal_icon_buttons"));
    let widths = [
        ("pause", "Pause for 1 hour"),
        ("pause", "Until I turn it on"),
    ];
    let each = equal_button_width(width_640, widths.len());
    for (icon, text) in widths {
        for kind in ["light", "dark"] {
            let needed = with_test_ui(|ui| {
                crate::ui_theme::apply_theme(ui.ctx(), kind, false);
                pill_button_width(ui, Some(icon), text)
            });
            assert!(
                needed <= each + 0.5,
                "{text:?} needs {needed}px but its equal share is {each}px"
            );
        }
    }
}

#[test]
fn library_counts_name_their_scope_and_agree_with_the_sidebar() {
    assert_eq!(
        library_counts_label(2, 2),
        "2 FOUND ON THIS PC · 2 TRACKED ON THIS PC"
    );
    assert_eq!(library_nav_count(2), "2 TRACKED");
    // The sidebar badge carries the same word and number as the Library page
    // so the badge can never disagree with the page for the same data.
    assert!(library_counts_label(2, 2).contains(&library_nav_count(2)));
    assert_eq!(
        library_counts_label(0, 0),
        "0 FOUND ON THIS PC · 0 TRACKED ON THIS PC"
    );
    let source = include_str!("library.rs");
    assert!(source.contains("library_counts_label("));
    assert!(source.contains("library_tracked_count("));
    let sidebar = include_str!("../ui.rs");
    assert!(sidebar.contains("library_nav_count("));
    assert!(sidebar.contains("library_tracked_count("));
    // Both numbers come from the scan results, not the tracked-apps map.
    assert!(!sidebar.contains("self.shared.tracked_games().len()"));
    assert!(!source.contains("self.shared.tracked_games().len()"));
    assert!(source.contains("library_counts_inline("));
}

#[test]
fn library_tracked_count_matches_the_page_for_empty_one_several_hidden_or_favourite_only() {
    fn folder_game(name: &str, dir: &str) -> crate::scan::ScannedGame {
        crate::scan::ScannedGame {
            name: name.into(),
            store: "Folder".into(),
            source: "Folder",
            install_dir: dir.into(),
            exe_path: format!("{dir}\\{name}.exe"),
            appid: None,
            kind: crate::scan::ScanKind::Folder,
            running: false,
        }
    }
    let config = crate::config::Config::default();
    let manual = std::collections::BTreeMap::new();
    let detected: Vec<crate::gamedetect::AutoGame> = Vec::new();
    // Empty library: no scan results, no tracked games.
    assert_eq!(library_tracked_count(&[], &config, &manual, &detected), 0);
    assert!(library_visible(&[], &config).is_empty());
    // One game found and tracked.
    let one = vec![folder_game("Alpha", r"C:\Games\Alpha")];
    assert_eq!(library_tracked_count(&one, &config, &manual, &detected), 1);
    assert_eq!(library_visible(&one, &config).len(), 1);
    // Several games found and tracked.
    let several = vec![
        folder_game("Alpha", r"C:\Games\Alpha"),
        folder_game("Beta", r"C:\Games\Beta"),
        folder_game("Gamma", r"C:\Games\Gamma"),
    ];
    assert_eq!(
        library_tracked_count(&several, &config, &manual, &detected),
        3
    );
    // A game switched off in the Library is listed but not tracked.
    let mut off = config.clone();
    off.steam_ignored
        .push(crate::scan::dir_appid(r"C:\Games\Beta"));
    assert_eq!(library_visible(&several, &off).len(), 3);
    assert_eq!(library_tracked_count(&several, &off, &manual, &detected), 2);
    // A library that only holds hidden entries counts as empty on both numbers.
    let mut hidden = config.clone();
    hidden.hidden_titles.push("Alpha".into());
    let hidden_only = vec![folder_game("Alpha", r"C:\Games\Alpha")];
    assert!(library_visible(&hidden_only, &hidden).is_empty());
    assert_eq!(
        library_tracked_count(&hidden_only, &hidden, &manual, &detected),
        0
    );
    // A private game stays out of Found games as well.
    let mut private = config.clone();
    private.private_games.push("Alpha".into());
    assert!(library_visible(&hidden_only, &private).is_empty());
    assert_eq!(
        library_tracked_count(&hidden_only, &private, &manual, &detected),
        0
    );
    // Favourites are saved in extras.json, not in the scan results, so a
    // library that only holds favourites has no games on the page.
    let favourites_only: Vec<crate::scan::ScannedGame> = Vec::new();
    assert_eq!(
        library_tracked_count(&favourites_only, &config, &manual, &detected),
        0
    );
}

#[test]
fn library_counts_wrap_instead_of_clipping_on_a_narrow_card() {
    let (counts_width, heading_width) = with_test_ui(|ui| {
        let counts = library_counts_label(2, 2);
        let counts_width = ui
            .painter()
            .layout_no_wrap(counts, mono_medium(8.0), muted_color())
            .size()
            .x;
        let heading_width = 15.0
            + 6.0
            + ui.painter()
                .layout_no_wrap("FOUND GAMES".into(), mono_medium(10.0), muted_color())
                .size()
                .x;
        (counts_width, heading_width)
    });
    let narrow = page_content_width(640.0) - 32.0;
    assert!(
        !library_counts_inline(narrow, counts_width, heading_width),
        "the full counts line must stack at the 640px window"
    );
    let wide = page_content_width(900.0) - 32.0;
    assert!(
        library_counts_inline(wide, counts_width, heading_width),
        "the counts line can stay inline at 900px"
    );
}

#[test]
fn privacy_card_lines_cover_storage_uploads_delete_and_the_website_link() {
    assert_eq!(PRIVACY_URL, "https://gamehours.pages.dev/privacy");
    let all = PRIVACY_LINES.join(" ");
    assert!(all.contains("stay on this PC"));
    assert!(all.contains("public leaderboard"));
    assert!(all.contains("update check"));
    assert!(all.contains("Delete"));
    assert!(all.contains("privacy page"));
    assert!(all.contains("Local-only mode"));
    let source = include_str!("settings.rs");
    assert!(source.contains("open::that(PRIVACY_URL)"));
}

#[test]
fn table_columns_fit_the_content_width() {
    let actions_col = with_test_ui(|ui| table_actions_width(ui));
    let breakpoint = table_breakpoint(actions_col);
    assert!(breakpoint >= 752.0, "table starts too early: {breakpoint}");
    for width in [
        breakpoint,
        breakpoint + 1.0,
        page_content_width(1280.0) - 32.0,
        page_content_width(1440.0) - 32.0,
        page_content_width(1920.0) - 32.0,
    ] {
        let [game, store, started, hours, actions] = table_columns(width, actions_col);
        let used = game + store + started + hours + actions + GAP_SM * 4.0;
        assert!(used <= width + 1.0, "columns overflow: {used} > {width}");
        assert!(game >= COL_GAME_MIN, "game column too narrow: {game}");
    }
    let [game, ..] = table_columns(breakpoint, actions_col);
    assert!((game - COL_GAME_MIN).abs() < 0.01);
}

#[test]
fn home_top_bar_fits_one_row_at_1024_and_stacks_at_640() {
    assert!(!home_header_stacked(page_content_width(1024.0)));
    assert!(home_header_stacked(page_content_width(920.0)));
    assert!(home_header_stacked(page_content_width(640.0)));
    assert!(!home_controls_split(page_content_width(1024.0)));
    assert!(home_controls_split(page_content_width(640.0)));
    let page = page_content_width(1024.0);
    let ctx = egui::Context::default();
    crate::ui_theme::add_fonts(&ctx);
    crate::ui_theme::apply_theme(&ctx, "dark", false);
    let mut title = 0.0;
    let mut refresh = 0.0;
    let mut nav = 0.0;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                Vec2::new(1024.0, 600.0),
            )),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            title = ui
                .painter()
                .layout_no_wrap("Your recap".into(), display_font(27.0), text_color())
                .size()
                .x;
            refresh = pill_button_width(ui, Some("refresh-01"), "Refresh");
            nav = period_navigator_width(ui, "Dec 28, 2026 – Jan 3, 2027");
        });
        output.drop_without_applying_deltas();
    }
    let selector = period_selector_width();
    let used = title + GAP_MD + refresh + GAP_SM + nav + GAP_SM + selector;
    assert!(
        used <= page,
        "title {title} + refresh {refresh} + nav {nav} + tabs {selector} + gaps = {used} > page {page}"
    );
}

#[test]
fn winter_note_wraps_and_stays_whole_from_642_to_1320() {
    let source: String = include_str!("settings.rs")
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect();
    assert!(
        source.contains("setting_toggle_wrapped(ui,\"Wintertheme\""),
        "Winter theme must use the wrapped setting row"
    );
    let note = "Cool blue colours and snow in December. It turns off by itself after New Year's.";
    let ctx = egui::Context::default();
    crate::ui_theme::add_fonts(&ctx);
    crate::ui_theme::apply_theme(&ctx, "dark", false);
    for window in [642.0_f32, 770.0, 1320.0] {
        let page = page_content_width(window);
        let outer = settings_card_width(page) - 32.0;
        let mut enabled = true;
        let (texts, _) = render_shapes(&ctx, outer, |ui| {
            let _ = setting_toggle_wrapped(ui, "Winter theme", note, &mut enabled);
        });
        let mut words = String::new();
        for (text, rect, clip) in &texts {
            words.push_str(text);
            words.push(' ');
            assert!(
                rect.left() >= -0.5 && rect.right() <= outer + 0.5,
                "{window}: note text leaves card width {outer}: {text:?} at {rect:?}"
            );
            assert!(
                rect_inside(*rect, *clip, 0.75),
                "{window}: note text is clipped: {text:?} at {rect:?} in {clip:?}"
            );
        }
        let flat = words.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains(note),
            "{window}: winter note was shortened: {flat:?}"
        );
    }
}

#[test]
fn period_navigator_keeps_the_full_date_range_whole_from_642_to_1320() {
    let ctx = egui::Context::default();
    crate::ui_theme::apply_theme(&ctx, "dark", false);
    let labels = [
        "Dec 28, 2026 – Jan 3, 2027",
        "Dec 28, 2025 – Jan 3, 2026",
        "December 2026",
        "2026",
    ];
    for window in [642.0_f32, 700.0, 770.0, 848.0, 1024.0, 1200.0, 1320.0] {
        let page = page_content_width(window);
        for label in labels {
            let width = with_test_ui(|ui| period_navigator_width(ui, label));
            assert!(
                width <= page + 0.5,
                "{window}: period navigator {width} wider than page {page} for {label:?}"
            );
            let (texts, rects) = render_shapes(&ctx, page, |ui| {
                let _ = period_navigator(ui, label);
            });
            let nav = rects
                .iter()
                .copied()
                .find(|rect| (rect.height() - CONTROL_H).abs() <= 0.75)
                .expect("period navigator background was not painted");
            assert!(
                nav.left() >= -0.5 && nav.right() <= page + 0.5,
                "{window}: navigator {nav:?} leaves page width {page} for {label:?}"
            );
            let (text, rect, clip) = texts
                .iter()
                .find(|(text, _, _)| text == label)
                .expect("full date range text is missing");
            assert!(
                rect_inside(*rect, nav, 0.75) && rect_inside(*rect, *clip, 0.75),
                "{window}: {text:?} is clipped at {rect:?} in {nav:?} / {clip:?}"
            );
        }
    }
}

#[test]
fn recap_stat_cards_fit_inside_the_home_page() {
    for width in [
        640.0 - SIDEBAR_W - PAGE_PAD * 2.0,
        1280.0 - SIDEBAR_W - PAGE_PAD * 2.0,
        1320.0 - SIDEBAR_W - PAGE_PAD * 2.0,
        1920.0 - SIDEBAR_W - PAGE_PAD * 2.0,
    ] {
        let cols = recap_stat_columns(width);
        let card_w = recap_stat_card_width(width);
        assert!(card_w >= 78.0);
        let used = card_w * cols as f32 + GAP_MD * (cols as f32 - 1.0);
        assert!(used <= width + 0.5, "stat row overflow: {used} > {width}");
    }
    assert_eq!(recap_stat_columns(368.0), 1);
    assert_eq!(recap_stat_columns(1008.0), 3);
    assert!(
        recap_stat_card_width(368.0) >= 150.0,
        "narrow stat cards stay wide enough for full labels"
    );
}

#[test]
fn rhythm_axis_rounds_to_readable_units() {
    assert_eq!(nice_axis_max(0), 60);
    assert_eq!(nice_axis_max(35), 35);
    assert_eq!(nice_axis_max(36), 40);
    assert_eq!(nice_axis_max(61), 120);
    assert_eq!(nice_axis_max(3661), 7200);
    assert!(nice_axis_max(35) >= 35);
    assert!(nice_axis_max(3661) >= 3661);
}

#[test]
fn posters_keep_three_by_four() {
    for width in [132.0, 160.0, 220.0] {
        let ratio = width / poster_height(width);
        assert!((ratio - 0.75).abs() < 0.02, "ratio {ratio}");
    }
}

#[test]
fn placeholder_initials_are_one_or_two_letters() {
    assert_eq!(initials("Elden Ring"), "ER");
    assert_eq!(initials("Cyberpunk 2077"), "C2");
    assert_eq!(initials(""), "?");
}

fn with_test_ui<R>(f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let ctx = egui::Context::default();
    crate::ui_theme::apply_theme(&ctx, "dark", false);
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            Vec2::new(800.0, 600.0),
        )),
        ..Default::default()
    };
    let mut f = Some(f);
    let mut out = None;
    let output = ctx.run_ui(input, |ui| {
        out = Some((f.take().expect("ui runs once"))(ui));
    });
    output.drop_without_applying_deltas();
    out.expect("ui ran")
}

#[test]
fn sidebar_search_pill_has_even_padding_even_gaps_and_a_roomy_keycap() {
    let text_w = 92.0_f32;
    let cap_text_w = 31.0_f32;
    for width in [208.0_f32, 180.0, 140.0, 100.0] {
        let rect = Rect::from_min_size(egui::pos2(20.0, 40.0), Vec2::new(width, CONTROL_H));
        let layout = sidebar_search_layout(rect, text_w, cap_text_w);
        let left_pad = layout.icon.left() - rect.left();
        let right_pad = rect.right() - layout.cap.right();
        assert!(
            (left_pad - right_pad).abs() < 0.01,
            "width {width}: left pad {left_pad}, right pad {right_pad}"
        );
        assert!(left_pad >= SIDEBAR_SEARCH_PAD_MIN - 0.01);
        assert!((layout.icon.width() - SIDEBAR_SEARCH_ICON).abs() < 0.01);
        assert!((layout.icon.center().y - rect.center().y).abs() < 0.01);
        assert!((layout.cap.center().y - rect.center().y).abs() < 0.01);
        assert!((layout.cap.height() - SIDEBAR_SEARCH_CAP_H).abs() < 0.01);
        let expected_cap_w = sidebar_search_cap_width(cap_text_w);
        assert!((layout.cap.width() - expected_cap_w).abs() < 0.01);
        assert!(
            layout.cap.width() >= cap_text_w + SIDEBAR_SEARCH_CAP_PAD_X * 2.0 - 0.01,
            "width {width}: keycap leaves no side padding for its text"
        );
        let icon_gap = layout.text_left - layout.icon.right();
        let text_end = layout.text_left + layout.text_room;
        let cap_gap = layout.cap.left() - text_end;
        assert!(
            (icon_gap - cap_gap).abs() <= 0.01,
            "width {width}: icon gap {icon_gap}, keycap gap {cap_gap}"
        );
        assert!(
            layout.text_room > 0.0,
            "width {width}: label loses all room"
        );
        assert!(layout.icon.left() >= rect.left() - 0.01);
        assert!(layout.text_left >= layout.icon.right() - 0.01);
        assert!(text_end <= layout.cap.left() + 0.01);
        assert!(layout.cap.right() <= rect.right() + 0.01);
    }

    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(208.0, CONTROL_H));
    let layout = sidebar_search_layout(rect, text_w, cap_text_w);
    assert!(
        (layout.text_room - text_w).abs() < 0.01,
        "the full label fits"
    );
    assert!(layout.text_left - layout.icon.right() <= SIDEBAR_SEARCH_GAP + 0.01);
    assert!(layout.cap.left() - (layout.text_left + layout.text_room) <= SIDEBAR_SEARCH_GAP + 0.01);
}

#[test]
fn sidebar_profile_switcher_label_names_current_profile() {
    assert_eq!(super::profile_switcher_label("Sam"), "Sam · Switch profile");
    assert_eq!(
        super::profile_switcher_label("  Parth  "),
        "Parth · Switch profile"
    );
}

#[test]
fn sidebar_search_pill_clears_snow_and_uses_computed_keycap_markup() {
    let source = include_str!("../ui.rs");
    let start = source
        .find("fn sidebar_rail(")
        .expect("sidebar rail function");
    let end = source[start..]
        .find("section(ui, \"Recap\")")
        .map(|offset| start + offset)
        .expect("sidebar search block");
    let block = &source[start..end];
    assert!(block.contains("crate::snow::keep_clear(ui, rect)"));
    assert!(block.contains("sidebar_search_layout(rect"));
    assert!(block.contains("crate::ui_theme::fit_label(ui, label"));
    assert!(block.contains("\"Ctrl F\""));
    assert!(block.contains("let cap = layout.cap;"));
    assert!(block.contains("Stroke::new(1.0_f32, with_alpha(line(), 230))"));
    assert!(block.contains("panel()"));
    assert!(block.contains("panel_soft()"));
    assert!(block.contains("muted_color()"));
    assert!(block.contains("faint_color()"));
    assert!(block.contains("line()"));
    assert!(
        !block.contains("Vec2::new(38.0, 18.0)"),
        "old tight keycap must be gone"
    );
    assert!(
        !block.contains("rect.right() - 10.0"),
        "old right cramped pad must be gone"
    );
    assert!(
        !block.contains("circle_filled"),
        "the pill itself must not draw a dot"
    );
}

#[test]
fn period_tabs_keep_a_three_px_inset_on_every_side() {
    let outer = Rect::from_min_size(
        egui::pos2(10.0, 20.0),
        Vec2::new(period_selector_width(), CONTROL_H),
    );
    let tabs = period_button_rects(outer);
    for tab in tabs {
        assert!((tab.top() - outer.top() - 3.0).abs() < 0.01);
        assert!((outer.bottom() - tab.bottom() - 3.0).abs() < 0.01);
        assert!((tab.height() - 28.0).abs() < 0.01);
    }
    assert!((tabs[0].left() - outer.left() - 3.0).abs() < 0.01);
    assert!((outer.right() - tabs[2].right() - 3.0).abs() < 0.01);
    assert!((tabs[1].left() - tabs[0].right() - 2.0).abs() < 0.01);
    assert!((tabs[2].left() - tabs[1].right() - 2.0).abs() < 0.01);
}

#[test]
fn text_and_search_fields_keep_their_height_and_center_text() {
    for kind in ["text", "search"] {
        let (outer_h, inner_h, outer_center, inner_center) = with_test_ui(|ui| {
            let mut value = String::new();
            let output = egui::Frame::NONE.show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                if kind == "text" {
                    crate::ui_theme::text_field(
                        ui,
                        "test-text",
                        &mut value,
                        "Game name",
                        240.0,
                        CONTROL_H,
                    )
                } else {
                    crate::ui_theme::search_field(
                        ui,
                        "test-search",
                        &mut value,
                        "Search sessions or stores…",
                        240.0,
                        CONTROL_H,
                    )
                }
            });
            let outer = output.response.rect;
            let inner = output.inner.rect;
            (
                outer.height(),
                inner.height(),
                outer.center().y,
                inner.center().y,
            )
        });
        assert!(
            (outer_h - CONTROL_H).abs() <= 0.5,
            "{kind} field height {outer_h}"
        );
        assert!(
            (inner_h - (CONTROL_H - 16.0)).abs() <= 0.5,
            "{kind} inner height {inner_h}"
        );
        assert!(
            (outer_center - inner_center).abs() <= 0.5,
            "{kind} text sits high"
        );
    }
}

#[test]
fn session_action_pills_fit_the_actions_column() {
    let (needed, reserved) = with_test_ui(|ui| (actions_width(ui), table_actions_width(ui)));
    assert!(
        needed <= reserved - GAP_XS + 0.01,
        "actions need {needed}, column reserves {reserved}"
    );
    assert!(reserved >= COL_ACTIONS);
}

fn filter_session(
    id: &str,
    game: &str,
    store: &str,
    start: chrono::DateTime<chrono::Utc>,
    minutes: i64,
) -> Session {
    let end = start + chrono::Duration::minutes(minutes);
    let mut extra = serde_json::Map::new();
    extra.insert("store".into(), serde_json::Value::String(store.into()));
    Session {
        id: id.into(),
        game: game.into(),
        start: format_iso(start),
        end: format_iso(end),
        duration: minutes * 60,
        deleted: false,
        extra,
    }
}

#[test]
fn session_filters_combine_search_game_and_period() {
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 18).expect("date");
    let (week_start, week_end) = period_bounds(PeriodKind::Weekly, today);
    assert!(week_start <= today && today <= week_end);
    let noon = local_midnight(today).expect("midnight") + chrono::Duration::hours(12);
    let earlier_this_month = local_midnight(today - chrono::Duration::days(16)).expect("midnight")
        + chrono::Duration::hours(12);
    let last_month = local_midnight(today - chrono::Duration::days(18)).expect("midnight")
        + chrono::Duration::hours(12);
    let sessions = [
        filter_session("today", "Hades II", "Steam", noon, 30),
        filter_session("dec2", "Hades II", "Steam", earlier_this_month, 45),
        filter_session(
            "knight",
            "Hollow Knight",
            "Steam",
            noon + chrono::Duration::hours(6),
            60,
        ),
        filter_session("nov", "Hades II", "GOG", last_month, 90),
    ];
    let week = |needle: &str, game: Option<&str>| {
        sessions
            .iter()
            .filter(|s| session_matches_filter(s, needle, game, SessionPeriod::Week, today))
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(week("hades", Some("Hades II")), vec!["today"]);
    assert_eq!(week("", Some("Hades II")), vec!["today"]);
    assert_eq!(week("", Some("Hollow Knight")), vec!["knight"]);
    assert!(week("hades", Some("Nope")).is_empty());
    assert_eq!(week("steam", None), vec!["today", "knight"]);
    assert_eq!(week("", None), vec!["today", "knight"]);
    assert_eq!(week("gog", None), Vec::<&str>::new());

    let month = sessions
        .iter()
        .filter(|s| session_matches_filter(s, "hades", None, SessionPeriod::Month, today))
        .map(|s| s.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(month, vec!["today", "dec2"]);
    let all = sessions
        .iter()
        .filter(|s| session_matches_filter(s, "gog", None, SessionPeriod::All, today))
        .map(|s| s.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(all, vec!["nov"]);

    let mut broken = filter_session("bad", "Hades II", "Steam", noon, 30);
    broken.start = "not a date".into();
    assert!(!session_matches_filter(
        &broken,
        "",
        None,
        SessionPeriod::Week,
        today
    ));
    assert!(session_matches_filter(
        &broken,
        "",
        None,
        SessionPeriod::All,
        today
    ));
}

#[test]
fn session_game_list_is_unique_and_sorted() {
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 18).expect("date");
    let noon = local_midnight(today).expect("midnight");
    let sessions = vec![
        filter_session("a", "Hades II", "Steam", noon, 30),
        filter_session("b", "hades ii", "Steam", noon, 30),
        filter_session("c", "Celeste", "Steam", noon, 30),
        filter_session("d", "  ", "Steam", noon, 30),
    ];
    assert_eq!(
        session_games(&sessions),
        vec!["Celeste".to_string(), "Hades II".to_string()]
    );
}

#[test]
fn session_filters_fit_the_card_at_640() {
    for available in [288.0_f32, 320.0, 352.0, 1008.0] {
        let (game_w, period_w) = session_filter_widths(available);
        assert!(game_w >= 96.0, "game box too narrow: {game_w}");
        assert!(period_w >= 112.0, "period box too narrow: {period_w}");
        assert!(
            game_w + period_w + GAP_SM <= available + 0.01,
            "filters overflow: {game_w} + {period_w} + gap > {available}"
        );
    }
}

#[test]
fn compact_session_row_keeps_text_and_actions_apart_at_640() {
    let actions_col = with_test_ui(|ui| table_actions_width(ui));
    for card_width in [288.0_f32, 320.0, 352.0, 500.0] {
        let row = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(card_width, COMPACT_ROW_H));
        let metrics = compact_row_metrics(row, actions_col);
        assert!(
            metrics.text_width >= 70.0,
            "text column too narrow at {card_width}: {}",
            metrics.text_width
        );
        if card_width >= 320.0 {
            assert!(
                metrics.text_width >= 100.0,
                "text column too narrow at {card_width}: {}",
                metrics.text_width
            );
        }
        assert!(metrics.poster.right() < metrics.text_left);
        assert!(
            metrics.text_left + metrics.text_width + GAP_SM <= metrics.actions.left() + 0.01,
            "text can overlap actions at {card_width}"
        );
        assert!(metrics.actions.right() <= row.right() + 0.01);
        assert!(metrics.actions.left() >= row.left());
    }
}

#[test]
fn session_rows_and_actions_name_the_game_and_date_for_screen_readers() {
    let session = filter_session(
        "aria-row",
        "Hades II",
        "Steam",
        parse_iso("2026-12-18T10:00:00Z").expect("time"),
        31,
    );
    let row = session_row_accessible(&session);
    assert!(row.contains("Hades II"), "{row}");
    assert!(row.contains("Steam"), "{row}");
    assert!(row.contains("2026"), "{row}");
    assert!(
        row.contains(&fmt_duration(session.duration, false)),
        "{row}"
    );
    let (edit, delete) = session_action_labels(&session);
    assert!(edit.starts_with("Edit Hades II on "), "{edit}");
    assert!(delete.starts_with("Delete Hades II on "), "{delete}");
    assert!(edit.contains("2026"), "{edit}");
    assert!(delete.contains("2026"), "{delete}");
}

#[test]
fn storage_label_reports_local_and_dashboard_when_optional_sync_is_off() {
    assert_eq!(storage_status_label("Local only"), "LOCAL + DASHBOARD");
    assert_eq!(storage_status_label("Synced 17:30"), "SYNC SYNCED 17:30");
    assert_eq!(storage_status_label_with("Local only", true), "LOCAL ONLY");
    assert_eq!(
        storage_status_label_with("Synced 17:30", false),
        "SYNC SYNCED 17:30"
    );
}

#[test]
fn sidebar_footer_fits_at_640x600() {
    for (version, expect_stacked) in [("2.12.0-build.192", true), ("2.12.0", false)] {
        let ctx = egui::Context::default();
        crate::ui_theme::apply_theme(&ctx, "dark", false);
        let screen = Vec2::new(640.0, 600.0);
        let mut texts = Vec::new();
        let mut footer_rect = Rect::NOTHING;
        let mut footer_h = 0.0;
        for frame in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::pos2(0.0, 0.0), screen)),
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                sidebar_panel(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let stacked = sidebar_data_row_stacked(ui, version);
                    assert_eq!(stacked, expect_stacked, "row fit for {version}");
                    footer_h = sidebar_footer_height(ui, version);
                    let mut open_data = false;
                    let mut toggle_theme = false;
                    let mut open_web = false;
                    footer_rect = sidebar_footer(
                        ui,
                        true,
                        false,
                        version,
                        &mut open_data,
                        &mut toggle_theme,
                        &mut open_web,
                    );
                });
            });
            if frame == 1 {
                let mut rects = Vec::new();
                texts.clear();
                for clipped in &output.shapes {
                    collect_rendered_shapes(
                        &clipped.shape,
                        clipped.clip_rect,
                        &mut rects,
                        &mut texts,
                    );
                }
            }
            output.drop_without_applying_deltas();
        }
        let sidebar = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(SIDEBAR_W, screen.y));
        let version_text = format!("V{version}");
        for label in [
            "Account key",
            "Linked to web dashboard",
            "Open data folder",
            version_text.as_str(),
            "Switch to light theme",
            "Open Web Dashboard",
        ] {
            let (_, rect, clip) = texts
                .iter()
                .find(|(text, _, _)| text == label)
                .unwrap_or_else(|| panic!("{label} label not drawn at 640"));
            assert!(
                rect_inside(*rect, sidebar, 0.5),
                "{label} leaves the sidebar at 640: {rect:?}"
            );
            assert!(
                rect_inside(*rect, *clip, 0.5),
                "{label} is clipped at 640: clip {clip:?}"
            );
        }
        let open = texts
            .iter()
            .find(|(text, _, _)| text == "Open data folder")
            .expect("Open data folder label drawn");
        let shown = texts
            .iter()
            .find(|(text, _, _)| text == &version_text)
            .expect("full version label drawn");
        let (_, open_rect, _) = open;
        let (_, version_rect, _) = shown;
        assert!(
            !rects_overlap(*open_rect, *version_rect),
            "Open data folder label overlaps {version_text} at 640"
        );
        let same_row = (open_rect.center().y - version_rect.center().y).abs() < 2.0;
        assert_eq!(
            same_row, !expect_stacked,
            "unexpected row layout for {version_text} at 640"
        );
        assert!(
            footer_rect.height() <= footer_h + 0.5,
            "footer needs {} px but only {footer_h} px is reserved",
            footer_rect.height()
        );
        assert!(
            rect_inside(footer_rect, sidebar, 0.5),
            "footer leaves the sidebar at 640: {footer_rect:?}"
        );
    }
}

#[test]
fn bottom_status_panel_is_not_drawn() {
    let ctx = egui::Context::default();
    crate::ui_theme::apply_theme(&ctx, "dark", false);
    let screen = Vec2::new(900.0, 600.0);
    let mut content_bottom = 0.0;
    let mut texts = Vec::new();
    for frame in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::pos2(0.0, 0.0), screen)),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            sidebar_panel(ui, |_| {});
            main_panel(ui, |ui| {
                content_bottom = ui.available_rect_before_wrap().bottom();
                ui.label("CONTENT_MARKER");
            });
        });
        if frame == 1 {
            let mut rects = Vec::new();
            for clipped in &output.shapes {
                collect_rendered_shapes(&clipped.shape, clipped.clip_rect, &mut rects, &mut texts);
            }
        }
        output.drop_without_applying_deltas();
    }
    // The only gap under the main content is the reserved Suggest pill band.
    let bottom_gap = screen.y - content_bottom;
    assert!(
        (bottom_gap - main_bottom_inset()).abs() <= 0.5,
        "main content stops {bottom_gap} px above the window bottom, expected only the {} px Suggest band",
        main_bottom_inset()
    );
    assert!(
        texts.iter().any(|(text, _, _)| text == "CONTENT_MARKER"),
        "main content was not drawn"
    );
    for (text, _, _) in &texts {
        assert!(!text.contains("TRACKED"), "status bar text drawn: {text}");
        assert!(
            !text.contains("Theme set to"),
            "status message drawn: {text}"
        );
        assert!(text != "Dismiss", "status bar Dismiss button drawn");
    }
}

#[test]
fn compact_date_fits_without_truncation_at_640() {
    let card_width = page_content_width(640.0) - 32.0;
    let (actions_col, date_w, duration_w) = with_test_ui(|ui| {
        let date_font = mono(10.0);
        let date_w = ui
            .painter()
            .layout_no_wrap("Dec 06 · 23:59".into(), date_font, muted_color())
            .size()
            .x;
        let duration_font = mono_semibold(10.0);
        let duration_w = ["0s", "12m 34s", "12h 34m", "123h 45m"]
            .iter()
            .map(|text| {
                ui.painter()
                    .layout_no_wrap((*text).into(), duration_font.clone(), text_color())
                    .size()
                    .x
            })
            .fold(0.0_f32, f32::max);
        (table_actions_width(ui), date_w, duration_w)
    });
    let row = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(card_width, COMPACT_ROW_H));
    let metrics = compact_row_metrics(row, actions_col);
    // The full date fits in the text column at 640 without an ellipsis. When
    // the duration does not fit beside it, it moves up beside the name.
    assert!(
        date_w <= metrics.text_width + 0.01,
        "compact date {date_w} does not fit the text column ({}) at 640",
        metrics.text_width
    );
    let _ = duration_w;
    // Even on the smallest card the date alone still fits in full.
    let small = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(288.0, COMPACT_ROW_H));
    let small_metrics = compact_row_metrics(small, actions_col);
    assert!(
        date_w <= small_metrics.text_width + 0.01,
        "compact date {date_w} does not fit the 288 px card ({})",
        small_metrics.text_width
    );
}

#[test]
fn library_row_poster_and_badge_fit_the_card_at_640() {
    let narrow = page_content_width(640.0) - 32.0;
    for (width, wide) in [(narrow, false), (900.0, true)] {
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(width, LIB_ROW_H));
        let metrics = library_row_metrics(rect, wide);
        assert!(metrics.poster.width() > 0.0 && metrics.poster.height() > 0.0);
        assert!(metrics.poster.right() < metrics.text_left);
        assert!(
            metrics.name_max >= 60.0,
            "name column too narrow: {}",
            metrics.name_max
        );
        assert!(
            metrics.badge.right() <= rect.right() - 56.0 - GAP_MD + 0.01,
            "badge {:.1} passes switch at {:.1}",
            metrics.badge.right(),
            rect.right() - 56.0
        );
        assert!(metrics.badge.right() <= metrics.switch.left() + 0.01);
    }
}

#[test]
fn header_controls_fit_the_page_at_640() {
    let page = page_content_width(640.0);
    let (add_w, rescan_w, refresh_w) = with_test_ui(|ui| {
        (
            pill_button_width(ui, Some("add-01"), "Add game"),
            pill_button_width(ui, Some("refresh-01"), "Rescan"),
            pill_button_width(ui, Some("refresh-01"), "Refresh"),
        )
    });
    // Sessions header: Add game and the search field on one row.
    let sessions_search = 240.0_f32.min((page - add_w - GAP_SM).max(120.0));
    assert!(
        add_w + GAP_SM + sessions_search <= page + 0.01,
        "sessions header needs {} of {page}",
        add_w + GAP_SM + sessions_search
    );
    // Library header: Rescan, search and Add game on one row.
    let library_search = 260.0_f32.min((page - rescan_w - add_w - GAP_SM * 2.0).max(100.0));
    assert!(
        rescan_w + library_search + add_w + GAP_SM * 2.0 <= page + 0.01,
        "library header overflows {page}"
    );
    // Home second row: Refresh and the three period tabs.
    assert!(
        refresh_w + GAP_SM + period_selector_width() <= page + 0.5,
        "home controls need {} of {page}",
        refresh_w + GAP_SM + period_selector_width()
    );
    assert!(208.0 <= page, "period navigator fits on its own row");
}

#[test]
fn leaderboard_username_field_fits_the_card_at_640() {
    let button_w = with_test_ui(|ui| pill_button_width(ui, None, "Save"));
    let card_inner = page_content_width(640.0) - 32.0;
    let field = leaderboard_field_width(card_inner, button_w);
    assert!(field >= 120.0, "leaderboard field too narrow: {field}");
    assert!(
        field + button_w + GAP_SM <= card_inner + 0.5,
        "leaderboard row overflows the card at 640: {} > {card_inner}",
        field + button_w + GAP_SM
    );
    assert!(leaderboard_field_width(100.0, 80.0) >= 120.0);
}

#[test]
fn library_narrow_actions_fit_the_card_at_640() {
    let needed = with_test_ui(|ui| {
        action_width(ui, "DELETE FROM LIBRARY") + GAP_SM + action_width(ui, "THIS IS NOT A GAME")
    });
    let card_inner = page_content_width(640.0) - 32.0;
    assert!(
        needed <= card_inner + 0.01,
        "library actions need {needed}, row has {card_inner}"
    );
}

#[test]
fn library_row_controls_share_height_and_centre_line_at_wide_and_narrow_widths() {
    let game = crate::scan::ScannedGame {
        name: "Hades II".into(),
        store: "Steam".into(),
        source: "Steam",
        install_dir: r"C:\Games\Hades II".into(),
        exe_path: r"C:\Games\Hades II\hades2.exe".into(),
        appid: None,
        kind: crate::scan::ScanKind::Steam,
        running: false,
    };
    let entry = LibraryEntry {
        game: &game,
        suggestion: None,
    };
    let ctx = egui::Context::default();
    crate::ui_theme::apply_theme(&ctx, "dark", false);
    for (card_width, wide) in [(900.0_f32, true), (520.0_f32, false)] {
        let (texts, rects) = render_shapes(&ctx, card_width, |ui| {
            let mut tracked = true;
            let _ = library_row(
                ui,
                &entry,
                false,
                &mut tracked,
                None,
                None,
                LibraryRowOptions::default(),
            );
        });
        let mut controls: Vec<Rect> = Vec::new();
        for rect in rects {
            if (rect.height() - ACTION_H).abs() <= 0.75 && rect.width() >= 24.0 {
                let duplicate = controls.iter().any(|seen: &Rect| {
                    (seen.min.x - rect.min.x).abs() <= 0.5
                        && (seen.min.y - rect.min.y).abs() <= 0.5
                        && (seen.width() - rect.width()).abs() <= 0.5
                        && (seen.height() - rect.height()).abs() <= 0.5
                });
                if !duplicate {
                    controls.push(rect);
                }
            }
        }
        let find_labeled = |label: &str| -> Rect {
            let label_rect = texts
                .iter()
                .find(|(text, _, _)| text == label)
                .unwrap_or_else(|| panic!("{label} label missing at {card_width}"))
                .1;
            controls
                .iter()
                .copied()
                .find(|rect| rect_inside(label_rect, *rect, 0.75))
                .unwrap_or_else(|| {
                    panic!("{label} has no {ACTION_H}px control at {card_width}: {controls:?}")
                })
        };
        let hide = find_labeled("Hide");
        let not_a_game = find_labeled("THIS IS NOT A GAME");
        let delete = find_labeled("DELETE FROM LIBRARY");
        let labeled = [hide, not_a_game, delete];
        let mut unlabeled: Vec<Rect> = controls
            .iter()
            .copied()
            .filter(|rect| {
                !labeled.iter().any(|known| {
                    (known.min.x - rect.min.x).abs() <= 0.5
                        && (known.min.y - rect.min.y).abs() <= 0.5
                        && (known.width() - rect.width()).abs() <= 0.5
                })
            })
            .collect();
        unlabeled.sort_by(|a, b| a.center().x.total_cmp(&b.center().x));
        assert_eq!(
            unlabeled.len(),
            2,
            "expected pencil and switch at {card_width}: {unlabeled:?}"
        );
        let pencil = unlabeled[0];
        let toggle = unlabeled[1];
        let all = [hide, pencil, not_a_game, delete, toggle];
        for (index, rect) in all.iter().enumerate() {
            assert!(
                (rect.height() - ACTION_H).abs() <= 0.75,
                "control {index} height {} differs from {ACTION_H} at {card_width}",
                rect.height()
            );
            assert!(
                (rect.center().y - all[0].center().y).abs() <= 0.75,
                "control {index} centre {} differs from {} at {card_width}",
                rect.center().y,
                all[0].center().y
            );
        }
        let expected_center = if wide {
            LIB_ROW_H * 0.5
        } else {
            LIB_ROW_H + (LIB_ROW_EXTRA_H - ACTION_H) * 0.5 + ACTION_H * 0.5
        };
        assert!(
            (all[0].center().y - expected_center).abs() <= 0.75,
            "controls at {card_width} are centred at {}, expected {expected_center}",
            all[0].center().y
        );
        assert!(
            hide.left() >= 0.0 && toggle.right() <= card_width + 0.75,
            "controls leave the row at {card_width}: {all:?}"
        );
    }
}

fn count_circles_and_text(shape: &egui::Shape, circles: &mut usize, texts: &mut usize) {
    match shape {
        egui::Shape::Circle(_) => *circles += 1,
        egui::Shape::Text(_) => *texts += 1,
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                count_circles_and_text(shape, circles, texts);
            }
        }
        _ => {}
    }
}

#[test]
fn sidebar_shows_settings_and_the_whole_week_card_at_800_and_900() {
    let today = local_date(utcnow());
    let week_buckets: Vec<Bucket> = WEEKDAYS
        .iter()
        .enumerate()
        .map(|(index, label)| Bucket {
            day: today - chrono::Duration::days(6 - index as i64),
            label: (*label).to_string(),
            seconds: match index {
                1 => 3600,
                3 => 7200,
                _ => 0,
            },
        })
        .collect();
    let version = "2.21.0-build.260";
    for (width, height) in [(1264.0_f32, 761.0_f32), (1584.0, 861.0)] {
        let ctx = egui::Context::default();
        crate::ui_theme::add_fonts(&ctx);
        crate::ui_theme::apply_theme(&ctx, "dark", false);
        let screen = Vec2::new(width, height);
        let sidebar = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(SIDEBAR_W, screen.y));
        let mut texts = Vec::new();
        let mut clipped_rects = Vec::new();
        let mut footer_rect = Rect::NOTHING;
        for frame in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::pos2(0.0, 0.0), screen)),
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                sidebar_panel(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let available = ui.available_height();
                    let footer_h = sidebar_footer_height(ui, version);
                    let scroll_h = (available - footer_h).max(120.0);
                    let compact = sidebar_compact(available);
                    let rail = SidebarRail {
                        compact,
                        screen: Screen::Library,
                        profile_name: "Player 1",
                        session_count: "29",
                        library_count: "3",
                        tracked_apps: "4",
                        week_sessions: 13,
                        week_seconds: 3 * 3600 + 35 * 60 + 36,
                        week_label: "Dec 21 – 27, 2026",
                        week_buckets: &week_buckets,
                        goal: None,
                    };
                    let mut icon = None;
                    egui::ScrollArea::vertical()
                        .id_salt("sidebar-scroll")
                        .max_height(scroll_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            sidebar_rail(ui, &rail, &mut icon);
                        });
                    let mut open_data = false;
                    let mut toggle_theme = false;
                    let mut open_web = false;
                    footer_rect = sidebar_footer(
                        ui,
                        true,
                        false,
                        version,
                        &mut open_data,
                        &mut toggle_theme,
                        &mut open_web,
                    );
                });
            });
            if frame == 1 {
                let mut rects = Vec::new();
                clipped_rects.clear();
                texts.clear();
                for clipped in &output.shapes {
                    collect_rendered_shapes(
                        &clipped.shape,
                        clipped.clip_rect,
                        &mut rects,
                        &mut texts,
                    );
                    collect_rects_with_clip(&clipped.shape, clipped.clip_rect, &mut clipped_rects);
                }
            }
            output.drop_without_applying_deltas();
        }
        let label = |text: &str| {
            texts
                .iter()
                .find(|(shown, _, _)| shown == text)
                .unwrap_or_else(|| {
                    panic!("{text:?} is not drawn in the sidebar at {width}x{height}")
                })
        };
        for text in [
            "Recap",
            "Library",
            "Plan",
            "Settings",
            "THIS WEEK",
            "3h 35m 36s",
            "Dec 21 – 27, 2026",
        ] {
            let (_, rect, clip) = label(text);
            assert!(
                rect_inside(*rect, sidebar, 0.5),
                "{text} leaves the sidebar at {width}x{height}: {rect:?}"
            );
            assert!(
                rect_inside(*rect, *clip, 0.5),
                "{text} is clipped at {width}x{height}: rect {rect:?} clip {clip:?}"
            );
            assert!(
                rect.bottom() <= footer_rect.top() + 0.5,
                "{text} runs under the footer at {width}x{height}: {rect:?} footer {footer_rect:?}"
            );
        }
        // The This week card frame itself must sit whole above the footer.
        let card_w = SIDEBAR_W - 32.0;
        let card = clipped_rects
            .iter()
            .find(|(rect, _)| {
                (rect.width() - card_w).abs() < 2.0 && rect.height() > 70.0 && rect.height() < 220.0
            })
            .unwrap_or_else(|| panic!("This week card frame not drawn at {width}x{height}"));
        assert!(
            rect_inside(card.0, card.1, 0.5),
            "This week card is clipped at {width}x{height}: rect {:?} clip {:?}",
            card.0,
            card.1
        );
        assert!(
            rect_inside(card.0, sidebar, 0.5) && card.0.bottom() <= footer_rect.top() + 0.5,
            "This week card leaves the sidebar or runs under the footer at {width}x{height}: {:?} footer {footer_rect:?}",
            card.0
        );
        // The mini bars stay only when the whole card still fits: 900 tall
        // keeps them, 800 tall drops them instead of clipping the card.
        let day_letters = texts
            .iter()
            .filter(|(shown, rect, _)| {
                matches!(shown.as_str(), "M" | "T" | "W" | "F" | "S")
                    && rect.left() < SIDEBAR_W
                    && rect.top() > card.0.top()
            })
            .count();
        if height > 800.0 {
            assert!(
                day_letters >= 4,
                "the mini bars draw at {width}x{height}, found {day_letters} day letters"
            );
        } else {
            assert_eq!(
                day_letters, 0,
                "the mini bars are dropped at {width}x{height} so the card stays whole"
            );
        }
    }
}

#[test]
fn library_drag_grip_paints_dots_instead_of_a_missing_glyph() {
    assert!(
        !include_str!("library.rs").contains('\u{22ee}'),
        "Library must not use the vertical ellipsis glyph the bundled fonts lack"
    );
    for kind in ["dark", "light"] {
        let ctx = egui::Context::default();
        crate::ui_theme::apply_theme(&ctx, kind, false);
        let screen = Vec2::new(800.0, 600.0);
        let mut circles = 0;
        let mut texts = 0;
        for frame in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::pos2(0.0, 0.0), screen)),
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                let handle = drag_grip(ui);
                assert!(!handle.drag_started());
            });
            if frame == 1 {
                circles = 0;
                texts = 0;
                for clipped in &output.shapes {
                    count_circles_and_text(&clipped.shape, &mut circles, &mut texts);
                }
            }
            output.drop_without_applying_deltas();
        }
        assert_eq!(texts, 0, "the drag grip lays out no font glyph ({kind})");
        assert_eq!(circles, 6, "the drag grip paints six dots ({kind})");
    }
}

fn collect_rendered_shapes(
    shape: &egui::Shape,
    clip: Rect,
    rects: &mut Vec<Rect>,
    texts: &mut Vec<(String, Rect, Rect)>,
) {
    match shape {
        egui::Shape::Text(text) => {
            let rect = text.galley.rect.translate(text.pos.to_vec2());
            rects.push(rect);
            texts.push((text.galley.text().to_string(), rect, clip));
        }
        egui::Shape::Rect(rect) => rects.push(rect.rect),
        egui::Shape::LineSegment { points, .. } => {
            rects.push(Rect::from_two_pos(points[0], points[1]));
        }
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_rendered_shapes(shape, clip, rects, texts);
            }
        }
        _ => {}
    }
}

fn render_shapes(
    ctx: &egui::Context,
    card_width: f32,
    mut add: impl FnMut(&mut Ui),
) -> (Vec<(String, Rect, Rect)>, Vec<Rect>) {
    let screen = Vec2::new(card_width.max(800.0), 400.0);
    let mut rendered = (Vec::new(), Vec::new());
    for frame in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::pos2(0.0, 0.0), screen)),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(card_width, 300.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(card_width);
                    ui.set_max_width(card_width);
                    add(ui);
                },
            );
        });
        if frame == 1 {
            let mut rects = Vec::new();
            let mut texts = Vec::new();
            for clipped in &output.shapes {
                collect_rendered_shapes(&clipped.shape, clipped.clip_rect, &mut rects, &mut texts);
            }
            rendered = (texts, rects);
        }
        output.drop_without_applying_deltas();
    }
    rendered
}

fn rect_inside(inner: Rect, outer: Rect, tolerance: f32) -> bool {
    inner.left() >= outer.left() - tolerance
        && inner.right() <= outer.right() + tolerance
        && inner.top() >= outer.top() - tolerance
        && inner.bottom() <= outer.bottom() + tolerance
}

fn rects_overlap(a: Rect, b: Rect) -> bool {
    a.left() < b.right() && b.left() < a.right() && a.top() < b.bottom() && b.top() < a.bottom()
}

fn collect_rects_with_clip(shape: &egui::Shape, clip: Rect, out: &mut Vec<(Rect, Rect)>) {
    match shape {
        egui::Shape::Rect(rect) => out.push((rect.rect, clip)),
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_rects_with_clip(shape, clip, out);
            }
        }
        _ => {}
    }
}

#[test]
fn compact_row_store_badge_is_not_clipped_by_its_container() {
    use chrono::TimeZone;
    let start = chrono::Utc
        .with_ymd_and_hms(2026, 12, 18, 10, 0, 0)
        .unwrap();
    let session = filter_session("row-badge", "Hollow Knight", "Steam", start, 44);
    let card_width = page_content_width(640.0) - 32.0;
    let root = std::path::Path::new(".");
    let mut covers = CoverCache::default();
    for ppp in [1.0_f32, 1.25, 1.5, 2.0] {
        let ctx = egui::Context::default();
        crate::ui_theme::apply_theme(&ctx, "dark", false);
        ctx.set_pixels_per_point(ppp);
        let screen = Vec2::new(card_width.max(800.0), 400.0);
        let mut badges = Vec::new();
        for frame in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::pos2(0.0, 0.0), screen)),
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(card_width, 300.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(card_width);
                        ui.set_max_width(card_width);
                        let _ = session_row(ui, &session, &mut covers, root);
                    },
                );
            });
            if frame == 1 {
                let mut rects = Vec::new();
                for clipped in &output.shapes {
                    collect_rects_with_clip(&clipped.shape, clipped.clip_rect, &mut rects);
                }
                badges = rects
                    .into_iter()
                    .filter(|(rect, _)| {
                        (rect.height() - crate::ui_theme::BADGE_HEIGHT).abs() <= 0.75
                            && rect.width() >= 40.0
                    })
                    .collect();
            }
            output.drop_without_applying_deltas();
        }
        assert!(
            !badges.is_empty(),
            "store badge was not painted at {card_width} / {ppp}x"
        );
        for (badge, clip) in badges {
            assert!(
                rect_inside(badge, clip, 0.75),
                "store badge is clipped at {ppp}x: badge {badge:?} clip {clip:?}"
            );
            assert!(
                badge.bottom() <= COMPACT_ROW_H + 0.75,
                "store badge leaves the compact row at {ppp}x: {badge:?}"
            );
        }
    }
}

#[test]
fn rendered_sessions_header_and_rows_never_overlap_pills_at_any_width() {
    use chrono::TimeZone;
    let start = chrono::Utc
        .with_ymd_and_hms(2026, 12, 18, 10, 0, 0)
        .unwrap();
    let sessions = [
        filter_session("row-1", "Hollow Knight: Silksong", "Steam", start, 44),
        filter_session(
            "row-2",
            "Cyberpunk 2077",
            "Epic Games Store",
            start,
            3 * 60 + 44,
        ),
        filter_session(
            "row-3",
            "The Legend of Heroes: Trails in the Sky the 3rd",
            "GOG",
            start,
            123 * 60 + 44,
        ),
    ];
    let actions_col = with_test_ui(|ui| table_actions_width(ui));
    let breakpoint = table_breakpoint(actions_col);
    let mut card_widths: Vec<f32> = [
        640.0_f32, 700.0, 800.0, 900.0, 1000.0, 1013.0, 1014.0, 1100.0, 1200.0, 1280.0, 1366.0,
        1440.0,
    ]
    .iter()
    .map(|window| page_content_width(*window) - 32.0)
    .collect();
    card_widths.extend([288.0, breakpoint - 0.5, breakpoint, breakpoint + 0.5]);

    for ppp in [1.0_f32, 1.25, 1.5, 2.0] {
        let ctx = egui::Context::default();
        crate::ui_theme::apply_theme(&ctx, "dark", false);
        ctx.set_pixels_per_point(ppp);
        let root = std::path::Path::new(".");
        let mut covers = CoverCache::default();
        for &card_width in &card_widths {
            let (labels, _) = render_shapes(&ctx, card_width, table_header);
            let row_left = 0.0;
            let row_right = card_width;
            for (text, rect, clip) in &labels {
                assert!(
                    rect.left() >= row_left - 0.75 && rect.right() <= row_right + 0.75,
                    "header {text:?} leaves the card at {card_width} / {ppp}x: {rect:?}"
                );
                assert!(
                    rect_inside(*rect, *clip, 0.75),
                    "header {text:?} is clipped at {card_width} / {ppp}x: {rect:?} clip {clip:?}"
                );
            }
            let expected = if card_width < breakpoint {
                vec!["GAME", "ACTIONS"]
            } else {
                vec!["GAME", "STORE", "STARTED", "RECORDED", "ACTIONS"]
            };
            for label in expected {
                let found = labels.iter().find(|(text, _, _)| text == label);
                assert!(
                    found.is_some(),
                    "header label {label} missing at {card_width} / {ppp}x"
                );
            }
            for (i, (a, a_rect, _)) in labels.iter().enumerate() {
                for (b, b_rect, _) in labels.iter().skip(i + 1) {
                    assert!(
                        !rects_overlap(*a_rect, *b_rect),
                        "header labels {a:?} and {b:?} overlap at {card_width} / {ppp}x"
                    );
                }
            }

            for session in &sessions {
                let (texts, rects) = render_shapes(&ctx, card_width, |ui| {
                    let _ = session_row(ui, session, &mut covers, root);
                });
                let row_bottom = rects
                    .iter()
                    .map(|rect| rect.bottom())
                    .fold(0.0_f32, f32::max);
                assert!(
                    (row_bottom - ROW_H).abs() <= 1.0 || (row_bottom - COMPACT_ROW_H).abs() <= 1.0,
                    "unexpected row height {row_bottom} at {card_width} / {ppp}x"
                );
                let pills: Vec<Rect> = rects
                    .iter()
                    .copied()
                    .filter(|rect| (rect.height() - 26.0).abs() <= 1.0 && rect.width() >= 40.0)
                    .collect();
                assert_eq!(
                    pills.len(),
                    2,
                    "expected EDIT and DELETE pills at {card_width} / {ppp}x, got {pills:?}"
                );
                let edit_pill = pills
                    .iter()
                    .copied()
                    .find(|pill| {
                        texts.iter().any(|(text, rect, _)| {
                            text == "EDIT" && rect_inside(*rect, *pill, 0.75)
                        })
                    })
                    .expect("EDIT label sits inside its pill");
                let delete_pill = pills
                    .iter()
                    .copied()
                    .find(|pill| {
                        texts.iter().any(|(text, rect, _)| {
                            text == "DELETE" && rect_inside(*rect, *pill, 0.75)
                        })
                    })
                    .expect("DELETE label sits inside its pill");
                for pill in [edit_pill, delete_pill] {
                    assert!(
                        pill.left() >= row_left - 0.75 && pill.right() <= row_right + 0.75,
                        "pill leaves the row at {card_width} / {ppp}x: {pill:?}"
                    );
                }
                assert!(
                    delete_pill.left() >= edit_pill.right() + GAP_SM - 0.75,
                    "pill gap too small at {card_width} / {ppp}x"
                );

                let duration = fmt_duration(session.duration, false);
                assert!(
                    texts.iter().any(|(text, _, _)| text == &duration),
                    "duration {duration} missing at {card_width} / {ppp}x"
                );
                let non_action: Vec<_> = texts
                    .iter()
                    .filter(|(text, _, _)| text != "EDIT" && text != "DELETE")
                    .collect();
                assert!(
                    non_action.len() >= 4,
                    "row cells missing at {card_width} / {ppp}x"
                );
                for (text, rect, clip) in non_action {
                    assert!(
                        rect.left() >= row_left - 0.75 && rect.right() <= row_right + 0.75,
                        "{text:?} leaves the row at {card_width} / {ppp}x: {rect:?}"
                    );
                    assert!(
                        rect.right() + GAP_SM <= edit_pill.left() + 0.75,
                        "{text:?} runs into the actions at {card_width} / {ppp}x: text ends {} pill starts {}",
                        rect.right(),
                        edit_pill.left()
                    );
                    assert!(
                        !rects_overlap(*rect, edit_pill) && !rects_overlap(*rect, delete_pill),
                        "{text:?} overlaps an action pill at {card_width} / {ppp}x"
                    );
                    assert!(
                        rect_inside(*rect, *clip, 0.75),
                        "{text:?} is clipped at {card_width} / {ppp}x: {rect:?} clip {clip:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn daily_goal_progress_reports_minutes_left_and_goal_met() {
    let (pct, note, met) = daily_goal_status(600, 30);
    assert!((pct - 0.333).abs() < 0.01, "pct was {pct}");
    assert_eq!(note, "20m left");
    assert!(!met);

    let (pct, note, met) = daily_goal_status(1800, 30);
    assert_eq!(pct, 1.0);
    assert_eq!(note, "Goal met");
    assert!(met);

    let (pct, _note, met) = daily_goal_status(5000, 30);
    assert_eq!(pct, 1.0);
    assert!(met);

    let (pct, note, met) = daily_goal_status(500, 0);
    assert_eq!(pct, 0.0);
    assert!(note.is_empty());
    assert!(!met);
}

#[test]
fn focused_game_uses_the_exact_game_filter_or_exact_search() {
    let games = vec!["Celeste".to_string(), "Hades II".to_string()];
    assert_eq!(focused_game(Some("hades ii"), "", &games), Some("Hades II"));
    assert_eq!(focused_game(None, "Hades II", &games), Some("Hades II"));
    assert_eq!(focused_game(None, "Hades", &games), None);
    assert_eq!(focused_game(None, "  ", &games), None);
}

#[test]
fn game_summary_totals_week_month_last_played_and_count() {
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 18).expect("date");
    let noon = local_midnight(today).expect("midnight") + chrono::Duration::hours(12);
    let earlier_this_month =
        local_midnight(chrono::NaiveDate::from_ymd_opt(2026, 12, 2).expect("date"))
            .expect("midnight")
            + chrono::Duration::hours(12);
    let last_month = local_midnight(chrono::NaiveDate::from_ymd_opt(2026, 11, 20).expect("date"))
        .expect("midnight")
        + chrono::Duration::hours(12);
    let mut deleted = filter_session("deleted", "Hades II", "Steam", noon, 10);
    deleted.deleted = true;
    let sessions = vec![
        filter_session("today", "Hades II", "Steam", noon, 30),
        filter_session("dec2", "Hades II", "Steam", earlier_this_month, 45),
        filter_session("nov", "Hades II", "Steam", last_month, 90),
        filter_session("other", "Celeste", "Steam", noon, 60),
        deleted,
    ];
    let summary = game_summary("Hades II", &sessions, today);
    assert_eq!(summary.game, "Hades II");
    assert_eq!(summary.total_seconds, (30 + 45 + 90) * 60);
    assert_eq!(summary.week_seconds, 30 * 60);
    assert_eq!(summary.month_seconds, (30 + 45) * 60);
    assert_eq!(summary.sessions, 3);
    assert!(summary
        .last_played
        .as_deref()
        .is_some_and(|text| text.contains("Dec 18")));
}

#[test]
fn session_sort_orders_newest_oldest_longest_and_game_a_to_z() {
    let at = |text: &str| parse_iso(text).expect("time");
    let sessions = [
        filter_session("old", "Hades II", "Steam", at("2026-12-01T10:00:00Z"), 60),
        filter_session("new", "Celeste", "Steam", at("2026-12-03T10:00:00Z"), 30),
        filter_session(
            "long",
            "A Short Hike",
            "Steam",
            at("2026-12-02T10:00:00Z"),
            300,
        ),
        filter_session("tie", "hades ii", "Steam", at("2026-12-02T11:00:00Z"), 45),
    ];
    let ids = |rows: &[&Session]| rows.iter().map(|s| s.id.clone()).collect::<Vec<_>>();
    let mut rows: Vec<&Session> = sessions.iter().collect();

    sort_sessions(&mut rows, SessionSort::Newest);
    assert_eq!(ids(&rows), ["new", "tie", "long", "old"]);
    sort_sessions(&mut rows, SessionSort::Oldest);
    assert_eq!(ids(&rows), ["old", "long", "tie", "new"]);
    sort_sessions(&mut rows, SessionSort::Longest);
    assert_eq!(ids(&rows), ["long", "old", "tie", "new"]);
    sort_sessions(&mut rows, SessionSort::GameAZ);
    assert_eq!(ids(&rows), ["long", "new", "old", "tie"]);

    assert_eq!(SessionSort::Newest.label(), "Newest first");
    assert_eq!(SessionSort::Oldest.label(), "Oldest first");
    assert_eq!(SessionSort::Longest.label(), "Longest");
    assert_eq!(SessionSort::GameAZ.label(), "Game A to Z");

    let mut filtered: Vec<&Session> = sessions
        .iter()
        .filter(|s| {
            session_matches_filter(
                s,
                "hades",
                None,
                SessionPeriod::All,
                local_date(at("2026-12-03T10:00:00Z")),
            )
        })
        .collect();
    sort_sessions(&mut filtered, SessionSort::Longest);
    assert_eq!(
        ids(&filtered),
        ["old", "tie"],
        "sort applies after filtering"
    );
}

#[test]
fn rename_game_options_count_exact_names_and_skip_deleted_rows() {
    let noon = parse_iso("2026-12-01T12:00:00Z").expect("time");
    let mut deleted = filter_session("del", "Hades II", "Steam", noon, 10);
    deleted.deleted = true;
    let sessions = [
        filter_session("a", "Hades II", "Steam", noon, 30),
        filter_session("b", "hades ii", "Steam", noon, 30),
        filter_session("c", "Hades II", "Steam", noon, 30),
        filter_session("d", "Celeste", "Steam", noon, 30),
        deleted,
    ];
    assert_eq!(
        rename_game_options(&sessions),
        vec![
            ("Celeste".to_string(), 1),
            ("Hades II".to_string(), 2),
            ("hades ii".to_string(), 1),
        ]
    );
}

#[test]
fn session_pages_reach_every_row_with_load_more() {
    assert_eq!(SESSION_PAGE_SIZE, 100);
    let total = 1_037;
    let mut limit = SESSION_PAGE_SIZE;
    let mut pages = 0;
    while limit < total {
        assert!(total.min(limit) < total, "more rows stay reachable");
        limit = next_session_limit(limit);
        pages += 1;
    }
    assert!(limit >= total);
    assert_eq!(pages, 10);
    assert_eq!(total.min(limit), total);
}

#[test]
fn live_counter_shows_todays_real_total_when_idle() {
    let now = crate::timeutil::local_to_utc(
        chrono::NaiveDate::from_ymd_opt(2026, 12, 27)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap(),
    )
    .expect("local noon");
    let (heading, detail, running) = live_counter_view(&[], 5400, now);
    assert_eq!(heading, "No game running");
    assert!(!running);
    assert_eq!(detail, "1h 30m today");
}

#[test]
fn live_counter_shows_session_elapsed_and_today_total() {
    let now = crate::timeutil::local_to_utc(
        chrono::NaiveDate::from_ymd_opt(2026, 12, 27)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap(),
    )
    .expect("local noon");
    let start = now - chrono::Duration::minutes(15);
    let live = vec![LiveSession {
        game: "Hades II".into(),
        start: crate::timeutil::format_iso(start),
        session_id: String::new(),
        exe: String::new(),
        exe_path: String::new(),
    }];
    let (heading, detail, running) = live_counter_view(&live, 3600, now);
    assert_eq!(heading, "Hades II");
    assert!(running);
    assert_eq!(detail, "15m 00s this session · 1h 15m today");
    assert_eq!(
        live_session_elapsed(&crate::timeutil::format_iso(start), now),
        900
    );
    assert_eq!(live_session_elapsed("bad", now), 0);
}

#[test]
fn live_counter_counts_multiple_live_sessions_together() {
    let now = crate::timeutil::local_to_utc(
        chrono::NaiveDate::from_ymd_opt(2026, 12, 27)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap(),
    )
    .expect("local noon");
    let session = |game: &str, minutes: i64| LiveSession {
        game: game.into(),
        start: crate::timeutil::format_iso(now - chrono::Duration::minutes(minutes)),
        session_id: String::new(),
        exe: String::new(),
        exe_path: String::new(),
    };
    let both = vec![session("Game A", 10), session("Game B", 5)];
    let (heading, detail, _) = live_counter_view(&both, 0, now);
    assert_eq!(heading, "Game A +1");
    assert!(detail.contains("15m") && detail.contains("this session"));
    let (_, only_one, _) = live_counter_view(&[session("Game A", 10)], 0, now);
    assert!(only_one.contains("10m") && only_one.contains("this session"));
}
