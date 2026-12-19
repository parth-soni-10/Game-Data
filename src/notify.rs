#[cfg(windows)]
pub fn notify(title: &str, message: &str) {
    use tauri_winrt_notification::{Duration, Toast};
    let _ = Toast::new(crate::shortcut::app_id())
        .title(title)
        .text1(message)
        .duration(Duration::Short)
        .show();
}

#[cfg(target_os = "macos")]
pub fn notify(title: &str, message: &str) {
    fn escape(text: &str) -> String {
        text.replace('\\', "\\\\").replace('"', "\\\"")
    }
    let script = format!(
        "display notification \"{}\" with title \"{}\"",
        escape(message),
        escape(title)
    );
    let _ = std::process::Command::new("osascript")
        .args(["-e", script.as_str()])
        .output();
}

#[cfg(target_os = "linux")]
pub fn notify(title: &str, message: &str) {
    let _ = std::process::Command::new("notify-send")
        .arg(title)
        .arg(message)
        .output();
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn notify(_title: &str, _message: &str) {}
