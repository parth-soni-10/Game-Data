use std::collections::{HashMap, HashSet};

use sysinfo::{ProcessesToUpdate, System};

#[derive(Clone, Debug)]
pub struct ProcEntry {
    pub pid: u32,
    pub name: String,
    pub exe: String,
    pub memory: u64,
    pub cpu: f32,
    pub start_time: u64,
    pub parent_pid: Option<u32>,
    /// Full command line when the OS exposes it. Empty when unavailable.
    pub command_line: String,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub by_name: HashMap<String, HashSet<u32>>,
    pub paths: Vec<String>,
    pub entries: Vec<ProcEntry>,
    pub foreground: Option<Foreground>,
    pub idle_seconds: u64,
}

#[derive(Clone, Debug)]
pub struct Foreground {
    pub name: String,
    pub exe: String,
}

pub fn scan(system: &mut System) -> Snapshot {
    system.refresh_processes(ProcessesToUpdate::All, true);
    let mut snapshot = Snapshot::default();
    let own_pid = std::process::id();
    for (pid, process) in system.processes() {
        let pid = pid.as_u32();
        if pid == own_pid {
            continue;
        }
        let name = process.name().to_string_lossy().to_string();
        if name.trim().is_empty() {
            continue;
        }
        let exe = process
            .exe()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        snapshot
            .by_name
            .entry(name.to_lowercase())
            .or_default()
            .insert(pid);
        if !exe.is_empty() {
            snapshot.paths.push(exe.clone());
        }
        let command_line = process
            .cmd()
            .iter()
            .map(|part| part.to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join(" ");
        snapshot.entries.push(ProcEntry {
            pid,
            name,
            exe,
            memory: process.memory(),
            cpu: process.cpu_usage(),
            start_time: process.start_time(),
            parent_pid: process.parent().map(|pid| pid.as_u32()),
            command_line,
        });
    }
    snapshot.idle_seconds = system_idle_seconds();
    if let Some(pid) = foreground_pid() {
        if let Some(entry) = snapshot.entries.iter().find(|entry| entry.pid == pid) {
            snapshot.foreground = Some(Foreground {
                name: entry.name.clone(),
                exe: entry.exe.clone(),
            });
        }
    }
    snapshot
}

/// Parse `_NET_ACTIVE_WINDOW` style xprop output: `... # 0x3a00007, ...`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_xprop_window_id(text: &str) -> Option<String> {
    let hash = text.split_once('#')?.1.trim_start();
    let id: String = hash
        .chars()
        .take_while(|ch| ch.is_ascii_hexdigit() || *ch == 'x' || *ch == 'X')
        .collect();
    id.starts_with("0x").then_some(id)
}

/// Parse `_NET_WM_PID(CARDINAL) = 1234` xprop output.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_xprop_pid(text: &str) -> Option<u32> {
    let value = text.split_once('=')?.1.trim();
    let digits: String = value.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    digits.parse().ok().filter(|pid| *pid != 0)
}

#[cfg(windows)]
fn foreground_pid() -> Option<u32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            None
        } else {
            Some(pid)
        }
    }
}

/// Active window on Linux. X11 and XWayland answer through xdotool or xprop.
/// A pure Wayland session has no portable active-window query, so this
/// returns None there and focus-only tracking stays off (never a fake match).
#[cfg(target_os = "linux")]
fn foreground_pid() -> Option<u32> {
    if let Ok(output) = std::process::Command::new("xdotool")
        .args(["getactivewindow", "getwindowpid"])
        .output()
    {
        if output.status.success() {
            if let Ok(pid) = String::from_utf8_lossy(&output.stdout)
                .trim()
                .parse::<u32>()
            {
                if pid != 0 {
                    return Some(pid);
                }
            }
        }
    }
    // Fallback for systems with xprop but without xdotool.
    let active = std::process::Command::new("xprop")
        .args(["-root", "_NET_ACTIVE_WINDOW"])
        .output()
        .ok()?;
    let window = parse_xprop_window_id(&String::from_utf8_lossy(&active.stdout))?;
    let pid = std::process::Command::new("xprop")
        .args(["-id", &window, "_NET_WM_PID"])
        .output()
        .ok()?;
    parse_xprop_pid(&String::from_utf8_lossy(&pid.stdout))
}

/// Active window on macOS through System Events. Without the Automation or
/// Accessibility permission macOS returns an error; in that case this is
/// None and focus-only tracking stays off rather than guessing.
#[cfg(target_os = "macos")]
fn foreground_pid() -> Option<u32> {
    let output = std::process::Command::new("osascript")
        .args([
            "-e",
            "tell application \"System Events\" to get unix id of first process whose frontmost is true",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|pid| *pid != 0)
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn foreground_pid() -> Option<u32> {
    None
}

#[cfg(windows)]
fn system_idle_seconds() -> u64 {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    unsafe {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut info) == 0 {
            return 0;
        }
        (GetTickCount().wrapping_sub(info.dwTime) / 1000) as u64
    }
}

/// Idle time on Linux from xprintidle (X11/XWayland). A Wayland session
/// without XWayland has no portable idle query, so this returns 0 and the
/// idle pause does not fire; it never invents idle time.
#[cfg(target_os = "linux")]
fn system_idle_seconds() -> u64 {
    let Ok(output) = std::process::Command::new("xprintidle").output() else {
        return 0;
    };
    if !output.status.success() {
        return 0;
    }
    parse_idle_millis(&String::from_utf8_lossy(&output.stdout))
}

/// Parse xprintidle output in milliseconds to whole seconds.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_idle_millis(text: &str) -> u64 {
    text.trim().parse::<u64>().map(|ms| ms / 1000).unwrap_or(0)
}

#[cfg(target_os = "macos")]
fn system_idle_seconds() -> u64 {
    let Ok(output) = std::process::Command::new("ioreg")
        .args(["-c", "IOHIDSystem"])
        .output()
    else {
        return 0;
    };
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        if let Some((_, value)) = line.split_once("HIDIdleTime") {
            let digits: String = value.chars().filter(|ch| ch.is_ascii_digit()).collect();
            if let Ok(nanos) = digits.parse::<u64>() {
                return nanos / 1_000_000_000;
            }
        }
    }
    0
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn system_idle_seconds() -> u64 {
    0
}

pub fn current_snapshot() -> Snapshot {
    let Ok(mut system) = System::new() else {
        log::warn!("could not create the process list");
        return Snapshot::default();
    };
    scan(&mut system)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xprop_helpers_read_real_x11_output() {
        assert_eq!(
            parse_xprop_window_id("_NET_ACTIVE_WINDOW(WINDOW): window id # 0x3a00007, 0x0"),
            Some("0x3a00007".into())
        );
        assert_eq!(parse_xprop_window_id("no window"), None);
        assert_eq!(parse_xprop_pid("_NET_WM_PID(CARDINAL) = 4242"), Some(4242));
        assert_eq!(parse_xprop_pid("_NET_WM_PID:  not found."), None);
    }

    #[test]
    fn idle_millis_convert_to_seconds_and_bad_text_is_zero() {
        assert_eq!(parse_idle_millis("30500\n"), 30);
        assert_eq!(parse_idle_millis("0"), 0);
        assert_eq!(parse_idle_millis("not a number"), 0);
    }
}
