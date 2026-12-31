//! The yearly wrapped, built only from the local sessions on this PC.
//! Every value comes from real recorded sessions in the year 2026
//! (1 January to 31 December). Missing or zero values stay absent; nothing
//! is filled in or shown as 0.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;

use crate::aggregate::clipped_seconds;
use crate::store::Session;
use crate::timeutil::{local_date, parse_iso};

pub const WRAPPED_YEAR: i32 = 2026;
/// The film runs 32 seconds, like the website film. All motion settles by
/// about 18 seconds, then the finished poster holds.
pub const WRAPPED_DURATION: f32 = 32.0;
pub const WRAPPED_FPS: u32 = 30;

const MAX_GAME_CHARS: usize = 80;

/// One user's real wrapped values for one year.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WrappedData {
    pub year: i32,
    pub total_seconds: i64,
    pub top_game: Option<(String, i64)>,
    pub games_played: Option<usize>,
    pub sessions: Option<usize>,
    pub longest_streak: Option<usize>,
    /// Busiest month name ("March") and its real seconds.
    pub busiest: Option<(String, i64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentencePart {
    pub text: String,
    pub highlight: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrappedStat {
    pub key: &'static str,
    pub value: String,
    pub label: &'static str,
    pub spoken: &'static str,
}

pub(crate) fn clean_text(value: &str, max_chars: usize) -> String {
    let collapsed = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    // Cut at a word boundary when one is close, so a long game name does not
    // end in the middle of a word.
    let head: String = collapsed
        .chars()
        .take(max_chars.saturating_sub(1))
        .collect();
    let cut = match head.rfind(' ') {
        Some(index) if index >= max_chars / 2 => &head[..index],
        _ => head.as_str(),
    };
    format!("{}…", cut.trim_end())
}

fn whole(value: i64) -> i64 {
    value.max(0)
}

/// Real play time in the given year, plus the games, session count, longest
/// run of consecutive local days with play time, and busiest month.
/// Returns None when the user has no play time in that year.
pub fn build_wrapped(records: &[Session], year: i32) -> Option<WrappedData> {
    let start = NaiveDate::from_ymd_opt(year, 1, 1)?;
    let end = NaiveDate::from_ymd_opt(year, 12, 31)?;
    // Time is clipped to the exact local days of this year, so a session that
    // crosses New Year counts only the part inside the year.
    let mut total_seconds = 0i64;
    let mut month_seconds = [0i64; 12];
    let mut game_map: BTreeMap<String, i64> = BTreeMap::new();
    let mut sessions = 0usize;
    let mut play_days: BTreeSet<NaiveDate> = BTreeSet::new();

    for record in records.iter().filter(|record| !record.deleted) {
        let seconds = clipped_seconds(record, start, end).max(0);
        if seconds <= 0 {
            continue;
        }
        sessions += 1;
        total_seconds += seconds;
        for (index, slot) in month_seconds.iter_mut().enumerate() {
            let month = index as u32 + 1;
            let month_start = NaiveDate::from_ymd_opt(year, month, 1)?;
            let month_end = if month == 12 {
                end
            } else {
                NaiveDate::from_ymd_opt(year, month + 1, 1)? - chrono::Duration::days(1)
            };
            *slot += clipped_seconds(record, month_start, month_end).max(0);
        }
        let name = clean_text(&record.game, MAX_GAME_CHARS);
        if !name.is_empty() {
            *game_map.entry(name).or_insert(0) += seconds;
        }
        let (Some(rec_start), Some(rec_end)) = (parse_iso(&record.start), parse_iso(&record.end))
        else {
            continue;
        };
        let mut day = local_date(rec_start).max(start);
        let last = local_date(rec_end).min(end);
        let mut guard = 0;
        while day <= last && guard < 400 {
            if clipped_seconds(record, day, day) > 0 {
                play_days.insert(day);
            }
            day += chrono::Duration::days(1);
            guard += 1;
        }
    }

    let mut games: Vec<(String, i64)> = game_map.into_iter().collect();
    games.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let top_game = games.first().cloned();

    let mut longest_streak = 0usize;
    let mut run = 0usize;
    let mut previous: Option<NaiveDate> = None;
    for day in &play_days {
        run = if previous
            .map(|p| *day == p + chrono::Duration::days(1))
            .unwrap_or(false)
        {
            run + 1
        } else {
            1
        };
        longest_streak = longest_streak.max(run);
        previous = Some(*day);
    }

    let mut busiest: Option<(String, i64)> = None;
    for (index, seconds) in month_seconds.iter().enumerate() {
        if *seconds > 0
            && busiest
                .as_ref()
                .map(|(_, best)| *seconds > *best)
                .unwrap_or(true)
        {
            let month = index as u32 + 1;
            let label = NaiveDate::from_ymd_opt(year, month, 1)?
                .format("%B")
                .to_string();
            busiest = Some((label, *seconds));
        }
    }

    if total_seconds <= 0 {
        return None;
    }
    Some(WrappedData {
        year,
        total_seconds: whole(total_seconds),
        top_game,
        games_played: (!games.is_empty()).then_some(games.len()),
        sessions: (sessions > 0).then_some(sessions),
        longest_streak: (longest_streak > 0).then_some(longest_streak),
        busiest,
    })
}

/// The wrapped for 2026 from all local sessions.
pub fn build_2026(records: &[Session]) -> Option<WrappedData> {
    build_wrapped(records, WRAPPED_YEAR)
}

/// Big counted total as (number, unit) parts: "412h 30m", "45m" or "38s".
/// Minutes are two digits when hours are shown.
pub fn total_parts(total_seconds: i64) -> Vec<(String, &'static str)> {
    let total = whole(total_seconds);
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        vec![(h.to_string(), "h"), (format!("{m:02}"), "m")]
    } else if m > 0 {
        vec![(m.to_string(), "m")]
    } else {
        vec![(s.to_string(), "s")]
    }
}

/// Short real duration used in the sentence and the transcript.
pub fn short_duration(total_seconds: i64) -> String {
    let total = whole(total_seconds);
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m")
    } else {
        format!("{s}s")
    }
}

