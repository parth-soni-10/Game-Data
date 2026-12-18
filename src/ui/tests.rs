use self::home::*;
use self::posters::*;
use self::sessions::*;
use self::settings::*;
use self::widgets::*;
use super::copy_key_with;
use super::*;
use crate::aggregate::{period_bounds, PeriodKind};
use crate::timeutil::{format_iso, local_midnight};

#[test]
fn copy_key_reports_failure_and_asks_to_try_again() {
    let failed = copy_key_with("key-123", |_| Err("clipboard busy".into()));
    assert_eq!(failed, "Copy failed — try again");
    let mut copied = String::new();
    let ok = copy_key_with("key-123", |text| {
        copied = text.to_string();
        Ok(())
    });
    assert_eq!(ok, "Key copied");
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
fn settings_columns_fit_the_page_at_1280() {
    let page = page_content_width(1280.0);
    assert!(page >= 720.0, "1280 window uses the two-column layout");
    assert!(
        page_content_width(640.0) < 720.0,
        "640 window stacks to one column"
    );
    let column = settings_column_width(page);
    assert!(column * 2.0 + GAP_LG <= page + 0.5);
}

#[test]
fn table_columns_fit_the_content_width() {
    for width in [
        TABLE_BREAKPOINT,
        TABLE_BREAKPOINT + 1.0,
        1280.0_f32 - SIDEBAR_W - PAGE_PAD * 2.0 - 32.0,
        1920.0 - SIDEBAR_W - PAGE_PAD * 2.0 - 32.0,
    ] {
        let [game, store, started, hours, actions] = table_columns(width);
        let used = game + store + started + hours + actions + GAP_SM * 4.0;
        assert!(used <= width + 1.0, "columns overflow: {used} > {width}");
        assert!(game >= 180.0, "game column too narrow: {game}");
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
    assert_eq!(recap_stat_columns(368.0), 2);
    assert_eq!(recap_stat_columns(1008.0), 4);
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
    crate::ui_theme::apply_theme(&ctx, "dark");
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
    let needed = with_test_ui(|ui| actions_width(ui));
    assert!(
        needed <= COL_ACTIONS + 0.01,
        "actions need {needed}, column has {COL_ACTIONS}"
    );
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
    for card_width in [320.0_f32, 352.0, 500.0] {
        let row = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(card_width, COMPACT_ROW_H));
        let metrics = compact_row_metrics(row);
        assert!(
            metrics.text_width >= 100.0,
            "text column too narrow at {card_width}: {}",
            metrics.text_width
        );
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
