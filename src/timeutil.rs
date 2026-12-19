use chrono::{DateTime, Local, LocalResult, NaiveDate, NaiveDateTime, TimeZone, Utc};

pub fn utcnow() -> DateTime<Utc> {
    Utc::now()
}

pub fn parse_iso(value: &str) -> Option<DateTime<Utc>> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(text) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(dt) = DateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f%z") {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S") {
        return Some(Utc.from_utc_datetime(&naive));
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S") {
        return Some(Utc.from_utc_datetime(&naive));
    }
    None
}

pub fn format_iso(dt: DateTime<Utc>) -> String {
    dt.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn local_date(dt: DateTime<Utc>) -> NaiveDate {
    dt.with_timezone(&Local).date_naive()
}

pub fn local_naive(dt: DateTime<Utc>) -> NaiveDateTime {
    dt.with_timezone(&Local).naive_local()
}

pub fn local_to_utc(naive: NaiveDateTime) -> Option<DateTime<Utc>> {
    match Local.from_local_datetime(&naive) {
        LocalResult::Single(dt) => Some(dt.with_timezone(&Utc)),
        LocalResult::Ambiguous(first, _second) => Some(first.with_timezone(&Utc)),
        // A DST spring-forward can skip local midnight. Use the first valid
        // local instant after the missing time so that day still gets bounds.
        LocalResult::None => {
            for minutes in 1..=180 {
                let candidate = naive + chrono::Duration::minutes(minutes);
                match Local.from_local_datetime(&candidate) {
                    LocalResult::Single(dt) => return Some(dt.with_timezone(&Utc)),
                    LocalResult::Ambiguous(first, _second) => {
                        return Some(first.with_timezone(&Utc))
                    }
                    LocalResult::None => {}
                }
            }
            None
        }
    }
}

pub fn local_midnight(date: NaiveDate) -> Option<DateTime<Utc>> {
    let naive = date.and_hms_opt(0, 0, 0)?;
    local_to_utc(naive)
}

pub fn next_local_midnight(date: NaiveDate) -> Option<DateTime<Utc>> {
    let next = date.succ_opt()?;
    local_midnight(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_iso_formats() {
        assert!(parse_iso("2026-01-01T00:00:00Z").is_some());
        assert!(parse_iso("2026-01-01T00:00:00+00:00").is_some());
        assert!(parse_iso("2026-01-01T00:00:00").is_some());
        assert!(parse_iso("2026-01-01 00:00:00").is_some());
        assert!(parse_iso("not a date").is_none());
        assert!(parse_iso("").is_none());
    }

    #[test]
    fn local_midnights_are_ordered() {
        let date = NaiveDate::from_ymd_opt(2026, 1, 1).expect("date");
        let start = local_midnight(date).expect("midnight");
        let next = next_local_midnight(date).expect("next midnight");
        assert!(next > start);
        assert!((next - start).num_hours() >= 23);
        assert!((next - start).num_hours() <= 25);
    }
}
