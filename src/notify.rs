use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static DO_NOT_DISTURB: AtomicBool = AtomicBool::new(false);
/// Notifications held while a fullscreen game is running. They are delivered
/// in order as soon as the fullscreen game ends.
const MAX_PENDING_NOTIFICATIONS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingNotification {
    pub title: String,
    pub message: String,
}

static PENDING: Mutex<Vec<PendingNotification>> = Mutex::new(Vec::new());

/// True when any detected game window is fullscreen.
pub fn fullscreen_dnd(detected: &[crate::gamedetect::AutoGame]) -> bool {
    detected
        .iter()
        .any(|game| game.reasons.iter().any(|reason| reason == "fullscreen"))
}

/// True when notifications should be delivered right now.
pub fn delivery_allowed(dnd: bool) -> bool {
    !dnd
}

/// Carry one notification through the do-not-disturb gate. Returns true when
/// it was delivered immediately, false when it was held for later.
pub fn queue_or_deliver<F>(
    dnd: bool,
    pending: &mut Vec<PendingNotification>,
    title: &str,
    message: &str,
    mut deliver: F,
) -> bool
where
    F: FnMut(&str, &str),
{
    if dnd {
        if pending.len() >= MAX_PENDING_NOTIFICATIONS {
            pending.remove(0);
        }
        pending.push(PendingNotification {
            title: title.to_string(),
            message: message.to_string(),
        });
        false
    } else {
        deliver(title, message);
        true
    }
}

/// Deliver held notifications in order once fullscreen do-not-disturb is off.
/// While DND is still on the queue stays untouched.
pub fn flush_pending<F>(dnd: bool, pending: &mut Vec<PendingNotification>, mut deliver: F) -> usize
where
    F: FnMut(&str, &str),
{
    if dnd || pending.is_empty() {
        return 0;
    }
    let count = pending.len();
    for item in pending.drain(..) {
        deliver(&item.title, &item.message);
    }
    count
}

pub fn set_do_not_disturb(on: bool) {
    let was = DO_NOT_DISTURB.swap(on, Ordering::SeqCst);
    if was && !on {
        flush_pending_notifications();
    }
}

pub fn do_not_disturb() -> bool {
    DO_NOT_DISTURB.load(Ordering::SeqCst)
}

fn flush_pending_notifications() {
    let mut held = match PENDING.lock() {
        Ok(mut pending) => std::mem::take(&mut *pending),
        Err(_) => return,
    };
    let total = held.len();
    let dnd = !delivery_allowed(do_not_disturb());
    let shown = flush_pending(dnd, &mut held, |title, message| {
        show_toast(title, message);
    });
    if shown < total && !held.is_empty() {
        if let Ok(mut pending) = PENDING.lock() {
            held.extend(pending.drain(..));
            *pending = held;
        }
    }
}

#[cfg(windows)]
fn show_toast(title: &str, message: &str) {
    use tauri_winrt_notification::{Duration, Toast};
    let _ = Toast::new(crate::shortcut::app_id())
        .title(title)
        .text1(message)
        .duration(Duration::Short)
        .show();
}

#[cfg(not(windows))]
fn show_toast(_title: &str, _message: &str) {}

pub fn notify(title: &str, message: &str) {
    if !delivery_allowed(do_not_disturb()) {
        if let Ok(mut pending) = PENDING.lock() {
            if !delivery_allowed(do_not_disturb()) {
                queue_or_deliver(true, &mut pending, title, message, |_, _| {});
                return;
            }
        }
    }
    flush_pending_notifications();
    if delivery_allowed(do_not_disturb()) {
        show_toast(title, message);
    } else if let Ok(mut pending) = PENDING.lock() {
        queue_or_deliver(true, &mut pending, title, message, |_, _| {});
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamedetect::AutoGame;

    #[test]
    fn fullscreen_game_suppresses_notifications_until_it_ends() {
        let game = |reason: &str| AutoGame {
            key: "auto:x".into(),
            name: "Game".into(),
            window_title: "Game".into(),
            has_visible_window: true,
            exe_path: r"C:\Games\game.exe".into(),
            score: 20,
            reasons: vec![reason.into()],
            store: "Other".into(),
        };
        assert!(fullscreen_dnd(&[game("fullscreen")]));
        assert!(!fullscreen_dnd(&[game("game window")]));
        assert!(!fullscreen_dnd(&[]));
        assert!(!delivery_allowed(fullscreen_dnd(&[game("fullscreen")])));
        assert!(delivery_allowed(false));
        set_do_not_disturb(true);
        assert!(do_not_disturb());
        set_do_not_disturb(false);
        assert!(!do_not_disturb());
    }

    #[test]
    fn held_notifications_wait_for_fullscreen_and_show_in_order_after() {
        fn deliver(shown: &mut Vec<(String, String)>) -> impl FnMut(&str, &str) + '_ {
            move |title: &str, message: &str| {
                shown.push((title.to_string(), message.to_string()));
            }
        }
        let mut pending = Vec::new();
        let mut shown: Vec<(String, String)> = Vec::new();

        assert!(!queue_or_deliver(
            true,
            &mut pending,
            "Game Hours",
            "Hades II - session started",
            deliver(&mut shown),
        ));
        assert!(!queue_or_deliver(
            true,
            &mut pending,
            "Game Hours",
            "Hades II - 1h tracked",
            deliver(&mut shown),
        ));
        assert!(shown.is_empty(), "nothing shows during fullscreen DND");
        assert_eq!(pending.len(), 2);
        assert_eq!(flush_pending(true, &mut pending, deliver(&mut shown)), 0);
        assert_eq!(pending.len(), 2, "held notices stay while still fullscreen");

        assert_eq!(flush_pending(false, &mut pending, deliver(&mut shown)), 2);
        assert!(pending.is_empty());
        assert_eq!(
            shown,
            vec![
                (
                    "Game Hours".to_string(),
                    "Hades II - session started".to_string()
                ),
                (
                    "Game Hours".to_string(),
                    "Hades II - 1h tracked".to_string()
                ),
            ]
        );

        assert!(queue_or_deliver(
            false,
            &mut pending,
            "Game Hours",
            "Back to normal",
            deliver(&mut shown),
        ));
        assert_eq!(shown.len(), 3);
        assert_eq!(shown[2].1, "Back to normal");
        assert!(pending.is_empty());
    }

    #[test]
    fn held_notifications_are_bounded_without_losing_the_newest() {
        let mut pending = Vec::new();
        for index in 0..(MAX_PENDING_NOTIFICATIONS + 3) {
            queue_or_deliver(
                true,
                &mut pending,
                "Game Hours",
                &format!("notice {index}"),
                |_, _| {},
            );
        }
        assert_eq!(pending.len(), MAX_PENDING_NOTIFICATIONS);
        assert_eq!(pending[0].message, "notice 3");
        assert_eq!(
            pending.last().map(|item| item.message.as_str()),
            Some("notice 18")
        );
    }

    #[test]
    fn update_prompts_use_the_fullscreen_gate_and_resume_after_it() {
        let ui = include_str!("ui.rs");
        assert!(
            ui.contains("delivery_allowed(crate::notify::do_not_disturb())"),
            "update banner and restart toast must wait for fullscreen DND to end"
        );
        assert!(
            ui.contains("held_since"),
            "a held update toast must resume its remaining time after fullscreen ends"
        );
        assert!(delivery_allowed(false));
        assert!(!delivery_allowed(true));
    }
}
