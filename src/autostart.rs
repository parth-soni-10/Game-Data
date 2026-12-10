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
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n<key>Label</key><string>com.gamehours.app</string>\n<key>ProgramArguments</key>\n<array><string>{escaped}</string></array>\n<key>RunAtLoad</key><true/>\n</dict>\n</plist>\n"
    )
}

#[cfg(target_os = "linux")]
fn autostart_content(exe: &std::path::Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Game Hours\nExec=\"{}\"\nX-GNOME-Autostart-enabled=true\nTerminal=false\n",
        exe.display()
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
    if content.contains(&current.display().to_string()) {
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

#[cfg(windows)]
pub fn ensure_current_exe() -> bool {
    let Some(registered) = registered_value() else {
        return false;
    };
    let current = format!(
        "\"{}\"",
        std::env::current_exe().unwrap_or_default().display()
    );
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
        let command = format!("\"{}\"", exe.display());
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
        assert!(set_enabled(false));
        assert!(!is_enabled());
    }
}
