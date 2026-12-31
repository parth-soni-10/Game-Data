//! The 10-slide wrapped story, built only from the local sessions of one year.
//!
//! Every number here is computed from real recorded sessions. There are no
//! stored counters: the totals, dates, leaderboard, longest session, months,
//! streak, player tag and badges all come from the same records, clipped to the
//! exact local days of the year. A value the data cannot support stays absent,
//! and its slide is skipped instead of being filled with a guess.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike, Weekday};

use crate::aggregate::clipped_seconds;
use crate::store::Session;
use crate::timeutil::{local_date, local_naive, parse_iso};
use crate::wrapped::{clean_text, short_duration, top_game_share, WrappedData};

/// How many games the leaderboard slide needs before it is shown.
pub const LEADERBOARD_SIZE: usize = 5;
/// A session of 2 hours or more counts as a marathon session.
pub const MARATHON_SECONDS: i64 = 2 * 3600;
/// Sessions that start before 6 am count as after midnight.
pub const NIGHT_END_HOUR: u32 = 6;
/// "After 10 pm": sessions that start at 22:00 or later.
pub const LATE_START_HOUR: u32 = 22;

pub const MONTH_NAMES: [&str; 12] = [
    "JANUARY",
    "FEBRUARY",
    "MARCH",
    "APRIL",
    "MAY",
    "JUNE",
    "JULY",
    "AUGUST",
    "SEPTEMBER",
    "OCTOBER",
    "NOVEMBER",
    "DECEMBER",
];
pub const MONTH_LETTERS: [&str; 12] = ["J", "F", "M", "A", "M", "J", "J", "A", "S", "O", "N", "D"];

/// One slide of the story, in play order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlideKind {
    Cover,
    YouPlayed,
    Leaderboard,
    TopGame,
    Marathon,
    Months,
    Combo,
    PlayerType,
    Achievements,
    ShareCard,
}

impl SlideKind {
    /// Short caption shown under the stage.
    pub fn label(self) -> &'static str {
        match self {
            SlideKind::Cover => "Cover",
            SlideKind::YouPlayed => "You played",
            SlideKind::Leaderboard => "Leaderboard",
            SlideKind::TopGame => "Your #1",
            SlideKind::Marathon => "Marathon",
            SlideKind::Months => "Year by month",
            SlideKind::Combo => "Combo",
            SlideKind::PlayerType => "Player type",
            SlideKind::Achievements => "Achievements",
            SlideKind::ShareCard => "Share card",
        }
    }

    /// How long the slide stays on screen while the story autoplays.
    pub fn duration(self) -> f32 {
        match self {
            SlideKind::Cover => 2.8,
            SlideKind::YouPlayed => 2.9,
            SlideKind::Leaderboard => 3.1,
            SlideKind::TopGame => 2.8,
            SlideKind::Marathon => 3.0,
            SlideKind::Months => 3.0,
            SlideKind::Combo => 2.8,
            SlideKind::PlayerType => 2.9,
            SlideKind::Achievements => 2.9,
            SlideKind::ShareCard => 2.8,
        }
    }
}

/// The player tag picked from real session start times.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerTag {
    NightOwl,
    WeekendWarrior,
    Marathoner,
}

