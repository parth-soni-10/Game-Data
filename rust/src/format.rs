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
    if show_seconds && (hours > 0 || minutes > 0) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_formatting_is_consistent() {
        assert_eq!(fmt_duration(0, false), "0s");
        assert_eq!(fmt_duration(59, false), "59s");
        assert_eq!(fmt_duration(60, false), "1m");
        assert_eq!(fmt_duration(3600, false), "1h 00m");
        assert_eq!(fmt_duration(3661, false), "1h 01m");
        assert_eq!(fmt_duration(3661, true), "1h 01m 01s");
        assert_eq!(fmt_duration(61, true), "1m 01s");
        assert_eq!(fmt_duration(-5, false), "0s");
    }
}
