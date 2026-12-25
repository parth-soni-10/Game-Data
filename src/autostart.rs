/// The autostart command passes this flag. A manual launch does not.
pub const MINIMIZED_FLAG: &str = "--minimized";

/// Only an autostart launch with `--minimized` may hide in the tray. A double
/// click, a shortcut or an update restart opens the dashboard window.
pub fn starts_minimized(args: &[String], setting_enabled: bool, show_key: bool) -> bool {
    args.iter().any(|arg| arg == MINIMIZED_FLAG) && setting_enabled && !show_key
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
pub fn supported() -> bool {
    true
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn supported() -> bool {
    false
}

#[cfg(windows)]
static ENABLED_CACHE: std::sync::Mutex<Option<(std::time::Instant, bool)>> =
    std::sync::Mutex::new(None);

#[cfg(windows)]
pub fn is_enabled() -> bool {
    use std::time::{Duration, Instant};

    if let Ok(guard) = ENABLED_CACHE.lock() {
        if let Some((checked, value)) = *guard {
            if checked.elapsed() < Duration::from_secs(2) {
                return value;
            }
        }
    }
    let value = read_enabled();
    if let Ok(mut guard) = ENABLED_CACHE.lock() {
        *guard = Some((Instant::now(), value));
    }
    value
}

#[cfg(windows)]
fn registered_value() -> Option<String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
        .ok()
        .and_then(|key| key.get_value::<String, _>("GameHours").ok())
}

#[cfg(windows)]
fn read_enabled() -> bool {
    registered_value()
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn autostart_file() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        std::path::PathBuf::from(home)
            .join("Library")
            .join("LaunchAgents")
            .join("com.gamehours.app.plist"),
    )
}

#[cfg(target_os = "linux")]
fn autostart_file() -> Option<std::path::PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".config"))
        })?;
    Some(config.join("autostart").join("gamehours.desktop"))
}

#[cfg(target_os = "macos")]
fn autostart_content(exe: &std::path::Path) -> String {
    let escaped = exe
        .display()
        .to_string()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n<key>Label</key><string>com.gamehours.app</string>\n<key>ProgramArguments</key>\n<array><string>{escaped}</string><string>{MINIMIZED_FLAG}</string></array>\n<key>RunAtLoad</key><true/>\n</dict>\n</plist>\n"
    )
}

