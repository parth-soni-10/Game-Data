#[cfg(windows)]
pub fn notify(title: &str, message: &str) {
    use winrt_notification::{Duration, Toast};
    let _ = Toast::new(Toast::POWERSHELL_APP_ID)
        .title(title)
        .text1(message)
        .duration(Duration::Short)
        .show();
}

#[cfg(not(windows))]
pub fn notify(_title: &str, _message: &str) {}
