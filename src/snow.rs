//! Falling snow for the winter theme.
//!
//! The flakes are painted on the middle layer, so they sit over the page
//! content but under dialogs, the Suggest pill and tooltips. Small dots with a
//! low alpha never cover text. Nothing runs outside December.

use std::time::{Duration, Instant};

use eframe::egui::{self, Id, LayerId, Order, Pos2, Rect, Ui};

/// One flake for every this many square points of window, within the limits.
const FLAKE_SPACING: f32 = 26000.0;
const MIN_FLAKES: usize = 22;
const MAX_FLAKES: usize = 90;
/// The snow redraws about 30 times a second while it is on screen.
const FRAME: Duration = Duration::from_millis(33);
/// Longest step a flake may take, so a slow frame cannot make one jump.
const MAX_STEP: f32 = 0.1;

/// Snow piles keep this far from a card's rounded corner, so the corner stays
/// clear and the pile never wraps around it.
const CAP_INSET: f32 = crate::ui_theme::CARD_RADIUS + 26.0;
/// Shortest free run of top edge a pile needs.
const CAP_MIN_ROOM: f32 = 20.0;
/// Some cards stay clear of snow, so the look is random, not every card.
const CAP_SKIP: f32 = 0.7;

/// A small stable random number generator, so a card keeps the same snow on
/// every frame and the piles do not move or flicker.
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 as f32 / u32::MAX as f32
    }
}

/// Seed from the card's own id, width and height, never its screen position.
/// Scrolling moves the rect every frame but must not change the pile; a
/// content or window change gives a new size or id and a new pile.
fn cap_seed(card_id: u64, card: Rect) -> u32 {
    let id = (card_id & 0xFFFF_FFFF) as u32 ^ ((card_id >> 32) as u32).wrapping_mul(40_503);
    let width = card.width().round() as u32;
    let height = card.height().round() as u32;
    id.wrapping_mul(2_654_435_761)
        ^ width.wrapping_mul(97)
        ^ height.wrapping_mul(7919)
        ^ 0x9E37_79B9
}

/// One pile in card-relative terms: x from the card edge, height and the icy
/// drip shape come only from the seed. Used by the painter and the tests.
#[derive(Clone, Debug, PartialEq)]
struct Pile {
    x: f32,
    width: f32,
    height: f32,
    lumps: Vec<(f32, f32, f32)>,
    drips: Vec<(f32, f32, f32)>,
}

fn cap_piles(card_id: u64, card: Rect) -> Vec<Pile> {
    if card.width() < 2.0 * CAP_INSET + CAP_MIN_ROOM {
        return Vec::new();
    }
    let mut rng = Rng(cap_seed(card_id, card));
    if rng.next() > CAP_SKIP {
        return Vec::new();
    }
    let room = card.width() - 2.0 * CAP_INSET;
    let count = 1 + (rng.next() * 3.0) as usize;
    let mut piles = Vec::with_capacity(count);
    for _ in 0..count {
        let width = (22.0 + rng.next() * 92.0).min(room);
        let height = 4.0 + rng.next() * 12.0;
        let x = CAP_INSET + rng.next() * (room - width);
        let lumps_count = 3 + (rng.next() * 3.0) as usize;
        let mut lumps = Vec::with_capacity(lumps_count);
        for lump in 0..lumps_count {
            let t = (lump as f32 + 0.5) / lumps_count as f32;
            let cx = x + width * (0.05 + 0.9 * t) + (rng.next() - 0.5) * width * 0.08;
            let r = height * (0.35 + rng.next() * 0.55);
            lumps.push((cx, r, height - r * 0.55));
        }
        let drips_count = 1 + (rng.next() * 4.0) as usize;
        let mut drips = Vec::with_capacity(drips_count);
        for _ in 0..drips_count {
            let thin = rng.next() < 0.55;
            let drip_w = if thin {
                2.4 + rng.next() * 1.6
            } else {
                4.5 + rng.next() * 3.5
            };
            let drip_h = if thin {
                6.0 + rng.next() * 8.0
            } else {
                3.0 + rng.next() * 5.0
            };
            let drip_x = x + 3.0 + rng.next() * (width - 10.0).max(2.0);
            drips.push((drip_x, drip_w, drip_h));
        }
        piles.push(Pile {
            x,
            width,
            height,
            lumps,
            drips,
        });
    }
    piles
}

