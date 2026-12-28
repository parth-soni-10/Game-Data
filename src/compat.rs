//! Install compatibility check: Windows version and required runtime.
//!
//! Game Hours is a native egui desktop app, so it needs no WebView2 runtime
//! and no separate .NET/Visual C++ runtime. It needs Windows 10 or 11.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowsVersion {
    pub major: u32,
    pub minor: u32,
    pub build: u32,
    pub product: String,
}

pub fn parse_version(product: &str, major: u32, minor: u32, build: u32) -> WindowsVersion {
    WindowsVersion {
        major,
        minor,
        build,
        product: product.trim().to_string(),
    }
}

/// Windows 10 (build 10240) and every later Windows release are supported.
pub fn is_supported(version: &WindowsVersion) -> bool {
    version.major > 10 || (version.major == 10 && version.build >= 10240)
}

/// One clear fix when the Windows version is too old, or None when supported.
pub fn compatibility_fix(version: &WindowsVersion) -> Option<String> {
    if is_supported(version) {
        return None;
    }
    let name = if version.product.is_empty() {
        format!(
            "Windows {}.{} (build {})",
            version.major, version.minor, version.build
        )
    } else {
        version.product.clone()
    };
    Some(format!(
        "{name} is not supported. Game Hours needs Windows 10 or 11 (build 10240 or later). Update Windows, then open Game Hours again. No WebView2 or extra runtime is needed."
    ))
}

#[cfg(windows)]
pub fn current() -> WindowsVersion {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let Ok(key) = key else {
        return parse_version("Windows", 10, 0, 19045);
    };
    let product: String = key
        .get_value("ProductName")
        .unwrap_or_else(|_| "Windows".into());
    let build = key
        .get_value::<String, _>("CurrentBuildNumber")
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0);
    let major = key
        .get_value::<u32, _>("CurrentMajorVersionNumber")
        .unwrap_or(10);
    let minor = key
        .get_value::<u32, _>("CurrentMinorVersionNumber")
        .unwrap_or(0);
    parse_version(&product, major, minor, build)
}

#[cfg(not(windows))]
pub fn current() -> WindowsVersion {
    parse_version("Windows", 10, 0, 19045)
}

/// Startup notice shown in the app when this Windows version is unsupported.
pub fn compatibility_notice() -> Option<String> {
    compatibility_fix(&current())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_10_and_11_are_supported_and_older_windows_gets_one_clear_fix() {
        let win10 = parse_version("Windows 10 Pro", 10, 0, 19045);
        assert!(is_supported(&win10));
        assert_eq!(compatibility_fix(&win10), None);
        let win11 = parse_version("Windows 11 Home", 10, 0, 26100);
        assert!(is_supported(&win11));
        let win81 = parse_version("Windows 8.1", 6, 3, 9600);
        assert!(!is_supported(&win81));
        let fix = compatibility_fix(&win81).expect("fix");
        assert!(fix.contains("Windows 8.1"));
        assert!(fix.contains("Windows 10 or 11"));
        assert!(fix.contains("No WebView2"));
        let no_product = parse_version("", 6, 1, 7601);
        assert!(compatibility_fix(&no_product)
            .unwrap()
            .contains("Windows 6.1"));
        assert_eq!(
            parse_version(" Windows 11 ", 10, 0, 26100).product,
            "Windows 11"
        );
    }
}