#[cfg(target_os = "linux")]
fn desktop_exec_quote(exe: &std::path::Path) -> String {
    // Desktop Entry spec: inside double quotes only `"`, `` ` ``, `$` and `\`
    // need a backslash. Percent signs are doubled because `%` starts a field.
    let raw = exe.to_string_lossy();
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            '%' => out.push_str("%%"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

#[cfg(target_os = "linux")]
fn autostart_content(exe: &std::path::Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Game Hours\nExec={} {MINIMIZED_FLAG}\nX-GNOME-Autostart-enabled=true\nTerminal=false\n",
        desktop_exec_quote(exe)
    )
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn is_enabled() -> bool {
    autostart_file().map(|path| path.exists()).unwrap_or(false)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn ensure_current_exe() -> bool {
    let Some(file) = autostart_file() else {
        return false;
    };
    if !file.exists() {
        return false;
    }
    let current = std::env::current_exe().unwrap_or_default();
    let content = std::fs::read_to_string(&file).unwrap_or_default();
    if content == autostart_content(&current) {
        true
    } else {
        set_enabled(true)
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn set_enabled(enabled: bool) -> bool {
    let Some(file) = autostart_file() else {
        return false;
    };
    if !enabled {
        let _ = std::fs::remove_file(&file);
        return true;
    }
    let exe = std::env::current_exe().unwrap_or_default();
    if let Some(parent) = file.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    std::fs::write(&file, autostart_content(&exe)).is_ok()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn is_enabled() -> bool {
    false
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn ensure_current_exe() -> bool {
    false
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn set_enabled(_enabled: bool) -> bool {
    false
}

#[cfg(any(windows, test))]
pub fn windows_launch_command(exe: &std::path::Path) -> String {
    format!("\"{}\" {MINIMIZED_FLAG}", exe.display())
}

#[cfg(windows)]
pub fn ensure_current_exe() -> bool {
    let Some(registered) = registered_value() else {
        return false;
    };
    let current = windows_launch_command(&std::env::current_exe().unwrap_or_default());
    if registered.trim() == current {
        true
    } else {
        set_enabled(true)
    }
}

/// True when the exe lives in a build/temp folder, where autostart is fragile.
pub fn temporary_location() -> bool {
    std::env::current_exe()
        .map(|path| {
            let text = path.to_string_lossy().replace('\\', "/").to_lowercase();
            text.contains("/target/")
                || text.contains("/temp/")
                || text.contains("/appdata/local/temp/")
        })
        .unwrap_or(false)
}

#[cfg(windows)]
pub fn set_enabled(enabled: bool) -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
    use winreg::RegKey;
    // The Run key may not exist yet on a fresh profile: create it when
    // enabling, and treat a missing key as "already off" when disabling.
    let opened = if enabled {
        RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey_with_flags(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                KEY_SET_VALUE | KEY_QUERY_VALUE,
            )
            .map(|(key, _)| key)
    } else {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            KEY_SET_VALUE | KEY_QUERY_VALUE,
        )
    };
    let Ok(key) = opened else {
        return !enabled;
    };
    if enabled {
        let exe = std::env::current_exe().unwrap_or_default();
        let command = windows_launch_command(&exe);
        let result = key.set_value("GameHours", &command).is_ok();
        if let Ok(mut cache) = ENABLED_CACHE.lock() {
            *cache = None;
        }
        result
    } else {
        let _ = key.delete_value("GameHours");
        if let Ok(mut cache) = ENABLED_CACHE.lock() {
            *cache = None;
        }
        true
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
    use winreg::RegKey;

    struct Restore(Option<String>);

    impl Drop for Restore {
        fn drop(&mut self) {
            if let Ok((key, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey_with_flags(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                KEY_SET_VALUE | KEY_QUERY_VALUE,
            ) {
                match &self.0 {
                    Some(value) => {
                        let _ = key.set_value("GameHours", value);
                    }
                    None => {
                        let _ = key.delete_value("GameHours");
                    }
                }
            }
            if let Ok(mut cache) = ENABLED_CACHE.lock() {
                *cache = None;
            }
        }
    }

    #[test]
    fn autostart_round_trip_restores_previous_value() {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey_with_flags(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                KEY_SET_VALUE | KEY_QUERY_VALUE,
            )
            .expect("run key");
        let previous = key.get_value::<String, _>("GameHours").ok();
        let _restore = Restore(previous);
        assert!(set_enabled(true));
        assert!(is_enabled());
        let value = registered_value().expect("run value");
        assert!(value.ends_with(" --minimized"), "{value}");
        assert!(set_enabled(false));
        assert!(!is_enabled());
    }
}

#[cfg(test)]
mod launch_tests {
    use super::*;

    fn args(flag: bool) -> Vec<String> {
        let mut items = vec!["gamehours.exe".to_string()];
        if flag {
            items.push(MINIMIZED_FLAG.to_string());
        }
        items
    }

    #[test]
    fn a_manual_launch_always_shows_the_dashboard() {
        assert!(!starts_minimized(&args(false), true, false));
        assert!(!starts_minimized(&args(false), false, false));
        assert!(!starts_minimized(&args(false), true, true));
    }

    #[test]
    fn only_the_autostart_flag_starts_in_the_tray_when_the_setting_is_on() {
        assert!(starts_minimized(&args(true), true, false));
        assert!(!starts_minimized(&args(true), false, false));
        assert!(!starts_minimized(&args(true), true, true));
    }

    #[test]
    fn windows_autostart_command_requests_a_minimized_start() {
        let command = windows_launch_command(std::path::Path::new(
            r"C:\Users\Example\AppData\Local\GameHours\gamehours.exe",
        ));
        assert_eq!(
            command,
            r#""C:\Users\Example\AppData\Local\GameHours\gamehours.exe" --minimized"#
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_autostart_command_requests_a_minimized_start() {
        let content = autostart_content(std::path::Path::new("/opt/Game Hours/gamehours"));
        assert!(content.contains("Exec=\"/opt/Game Hours/gamehours\" --minimized"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_autostart_quotes_special_paths_for_desktop_entry() {
        let quoted = desktop_exec_quote(std::path::Path::new("/home/a b/$100%/game\"x"));
        assert_eq!(quoted, "\"/home/a b/\\$100%%/game\\\"x\"");
        assert!(!quoted.contains('\n'));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_autostart_command_requests_a_minimized_start() {
        let content = autostart_content(std::path::Path::new("/Applications/Game Hours.app"));
        assert!(content
            .contains("<string>/Applications/Game Hours.app</string><string>--minimized</string>"));
    }
}