impl PlayerTag {
    pub fn name(self) -> &'static str {
        match self {
            PlayerTag::NightOwl => "NIGHT OWL",
            PlayerTag::WeekendWarrior => "WEEKEND WARRIOR",
            PlayerTag::Marathoner => "MARATHONER",
        }
    }

    /// The plain rule that picks this tag, shown word for word on the slide.
    pub fn rule(self) -> &'static str {
        match self {
            PlayerTag::NightOwl => "More than half of your hours start after 10 pm.",
            PlayerTag::WeekendWarrior => {
                "More than half of your hours start on Saturday or Sunday."
            }
            PlayerTag::Marathoner => {
                "More than half of your hours come from sessions of 2 h or more."
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LongestSession {
    pub game: String,
    /// Play time of this session inside the year, in seconds.
    pub seconds: i64,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub crossed_midnight: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Streak {
    pub days: usize,
    pub start: NaiveDate,
    pub end: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerType {
    pub tag: PlayerTag,
    /// Share of timed hours that meet the rule, in tenths of a percent
    /// (864 means 86.4%). It is always above 500 because the rule needs more
    /// than half.
    pub share_tenths: u32,
    /// Hours from sessions that started at 22:00 or later.
    pub late_seconds: i64,
    /// Hours from sessions that started before 6 am.
    pub early_seconds: i64,
}

impl PlayerType {
    /// "86%" or "50.4%": a tenth is shown only when the share has one.
    pub fn share_label(&self) -> String {
        if self.share_tenths.is_multiple_of(10) {
            format!("{}%", self.share_tenths / 10)
        } else {
            format!("{}.{}%", self.share_tenths / 10, self.share_tenths % 10)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Badge {
    pub key: &'static str,
    pub name: &'static str,
    pub count: String,
    pub caption: String,
}

/// The whole story, computed from real sessions of one year.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WrappedStory {
    pub year: i32,
    pub total_seconds: i64,
    pub sessions: usize,
    pub games_played: usize,
    pub first_day: Option<NaiveDate>,
    pub last_day: Option<NaiveDate>,
    pub play_days: usize,
    /// Every game played, sorted by time (most first), then by name.
    pub games: Vec<(String, i64)>,
    pub months: [i64; 12],
    pub peak_month: Option<(usize, i64)>,
    pub lowest_month: Option<(usize, i64)>,
    pub longest_session: Option<LongestSession>,
    pub average_seconds: i64,
    pub streak: Option<Streak>,
    pub player_type: Option<PlayerType>,
    /// Sessions that started between midnight and 6 am.
    pub night_sessions: usize,
    /// Different games with at least one finished session in the year.
    pub finished_games: usize,
    /// Play seconds of sessions with a readable start time. Player tags and
    /// late/early hours use this as their denominator.
    pub timed_seconds: i64,
}

/// Build the story for one year from all local sessions. Returns None when
/// there is no play time in that year.
pub fn build_story(records: &[Session], year: i32) -> Option<WrappedStory> {
    let start = NaiveDate::from_ymd_opt(year, 1, 1)?;
    let end = NaiveDate::from_ymd_opt(year, 12, 31)?;

    let mut total_seconds = 0i64;
    let mut sessions = 0usize;
    let mut months = [0i64; 12];
    let mut game_map: BTreeMap<String, i64> = BTreeMap::new();
    let mut play_days: BTreeSet<NaiveDate> = BTreeSet::new();
    let mut longest: Option<LongestSession> = None;
    let mut finished: BTreeSet<String> = BTreeSet::new();
    let mut night_sessions = 0usize;
    let mut timed_seconds = 0i64;
    let mut late_seconds = 0i64;
    let mut early_seconds = 0i64;
    let mut weekend_seconds = 0i64;
    let mut marathon_seconds = 0i64;

    for record in records.iter().filter(|record| !record.deleted) {
        let seconds = clipped_seconds(record, start, end).max(0);
        if seconds <= 0 {
            continue;
        }
        sessions += 1;
        total_seconds += seconds;
        for (index, slot) in months.iter_mut().enumerate() {
            let month = index as u32 + 1;
            let month_start = NaiveDate::from_ymd_opt(year, month, 1)?;
            let month_end = if month == 12 {
                end
            } else {
                NaiveDate::from_ymd_opt(year, month + 1, 1)? - chrono::Duration::days(1)
            };
            *slot += clipped_seconds(record, month_start, month_end).max(0);
        }
        let name = clean_text(&record.game, 80);
        if !name.is_empty() {
            *game_map.entry(name.clone()).or_insert(0) += seconds;
        }

        let (Some(start_dt), Some(end_dt)) = (parse_iso(&record.start), parse_iso(&record.end))
        else {
            // A session without readable times still counts for the total,
            // the months and the games, but not for dates, tags or badges.
            continue;
        };
        let local_start = local_naive(start_dt);
        let local_end = local_naive(end_dt);

        let mut day = local_date(start_dt).max(start);
        let last = local_date(end_dt).min(end);
        let mut guard = 0;
        while day <= last && guard < 400 {
            if clipped_seconds(record, day, day) > 0 {
                play_days.insert(day);
            }
            day += chrono::Duration::days(1);
            guard += 1;
        }

        timed_seconds += seconds;
        let hour = local_start.hour();
        if hour >= LATE_START_HOUR {
            late_seconds += seconds;
        }
        if hour < NIGHT_END_HOUR {
            early_seconds += seconds;
            night_sessions += 1;
        }
        if matches!(local_start.weekday(), Weekday::Sat | Weekday::Sun) {
            weekend_seconds += seconds;
        }
        if seconds >= MARATHON_SECONDS {
            marathon_seconds += seconds;
        }
        if record.is_finished() && !name.is_empty() {
            finished.insert(name.clone());
        }

        let candidate = LongestSession {
            game: name,
            seconds,
            start: local_start,
            end: local_end,
            crossed_midnight: local_end.date() > local_start.date(),
        };
        let better = match &longest {
            None => true,
            Some(current) => {
                candidate.seconds > current.seconds
                    || (candidate.seconds == current.seconds
                        && (candidate.start, &candidate.game) < (current.start, &current.game))
            }
        };
        if better {
            longest = Some(candidate);
        }
    }

    if total_seconds <= 0 {
        return None;
    }

    let mut games: Vec<(String, i64)> = game_map.into_iter().collect();
    games.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut streak: Option<Streak> = None;
    let mut run = 0usize;
    let mut run_start: Option<NaiveDate> = None;
    let mut previous: Option<NaiveDate> = None;
    for day in &play_days {
        if previous
            .map(|p| *day == p + chrono::Duration::days(1))
            .unwrap_or(false)
        {
            run += 1;
        } else {
            run = 1;
            run_start = Some(*day);
        }
        if streak
            .as_ref()
            .map(|best| run > best.days)
            .unwrap_or(run > 0)
        {
            streak = Some(Streak {
                days: run,
                start: run_start.unwrap_or(*day),
                end: *day,
            });
        }
        previous = Some(*day);
    }

    let mut peak_month: Option<(usize, i64)> = None;
    let mut lowest_month: Option<(usize, i64)> = None;
    for (index, seconds) in months.iter().enumerate() {
        if peak_month.map(|(_, best)| *seconds > best).unwrap_or(true) {
            peak_month = Some((index, *seconds));
        }
        if lowest_month.map(|(_, low)| *seconds < low).unwrap_or(true) {
            lowest_month = Some((index, *seconds));
        }
    }

    // The rules are checked in this order: Night Owl, Weekend warrior,
    // Marathoner. A rule needs strictly more than half of the timed hours.
    let player_type = if timed_seconds > 0 {
        let pick = if late_seconds * 2 > timed_seconds {
            Some((PlayerTag::NightOwl, late_seconds))
        } else if weekend_seconds * 2 > timed_seconds {
            Some((PlayerTag::WeekendWarrior, weekend_seconds))
        } else if marathon_seconds * 2 > timed_seconds {
            Some((PlayerTag::Marathoner, marathon_seconds))
        } else {
            None
        };
        pick.map(|(tag, qualifying)| PlayerType {
            tag,
            share_tenths: ((qualifying as f64 / timed_seconds as f64) * 1000.0).round() as u32,
            late_seconds,
            early_seconds,
        })
    } else {
        None
    };

    let first_day = play_days.first().copied();
    let last_day = play_days.last().copied();

    Some(WrappedStory {
        year,
        total_seconds,
        sessions,
        games_played: games.len(),
        first_day,
        last_day,
        play_days: play_days.len(),
        games,
        months,
        peak_month,
        lowest_month,
        longest_session: longest,
        average_seconds: if sessions > 0 {
            total_seconds / sessions as i64
        } else {
            0
        },
        streak,
        player_type,
        night_sessions,
        finished_games: finished.len(),
        timed_seconds,
    })
}

/// The story for 2026 from all local sessions.
pub fn build_story_2026(records: &[Session]) -> Option<WrappedStory> {
    build_story(records, crate::wrapped::WRAPPED_YEAR)
}

impl WrappedStory {
    pub fn top_game(&self) -> Option<&(String, i64)> {
        self.games.first()
    }

    pub fn top_game_share(&self) -> Option<u32> {
        top_game_share(&self.as_wrapped_data())
    }

    /// The wrapped film data for the same year, so the film and the story
    /// always read the same numbers.
    pub fn as_wrapped_data(&self) -> WrappedData {
        WrappedData {
            year: self.year,
            total_seconds: self.total_seconds,
            top_game: self.top_game().cloned(),
            games_played: (self.games_played > 0).then_some(self.games_played),
            sessions: (self.sessions > 0).then_some(self.sessions),
            longest_streak: self.streak.as_ref().map(|streak| streak.days),
            busiest: self
                .peak_month
                .filter(|(_, seconds)| *seconds > 0)
                .map(|(month, seconds)| (month_title(month), seconds)),
        }
    }

    /// Share of the year's days that the recorded date range covers, rounded
    /// down to a whole percent. None when the range rounds to 0%.
    pub fn coverage_percent(&self) -> Option<u32> {
        let (Some(first), Some(last)) = (self.first_day, self.last_day) else {
            return None;
        };
        let days = (last - first).num_days() + 1;
        let total = (NaiveDate::from_ymd_opt(self.year, 12, 31)?
            - NaiveDate::from_ymd_opt(self.year, 1, 1)?)
        .num_days()
            + 1;
        if days <= 0 || total <= 0 {
            return None;
        }
        let percent = ((days as f64 / total as f64) * 100.0).floor() as u32;
        (percent > 0).then_some(percent.min(100))
    }

    /// Games behind the top five on the leaderboard.
    pub fn games_behind_top_five(&self) -> usize {
        self.games_played.saturating_sub(LEADERBOARD_SIZE)
    }

    /// How many times the longest session is longer than the average session,
    /// rounded to a whole number. None when there is no longest session or the
    /// average is zero.
    pub fn longest_vs_average(&self) -> Option<u32> {
        let longest = self.longest_session.as_ref()?;
        if self.average_seconds <= 0 || longest.seconds <= 0 {
            return None;
        }
        Some((longest.seconds as f64 / self.average_seconds as f64).round() as u32)
    }

    /// Badges that have a real count, in the fixed order: Night Shift,
    /// Finisher, Combo, Game Hopper. A badge without a real count is left out.
    pub fn badges(&self) -> Vec<Badge> {
        let mut badges = Vec::new();
        if self.night_sessions > 0 {
            badges.push(Badge {
                key: "night_shift",
                name: "NIGHT SHIFT",
                count: self.night_sessions.to_string(),
                caption: if self.night_sessions == 1 {
                    "session after midnight".into()
                } else {
                    "sessions after midnight".into()
                },
            });
        }
        if self.finished_games > 0 {
            badges.push(Badge {
                key: "finisher",
                name: "FINISHER",
                count: self.finished_games.to_string(),
                caption: if self.finished_games == 1 {
                    "game completed".into()
                } else {
                    "games completed".into()
                },
            });
        }
        if let Some(streak) = &self.streak {
            if streak.days >= 2 {
                badges.push(Badge {
                    key: "combo",
                    name: "COMBO",
                    count: format!("×{}", streak.days),
                    caption: "days in a row".into(),
                });
            }
        }
        if self.games_played >= 2 {
            badges.push(Badge {
                key: "game_hopper",
                name: "GAME HOPPER",
                count: self.games_played.to_string(),
                caption: "different games".into(),
            });
        }
        badges
    }

    pub fn has_leaderboard(&self) -> bool {
        self.games_played >= LEADERBOARD_SIZE
    }

    /// The slides the data can support, in the fixed order of the story.
    pub fn slides(&self) -> Vec<SlideKind> {
        let mut slides = vec![SlideKind::Cover, SlideKind::YouPlayed];
        if self.has_leaderboard() {
            slides.push(SlideKind::Leaderboard);
        }
        if self.top_game().is_some() {
            slides.push(SlideKind::TopGame);
        }
        if self.longest_session.is_some() {
            slides.push(SlideKind::Marathon);
        }
        if self.peak_month.is_some() {
            slides.push(SlideKind::Months);
        }
        if self.streak.is_some() {
            slides.push(SlideKind::Combo);
        }
        if self.player_type.is_some() {
            slides.push(SlideKind::PlayerType);
        }
        if !self.badges().is_empty() {
            slides.push(SlideKind::Achievements);
        }
        slides.push(SlideKind::ShareCard);
        slides
    }

    /// Plain text version of the story for the transcript and screen readers.
    pub fn story_text(&self) -> String {
        let mut lines = Vec::new();
        lines.push(format!("Your {} wrapped", self.year));
        let mut first = format!(
            "You played {} in {} {}",
            total_short_label(self.total_seconds),
            self.sessions,
            if self.sessions == 1 {
                "session"
            } else {
                "sessions"
            }
        );
        if let Some(range) = date_range_label(self.first_day, self.last_day, self.year) {
            first.push_str(&format!(", from {range}"));
        }
        first.push('.');
        lines.push(first);
        if self.has_leaderboard() {
            let top: Vec<String> = self
                .games
                .iter()
                .take(LEADERBOARD_SIZE)
                .map(|(name, seconds)| format!("{name} {}", hours_label(*seconds)))
                .collect();
            lines.push(format!("Top 5: {}", top.join(" · ")));
        }
        if let Some((name, seconds)) = self.top_game() {
            let mut line = format!("Your #1: {name} at {}", hours_label(*seconds));
            if let Some(share) = self.top_game_share() {
                line.push_str(&format!(", {share}% of your {}", self.year));
            }
            if let Some(longest) = &self.longest_session {
                line.push_str(&format!(
                    " Longest single run: {}",
                    short_duration(longest.seconds)
                ));
            }
            line.push('.');
            lines.push(line);
        }
        if let Some(longest) = &self.longest_session {
            let mut line = format!(
                "Marathon: {} in {}",
                short_duration(longest.seconds),
                longest.game
            );
            let when = weekday_date_label(longest.start);
            let times = time_range_label(longest.start, longest.end);
            line.push_str(&format!(", {when}"));
            if !times.is_empty() {
                line.push_str(&format!(", {times}"));
            }
            line.push_str(if longest.crossed_midnight {
                ", crossed midnight"
            } else {
                ""
            });
            if let Some(times) = self.longest_vs_average() {
                line.push_str(&format!(
                    ", ×{times} your {} average session",
                    average_label(self.average_seconds)
                ));
            }
            line.push('.');
            lines.push(line);
        }
        if let (Some((peak, peak_seconds)), Some((low, low_seconds))) =
            (self.peak_month, self.lowest_month)
        {
            lines.push(format!(
                "Months: peak {} {}, lowest {} {}.",
                month_title(peak),
                hours_label(peak_seconds),
                month_title(low),
                hours_label(low_seconds)
            ));
        }
        if let Some(streak) = &self.streak {
            let range = streak_range_label(streak.start, streak.end);
            lines.push(format!(
                "Streak: {} {} in a row{}.",
                streak.days,
                if streak.days == 1 { "day" } else { "days" },
                range.map(|text| format!(", {text}")).unwrap_or_default()
            ));
        }
        if let Some(player) = &self.player_type {
            let mut line = format!("Player type: {}. {}", player.tag.name(), player.tag.rule());
            line.push_str(&format!(
                " Share: {}. Late hours {} · Early hours {}.",
                player.share_label(),
                hours_label(player.late_seconds),
                hours_label(player.early_seconds)
            ));
            lines.push(line);
        }
        let badges = self.badges();
        if !badges.is_empty() {
            let list: Vec<String> = badges
                .iter()
                .map(|badge| format!("{} {} {}", badge.name, badge.count, badge.caption))
                .collect();
            lines.push(format!("Badges: {}.", list.join(" · ")));
        }
        lines.push("gamehours.pages.dev".into());
        lines.join("\n")
    }
}

/// Month title in caps ("DECEMBER").
pub fn month_title(index: usize) -> String {
    MONTH_NAMES.get(index).copied().unwrap_or("").to_string()
}

/// Hours rounded to a tenth, for bar and row labels: "0 h", "<0.1 h",
/// "41.2 h". A real zero month shows "0 h"; a tiny non-zero value shows
/// "<0.1 h" instead of a false zero.
pub fn hours_label(seconds: i64) -> String {
    let seconds = seconds.max(0);
    if seconds == 0 {
        return "0 h".into();
    }
    let tenths = ((seconds as f64 / 360.0).round()) as i64;
    if tenths <= 0 {
        return "<0.1 h".into();
    }
    format!("{}.{} h", tenths / 10, tenths % 10)
}

/// The big total as (number, unit): "128.4" HRS, or "42" MIN under an hour.
pub fn total_hours_label(seconds: i64) -> (String, &'static str) {
    let seconds = seconds.max(0);
    if seconds >= 3600 {
        let tenths = ((seconds as f64 / 360.0).round()) as i64;
        (format!("{}.{}", tenths / 10, tenths % 10), "HRS")
    } else {
        let minutes = ((seconds as f64 / 60.0).round() as i64).max(1);
        (minutes.to_string(), "MIN")
    }
}

/// Hours without the unit, for prose: "128.4 h" or "42 min".
pub fn total_short_label(seconds: i64) -> String {
    let (number, unit) = total_hours_label(seconds);
    if unit == "HRS" {
        format!("{number} h")
    } else {
        format!("{number} min")
    }
}

/// Average session length: "36 min" under an hour, otherwise "1h 12m".
pub fn average_label(seconds: i64) -> String {
    let minutes = ((seconds.max(0) as f64) / 60.0).round() as i64;
    if minutes >= 60 {
        format!("{}h {:02}m", minutes / 60, minutes % 60)
    } else {
        format!("{} min", minutes.max(1))
    }
}

fn upper_month(date: NaiveDate) -> String {
    date.format("%b").to_string().to_uppercase()
}

fn day_month(date: NaiveDate) -> String {
    format!("{} {}", upper_month(date), date.day())
}

/// "JAN 4 – DEC 26, 2026", or "JAN 4, 2026" when both dates are the same.
pub fn date_range_label(
    first: Option<NaiveDate>,
    last: Option<NaiveDate>,
    year: i32,
) -> Option<String> {
    let first = first?;
    let last = last?;
    if first == last {
        Some(format!("{}, {year}", day_month(first)))
    } else {
        Some(format!(
            "{} – {}, {year}",
            day_month(first),
            day_month(last)
        ))
    }
}

/// "SATURDAY 14 MARCH 2026".
pub fn weekday_date_label(date: NaiveDateTime) -> String {
    date.format("%A %-d %B %Y").to_string().to_uppercase()
}

/// "21:10 – 02:52".
pub fn time_range_label(start: NaiveDateTime, end: NaiveDateTime) -> String {
    format!("{} – {}", start.format("%H:%M"), end.format("%H:%M"))
}

/// "FEB 5 – FEB 8, 2026", or "MAR 14, 2026" for a single day.
pub fn streak_range_label(start: NaiveDate, end: NaiveDate) -> Option<String> {
    if start == end {
        Some(format!("{}, {}", day_month(start), start.year()))
    } else {
        Some(format!(
            "{} – {}, {}",
            day_month(start),
            day_month(end),
            end.year()
        ))
    }
}

/// Playback state of the story: which slide, how far into it, and whether it
/// autoplays. Tap and hold are handled by the screen; this holds the timing.
#[derive(Clone, Debug, PartialEq)]
pub struct StoryPlayback {
    pub slide: usize,
    pub time: f32,
    pub playing: bool,
}

impl Default for StoryPlayback {
    fn default() -> Self {
        Self::new(false)
    }
}

impl StoryPlayback {
    pub fn new(playing: bool) -> Self {
        Self {
            slide: 0,
            time: 0.0,
            playing,
        }
    }

    fn duration(slides: &[SlideKind], slide: usize) -> f32 {
        slides.get(slide).map(|kind| kind.duration()).unwrap_or(1.0)
    }

    /// Keep the slide inside the current list when the supported slides change.
    pub fn clamp(&mut self, slides: &[SlideKind]) {
        if slides.is_empty() {
            self.slide = 0;
            self.time = 0.0;
            self.playing = false;
            return;
        }
        if self.slide >= slides.len() {
            self.slide = slides.len() - 1;
            self.time = Self::duration(slides, self.slide);
            self.playing = false;
        }
        self.time = self.time.clamp(0.0, Self::duration(slides, self.slide));
    }

    /// Advance the autoplay clock. A finished slide moves to the next one and
    /// carries the leftover time; the last slide holds and stops autoplay.
    pub fn advance(&mut self, slides: &[SlideKind], dt: f32) {
        if !self.playing || slides.is_empty() {
            return;
        }
        self.time += dt.clamp(0.0, 0.25);
        loop {
            let duration = Self::duration(slides, self.slide);
            if self.time < duration {
                break;
            }
            if self.slide + 1 < slides.len() {
                self.slide += 1;
                self.time -= duration;
            } else {
                self.time = duration;
                self.playing = false;
                break;
            }
        }
    }

    /// Tap: move to the next slide. A tap on the last slide starts again.
    pub fn next(&mut self, slides: &[SlideKind], autoplay: bool) {
        if slides.is_empty() {
            return;
        }
        if self.slide + 1 < slides.len() {
            self.slide += 1;
            self.time = 0.0;
        } else {
            self.slide = 0;
            self.time = 0.0;
            self.playing = autoplay;
        }
    }

    /// Back: restart the current slide if it is under way, else the one before.
    pub fn prev(&mut self, slides: &[SlideKind]) {
        if slides.is_empty() {
            return;
        }
        if self.time > 0.6 || self.slide == 0 {
            self.time = 0.0;
        } else {
            self.slide -= 1;
            self.time = 0.0;
        }
    }

    pub fn restart(&mut self, autoplay: bool) {
        self.slide = 0;
        self.time = 0.0;
        self.playing = autoplay;
    }

    /// Go to the last slide (the share card) and hold it.
    pub fn show_end(&mut self, slides: &[SlideKind]) {
        if slides.is_empty() {
            return;
        }
        self.slide = slides.len() - 1;
        self.time = Self::duration(slides, self.slide);
        self.playing = false;
    }

    /// Play or pause. Playing from the finished last slide starts over.
    pub fn toggle(&mut self, slides: &[SlideKind]) {
        if slides.is_empty() {
            return;
        }
        if self.playing {
            self.playing = false;
            return;
        }
        if self.slide + 1 == slides.len() && self.time >= Self::duration(slides, self.slide) - 0.05
        {
            self.slide = 0;
            self.time = 0.0;
        }
        self.playing = true;
    }

    /// The last slide has played to its end.
    pub fn ended(&self, slides: &[SlideKind]) -> bool {
        !slides.is_empty()
            && self.slide + 1 == slides.len()
            && self.time >= Self::duration(slides, self.slide) - 0.05
    }

    /// Overall story progress from 0 to 1.
    pub fn progress(&self, slides: &[SlideKind]) -> f32 {
        let total: f32 = slides.iter().map(|kind| kind.duration()).sum();
        if total <= 0.0 {
            return 0.0;
        }
        let done: f32 = slides
            .iter()
            .take(self.slide)
            .map(|kind| kind.duration())
            .sum();
        ((done + self.time.min(Self::duration(slides, self.slide))) / total).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeutil::{format_iso, local_midnight};
    use serde_json::{json, Map};

    fn record(game: &str, start: chrono::DateTime<chrono::Utc>, hours: f64) -> Session {
        let end = start + chrono::Duration::seconds((hours * 3600.0).round() as i64);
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

    fn finished(mut session: Session) -> Session {
        session.extra.insert("finished".into(), json!(true));
        session
    }

    fn day(year: i32, month: u32, d: u32, hour: u32) -> chrono::DateTime<chrono::Utc> {
        let date = NaiveDate::from_ymd_opt(year, month, d).expect("date");
        local_midnight(date).expect("midnight") + chrono::Duration::hours(hour as i64)
    }

    fn minutes(
        year: i32,
        month: u32,
        d: u32,
        hour: u32,
        minute: u32,
    ) -> chrono::DateTime<chrono::Utc> {
        day(year, month, d, hour) + chrono::Duration::minutes(minute as i64)
    }

    #[test]
    fn totals_sessions_and_date_range_come_from_real_sessions() {
        let records = vec![
            record("A", day(2026, 1, 4, 10), 2.0),
            record("B", day(2026, 12, 26, 22), 1.5),
            // Deleted sessions and other years never count.
            {
                let mut gone = record("Gone", day(2026, 6, 1, 10), 9.0);
                gone.deleted = true;
                gone
            },
            record("Old", day(2025, 6, 1, 10), 3.0),
            // A New Year session counts only its 2026 part: 2 hours.
            record("Cross", day(2025, 12, 31, 23), 3.0),
        ];
        let story = build_story(&records, 2026).expect("story");
        assert_eq!(story.total_seconds, (2.0f64 * 3600.0) as i64 + 5400 + 7200);
        assert_eq!(story.sessions, 3);
        assert_eq!(story.games_played, 3);
        assert_eq!(
            story.first_day,
            Some(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap())
        );
        assert_eq!(
            story.last_day,
            Some(NaiveDate::from_ymd_opt(2026, 12, 26).unwrap())
        );
        assert_eq!(story.play_days, 3);
        assert!(build_story(&records, 2024).is_none());
        assert!(build_story(&[], 2026).is_none());
    }

    #[test]
    fn average_session_is_total_over_sessions() {
        let records = vec![
            record("A", day(2026, 3, 1, 10), 1.0),
            record("A", day(2026, 3, 2, 10), 2.0),
            record("B", day(2026, 3, 3, 10), 0.5),
        ];
        let story = build_story(&records, 2026).expect("story");
        assert_eq!(story.total_seconds, 3 * 3600 + 1800);
        assert_eq!(story.sessions, 3);
        // 3.5 hours over 3 sessions = 70 minutes each.
        assert_eq!(story.average_seconds, 70 * 60);
        assert_eq!(average_label(story.average_seconds), "1h 10m");
        assert_eq!(average_label(36 * 60), "36 min");
        assert_eq!(average_label(20), "1 min");
        // A 7-hour session is 6 times the 70 minute average.
        let with_long = vec![
            record("A", day(2026, 3, 1, 10), 7.0),
            record("A", day(2026, 3, 2, 10), 0.0),
        ];
        let story = build_story(&with_long, 2026).expect("story");
        assert_eq!(story.average_seconds, 7 * 3600);
        assert_eq!(story.longest_vs_average(), Some(1));
        let mixed = vec![
            record("A", day(2026, 3, 1, 10), 7.0),
            record("A", day(2026, 3, 2, 10), 1.0),
        ];
        let story = build_story(&mixed, 2026).expect("story");
        // 8 hours over 2 sessions = 4 hours each; the longest is 7 hours.
        assert_eq!(story.average_seconds, 4 * 3600);
        assert_eq!(story.longest_vs_average(), Some(2));
    }

    #[test]
    fn month_aggregation_sums_to_the_total_and_finds_peak_and_lowest() {
        let records = vec![
            record("A", day(2026, 1, 10, 10), 2.0),
            record("A", day(2026, 12, 15, 10), 5.0),
            record("B", day(2026, 12, 16, 10), 1.0),
            record("C", day(2026, 7, 1, 10), 3.0),
        ];
        let story = build_story(&records, 2026).expect("story");
        assert_eq!(story.months[0], 2 * 3600);
        assert_eq!(story.months[6], 3 * 3600);
        assert_eq!(story.months[11], 6 * 3600);
        assert_eq!(story.months.iter().sum::<i64>(), story.total_seconds);
        assert_eq!(story.peak_month, Some((11, 6 * 3600)));
        // February is the first month with no play time, so it is the lowest.
        assert_eq!(story.lowest_month, Some((1, 0)));
        assert_eq!(month_title(11), "DECEMBER");
        assert_eq!(hours_label(6 * 3600), "6.0 h");
        assert_eq!(hours_label(0), "0 h");
        assert_eq!(hours_label(60), "<0.1 h");
        // A small true value is never rounded to a false zero.
        assert!(hours_label(1).starts_with('<'));
    }

    #[test]
    fn streak_finds_the_longest_consecutive_run_with_its_dates() {
        let records = vec![
            record("A", day(2026, 2, 1, 10), 1.0),
            record("A", day(2026, 2, 2, 10), 1.0),
            record("B", day(2026, 2, 3, 10), 1.0),
            // Gap on 4 February.
            record("B", day(2026, 2, 5, 10), 1.0),
            record("B", day(2026, 2, 6, 10), 1.0),
            record("B", day(2026, 2, 7, 10), 1.0),
            record("B", day(2026, 2, 8, 10), 1.0),
            record("A", day(2026, 2, 20, 10), 1.0),
        ];
        let story = build_story(&records, 2026).expect("story");
        assert_eq!(
            story.streak,
            Some(Streak {
                days: 4,
                start: NaiveDate::from_ymd_opt(2026, 2, 5).unwrap(),
                end: NaiveDate::from_ymd_opt(2026, 2, 8).unwrap(),
            })
        );
        assert_eq!(story.play_days, 8);
        assert_eq!(
            streak_range_label(
                NaiveDate::from_ymd_opt(2026, 2, 5).unwrap(),
                NaiveDate::from_ymd_opt(2026, 2, 8).unwrap()
            )
            .as_deref(),
            Some("FEB 5 – FEB 8, 2026")
        );
        assert_eq!(
            streak_range_label(
                NaiveDate::from_ymd_opt(2026, 3, 14).unwrap(),
                NaiveDate::from_ymd_opt(2026, 3, 14).unwrap()
            )
            .as_deref(),
            Some("MAR 14, 2026")
        );
    }

    #[test]
    fn leaderboard_takes_the_top_five_and_counts_games_behind_them() {
        let mut records = Vec::new();
        for (index, hours) in [10.0f64, 8.0, 6.0, 4.0, 2.0, 1.0, 0.5].iter().enumerate() {
            records.push(record(
                &format!("Game {index}"),
                day(2026, 4, 1 + index as u32, 10),
                *hours,
            ));
        }
        let story = build_story(&records, 2026).expect("story");
        assert!(story.has_leaderboard());
        assert_eq!(story.games_played, 7);
        assert_eq!(story.games_behind_top_five(), 2);
        let top: Vec<&str> = story
            .games
            .iter()
            .take(5)
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(top, vec!["Game 0", "Game 1", "Game 2", "Game 3", "Game 4"]);
        assert_eq!(hours_label(story.games[0].1), "10.0 h");
        // Four games cannot fill the five-row leaderboard, so the slide is skipped.
        let four = &records[..4];
        let story = build_story(four, 2026).expect("story");
        assert!(!story.has_leaderboard());
        assert!(!story.slides().contains(&SlideKind::Leaderboard));
        // Exactly five games is shown, with nothing behind them.
        let story = build_story(&records[..5], 2026).expect("story");
        assert_eq!(story.games_behind_top_five(), 0);
    }

    #[test]
    fn longest_session_keeps_real_times_and_crossed_midnight() {
        // Saturday 14 March 2026, 21:10 to 02:52 (5 h 42 m), crossing midnight.
        let start = minutes(2026, 3, 14, 21, 10);
        let session = record("Hades II", start, 5.0 + 42.0 / 60.0);
        let story = build_story(&[session], 2026).expect("story");
        let longest = story.longest_session.clone().expect("longest");
        assert_eq!(longest.game, "Hades II");
        assert_eq!(longest.seconds, 5 * 3600 + 42 * 60);
        assert_eq!(
            longest.start.date(),
            NaiveDate::from_ymd_opt(2026, 3, 14).unwrap()
        );
        assert_eq!(longest.start.hour(), 21);
        assert_eq!(longest.start.minute(), 10);
        assert_eq!(longest.end.hour(), 2);
        assert_eq!(longest.end.minute(), 52);
        assert!(longest.crossed_midnight);
        assert_eq!(weekday_date_label(longest.start), "SATURDAY 14 MARCH 2026");
        assert_eq!(
            time_range_label(longest.start, longest.end),
            "21:10 – 02:52"
        );
        assert_eq!(short_duration(longest.seconds), "5h 42m");
        // The same session that ends before midnight does not claim a crossing.
        let noon = record("Celeste", day(2026, 3, 15, 10), 2.0);
        let story = build_story(&[noon], 2026).expect("story");
        assert!(!story.longest_session.unwrap().crossed_midnight);
        // Two equal sessions: the earlier one is kept, deterministically.
        let a = record("Same", day(2026, 3, 16, 9), 2.0);
        let b = record("Same", day(2026, 3, 15, 9), 2.0);
        let story = build_story(&[a, b], 2026).expect("story");
        assert_eq!(
            story.longest_session.unwrap().start.date(),
            NaiveDate::from_ymd_opt(2026, 3, 15).unwrap()
        );
    }

    #[test]
    fn player_type_uses_only_the_three_real_rules_in_order() {
        // Night Owl: 3 of 5 hours start at 22:00 or later (60%).
        let records = vec![
            record("A", day(2026, 5, 1, 22), 3.0),
            record("B", day(2026, 5, 2, 15), 2.0),
        ];
        let story = build_story(&records, 2026).expect("story");
        let player = story.player_type.clone().expect("player type");
        assert_eq!(player.tag, PlayerTag::NightOwl);
        assert_eq!(player.share_label(), "60%");
        assert_eq!(player.late_seconds, 3 * 3600);
        assert_eq!(player.early_seconds, 0);
        // 22:00 exactly is after 10 pm; 21:59 is not. Short daytime sessions
        // on a Friday and a Monday meet no other rule either.
        let before = vec![
            record("A", minutes(2026, 5, 1, 21, 59), 1.0),
            record("B", day(2026, 5, 4, 15), 1.0),
        ];
        assert!(build_story(&before, 2026).unwrap().player_type.is_none());

        // Weekend warrior: more than half of the hours start on Saturday or Sunday.
        // Saturday 2 May 2026.
        let weekend = vec![
            record("A", day(2026, 5, 2, 12), 4.0),
            record("B", day(2026, 5, 4, 12), 3.0),
        ];
        let story = build_story(&weekend, 2026).expect("story");
        assert_eq!(
            story.player_type.as_ref().unwrap().tag,
            PlayerTag::WeekendWarrior
        );
        assert!(story.slides().contains(&SlideKind::PlayerType));

        // Marathoner: more than half of the hours come from sessions of 2 h or more.
        let marathons = vec![
            record("A", day(2026, 5, 4, 12), 2.0),
            record("A", day(2026, 5, 5, 12), 2.0),
            record("B", day(2026, 5, 6, 12), 1.0),
        ];
        let story = build_story(&marathons, 2026).expect("story");
        assert_eq!(
            story.player_type.as_ref().unwrap().tag,
            PlayerTag::Marathoner
        );
        assert_eq!(story.player_type.as_ref().unwrap().share_label(), "80%");

        // Exactly half is not "more than half": no tag, and the slide is skipped.
        // Monday 4 May 2026: half the hour is late, neither session is 2 h.
        let half = vec![
            record("A", day(2026, 5, 4, 22), 0.5),
            record("B", day(2026, 5, 4, 12), 0.5),
        ];
        let story = build_story(&half, 2026).expect("story");
        assert!(story.player_type.is_none());
        assert!(!story.slides().contains(&SlideKind::PlayerType));

        // Priority order: when several rules match, Night Owl wins.
        let saturday_night = vec![record("A", day(2026, 5, 2, 23), 3.0)];
        let story = build_story(&saturday_night, 2026).expect("story");
        assert_eq!(story.player_type.as_ref().unwrap().tag, PlayerTag::NightOwl);
        // Early hours (before 6 am) are real play time, separate from late hours.
        let early = vec![
            record("A", day(2026, 5, 2, 1), 1.0),
            record("B", day(2026, 5, 4, 23), 3.0),
            record("C", day(2026, 5, 5, 1), 1.5),
        ];
        let story = build_story(&early, 2026).expect("story");
        let player = story.player_type.clone().expect("player type");
        assert_eq!(player.tag, PlayerTag::NightOwl);
        assert_eq!(player.late_seconds, 3 * 3600);
        assert_eq!(player.early_seconds, 2 * 3600 + 1800);
    }

    #[test]
    fn badges_count_only_logged_sessions() {
        let records = vec![
            finished(record("A", day(2026, 6, 1, 1), 2.0)),
            record("A", day(2026, 6, 2, 1), 1.0),
            finished(record("B", day(2026, 6, 3, 23), 2.0)),
            finished(record("B", day(2026, 6, 4, 14), 1.0)),
            finished(record("C", day(2026, 6, 5, 14), 1.0)),
        ];
        let story = build_story(&records, 2026).expect("story");
        let badges = story.badges();
        let by_key = |key: &str| badges.iter().find(|badge| badge.key == key).cloned();
        // Two sessions started before 6 am: 1 and 2 June.
        let night = by_key("night_shift").expect("night shift");
        assert_eq!(night.count, "2");
        assert_eq!(night.caption, "sessions after midnight");
        // A finished game needs a real finished session: A, B and C.
        let finisher = by_key("finisher").expect("finisher");
        assert_eq!(finisher.count, "3");
        assert_eq!(finisher.caption, "games completed");
        // 1 to 5 June is a 5-day streak.
        let combo = by_key("combo").expect("combo");
        assert_eq!(combo.count, "×5");
        let hopper = by_key("game_hopper").expect("game hopper");
        assert_eq!(hopper.count, "3");

        // One ordinary session in one game earns no Night Shift, no Finisher
        // and no Combo or Game Hopper, so the achievements slide is skipped.
        let plain = build_story(&[record("A", day(2026, 6, 1, 14), 1.0)], 2026).unwrap();
        assert!(plain.badges().is_empty());
        assert!(!plain.slides().contains(&SlideKind::Achievements));
        // A deleted finished session is not a completed game.
        let mut gone = finished(record("Z", day(2026, 6, 1, 14), 1.0));
        gone.deleted = true;
        let story = build_story(&[record("A", day(2026, 6, 1, 14), 1.0), gone], 2026).unwrap();
        assert_eq!(story.finished_games, 0);
    }

    #[test]
    fn slides_follow_the_fixed_order_and_skip_unsupported_ones() {
        // Minimal real data: one daytime session in one game. No second game,
        // no after-midnight session, no finished game, no tag rule met.
        let minimal = build_story(&[record("Only", day(2026, 6, 1, 14), 1.0)], 2026).unwrap();
        assert_eq!(
            minimal.slides(),
            vec![
                SlideKind::Cover,
                SlideKind::YouPlayed,
                SlideKind::TopGame,
                SlideKind::Marathon,
                SlideKind::Months,
                SlideKind::Combo,
                SlideKind::ShareCard,
            ]
        );
        assert!(!minimal.slides().contains(&SlideKind::Leaderboard));
        assert!(!minimal.slides().contains(&SlideKind::PlayerType));
        assert!(!minimal.slides().contains(&SlideKind::Achievements));
        assert_eq!(minimal.coverage_percent(), None);

        // Full data: every slide, in the reference order.
        let mut records = Vec::new();
        for (index, hours) in [10.0f64, 8.0, 6.0, 4.0, 2.0].iter().enumerate() {
            records.push(finished(record(
                &format!("Game {index}"),
                minutes(2026, 3, 1 + index as u32, 22, 30),
                *hours,
            )));
        }
        // One late-night session in June adds a Night Shift badge without
        // changing the March streak.
        records.push(record("Night Game", day(2026, 6, 1, 1), 1.0));
        let full = build_story(&records, 2026).unwrap();
        assert_eq!(
            full.slides(),
            vec![
                SlideKind::Cover,
                SlideKind::YouPlayed,
                SlideKind::Leaderboard,
                SlideKind::TopGame,
                SlideKind::Marathon,
                SlideKind::Months,
                SlideKind::Combo,
                SlideKind::PlayerType,
                SlideKind::Achievements,
                SlideKind::ShareCard,
            ]
        );
        // Sessions run from March 1 into March 6, so the streak is 6 days.
        assert_eq!(full.streak.as_ref().unwrap().days, 6);
        assert_eq!(full.games_played, 6);
        assert!(full.player_type.is_some());
        assert_eq!(
            full.badges().iter().map(|b| b.key).collect::<Vec<_>>(),
            vec!["night_shift", "finisher", "combo", "game_hopper"]
        );
        assert_eq!(full.badges()[3].count, "6");
        // Duration is the sum of the supported slide durations, under 32 s.
        let duration = |story: &WrappedStory| -> f32 {
            story.slides().iter().map(|slide| slide.duration()).sum()
        };
        assert!((duration(&full) - 29.0).abs() < 0.01);
        assert!(duration(&minimal) < duration(&full));
    }

    #[test]
    fn labels_use_real_dates_hours_and_plain_rules() {
        assert_eq!(
            total_hours_label(128 * 3600 + 24 * 60),
            ("128.4".into(), "HRS")
        );
        assert_eq!(total_hours_label(45 * 60), ("45".into(), "MIN"));
        assert_eq!(total_short_label(45 * 60), "45 min");
        assert_eq!(
            date_range_label(
                Some(NaiveDate::from_ymd_opt(2026, 1, 4).unwrap()),
                Some(NaiveDate::from_ymd_opt(2026, 12, 26).unwrap()),
                2026
            )
            .as_deref(),
            Some("JAN 4 – DEC 26, 2026")
        );
        assert_eq!(
            date_range_label(
                Some(NaiveDate::from_ymd_opt(2026, 12, 26).unwrap()),
                Some(NaiveDate::from_ymd_opt(2026, 12, 26).unwrap()),
                2026
            )
            .as_deref(),
            Some("DEC 26, 2026")
        );
        assert_eq!(date_range_label(None, None, 2026), None);
        assert_eq!(PlayerTag::NightOwl.name(), "NIGHT OWL");
        assert_eq!(PlayerTag::WeekendWarrior.name(), "WEEKEND WARRIOR");
        assert_eq!(PlayerTag::Marathoner.name(), "MARATHONER");
        assert!(PlayerTag::NightOwl.rule().contains("after 10 pm"));
        assert!(PlayerTag::WeekendWarrior
            .rule()
            .contains("Saturday or Sunday"));
        assert!(PlayerTag::Marathoner.rule().contains("2 h or more"));
        // Coverage is real: Jan 4 to Dec 26 covers 357 of 365 days = 97%.
        let records = vec![
            record("A", day(2026, 1, 4, 12), 1.0),
            record("B", day(2026, 12, 26, 12), 1.0),
        ];
        let story = build_story(&records, 2026).expect("story");
        assert_eq!(story.coverage_percent(), Some(97));
        let text = story.story_text();
        assert!(text.contains("Your 2026 wrapped"));
        assert!(text.contains("You played 2.0 h in 2 sessions, from JAN 4 – DEC 26, 2026."));
        assert!(text.contains("gamehours.pages.dev"));
    }

    #[test]
    fn story_playback_autoplays_taps_holds_and_wraps() {
        let slides = [SlideKind::Cover, SlideKind::YouPlayed, SlideKind::ShareCard];
        let mut playback = StoryPlayback::new(true);
        // Cover (2.8 s) plus 0.2 s moves into the second slide.
        playback.advance(&slides, 0.25);
        for _ in 0..11 {
            playback.advance(&slides, 0.25);
        }
        assert_eq!(playback.slide, 1);
        assert!(playback.playing);
        assert!(playback.time > 0.0 && playback.time < 0.4);
        // The last slide holds and stops autoplay at its full duration.
        playback.show_end(&slides);
        assert!(playback.ended(&slides));
        assert!(!playback.playing);
        playback.advance(&slides, 0.25);
        assert_eq!(playback.time, SlideKind::ShareCard.duration());
        // A tap on the last slide starts the story again.
        playback.next(&slides, true);
        assert_eq!(
            (playback.slide, playback.time, playback.playing),
            (0, 0.0, true)
        );
        // Next moves on and clamps at the end; previous wakes back.
        playback.next(&slides, true);
        playback.next(&slides, true);
        assert_eq!(playback.slide, 2);
        playback.prev(&slides);
        assert_eq!(playback.slide, 1);
        // Pause stops the clock; toggle resumes. A held press simply does not
        // call advance, so the slide time stays still.
        playback.toggle(&slides);
        assert!(!playback.playing);
        playback.advance(&slides, 0.25);
        assert_eq!(playback.time, 0.0);
        playback.toggle(&slides);
        playback.advance(&slides, 0.25);
        assert_eq!(playback.time, 0.25);
        // Progress runs from 0 on the first slide to 1 at the end.
        playback.restart(false);
        assert_eq!(playback.progress(&slides), 0.0);
        playback.show_end(&slides);
        assert_eq!(playback.progress(&slides), 1.0);
        // A shorter slide list clamps a stale position.
        playback.slide = 2;
        playback.time = 5.0;
        playback.clamp(&slides[..1]);
        assert_eq!(playback.slide, 0);
        assert!(!playback.playing);
    }
}
