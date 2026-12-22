//! Dates as people type and read them: `YYYY-MM-DD` in the computer's time zone. A due date means
//! the end of that day, so a task due today is not overdue until tonight.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use chrono::{Datelike, Local, NaiveDate, NaiveTime, TimeZone};

use crate::i18n::tr;
use crate::settings::DateFormat;

/// The day a timestamp (milliseconds) falls on here, as `YYYY-MM-DD`.
pub fn date_text(at: i64) -> String {
    Local
        .timestamp_millis_opt(at)
        .single()
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

/// The short name of a month (1 to 12) in the interface language.
pub fn month_short(month: u32) -> &'static str {
    match month {
        1 => tr("Jan"),
        2 => tr("Feb"),
        3 => tr("Mar"),
        4 => tr("Apr"),
        5 => tr("May"),
        6 => tr("Jun"),
        7 => tr("Jul"),
        8 => tr("Aug"),
        9 => tr("Sep"),
        10 => tr("Oct"),
        11 => tr("Nov"),
        _ => tr("Dec"),
    }
}

static TWELVE_HOURS: AtomicBool = AtomicBool::new(false);
static DATE: AtomicU8 = AtomicU8::new(0);

/// How [`short`] and [`when`] write, from Preferences. Kept for the whole app, like the language.
pub fn set(twelve_hours: bool, date: DateFormat) {
    TWELVE_HOURS.store(twelve_hours, Ordering::Relaxed);
    DATE.store(date as u8, Ordering::Relaxed);
}

fn format() -> DateFormat {
    match DATE.load(Ordering::Relaxed) {
        1 => DateFormat::DayFirst,
        2 => DateFormat::MonthFirst,
        3 => DateFormat::Iso,
        _ => DateFormat::Words,
    }
}

fn day_text(d: NaiveDate, format: DateFormat) -> String {
    match format {
        DateFormat::Words => format!("{} {} {}", d.day(), month_short(d.month()), d.year()),
        DateFormat::DayFirst => d.format("%d/%m/%Y").to_string(),
        DateFormat::MonthFirst => d.format("%m/%d/%Y").to_string(),
        DateFormat::Iso => d.format("%Y-%m-%d").to_string(),
    }
}

fn time_text(t: NaiveTime, twelve_hours: bool) -> String {
    let pattern = if twelve_hours { "%-I:%M %p" } else { "%H:%M" };
    t.format(pattern).to_string()
}

/// A short readable day ("18 Nov 2026"), in the format chosen in Preferences.
pub fn short(at: i64) -> String {
    Local
        .timestamp_millis_opt(at)
        .single()
        .map(|d| day_text(d.date_naive(), format()))
        .unwrap_or_default()
}

/// Day and time, for activity and comments.
pub fn when(at: i64) -> String {
    Local
        .timestamp_millis_opt(at)
        .single()
        .map(|d| {
            format!(
                "{}, {}",
                day_text(d.date_naive(), format()),
                time_text(d.time(), TWELVE_HOURS.load(Ordering::Relaxed))
            )
        })
        .unwrap_or_default()
}

/// The calendar date of a day number (days since 1970-01-01).
pub fn date_of_day(day: i64) -> Option<NaiveDate> {
    NaiveDate::from_num_days_from_ce_opt(i32::try_from(day.checked_add(719_163)?).ok()?)
}

/// A typed date: `Some(None)` for an empty field (no date), `Some(Some(ms))` for the end of that
/// day here, `None` when it is not a date.
pub fn parse_date(text: &str) -> Option<Option<i64>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(None);
    }
    let day = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    let end = day.and_hms_opt(23, 59, 59)?;
    let local = Local.from_local_datetime(&end).earliest()?;
    Some(Some(local.timestamp_millis()))
}

/// A typed start date: like [`parse_date`], but the start of that day, so a task that starts
/// today already covers today on the timeline.
pub fn parse_start(text: &str) -> Option<Option<i64>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(None);
    }
    let day = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    let start = day.and_hms_opt(0, 0, 0)?;
    let local = Local.from_local_datetime(&start).earliest()?;
    Some(Some(local.timestamp_millis()))
}

/// The computer's offset from UTC right now, in milliseconds, for day arithmetic.
pub fn utc_offset_ms() -> i64 {
    i64::from(Local::now().offset().local_minus_utc()) * 1000
}

/// Now, in milliseconds.
pub fn now_ms() -> i64 {
    Local::now().timestamp_millis()
}

/// Whole days from now until `at` (negative when past), counted by calendar day here.
pub fn days_until(at: i64) -> i64 {
    let today = Local::now().date_naive();
    Local
        .timestamp_millis_opt(at)
        .single()
        .map(|d| (d.date_naive() - today).num_days())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_date_is_the_beginning_of_its_day() {
        assert_eq!(parse_start(""), Some(None));
        assert_eq!(parse_start("soon"), None);
        let (Some(Some(start)), Some(Some(end))) =
            (parse_start("2026-11-18"), parse_date("2026-11-18"))
        else {
            panic!("a valid date");
        };
        assert_eq!(date_text(start), "2026-11-18");
        assert!(start < end && end - start < 86_400_000);
    }

    #[test]
    fn each_format_writes_the_same_moment_its_own_way() {
        let (Some(day), Some(time)) = (
            NaiveDate::from_ymd_opt(2026, 11, 8),
            NaiveTime::from_hms_opt(15, 5, 0),
        ) else {
            panic!("a valid moment");
        };
        assert_eq!(day_text(day, DateFormat::DayFirst), "08/11/2026");
        assert_eq!(day_text(day, DateFormat::MonthFirst), "11/08/2026");
        assert_eq!(day_text(day, DateFormat::Iso), "2026-11-08");
        assert!(day_text(day, DateFormat::Words).starts_with("8 "));
        assert_eq!(time_text(time, false), "15:05");
        assert_eq!(time_text(time, true), "3:05 PM");
    }

    #[test]
    fn typed_dates_round_trip() {
        assert_eq!(parse_date("  "), Some(None));
        assert_eq!(parse_date("mañana"), None);
        assert_eq!(parse_date("2026-02-30"), None);
        let Some(Some(at)) = parse_date("2026-11-18") else {
            panic!("a valid date");
        };
        assert_eq!(date_text(at), "2026-11-18");
    }
}
