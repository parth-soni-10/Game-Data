//! Windows power-event guard: sleep, hibernate, lid close, lock screen,
//! screensaver and display off.
//!
//! A hidden message-only window receives WM_POWERBROADCAST (suspend/resume and
//! power-setting changes), WM_WTSSESSION_CHANGE (lock/unlock) and polls the
//! real screensaver state. Events are queued for the tracker, which trims the
//! active segments at the last sighting so that time is never counted. On a
//! system without a message, the detector's 60-second tick gap still excludes
//! sleep.

use std::sync::Arc;

use crate::shared::Shared;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerEvent {
    Suspend,
    Resume,
    LidClosed,
    LidOpened,
    ScreenLocked,
    ScreenUnlocked,
    ScreensaverOn,
    ScreensaverOff,
    DisplayOff,
    DisplayOn,
}

/// Interpret one WM_POWERBROADCAST wParam and optional lid-switch byte.
/// Sleep and hibernate both arrive as PBT_APMSUSPEND on Windows.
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

/// Interpret one WM_WTSSESSION_CHANGE wParam (0x7 lock, 0x8 unlock).
pub fn event_for_session_change(wparam: u32) -> Option<PowerEvent> {
    const WTS_SESSION_LOCK: u32 = 0x7;
    const WTS_SESSION_UNLOCK: u32 = 0x8;
    match wparam {
        WTS_SESSION_LOCK => Some(PowerEvent::ScreenLocked),
        WTS_SESSION_UNLOCK => Some(PowerEvent::ScreenUnlocked),
        _ => None,
    }
}

/// Interpret the GUID_CONSOLE_DISPLAY_STATE byte: 0 off, 1 on, 2 dimmed.
pub fn event_for_display_state(state: u8) -> Option<PowerEvent> {
    match state {
        0 => Some(PowerEvent::DisplayOff),
        1 | 2 => Some(PowerEvent::DisplayOn),
        _ => None,
    }
}

/// Interpret a real screensaver-running boolean transition.
pub fn event_for_screensaver(running: bool) -> PowerEvent {
    if running {
        PowerEvent::ScreensaverOn
    } else {
        PowerEvent::ScreensaverOff
    }
}

/// True when this event means no play time may be counted until input/play
/// comes back.
pub fn pauses_tracking(event: PowerEvent) -> bool {
    matches!(
        event,
        PowerEvent::Suspend
            | PowerEvent::LidClosed
            | PowerEvent::ScreenLocked
            | PowerEvent::ScreensaverOn
            | PowerEvent::DisplayOff
    )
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
    use windows_sys::Win32::System::RemoteDesktop::WTSRegisterSessionNotification;
    use windows_sys::Win32::System::SystemServices::{
        GUID_CONSOLE_DISPLAY_STATE, GUID_LIDSWITCH_STATE_CHANGE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassExW,
        SystemParametersInfoW, TranslateMessage, DEVICE_NOTIFY_WINDOW_HANDLE, MSG,
        SPI_GETSCREENSAVERRUNNING, WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WNDCLASSEXW,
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
            let mut display = None;
            if wparam == 32787 && lparam != 0 {
                let setting = &*(lparam as *const POWERBROADCAST_SETTING);
                let same_guid = |target: &windows_sys::core::GUID| {
                    let left = &setting.PowerSetting as *const _ as *const [u8; 16];
                    let right = target as *const _ as *const [u8; 16];
                    *left == *right
                };
                if setting.DataLength >= 1 && same_guid(&GUID_LIDSWITCH_STATE_CHANGE) {
                    lid = Some(setting.Data[0] == 0);
                }
                if setting.DataLength >= 1 && same_guid(&GUID_CONSOLE_DISPLAY_STATE) {
                    display = Some(setting.Data[0]);
                }
            }
            if let Some(shared) = SHARED.get() {
                if let Some(event) = event_for_broadcast(wparam, lid) {
                    shared.push_power_event(event);
                } else if let Some(state) = display {
                    if let Some(event) = event_for_display_state(state) {
                        if event == PowerEvent::DisplayOn {
                            shared.push_power_event(PowerEvent::DisplayOn);
                        } else {
                            shared.push_power_event(event);
                        }
                    }
                }
            }
            return 1;
        }
        if msg == WM_WTSSESSION_CHANGE {
            if let Some(shared) = SHARED.get() {
                if let Some(event) = event_for_session_change(wparam as u32) {
                    shared.push_power_event(event);
                }
            }
            return 1;
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    fn screensaver_running() -> bool {
        let mut running: i32 = 0;
        unsafe {
            SystemParametersInfoW(
                SPI_GETSCREENSAVERRUNNING,
                0,
                &mut running as *mut i32 as *mut _,
                0,
            ) != 0
                && running != 0
        }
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
                let _lid_notify = RegisterPowerSettingNotification(
                    hwnd,
                    &GUID_LIDSWITCH_STATE_CHANGE,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                );
                let _display_notify = RegisterPowerSettingNotification(
                    hwnd,
                    &GUID_CONSOLE_DISPLAY_STATE,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                );
                let _session_notify = WTSRegisterSessionNotification(hwnd, 0);
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            });
        let _ = std::thread::Builder::new()
            .name("screensaver-state".into())
            .spawn(|| {
                let mut last = screensaver_running();
                loop {
                    let Some(shared) = SHARED.get() else {
                        std::thread::sleep(std::time::Duration::from_secs(1));
                        continue;
                    };
                    if shared.stop.load(std::sync::atomic::Ordering::SeqCst) {
                        break;
                    }
                    let running = screensaver_running();
                    if running != last {
                        shared.push_power_event(event_for_screensaver(running));
                        last = running;
                    }
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
            });
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;

    pub fn start(_shared: Arc<Shared>) {}
}

pub fn start(shared: Arc<Shared>) {
    platform::start(shared);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_hibernate_resume_and_lid_broadcasts_map_to_real_events() {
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
        assert_eq!(event_for_broadcast(32787, None), None);
        assert_eq!(event_for_broadcast(0, None), None);
    }

    #[test]
    fn lock_screensaver_and_display_off_pause_tracking_until_they_end() {
        assert_eq!(
            event_for_session_change(0x7),
            Some(PowerEvent::ScreenLocked)
        );
        assert_eq!(
            event_for_session_change(0x8),
            Some(PowerEvent::ScreenUnlocked)
        );
        assert_eq!(event_for_display_state(0), Some(PowerEvent::DisplayOff));
        assert_eq!(event_for_display_state(1), Some(PowerEvent::DisplayOn));
        assert_eq!(event_for_display_state(2), Some(PowerEvent::DisplayOn));
        assert_eq!(event_for_screensaver(true), PowerEvent::ScreensaverOn);
        assert_eq!(event_for_screensaver(false), PowerEvent::ScreensaverOff);
        assert!(pauses_tracking(PowerEvent::ScreenLocked));
        assert!(pauses_tracking(PowerEvent::DisplayOff));
        assert!(pauses_tracking(PowerEvent::ScreensaverOn));
        assert!(!pauses_tracking(PowerEvent::ScreenUnlocked));
        assert!(!pauses_tracking(PowerEvent::DisplayOn));
        assert!(!pauses_tracking(PowerEvent::ScreensaverOff));
    }

    #[test]
    fn sleep_and_lock_pause_events_are_recognized() {
        assert!(pauses_tracking(PowerEvent::Suspend));
        assert!(pauses_tracking(PowerEvent::LidClosed));
        assert!(!pauses_tracking(PowerEvent::Resume));
        assert!(!pauses_tracking(PowerEvent::LidOpened));
    }
}
