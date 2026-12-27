//! Global pause/resume hotkey (Ctrl+Alt+P) and the configurable screenshot
//! hotkey on Windows.
//!
//! On other systems this is a no-op stub, so the app ports stay simple. The
//! pause hotkey only acts while the Global shortcut setting is on. The
//! screenshot hotkey is registered while the screenshot setting is on and the
//! configured hotkey is valid.

use std::sync::Arc;
use std::time::Duration;

use crate::config::Setting;
use crate::shared::Shared;

/// Shortcut shown in Settings.
#[allow(dead_code)]
pub const HOTKEY_LABEL: &str = "Ctrl+Alt+P";

/// Toggle tracking pause using the shared pause switch. Returns true when
/// tracking is paused after the toggle.
#[allow(dead_code)]
pub fn toggle_pause(shared: &Shared) -> bool {
    if !shared.config().enabled(Setting::GlobalShortcut) {
        return shared.is_tracking_paused();
    }
    shared.toggle_pause_tracking()
}

#[cfg(windows)]
fn virtual_key(key: crate::screenshots::HotkeyKey) -> u32 {
    use crate::screenshots::HotkeyKey;
    match key {
        HotkeyKey::Letter(ch) => ch as u32,
        HotkeyKey::Digit(ch) => ch as u32,
        HotkeyKey::Function(number) => 0x70 + u32::from(number.saturating_sub(1)),
    }
}

#[cfg(windows)]
fn modifier_flags(spec: crate::screenshots::HotkeySpec) -> u32 {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    };
    let mut mods = MOD_NOREPEAT;
    if spec.ctrl {
        mods |= MOD_CONTROL;
    }
    if spec.alt {
        mods |= MOD_ALT;
    }
    if spec.shift {
        mods |= MOD_SHIFT;
    }
    if spec.win {
        mods |= MOD_WIN;
    }
    mods
}

/// Register the hotkeys in a small message loop thread on Windows. Does
/// nothing on other systems.
pub fn start(shared: Arc<Shared>) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY,
        };

        let _ = std::thread::Builder::new()
            .name("hotkey".into())
            .spawn(move || {
                let pause_id = 0x4748; // "GH"
                let shot_id = 0x4749;
                let ok = unsafe {
                    RegisterHotKey(
                        std::ptr::null_mut(),
                        pause_id,
                        MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                        'P' as u32,
                    )
                };
                if ok == 0 {
                    log::warn!("global shortcut {HOTKEY_LABEL} could not be registered");
                }
                let mut shot_registered_for: Option<String> = None;
                loop {
                    if shared.stop.load(std::sync::atomic::Ordering::SeqCst) {
                        break;
                    }
                    let config = shared.config();
                    let wanted = if config.screenshots_enabled {
                        let text = config.screenshot_hotkey.trim().to_string();
                        crate::screenshots::parse_hotkey(&text).map(|spec| (text, spec))
                    } else {
                        None
                    };
                    let wanted_key = wanted.as_ref().map(|(text, _)| text.clone());
                    if wanted_key != shot_registered_for {
                        if shot_registered_for.is_some() {
                            unsafe {
                                UnregisterHotKey(std::ptr::null_mut(), shot_id);
                            }
                        }
                        if let Some((text, spec)) = &wanted {
                            let registered = unsafe {
                                RegisterHotKey(
                                    std::ptr::null_mut(),
                                    shot_id,
                                    modifier_flags(*spec),
                                    virtual_key(spec.key),
                                )
                            };
                            if registered == 0 {
                                log::warn!(
                                    "screenshot hotkey {text} could not be registered; it may be used by another app"
                                );
                            }
                        }
                        shot_registered_for = wanted_key;
                    }
                    let mut message: MSG = unsafe { std::mem::zeroed() };
                    while unsafe {
                        PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE)
                    } != 0
                    {
                        if message.message == WM_HOTKEY {
                            if message.wParam == pause_id as usize {
                                toggle_pause(&shared);
                            } else if message.wParam == shot_id as usize {
                                let message = match crate::screenshots::capture_and_save(&shared) {
                                    Ok(text) => text,
                                    Err(err) => {
                                        log::warn!("screenshot failed: {err}");
                                        err
                                    }
                                };
                                if shared.config().enabled(Setting::Notifications) {
                                    crate::notify::notify("Game Hours", &message);
                                }
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
            });
    }
    #[cfg(not(windows))]
    {
        let _ = shared;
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
