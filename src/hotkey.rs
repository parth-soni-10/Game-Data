//! Global pause/resume hotkey (Ctrl+Alt+P) on Windows.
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

/// Shortcut shown in Settings.
#[allow(dead_code)]
pub const HOTKEY_LABEL: &str = "Ctrl+Alt+P";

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
            RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

        let _ = std::thread::Builder::new()
            .name("hotkey".into())
            .spawn(move || {
                let id = 0x4748; // "GH"
                let ok = unsafe {
                    RegisterHotKey(
                        std::ptr::null_mut(),
                        id,
                        MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                        'P' as u32,
                    )
                };
                if ok == 0 {
                    log::warn!("global shortcut {HOTKEY_LABEL} could not be registered");
                    return;
                }
                let mut message: MSG = unsafe { std::mem::zeroed() };
                loop {
                    let got = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
                    if got <= 0 {
                        break;
                    }
                    if message.message == WM_HOTKEY && message.wParam == id as usize {
                        toggle_pause(&shared);
                    }
                }
            });
    }
    #[cfg(not(windows))]
    {
        if shared.config().enabled(Setting::GlobalShortcut) {
            log::warn!(
                "global shortcut {HOTKEY_LABEL} is not available on this platform; use the tray or Pause button"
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
    }

    #[test]
    fn supported_matches_the_platform_build() {
        assert_eq!(supported(), cfg!(windows));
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