/// Header rows that must stay clear of drifting flakes.
fn keep_clear_id() -> Id {
    Id::unique("gamehours-snow-keep-clear")
}

/// Ask the drifting snow to keep out of this rect this frame. A flake never
/// sits inside it, so a stray dot cannot be mistaken for a control.
pub fn keep_clear(ui: &Ui, rect: Rect) {
    let id = keep_clear_id();
    let rect = rect.expand(6.0);
    ui.ctx().data_mut(|data| {
        let mut rects = data.get_temp::<Vec<Rect>>(id).unwrap_or_default();
        rects.push(rect);
        data.insert_temp(id, rects);
    });
}

fn take_keep_clear(ctx: &egui::Context) -> Vec<Rect> {
    let id = keep_clear_id();
    ctx.data_mut(|data| {
        let rects = data.get_temp::<Vec<Rect>>(id).unwrap_or_default();
        data.remove_temp::<Vec<Rect>>(id);
        rects
    })
}

/// Settled snow: a short lumpy pile on the card's top edge, with icy drips that
/// hang below it. Some cards get one to three piles, others get none. Piles
/// stay on the flat edge, away from the rounded corners, and stay put while the
/// page scrolls because the seed ignores the card's screen position.
pub fn paint_cap(painter: &egui::Painter, card: Rect, card_id: u64) {
    if crate::ui_theme::reduce_motion() {
        return;
    }
    if !crate::ui_theme::is_winter() {
        return;
    }
    if !card.is_positive() || !painter.clip_rect().intersects(card) {
        return;
    }
    for pile in cap_piles(card_id, card) {
        let x = card.left() + pile.x;
        let edge = card.top() + 1.0;
        let face = crate::ui_theme::snow_cap_face();
        let under = crate::ui_theme::snow_cap_under();
        let width = pile.width;
        let height = pile.height;
        let radius = (height * 0.45).max(1.0);
        // The heap sits on the edge and rises above it.
        let body = Rect::from_min_max(
            egui::pos2(x, edge - height),
            egui::pos2(x + width, edge + 0.5),
        );
        painter.rect_filled(body, radius, under);
        // The white face covers the top part, so the base reads as icy.
        let face_height = (height * 0.62).max(1.0);
        let top = Rect::from_min_max(
            egui::pos2(x, edge - height),
            egui::pos2(x + width, edge - height + face_height),
        );
        painter.rect_filled(top, radius, face);
        // A few round lumps, so the top edge is uneven.
        for (cx, r, up) in &pile.lumps {
            painter.circle_filled(egui::pos2(x + cx, edge - height + height - up), *r, face);
        }
        // Icy drips hang below the edge: thin drops and short round blobs.
        for (drip_x, drip_w, drip_h) in &pile.drips {
            let drip = Rect::from_min_size(
                egui::pos2(x + drip_x - drip_w * 0.5, edge - 1.0),
                egui::vec2(*drip_w, *drip_h),
            );
            painter.rect_filled(drip, drip_w * 0.5, under);
        }
    }
}

/// True when a flake would sit inside a keep-clear zone, with a little pad so
/// its edge does not touch the zone either.
fn flake_in_clear_zone(pos: Pos2, radius: f32, zones: &[Rect]) -> bool {
    zones.iter().any(|zone| zone.expand(radius).contains(pos))
}

struct Flake {
    x: f32,
    y: f32,
    speed: f32,
    sway: f32,
    phase: f32,
    radius: f32,
    alpha: u8,
}

