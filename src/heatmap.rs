//! Weekday by hour play-rhythm heatmap from real saved sessions.

use crate::store::Session;
use crate::timeutil::parse_iso;

/// Seven rows Monday..Sunday and 24 columns local hours.
pub fn weekday_hour_heatmap(sessions: &[Session]) -> [[i64; 24]; 7] {
    let mut grid = [[0i64; 24]; 7];
    for session in sessions {
        if session.deleted || session.duration <= 0 {
            continue;
        }
        let Some(start) = parse_iso(&session.start) else {
            continue;
        };
        let end = start + chrono::Duration::seconds(session.duration);
        let mut cursor = start;
        while cursor < end {
            use chrono::{Datelike, Timelike};
            let local = cursor.with_timezone(&chrono::Local);
            let day = local.weekday().num_days_from_monday() as usize;
            let hour = local.hour() as usize;
            let to_hour_end = 3600 - i64::from(local.minute()) * 60 - i64::from(local.second());
            let remaining = (end - cursor).num_seconds().max(1);
            let slice = to_hour_end.clamp(1, remaining);
            grid[day][hour] += slice;
            cursor += chrono::Duration::seconds(slice);
        }
    }
    grid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heatmap_counts_real_hours_in_the_local_weekday_and_hour() {
        let mut local = chrono::Local::now();
        local -= chrono::Duration::days(local.weekday().num_days_from_monday() as i64);
        use chrono::Datelike;
        local = local
            .date_naive()
            .and_hms_opt(9, 0, 0)
            .unwrap()
            .and_local_timezone(chrono::Local)
            .single()
            .unwrap();
        let start = local.with_timezone(&chrono::Utc);
        let session = Session {
            id: "h".into(),
            game: "Heat".into(),
            start: crate::timeutil::format_iso(start),
            end: crate::timeutil::format_iso(start + chrono::Duration::minutes(90)),
            duration: 5400,
            ..Session::default()
        };
        let grid = weekday_hour_heatmap(&[session]);
        assert_eq!(grid[0][9], 3600);
        assert_eq!(grid[0][10], 1800);
        assert_eq!(
            grid.iter().map(|row| row.iter().sum::<i64>()).sum::<i64>(),
            5400
        );
        let deleted = Session {
            id: "d".into(),
            deleted: true,
            ..Session::default()
        };
        assert_eq!(
            weekday_hour_heatmap(&[deleted])
                .iter()
                .map(|row| row.iter().sum::<i64>())
                .sum::<i64>(),
            0
        );
    }
}
