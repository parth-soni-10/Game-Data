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

#[cfg(not(any(windows, target_os = "macos")))]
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

#[cfg(not(any(windows, target_os = "macos")))]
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