/// The plain sentence, split into plain and highlighted parts. The top game
/// is marked without building any markup.
pub fn sentence_parts(data: &WrappedData) -> Vec<SentencePart> {
    let plain = |text: String| SentencePart {
        text,
        highlight: false,
    };
    let game = data.top_game.as_ref().map(|(name, _)| name.as_str());
    let month = data.busiest.as_ref().map(|(month, _)| month.as_str());
    match (game, month) {
        (Some(game), Some(month)) => {
            let month_time = short_duration(data.busiest.as_ref().map(|(_, s)| *s).unwrap_or(0));
            vec![
                plain("You kept coming back to ".into()),
                SentencePart {
                    text: game.to_string(),
                    highlight: true,
                },
                plain(format!(
                    ", and {month} was your busiest month at {month_time}."
                )),
            ]
        }
        (Some(game), None) => vec![
            plain("You kept coming back to ".into()),
            SentencePart {
                text: game.to_string(),
                highlight: true,
            },
            plain(".".into()),
        ],
        (None, Some(month)) => {
            let month_time = short_duration(data.busiest.as_ref().map(|(_, s)| *s).unwrap_or(0));
            vec![plain(format!(
                "{month} was your busiest month at {month_time}."
            ))]
        }
        (None, None) => vec![plain(format!(
            "You put {} into {}.",
            short_duration(data.total_seconds),
            data.year
        ))],
    }
}

pub fn sentence_text(data: &WrappedData) -> String {
    sentence_parts(data)
        .into_iter()
        .map(|part| part.text)
        .collect()
}

/// Three-stat row: only stats with a real value, in the fixed order.
pub fn wrapped_stats(data: &WrappedData) -> Vec<WrappedStat> {
    let mut stats = Vec::new();
    if let Some(games) = data.games_played.filter(|value| *value > 0) {
        stats.push(WrappedStat {
            key: "games",
            value: games.to_string(),
            label: "GAMES PLAYED",
            spoken: "Games played",
        });
    }
    if let Some(sessions) = data.sessions.filter(|value| *value > 0) {
        stats.push(WrappedStat {
            key: "sessions",
            value: sessions.to_string(),
            label: "SESSIONS",
            spoken: "Sessions",
        });
    }
    if let Some(streak) = data.longest_streak.filter(|value| *value > 0) {
        stats.push(WrappedStat {
            key: "streak",
            value: streak.to_string(),
            label: "DAYS IN A ROW",
            spoken: "Longest streak, days in a row",
        });
    }
    stats
}

