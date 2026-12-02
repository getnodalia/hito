// SPDX-License-Identifier: MIT OR Apache-2.0
//! Recurring tasks: how often a task comes back, and on which day.
//!
//! A recurrence is sealed with the task, so the server never learns that a task repeats. When a
//! client completes a recurring task it makes the next one itself. Days are numbers of days since
//! 1970-01-01 in the person's calendar, so the arithmetic needs no clock and no time zone.

use serde::{Deserialize, Serialize};

/// The most steps between two occurrences, per unit.
pub const INTERVAL_MAX: u32 = 99;

/// Days either side of 1970 that the calendar arithmetic accepts (about 27,000 years).
const DAY_RANGE: u64 = 10_000_000;

/// How the interval is counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    Daily,
    /// Monday to Friday; the interval is ignored.
    Weekdays,
    Weekly,
    Monthly,
    Yearly,
}

impl Repeat {
    pub const ALL: [Repeat; 5] = [
        Repeat::Daily,
        Repeat::Weekdays,
        Repeat::Weekly,
        Repeat::Monthly,
        Repeat::Yearly,
    ];
}

/// "Every `interval` days, weeks, months or years", until `until` if it has an end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recurrence {
    pub every: Repeat,
    /// At least 1, at most [`INTERVAL_MAX`].
    pub interval: u32,
    /// The last day (as a day number) a new task may fall on. `None` repeats for ever.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
}

impl Recurrence {
    pub const fn new(every: Repeat, interval: u32) -> Recurrence {
        Recurrence {
            every,
            interval,
            until: None,
        }
    }

    /// The same recurrence with its interval brought into range.
    pub fn clamped(self) -> Recurrence {
        Recurrence {
            interval: self.interval.clamp(1, INTERVAL_MAX),
            ..self
        }
    }

    /// The day `n` occurrences after `anchor`. Months and years keep the anchor's day of the
    /// month where they can, so 31 January goes to 28 February and back to 31 March.
    pub fn step(&self, anchor: i64, n: u32) -> Option<i64> {
        if anchor.unsigned_abs() > DAY_RANGE {
            return None;
        }
        let k = i64::from(self.interval.clamp(1, INTERVAL_MAX)) * i64::from(n);
        match self.every {
            Repeat::Daily => anchor.checked_add(k),
            Repeat::Weekly => anchor.checked_add(k.checked_mul(7)?),
            Repeat::Weekdays => Some(add_weekdays(anchor, i64::from(n))),
            Repeat::Monthly => add_months(anchor, k),
            Repeat::Yearly => add_months(anchor, k.checked_mul(12)?),
        }
    }

    /// The first occurrence after `anchor` that is not before `floor` (usually today, so a task
    /// finished late does not come back already overdue several times over). `None` once it is
    /// past its end, or if the arithmetic runs out of range.
    pub fn next(&self, anchor: i64, floor: i64) -> Option<i64> {
        // Bounded: a daily task finished a few years late still ends well inside this.
        for n in 1..=5_000u32 {
            let day = self.step(anchor, n)?;
            if day < floor {
                continue;
            }
            return match self.until {
                Some(end) if day > end => None,
                _ => Some(day),
            };
        }
        None
    }
}

/// 0 is Sunday: 1970-01-01 was a Thursday.
fn weekday(day: i64) -> i64 {
    (day + 4).rem_euclid(7)
}

fn add_weekdays(mut day: i64, n: i64) -> i64 {
    // From a Saturday or Sunday, the first weekday after is the Monday.
    let mut left = n;
    while left > 0 {
        day += 1;
        if !matches!(weekday(day), 0 | 6) {
            left -= 1;
        }
    }
    day
}

fn add_months(day: i64, months: i64) -> Option<i64> {
    let (y, m, d) = civil_from_days(day);
    let total = y.checked_mul(12)?.checked_add(m - 1)?.checked_add(months)?;
    let (ny, nm) = (total.div_euclid(12), total.rem_euclid(12) + 1);
    let last = days_in_month(ny, nm);
    Some(days_from_civil(ny, nm, d.min(last)))
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if is_leap(y) => 29,
        _ => 28,
    }
}

