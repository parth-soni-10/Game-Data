//! Windows power-event guard: sleep, hibernate and lid close.
//!
//! A hidden message-only window receives WM_POWERBROADCAST:
//! PBT_APMSUSPEND (Windows delivers both sleep and hibernate through this),
//! PBT_APMRESUMEAUTOMATIC / RESUME and PBT_POWERSETTINGCHANGE for the lid
//! switch GUID. Events are queued for the tracker, which trims the active
//! segments at the last sighting so sleep time is never counted. On a system
//! without the message, the detector's 60-second tick gap still excludes it.

use std::sync::Arc;

use crate::shared::Shared;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerEvent {
    Suspend,
    Resume,
    LidClosed,
    LidOpened,
}

/// Interpret one WM_POWERBROADCAST wParam and optional lid-switch byte. Sleep
/// and hibernate both arrive as PBT_APMSUSPEND on Windows.
pub fn event_for_broadcast(wparam: u32, lid_closed: Option<bool>) -> Option<PowerEvent> {
    const PBT_APMSUSPEND: u32 = 4;
    const PBT_APMRESUME: u32 = 7;
    const PBT_APMRESUMECRITICAL: u32 = 6;
    const PBT_APMRESUMEAUTOMATIC: u32 = 18;
    const PBT_POWERSETTINGCHANGE: u32 = 32787;
    match wparam {
        PBT_APMSUSPEND => Some(PowerEvent::Suspend),
        PBT_APMRESUME | PBT_APMRESUMECRITICAL | PBT_APMRESUMEAUTOMATIC => Some(PowerEvent::Resume),
        PBT_POWERSETTINGCHANGE => lid_closed.map(|closed| {
            if closed {
                PowerEvent::LidClosed
            } else {
                PowerEvent::LidOpened
            }
        }),
        _ => None,
    }
}

/// True when this event means no play time may be counted until input/play
/// comes back. Sleep, hibernate and lid close all share this path.
pub fn pauses_tracking(event: PowerEvent) -> bool {
    matches!(event, PowerEvent::Suspend | PowerEvent::LidClosed)
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Power::{
        RegisterPowerSettingNotification, POWERBROADCAST_SETTING,
    };
    use windows_sys::Win32::System::SystemServices::GUID_LIDSWITCH_STATE_CHANGE;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassExW,
        TranslateMessage, DEVICE_NOTIFY_WINDOW_HANDLE, MSG, WM_POWERBROADCAST, WNDCLASSEXW,
    };

    static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_POWERBROADCAST {
            let wparam = wparam as u32;
            let mut lid = None;
            if wparam == 32787 && lparam != 0 {
                let setting = &*(lparam as *const POWERBROADCAST_SETTING);
                let same_guid = {
                    let left = &setting.PowerSetting as *const _ as *const [u8; 16];
                    let right = &GUID_LIDSWITCH_STATE_CHANGE as *const _ as *const [u8; 16];
                    *left == *right
                };
                if same_guid && setting.DataLength >= 1 {
                    lid = Some(setting.Data[0] == 0);
                }
            }
            if let Some(event) = event_for_broadcast(wparam, lid) {
                if let Some(shared) = SHARED.get() {
                    shared.push_power_event(event);
                }
            }
            return 1;
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub fn start(shared: Arc<Shared>) {
        if SHARED.set(shared).is_err() {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("power-events".into())
            .spawn(|| unsafe {
                let instance = GetModuleHandleW(std::ptr::null());
                let class_name: Vec<u16> = "GameHoursPowerWindow\0".encode_utf16().collect();
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(wnd_proc),
                    hInstance: instance,
                    lpszClassName: class_name.as_ptr(),
                    ..Default::default()
                };
                RegisterClassExW(&wc);
                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    class_name.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    instance,
                    std::ptr::null(),
                );
                if hwnd.is_null() {
                    log::warn!("power-event window could not be created");
                    return;
                }
                // Keep the registration alive for the process lifetime.
                let _notify = RegisterPowerSettingNotification(
                    hwnd,
                    &GUID_LIDSWITCH_STATE_CHANGE,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                );
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            });
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;

    pub fn start(_shared: Arc<Shared>) {
        // No power broadcast API here; tick-gap trimming still excludes sleep.
    }
}

pub fn start(shared: Arc<Shared>) {
    platform::start(shared);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_hibernate_resume_and_lid_broadcasts_map_to_real_events() {
        // Sleep and hibernate use the same real Windows PBT_APMSUSPEND event.
        assert_eq!(event_for_broadcast(4, None), Some(PowerEvent::Suspend));
        assert_eq!(event_for_broadcast(18, None), Some(PowerEvent::Resume));
        assert_eq!(event_for_broadcast(7, None), Some(PowerEvent::Resume));
        assert_eq!(event_for_broadcast(6, None), Some(PowerEvent::Resume));
        assert_eq!(
            event_for_broadcast(32787, Some(true)),
            Some(PowerEvent::LidClosed)
        );
        assert_eq!(
            event_for_broadcast(32787, Some(false)),
            Some(PowerEvent::LidOpened)
        );
        assert_eq!(
            event_for_broadcast(32787, None),
            None,
            "other power settings ignored"
        );
        assert_eq!(event_for_broadcast(1, None), None);
        assert!(pauses_tracking(PowerEvent::Suspend));
        assert!(pauses_tracking(PowerEvent::LidClosed));
        assert!(!pauses_tracking(PowerEvent::Resume));
        assert!(!pauses_tracking(PowerEvent::LidOpened));
    }
}