/// Real whole-percent share of the year spent in the top game, for example
/// `83`. None when there is no top game or the share rounds to zero, so the
/// film never shows a 0% or an invented share.
pub fn top_game_share(data: &WrappedData) -> Option<u32> {
    let (_, seconds) = data.top_game.as_ref()?;
    if data.total_seconds <= 0 || *seconds <= 0 {
        return None;
    }
    let share = ((*seconds as f64 / data.total_seconds as f64) * 100.0).round() as u32;
    (share > 0).then_some(share.min(100))
}

/// Closing sign-off for the film, built only from real values, for example
/// "27 sessions. 4 games. 6 days in a row." Missing or zero values are left
/// out. When no stat is present it falls back to the real total.
pub fn closing_line(data: &WrappedData) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(sessions) = data.sessions.filter(|value| *value > 0) {
        parts.push(format!(
            "{sessions} {}.",
            if sessions == 1 { "session" } else { "sessions" }
        ));
    }
    if let Some(games) = data.games_played.filter(|value| *value > 0) {
        parts.push(format!(
            "{games} {}.",
            if games == 1 { "game" } else { "games" }
        ));
    }
    if let Some(streak) = data.longest_streak.filter(|value| *value > 0) {
        parts.push(format!(
            "{streak} {} in a row.",
            if streak == 1 { "day" } else { "days" }
        ));
    }
    if parts.is_empty() {
        return format!("{} in {}.", short_duration(data.total_seconds), data.year);
    }
    parts.join(" ")
}

/// Plain text version for screen readers and the page transcript.
pub fn wrapped_text(data: &WrappedData) -> String {
    let mut lines = Vec::new();
    lines.push(format!("Your {} wrapped", data.year));
    lines.push(format!(
        "Total play time: {}",
        short_duration(data.total_seconds)
    ));
    lines.push(sentence_text(data));
    let mut facts = Vec::new();
    if let Some((name, seconds)) = &data.top_game {
        facts.push(format!("Top game: {} ({})", name, short_duration(*seconds)));
    }
    if let Some(games) = data.games_played {
        facts.push(format!("Games played: {games}"));
    }
    if let Some(sessions) = data.sessions {
        facts.push(format!("Sessions: {sessions}"));
    }
    if let Some(streak) = data.longest_streak {
        facts.push(format!(
            "Longest streak: {streak} {} in a row",
            if streak == 1 { "day" } else { "days" }
        ));
    }
    if let Some((month, seconds)) = &data.busiest {
        facts.push(format!(
            "Busiest month: {} ({})",
            month,
            short_duration(*seconds)
        ));
    }
    lines.push(facts.join(" · "));
    lines.push("gamehours.pages.dev".into());
    lines.join("\n")
}

/// File name base for the saved clip and still.
pub fn file_base() -> String {
    format!("gamehours-wrapped-{WRAPPED_YEAR}")
}