/// A cheap stable random number in 0.0..1.0. No crate is needed for a handful
/// of flakes, and the same seed always gives the same flake.
fn wobble(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    x = ((x >> ((x >> 28).wrapping_add(4))) ^ x).wrapping_mul(277_803_737);
    x = (x >> 22) ^ x;
    x as f32 / u32::MAX as f32
}

impl Flake {
    fn new(seed: u32, rect: Rect) -> Self {
        Self {
            x: rect.left() + wobble(seed.wrapping_mul(7).wrapping_add(1)) * rect.width(),
            y: rect.top() + wobble(seed.wrapping_mul(13).wrapping_add(2)) * rect.height(),
            speed: 12.0 + wobble(seed.wrapping_mul(17).wrapping_add(3)) * 26.0,
            sway: 0.4 + wobble(seed.wrapping_mul(19).wrapping_add(4)) * 0.8,
            phase: wobble(seed.wrapping_mul(23).wrapping_add(5)) * std::f32::consts::TAU,
            radius: 1.2 + wobble(seed.wrapping_mul(29).wrapping_add(6)) * 1.9,
            alpha: 45 + (wobble(seed.wrapping_mul(31).wrapping_add(7)) * 70.0) as u8,
        }
    }
}

/// Drifting snow only runs when the winter theme is on and the user has not
/// asked for reduced motion.
pub fn snow_active(winter: bool, reduce_motion: bool) -> bool {
    winter && !reduce_motion
}

#[derive(Default)]
pub struct Snow {
    flakes: Vec<Flake>,
    last: Option<Instant>,
    spawned: u32,
}

impl Snow {
    /// Draws the drifting flakes while the winter theme is on. A window that is
    /// hidden or a theme that is off costs nothing.
    pub fn paint(&mut self, ctx: &egui::Context, enabled: bool) {
        let keep_clear = take_keep_clear(ctx);
        if !snow_active(enabled, crate::ui_theme::reduce_motion()) {
            if !self.flakes.is_empty() {
                self.flakes.clear();
            }
            self.last = None;
            return;
        }
        let rect = ctx.content_rect();
        if rect.width() < 1.0 || rect.height() < 1.0 {
            return;
        }
        let now = Instant::now();
        let step = match self.last {
            Some(last) => now.duration_since(last).as_secs_f32().min(MAX_STEP),
            None => 0.0,
        };
        self.last = Some(now);
        self.fill(rect);
        for flake in &mut self.flakes {
            flake.y += flake.speed * step;
            flake.phase += flake.sway * step;
            if flake.y - flake.radius > rect.bottom() {
                flake.y = rect.top() - flake.radius * 2.0;
            }
        }
        let painter = ctx.layer_painter(LayerId::new(Order::Middle, Id::unique("gamehours-snow")));
        let color = crate::ui_theme::snow_flake_color();
        for flake in &self.flakes {
            let pos = Pos2::new(flake.x + flake.phase.sin() * 6.0, flake.y);
            if !rect.contains(pos) {
                continue;
            }
            if flake_in_clear_zone(pos, flake.radius, &keep_clear) {
                continue;
            }
            painter.circle_filled(
                pos,
                flake.radius,
                crate::ui_theme::with_alpha(color, flake.alpha),
            );
        }
        ctx.request_repaint_after(FRAME);
    }

    /// Grows or shrinks the flake count to fit the window.
    fn fill(&mut self, rect: Rect) {
        let target = ((rect.width() * rect.height()) / FLAKE_SPACING) as usize;
        let target = target.clamp(MIN_FLAKES, MAX_FLAKES);
        while self.flakes.len() < target {
            self.spawned = self.spawned.wrapping_add(1);
            let flake = Flake::new(self.spawned, rect);
            self.flakes.push(flake);
        }
        self.flakes.truncate(target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window() -> Rect {
        Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 800.0))
    }

