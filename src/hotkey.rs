//! Global pause/resume hotkey (Ctrl+Alt+P) and local screenshot hotkey
//! (Ctrl+Alt+S) on Windows.
//!
//! Registering a system-wide key grab needs a platform API. Windows uses
//! RegisterHotKey. Linux and macOS builds compile and run without it: Wayland
//! has no portable global grab, and macOS needs an Accessibility permission
//! the app does not request yet. `supported()` reports this honestly so the
//! Settings row can be disabled instead of looking broken. The hotkey only
//! acts while the Global shortcut setting is on.

use std::sync::Arc;

use crate::config::Setting;
use crate::shared::Shared;

/// Pause shortcut shown in Settings.
pub const HOTKEY_LABEL: &str = "Ctrl+Alt+P";

/// Selectable global pause/resume shortcuts. Only these real key combinations
/// are registered, so there is no unverified free-form parsing.
pub const PAUSE_HOTKEY_PRESETS: [&str; 4] = ["Ctrl+Alt+P", "Ctrl+Alt+F9", "Ctrl+Shift+P", "F9"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PauseHotkey {
    pub label: String,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub vk: u32,
}

pub fn parse_pause_hotkey(raw: &str) -> Option<PauseHotkey> {
    let cleaned = raw.trim();
    let upper = cleaned.to_ascii_uppercase();
    let preset = PAUSE_HOTKEY_PRESETS
        .iter()
        .find(|label| label.eq_ignore_ascii_case(&upper))?;
    let (ctrl, alt, shift, key) = match *preset {
        "Ctrl+Alt+P" => (true, true, false, 'P'),
        "Ctrl+Alt+F9" => (true, true, false, 'F'),
        "Ctrl+Shift+P" => (true, false, true, 'P'),
        "F9" => (false, false, false, 'F'),
        _ => return None,
    };
    let vk = if key == 'F' { 0x78 } else { key as u32 };
    Some(PauseHotkey {
        label: (*preset).to_string(),
        ctrl,
        alt,
        shift,
        vk,
    })
}

pub fn active_pause_hotkey(config: &crate::config::Config) -> PauseHotkey {
    parse_pause_hotkey(&config.pause_hotkey)
        .or_else(|| parse_pause_hotkey(HOTKEY_LABEL))
        .expect("default hotkey preset")
}

/// Screenshot shortcut shown in Settings.
pub const SCREENSHOT_HOTKEY_LABEL: &str = "Ctrl+Alt+S";

/// True when this build can register a system-wide hotkey. Windows only for
/// now; Linux (X11/Wayland) and macOS report false instead of a silent no-op.
/// Settings should hide or disable the shortcut row when this is false.
#[allow(dead_code)]
pub fn supported() -> bool {
    cfg!(windows)
}

/// Toggle tracking pause using the shared pause switch. Returns true when
/// tracking is paused after the toggle.
#[allow(dead_code)]
pub fn toggle_pause(shared: &Shared) -> bool {
    if !shared.config().enabled(Setting::GlobalShortcut) {
        return shared.is_tracking_paused();
    }
    shared.toggle_pause_tracking()
}

/// Register the hotkey in a small message loop thread on Windows. Does nothing
/// on other systems.
pub fn start(shared: Arc<Shared>) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

        let _ = std::thread::Builder::new()
            .name("hotkey".into())
            .spawn(move || {
                let pause_id: u32 = 0x4748; // "GH"
                let screenshot_id: u32 = 0x4749;
                let pause_key = active_pause_hotkey(&shared.config());
                let mut pause_modifiers = MOD_NOREPEAT;
                if pause_key.ctrl {
                    pause_modifiers |= MOD_CONTROL;
                }
                if pause_key.alt {
                    pause_modifiers |= MOD_ALT;
                }
                if pause_key.shift {
                    pause_modifiers |= MOD_SHIFT;
                }
                let modifiers = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
                let pause_ok = unsafe {
                    RegisterHotKey(
                        std::ptr::null_mut(),
                        pause_id as i32,
                        pause_modifiers,
                        pause_key.vk,
                    )
                };
                if pause_ok == 0 {
                    log::warn!(
                        "global shortcut {} could not be registered",
                        pause_key.label
                    );
                }
                let screenshot_ok = unsafe {
                    RegisterHotKey(
                        std::ptr::null_mut(),
                        screenshot_id as i32,
                        modifiers,
                        'S' as u32,
                    )
                };
                if screenshot_ok == 0 {
                    log::warn!("global shortcut {SCREENSHOT_HOTKEY_LABEL} could not be registered");
                }
                if pause_ok == 0 && screenshot_ok == 0 {
                    return;
                }
                let mut message: MSG = unsafe { std::mem::zeroed() };
                loop {
                    let got = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
                    if got <= 0 {
                        break;
                    }
                    if message.message == WM_HOTKEY {
                        match message.wParam as u32 {
                            id if id == pause_id => {
                                toggle_pause(&shared);
                            }
                            id if id == screenshot_id => {
                                let outcome = crate::screenshots::requested(&shared);
                                match &outcome {
                                    crate::screenshots::CaptureOutcome::Saved(_) => {
                                        log::info!("{}", outcome.log_line());
                                    }
                                    crate::screenshots::CaptureOutcome::Failed(_) => {
                                        log::warn!("{}", outcome.log_line());
                                    }
                                    _ => log::debug!("{}", outcome.log_line()),
                                }
                            }
                            _ => {}
                        }
                    }
                }
            });
    }
    #[cfg(not(windows))]
    {
        if shared.config().enabled(Setting::GlobalShortcut) {
            let label = active_pause_hotkey(&shared.config()).label;
            log::warn!(
                "global shortcut {label} is not available on this platform; use the tray or Pause button"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_label_names_the_shortcut() {
        assert_eq!(HOTKEY_LABEL, "Ctrl+Alt+P");
        let default = parse_pause_hotkey(HOTKEY_LABEL).expect("default");
        assert!(default.ctrl && default.alt && !default.shift);
        assert_eq!(default.vk, 'P' as u32);
        let f9 = parse_pause_hotkey("ctrl+alt+f9").expect("f9");
        assert_eq!(f9.label, "Ctrl+Alt+F9");
        assert_eq!(f9.vk, 0x78);
        let shift = parse_pause_hotkey("Ctrl+Shift+P").expect("shift");
        assert!(shift.ctrl && !shift.alt && shift.shift);
        let plain = parse_pause_hotkey("F9").expect("F9");
        assert!(!plain.ctrl && !plain.alt && !plain.shift);
        assert!(parse_pause_hotkey("Ctrl+Q").is_none());
    }

    #[test]
    fn pause_hotkey_choice_round_trips_through_config() {
        let root = std::env::temp_dir().join(format!("gh-hotkey-cfg-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let shared = Shared::new(
            crate::config::AppPaths { root: root.clone() },
            crate::config::Config::default(),
            crate::config::GameList::load(root.join("games.json")),
            crate::store::SessionStore::load(root.join("sessions.json")),
        );
        assert_eq!(active_pause_hotkey(&shared.config()).label, "Ctrl+Alt+P");
        shared.update_config(|config| config.pause_hotkey = "F9".into());
        let saved = crate::config::Config::load(&root.join("config.json"));
        assert_eq!(active_pause_hotkey(&saved).label, "F9");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn screenshot_hotkey_label_names_the_shortcut() {
        assert_eq!(SCREENSHOT_HOTKEY_LABEL, "Ctrl+Alt+S");
    }

    #[test]
    fn supported_matches_the_platform_build() {
        assert_eq!(supported(), cfg!(windows));
    }

    #[test]
    fn screenshot_hotkey_does_nothing_while_the_setting_is_off() {
        let root = std::env::temp_dir().join(format!("gh-shot-hotkey-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let shared = Shared::new(
            crate::config::AppPaths { root: root.clone() },
            crate::config::Config::default(),
            crate::config::GameList::load(root.join("games.json")),
            crate::store::SessionStore::load(root.join("sessions.json")),
        );
        assert_eq!(
            crate::screenshots::requested(&shared),
            crate::screenshots::CaptureOutcome::Disabled
        );
        assert!(!matches!(
            crate::screenshots::requested(&shared),
            crate::screenshots::CaptureOutcome::Saved(_)
        ));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn toggle_does_nothing_while_the_setting_is_off() {
        let root = std::env::temp_dir().join(format!("gh-hotkey-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let shared = Shared::new(
            crate::config::AppPaths { root: root.clone() },
            crate::config::Config::default(),
            crate::config::GameList::load(root.join("games.json")),
            crate::store::SessionStore::load(root.join("sessions.json")),
        );
        assert!(!toggle_pause(&shared));
        assert!(!shared.is_tracking_paused());
        shared.update_config(|config| config.set_enabled(Setting::GlobalShortcut, true));
        assert!(toggle_pause(&shared));
        assert!(shared.is_tracking_paused());
        assert!(!toggle_pause(&shared));
        assert!(!shared.is_tracking_paused());
        let _ = std::fs::remove_dir_all(root);
    }
}