/// Which scene plays at this time, for the scrubber caption.
pub fn scene_label(time: f32) -> &'static str {
    let t = time.clamp(0.0, WRAPPED_DURATION);
    if t < 10.0 {
        "Your total"
    } else if t < 14.4 {
        "The sentence"
    } else if t < 17.4 {
        "The numbers"
    } else {
        "Your wrapped"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeutil::{format_iso, local_midnight};
    use serde_json::Map;

    fn record(game: &str, start: chrono::DateTime<chrono::Utc>, hours: i64) -> Session {
        let end = start + chrono::Duration::hours(hours);
        Session {
            id: uuid::Uuid::new_v4().simple().to_string(),
            game: game.into(),
            start: format_iso(start),
            end: format_iso(end),
            duration: (end - start).num_seconds(),
            deleted: false,
            extra: Map::new(),
        }
    }

    fn day(year: i32, month: u32, day: u32, hour: u32) -> chrono::DateTime<chrono::Utc> {
        let date = NaiveDate::from_ymd_opt(year, month, day).expect("date");
        local_midnight(date).expect("midnight") + chrono::Duration::hours(hour as i64)
    }

    #[test]
    fn zero_sessions_has_no_wrapped() {
        assert_eq!(build_2026(&[]), None);
        let deleted = Session {
            id: "gone".into(),
            game: "Game".into(),
            start: format_iso(day(2026, 3, 1, 10)),
            end: format_iso(day(2026, 3, 1, 11)),
            duration: 3600,
            deleted: true,
            extra: Map::new(),
        };
        assert_eq!(build_2026(&[deleted]), None);
        // Only play from another year gives no 2026 wrapped.
        let old = record("Old Game", day(2025, 6, 1, 10), 5);
        assert_eq!(build_2026(&[old]), None);
    }

    #[test]
    fn one_game_one_session_gives_real_values() {
        let records = vec![record("Hades II", day(2026, 3, 14, 20), 3)];
        let data = build_2026(&records).expect("wrapped");
        assert_eq!(data.year, 2026);
        assert_eq!(data.total_seconds, 3 * 3600);
        assert_eq!(data.top_game, Some(("Hades II".into(), 3 * 3600)));
        assert_eq!(data.games_played, Some(1));
        assert_eq!(data.sessions, Some(1));
        assert_eq!(data.longest_streak, Some(1));
        assert_eq!(data.busiest, Some(("March".into(), 3 * 3600)));
        assert_eq!(
            total_parts(data.total_seconds),
            vec![("3".into(), "h"), ("00".into(), "m")]
        );
        assert_eq!(
            sentence_text(&data),
            "You kept coming back to Hades II, and March was your busiest month at 3h 00m."
        );
        let stats = wrapped_stats(&data);
        assert_eq!(
            stats.iter().map(|stat| stat.label).collect::<Vec<_>>(),
            vec!["GAMES PLAYED", "SESSIONS", "DAYS IN A ROW"]
        );
        assert_eq!(stats[2].value, "1");
    }

    #[test]
    fn missing_values_are_left_out_not_zeroed() {
        // A month with no play and no streak above 0 is not shown. A one-hour
        // session only has a top game, games played, sessions and a streak.
        let data = WrappedData {
            year: 2026,
            total_seconds: 38,
            top_game: None,
            games_played: None,
            sessions: None,
            longest_streak: None,
            busiest: None,
        };
        assert!(wrapped_stats(&data).is_empty());
        assert_eq!(sentence_text(&data), "You put 38s into 2026.");
        assert_eq!(total_parts(38), vec![("38".into(), "s")]);
        assert_eq!(total_parts(45 * 60), vec![("45".into(), "m")]);
        assert_eq!(short_duration(45 * 60), "45m");
        assert_eq!(
            wrapped_text(&data),
            "Your 2026 wrapped\nTotal play time: 38s\nYou put 38s into 2026.\n\ngamehours.pages.dev"
        );
    }

    #[test]
    fn huge_hour_count_keeps_full_number() {
        let seconds = 100_000 * 3600 + 30 * 60 + 15;
        let data = WrappedData {
            year: 2026,
            total_seconds: seconds,
            top_game: Some(("A Very Long Game Name".into(), 12_345 * 3600)),
            games_played: Some(1234),
            sessions: Some(98_765),
            longest_streak: Some(366),
            busiest: Some(("July".into(), 9_000 * 3600)),
        };
        assert_eq!(
            total_parts(data.total_seconds),
            vec![("100000".into(), "h"), ("30".into(), "m")]
        );
        assert_eq!(short_duration(seconds), "100000h 30m");
        let stats = wrapped_stats(&data);
        assert_eq!(stats[0].value, "1234");
        assert_eq!(stats[1].value, "98765");
        assert_eq!(stats[2].value, "366");
    }

    #[test]
    fn very_long_game_name_is_trimmed_and_kept_in_the_sentence() {
        let name = format!("{} {}", "Supercalifragilistic".repeat(8), "The Final Cut");
        let records = vec![record(&name, day(2026, 5, 2, 18), 2)];
        let data = build_2026(&records).expect("wrapped");
        let (trimmed, _) = data.top_game.clone().expect("top game");
        assert!(trimmed.chars().count() <= MAX_GAME_CHARS);
        assert!(trimmed.ends_with('…'));
        assert!(!trimmed.contains("  "));
        assert!(sentence_text(&data).contains(&trimmed));
        // A long name with spaces is cut between words, not inside one.
        let words = format!("{} tail", "word ".repeat(20));
        let data = build_2026(&[record(&words, day(2026, 5, 4, 18), 1)]).expect("wrapped");
        let (trimmed, _) = data.top_game.expect("top game");
        assert_eq!(trimmed, format!("{}…", "word ".repeat(15).trim_end()));
        // A name with extra spaces is collapsed to single spaces.
        let spaced = record("  Game   With   Spaces  ", day(2026, 5, 3, 18), 1);
        let data = build_2026(&[spaced]).expect("wrapped");
        assert_eq!(data.top_game.unwrap().0, "Game With Spaces");
    }

    #[test]
    fn streak_counts_consecutive_local_days_and_skips_gaps() {
        let records = vec![
            record("A", day(2026, 2, 1, 10), 1),
            record("A", day(2026, 2, 2, 10), 1),
            record("B", day(2026, 2, 3, 10), 1),
            // Gap on 4 February.
            record("B", day(2026, 2, 5, 10), 1),
            record("B", day(2026, 2, 6, 10), 1),
            record("B", day(2026, 2, 7, 10), 1),
            record("B", day(2026, 2, 8, 10), 1),
            record("A", day(2026, 2, 6, 22), 3),
        ];
        let data = build_2026(&records).expect("wrapped");
        assert_eq!(data.longest_streak, Some(4));
        assert_eq!(data.games_played, Some(2));
        // Both games have 5 hours; a tie sorts by name, so A is first.
        assert_eq!(data.top_game.unwrap().0, "A");
        assert_eq!(data.busiest.unwrap().0, "February");
    }

    #[test]
    fn only_2026_time_counts_for_a_session_across_new_year() {
        let start = day(2025, 12, 31, 23);
        let cross = record("New Year Game", start, 3);
        let data = build_2026(&[cross]).expect("wrapped");
        // Two hours of the three fall on 1 January 2026.
        assert_eq!(data.total_seconds, 2 * 3600);
        assert_eq!(data.top_game.unwrap().1, 2 * 3600);
        assert_eq!(data.busiest.unwrap().0, "January");
    }

    #[test]
    fn closing_line_and_top_game_share_use_only_real_values() {
        let data = build_2026(&[record("Hades II", day(2026, 3, 14, 20), 3)]).expect("wrapped");
        // One 3-hour session in one game: streak 1, share 100%.
        assert_eq!(closing_line(&data), "1 session. 1 game. 1 day in a row.");
        assert_eq!(top_game_share(&data), Some(100));
        // Two games, the top one holds 3 of 4 hours: 75%.
        let records = vec![
            record("Hades II", day(2026, 3, 14, 20), 3),
            record("Celeste", day(2026, 3, 15, 20), 1),
        ];
        let data = build_2026(&records).expect("wrapped");
        assert_eq!(closing_line(&data), "2 sessions. 2 games. 2 days in a row.");
        assert_eq!(top_game_share(&data), Some(75));
        // A top game that rounds to 0% is left out, not shown as 0%.
        let spread = vec![
            record("Big", day(2026, 4, 1, 10), 1),
            record("Rest", day(2026, 4, 2, 10), 400),
        ];
        let data = build_2026(&spread).expect("wrapped");
        assert_eq!(top_game_share(&data), Some(100));
        let mut tiny = data.clone();
        tiny.total_seconds = 100_000;
        if let Some((_, seconds)) = tiny.top_game.as_mut() {
            *seconds = 1;
        }
        assert_eq!(top_game_share(&tiny), None);
        // No stats and no top game: the closing falls back to the total.
        let minimal = WrappedData {
            year: 2026,
            total_seconds: 38,
            top_game: None,
            games_played: None,
            sessions: None,
            longest_streak: None,
            busiest: None,
        };
        assert_eq!(closing_line(&minimal), "38s in 2026.");
        assert_eq!(top_game_share(&minimal), None);
    }

    #[test]
    fn file_name_and_scene_labels_are_stable() {
        assert_eq!(file_base(), "gamehours-wrapped-2026");
        assert_eq!(scene_label(0.0), "Your total");
        assert_eq!(scene_label(11.0), "The sentence");
        assert_eq!(scene_label(15.0), "The numbers");
        assert_eq!(scene_label(WRAPPED_DURATION), "Your wrapped");
        let last_day = record("New Year Eve", day(2026, 12, 31, 20), 2);
        let data = build_2026(&[last_day]).expect("wrapped");
        assert_eq!(data.busiest.unwrap().0, "December");
    }
}
