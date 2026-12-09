pub fn fmt_duration(seconds: i64, show_seconds: bool) -> String {
    let seconds = seconds.max(0);
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    let mut text = if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m")
    } else {
        format!("{secs}s")
    };
    if show_seconds && hours > 0 {
        text.push_str(&format!(" {secs:02}s"));
    } else if show_seconds && minutes > 0 {
        text.push_str(&format!(" {secs:02}s"));
    }
    text
}

pub fn fmt_hours_short(seconds: i64) -> String {
    format!("{:.1}h", seconds.max(0) as f64 / 3600.0)
}

pub fn fmt_hours(seconds: i64) -> String {
    format!("{:.1}", seconds.max(0) as f64 / 3600.0)
}
