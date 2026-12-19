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
        assert_eq!(fmt_duration(0, true), "0s");
        assert_eq!(fmt_duration(45, true), "45s");
        assert_eq!(fmt_duration(60, true), "1m 00s");
        assert_eq!(fmt_duration(3600, true), "1h 00m 00s");
        assert_eq!(fmt_duration(3605, true), "1h 00m 05s");
        assert_eq!(fmt_duration(6190, true), "1h 43m 10s");
        assert_eq!(fmt_duration(10390, true), "2h 53m 10s");
        assert_eq!(fmt_duration(445507, true), "123h 45m 07s");
        assert_eq!(fmt_duration(-5, false), "0s");
    }
}