/// Days since 1970-01-01 of a calendar date (proleptic Gregorian).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The calendar date `(year, month, day)` of a day number.
pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i64, m: i64, d: i64) -> i64 {
        days_from_civil(y, m, d)
    }

    #[test]
    fn civil_dates_round_trip() {
        assert_eq!(day(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        for z in (-800_000..800_000).step_by(997) {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z);
        }
        assert_eq!(civil_from_days(day(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(weekday(day(2026, 12, 2)), 3); // a Wednesday
    }

    #[test]
    fn daily_and_weekly_steps() {
        let start = day(2026, 11, 30);
        assert_eq!(
            Recurrence::new(Repeat::Daily, 1).step(start, 1),
            Some(day(2026, 12, 1))
        );
        assert_eq!(
            Recurrence::new(Repeat::Weekly, 2).step(start, 1),
            Some(day(2026, 12, 14))
        );
    }

    #[test]
    fn weekdays_skip_the_weekend() {
        let friday = day(2026, 12, 4);
        let rec = Recurrence::new(Repeat::Weekdays, 1);
        assert_eq!(rec.step(friday, 1), Some(day(2026, 12, 7)));
        assert_eq!(rec.step(friday, 6), Some(day(2026, 12, 14)));
        // Starting on a Saturday, the first weekday is the Monday.
        assert_eq!(rec.step(day(2026, 12, 5), 1), Some(day(2026, 12, 7)));
    }

    #[test]
    fn months_keep_the_day_and_clamp_to_the_month() {
        let rec = Recurrence::new(Repeat::Monthly, 1);
        let jan31 = day(2026, 1, 31);
        assert_eq!(rec.step(jan31, 1), Some(day(2026, 2, 28)));
        assert_eq!(rec.step(jan31, 2), Some(day(2026, 3, 31)));
        assert_eq!(rec.step(day(2026, 11, 15), 3), Some(day(2027, 2, 15)));
        let leap = Recurrence::new(Repeat::Yearly, 1);
        assert_eq!(leap.step(day(2024, 2, 29), 1), Some(day(2025, 2, 28)));
        assert_eq!(leap.step(day(2024, 2, 29), 4), Some(day(2028, 2, 29)));
    }

    #[test]
    fn a_late_task_comes_back_from_today_not_from_the_past() {
        let rec = Recurrence::new(Repeat::Weekly, 1);
        let due = day(2026, 11, 1);
        let today = day(2026, 12, 2);
        // Weekly from 1 November: 8, 15, 22, 29 Nov are past; 6 Dec is the first not before today.
        assert_eq!(rec.next(due, today), Some(day(2026, 12, 6)));
        // On time: just the next one.
        assert_eq!(rec.next(due, day(2026, 11, 1)), Some(day(2026, 11, 8)));
    }

    #[test]
    fn it_stops_after_its_end() {
        let rec = Recurrence {
            until: Some(day(2026, 12, 10)),
            ..Recurrence::new(Repeat::Weekly, 1)
        };
        assert_eq!(rec.next(day(2026, 12, 2), 0), Some(day(2026, 12, 9)));
        assert_eq!(rec.next(day(2026, 12, 9), 0), None);
    }

    #[test]
    fn hostile_numbers_never_panic() {
        let rec = Recurrence::new(Repeat::Yearly, u32::MAX);
        assert!(rec.step(i64::MAX, 1).is_none());
        assert!(rec.next(i64::MAX / 2, 0).is_none());
        assert!(rec.next(0, 0).is_some());
        let zero = Recurrence::new(Repeat::Daily, 0);
        assert_eq!(zero.step(10, 1), Some(11), "an interval of 0 counts as 1");
        assert_eq!(Recurrence::new(Repeat::Monthly, 1).step(i64::MIN, 1), None);
    }
}