    #[test]
    fn reduced_motion_stops_the_drifting_snow() {
        assert!(snow_active(true, false));
        assert!(!snow_active(true, true));
        assert!(!snow_active(false, false));
    }

    #[test]
    fn flakes_fill_the_window_and_stay_in_limits() {
        let mut snow = Snow::default();
        snow.fill(window());
        assert!(snow.flakes.len() >= MIN_FLAKES);
        assert!(snow.flakes.len() <= MAX_FLAKES);
        for flake in &snow.flakes {
            assert!(flake.x >= 0.0 && flake.x <= 1280.0);
            assert!(flake.radius > 0.0 && flake.alpha >= 45);
        }
    }

    #[test]
    fn a_small_window_gets_fewer_flakes() {
        let mut big = Snow::default();
        big.fill(window());
        let mut small = Snow::default();
        small.fill(Rect::from_min_size(Pos2::ZERO, egui::vec2(500.0, 400.0)));
        assert!(small.flakes.len() <= big.flakes.len());
    }

    #[test]
    fn randoms_stay_in_range() {
        let mut rng = Rng(7);
        for _ in 0..500 {
            let value = rng.next();
            assert!((0.0..=1.0).contains(&value), "{value}");
        }
    }

    #[test]
    fn a_card_pile_stays_the_same_at_every_scroll_offset() {
        let card = Rect::from_min_size(Pos2::new(120.0, 340.0), egui::vec2(320.0, 180.0));
        let expected = cap_piles(77, card);
        for step in 0..=200 {
            let offset = step as f32 * 4.5;
            let moved = card.translate(egui::vec2(0.0, -offset));
            assert_eq!(cap_piles(77, moved), expected, "offset {offset}");
        }
        // A different card gets its own pile, and a width change makes a new one.
        assert_ne!(cap_piles(78, card), expected);
        let wide = Rect::from_min_size(card.min, egui::vec2(360.0, 180.0));
        assert_ne!(cap_seed(77, wide), cap_seed(77, card));
    }

    #[test]
    fn a_clear_zone_hides_flakes_inside_it() {
        let ctx = egui::Context::default();
        let zone = Rect::from_min_size(Pos2::new(40.0, 40.0), egui::vec2(80.0, 30.0));
        ctx.data_mut(|data| {
            data.insert_temp(keep_clear_id(), vec![zone]);
        });
        let taken = take_keep_clear(&ctx);
        assert_eq!(taken, vec![zone]);
        assert!(
            flake_in_clear_zone(Pos2::new(80.0, 55.0), 2.0, &taken),
            "a flake inside the zone is hidden"
        );
        assert!(
            !flake_in_clear_zone(Pos2::new(200.0, 55.0), 2.0, &taken),
            "a flake outside the zone still shows"
        );
        assert!(
            take_keep_clear(&ctx).is_empty(),
            "the list is cleared each frame"
        );
    }

    #[test]
    fn cap_seed_changes_with_size_and_id_only() {
        let card = Rect::from_min_size(Pos2::new(120.0, 340.0), egui::vec2(320.0, 180.0));
        let base = cap_seed(11, card);
        // No scroll direction, small or large, changes the pile.
        for shift in [
            egui::vec2(0.0, -517.0),
            egui::vec2(0.0, 0.4),
            egui::vec2(140.0, 0.0),
            egui::vec2(-33.0, 640.0),
        ] {
            assert_eq!(base, cap_seed(11, card.translate(shift)), "shift {shift:?}");
        }
        assert_ne!(base, cap_seed(12, card));
        let taller = Rect::from_min_size(card.min, egui::vec2(320.0, 220.0));
        assert_ne!(base, cap_seed(11, taller));
    }

    #[test]
    fn wobble_stays_in_range() {
        for seed in 0..500 {
            let value = wobble(seed);
            assert!((0.0..=1.0).contains(&value), "{seed}: {value}");
        }
    }
}
