//! Auto-pause during video calls, streaming and screen sharing.
//!
//! Uses real local signals: a microphone currently in use from the Windows
//! CapabilityAccessManager registry, known call apps in the foreground
//! (Teams, Zoom, Discord, Webex) and running streaming/recording apps (OBS,
//! Streamlabs, XSplit). No game time is recorded while one of these is active.
//! No window title or call content is read or stored.

use crate::procs::{Foreground, ProcEntry};

fn normalized_process(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Known streaming or recording hosts that hold the microphone/screen.
pub fn is_streaming_process(name: &str) -> bool {
    let name = normalized_process(name);
    matches!(
        name.as_str(),
        "obs64.exe"
            | "obs32.exe"
            | "obs.exe"
            | "streamlabs obs.exe"
            | "streamlabsdesktop.exe"
            | "xsplit.core.exe"
            | "xsplitbroadcaster.exe"
            | "xsplit gamercast.exe"
    )
}

/// Known call/meeting apps. In the background they only pause when the OS
/// says the microphone is in use, so a chat app left open does not pause play.
pub fn is_call_app(name: &str) -> bool {
    let name = normalized_process(name);
    matches!(
        name.as_str(),
        "ms-teams.exe"
            | "teams.exe"
            | "zoom.exe"
            | "discord.exe"
            | "webexmta.exe"
            | "webex.exe"
            | "ciscocollabhost.exe"
            | "ringcentral.exe"
    )
}

/// Return the plain reason when tracking should pause now.
pub fn active_pause(
    entries: &[ProcEntry],
    foreground: Option<&Foreground>,
    microphone_in_use: bool,
) -> Option<&'static str> {
    if microphone_in_use {
        return Some("a call or recording is using the microphone");
    }
    for entry in entries {
        if is_streaming_process(&entry.name) {
            return Some("a streaming or recording app is running");
        }
    }
    if let Some(fg) = foreground {
        if is_call_app(&fg.name) {
            return Some("a call app is in the foreground");
        }
    }
    None
}

/// True when Windows reports a real microphone currently in use, by reading
/// the per-app LastUsedTimeStart/Stop values. Non-Windows builds return false
/// instead of guessing.
#[cfg(windows)]
pub fn microphone_in_use() -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    use winreg::RegKey;

    fn scan(key: &RegKey, depth: u8) -> bool {
        for sub_name in key.enum_keys().flatten() {
            let Ok(sub) = key.open_subkey(&sub_name) else {
                continue;
            };
            let start = sub.get_value::<u64, _>("LastUsedTimeStart").unwrap_or(0);
            let stop = sub.get_value::<u64, _>("LastUsedTimeStop").unwrap_or(0);
            if start > 0 && stop == 0 {
                return true;
            }
            if depth > 0 && scan(&sub, depth - 1) {
                return true;
            }
        }
        false
    }

    let Ok(hkcu) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone",
            KEY_READ,
        )
    else {
        return false;
    };
    scan(&hkcu, 2)
}

#[cfg(not(windows))]
pub fn microphone_in_use() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(name: &str) -> ProcEntry {
        ProcEntry {
            pid: 1,
            name: name.into(),
            exe: format!(r"C:\Program Files\App\{name}"),
            memory: 0,
            cpu: 0.0,
            start_time: 0,
            parent_pid: None,
            command_line: String::new(),
        }
    }

    fn fg(name: &str) -> Foreground {
        Foreground {
            name: name.into(),
            exe: format!(r"C:\Program Files\App\{name}"),
        }
    }

    #[test]
    fn microphone_use_pauses_for_any_call_or_recording_app() {
        let entries = vec![proc("explorer.exe")];
        assert_eq!(
            active_pause(&entries, None, true),
            Some("a call or recording is using the microphone")
        );
        assert_eq!(active_pause(&entries, None, false), None);
    }

    #[test]
    fn streaming_apps_and_foreground_call_apps_pause_without_microphone() {
        let obs = vec![proc("obs64.exe")];
        assert_eq!(
            active_pause(&obs, None, false),
            Some("a streaming or recording app is running")
        );
        let teams_bg = vec![proc("ms-teams.exe")];
        assert_eq!(
            active_pause(&teams_bg, Some(&fg("explorer.exe")), false),
            None,
            "an idle background Teams must not pause tracking"
        );
        assert_eq!(
            active_pause(&teams_bg, Some(&fg("ms-teams.exe")), false),
            Some("a call app is in the foreground")
        );
        let zoom = vec![proc("zoom.exe")];
        assert_eq!(
            active_pause(&zoom, Some(&fg("zoom.exe")), false),
            Some("a call app is in the foreground")
        );
    }

    #[test]
    fn ordinary_games_and_launchers_do_not_pause() {
        let entries = vec![proc("steam.exe"), proc("Hades2.exe"), proc("Code.exe")];
        assert_eq!(active_pause(&entries, Some(&fg("Hades2.exe")), false), None);
        assert!(is_streaming_process("Streamlabs OBS.exe"));
        assert!(is_streaming_process("XSplit.Core.exe"));
        assert!(!is_streaming_process("notepad.exe"));
        assert!(is_call_app("Discord.exe"));
    }
}
