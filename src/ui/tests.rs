use self::home::*;
use self::posters::*;
use self::sessions::*;
use self::settings::*;
use self::widgets::*;
use super::copy_key_with;
use super::*;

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
