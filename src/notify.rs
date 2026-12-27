#[cfg(windows)]
pub fn notify(title: &str, message: &str) {
    use tauri_winrt_notification::{Duration, Toast};
    let _ = Toast::new(crate::shortcut::app_id())
        .title(title)
        .text1(message)
        .duration(Duration::Short)
        .show();
}

#[cfg(not(windows))]
pub fn notify(_title: &str, _message: &str) {}
