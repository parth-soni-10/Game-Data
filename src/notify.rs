use std::sync::atomic::{AtomicBool, Ordering};

static DO_NOT_DISTURB: AtomicBool = AtomicBool::new(false);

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

pub fn set_do_not_disturb(on: bool) {
    DO_NOT_DISTURB.store(on, Ordering::SeqCst);
}

pub fn do_not_disturb() -> bool {
    DO_NOT_DISTURB.load(Ordering::SeqCst)
}

#[cfg(windows)]
pub fn notify(title: &str, message: &str) {
    if !delivery_allowed(do_not_disturb()) {
        return;
    }
    use tauri_winrt_notification::{Duration, Toast};
    let _ = Toast::new(crate::shortcut::app_id())
        .title(title)
        .text1(message)
        .duration(Duration::Short)
        .show();
}

#[cfg(not(windows))]
pub fn notify(_title: &str, _message: &str) {
    if !delivery_allowed(do_not_disturb()) {
        return;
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
}
