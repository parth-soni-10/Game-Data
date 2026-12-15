//! Windows Start Menu shortcut / AppUserModelID support.
//!
//! Toasts are only allowed to use a custom AUMID when a Start Menu shortcut
//! carries that AUMID. We create one on first run and fall back to the
//! PowerShell AUMID (which always works) if anything fails.

#[cfg(windows)]
pub const APP_ID: &str = "GameHours";

#[cfg(windows)]
pub fn ensure_ready() {
    if let Err(err) = ensure_shortcut() {
        log::warn!("could not create Start Menu shortcut: {err}");
    }
}

#[cfg(not(windows))]
pub fn ensure_ready() {}

#[cfg(windows)]
pub fn app_id() -> &'static str {
    use std::sync::OnceLock;
    static APP: OnceLock<&'static str> = OnceLock::new();
    APP.get_or_init(|| {
        if ensure_shortcut().is_ok() {
            APP_ID
        } else {
            "Microsoft.Windows.PowerShell"
        }
    })
}

#[cfg(windows)]
fn ensure_shortcut() -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    use windows::core::{Interface, PCWSTR};
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| "APPDATA is not set".to_string())?;
    let link_path = std::path::PathBuf::from(appdata)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Game Hours.lnk");
    let exe_wide = exe
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let link_wide = link_path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|err| err.to_string())?;
        link.SetPath(PCWSTR(exe_wide.as_ptr()))
            .map_err(|err| err.to_string())?;
        let store: IPropertyStore = link.cast().map_err(|err| err.to_string())?;
        let value = PROPVARIANT::from(APP_ID);
        store
            .SetValue(&PKEY_AppUserModel_ID, &value as *const _)
            .map_err(|err| err.to_string())?;
        store.Commit().map_err(|err| err.to_string())?;
        let persist: IPersistFile = link.cast().map_err(|err| err.to_string())?;
        persist
            .Save(PCWSTR(link_wide.as_ptr()), true)
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}
