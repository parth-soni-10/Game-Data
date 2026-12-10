#[cfg(windows)]
pub fn supported() -> bool {
    true
}

#[cfg(not(windows))]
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

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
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

#[cfg(not(windows))]
pub fn ensure_current_exe() -> bool {
    false
}

/// True when the exe lives in a build/temp folder, where autostart is fragile.
pub fn temporary_location() -> bool {
    std::env::current_exe()
        .map(|path| {
            let text = path.to_string_lossy().to_lowercase();
            text.contains("\\target\\")
                || text.contains("\\temp\\")
                || text.contains("\\appdata\\local\\temp\\")
        })
        .unwrap_or(false)
}

#[cfg(windows)]
pub fn set_enabled(enabled: bool) -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
    use winreg::RegKey;
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
        KEY_SET_VALUE | KEY_QUERY_VALUE,
    ) else {
        return false;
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

#[cfg(not(windows))]
pub fn set_enabled(_enabled: bool) -> bool {
    false
}
