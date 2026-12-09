#[cfg(windows)]
pub fn supported() -> bool {
    true
}

#[cfg(not(windows))]
pub fn supported() -> bool {
    false
}

#[cfg(windows)]
pub fn is_enabled() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
        .ok()
        .and_then(|key| key.get_value::<String, _>("GameHours").ok())
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
}

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    false
}

#[cfg(windows)]
pub fn set_enabled(enabled: bool) -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS};
    use winreg::RegKey;
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
        KEY_ALL_ACCESS,
    ) else {
        return false;
    };
    if enabled {
        let exe = std::env::current_exe().unwrap_or_default();
        let command = format!("\"{}\"", exe.display());
        key.set_value("GameHours", &command).is_ok()
    } else {
        let _ = key.delete_value("GameHours");
        true
    }
}

#[cfg(not(windows))]
pub fn set_enabled(_enabled: bool) -> bool {
    false
}
