// SPDX-License-Identifier: MIT OR Apache-2.0
//! Recurring tasks, on this device: when a task that repeats is completed, the next occurrence
//! is made here and sealed like any other task, so the server never learns that it repeats.

use chrono::{Datelike, Local, NaiveDate, TimeZone};
use hito_core::Recurrence;
use hito_protocol::TaskContent;

use crate::dates;

/// The day a timestamp falls on here, as days since 1970-01-01.
pub fn day_of(at: i64) -> Option<i64> {
    let d = Local.timestamp_millis_opt(at).single()?.date_naive();
    Some(i64::from(d.num_days_from_ce()) - 719_163)
}

/// Today here, as a day number.
pub fn today() -> i64 {
    day_of(dates::now_ms()).unwrap_or(0)
}

fn at_hour(day: i64, hour: u32, minute: u32, second: u32) -> Option<i64> {
    let date: NaiveDate = dates::date_of_day(day)?;
    let local = Local
        .from_local_datetime(&date.and_hms_opt(hour, minute, second)?)
        .earliest()?;
    Some(local.timestamp_millis())
}

/// The end of a day here: what a due date means.
pub fn end_of_day(day: i64) -> Option<i64> {
    at_hour(day, 23, 59, 59)
}

/// The start of a day here: what a start date means.
pub fn start_of_day(day: i64) -> Option<i64> {
    at_hour(day, 0, 0, 0)
}

/// The next occurrence of a completed recurring task: its new content and due date, or `None`
/// when the task does not repeat or its repetition has ended.
///
/// The next day counts from the task's due date (or its start, or today when it has neither),
/// and is never before `today`, so a task finished late does not come back already overdue. A
/// start date moves by the same number of days as the due date.
pub fn next_occurrence(
    content: &TaskContent,
    due_at: Option<i64>,
    today: i64,
) -> Option<(TaskContent, Option<i64>)> {
    let recurrence: Recurrence = content.recurrence?;
    let due = due_at.and_then(day_of);
    let start = content.start_at.and_then(day_of);
    let anchor = due.or(start).unwrap_or(today);
    let next = recurrence.next(anchor, today)?;
    let mut renewed = content.renewed();
    renewed.start_at = match start {
        Some(s) => Some(start_of_day(s.checked_add(next.checked_sub(anchor)?)?)?),
        None => None,
    };
    // A repeating task with no start date always gets a due date: that is what repeats.
    let due_at = if due.is_some() || start.is_none() {
        Some(end_of_day(next)?)
    } else {
        None
    };
    Some((renewed, due_at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hito_core::recur::days_from_civil;
    use hito_core::Repeat;
    use hito_protocol::ChecklistItem;

    fn day(y: i64, m: i64, d: i64) -> i64 {
        days_from_civil(y, m, d)
    }

    fn weekly() -> TaskContent {
        TaskContent {
            title: "Informe".into(),
            checklist: vec![
                ChecklistItem {
                    text: "datos".into(),
                    done: true,
                },
                ChecklistItem {
                    text: "revisión".into(),
                    done: true,
                },
            ],
            blocked_by: vec![hito_core::TaskId(3)],
            recurrence: Some(Recurrence::new(Repeat::Weekly, 1)),
            ..TaskContent::default()
        }
    }

    #[test]
    fn a_task_that_does_not_repeat_has_no_next() {
        let plain = TaskContent {
            title: "Una vez".into(),
            ..TaskContent::default()
        };
        assert!(next_occurrence(&plain, end_of_day(day(2026, 12, 2)), day(2026, 12, 2)).is_none());
    }

    #[test]
    fn the_next_one_comes_a_week_later_unticked_and_unblocked() {
        let due = end_of_day(day(2026, 12, 2));
        let (next, next_due) = next_occurrence(&weekly(), due, day(2026, 12, 2)).unwrap();
        assert_eq!(day_of(next_due.unwrap()), Some(day(2026, 12, 9)));
        assert_eq!(next.title, "Informe");
        assert!(next.checklist.iter().all(|i| !i.done));
        assert_eq!(next.checklist.len(), 2);
        assert!(next.blocked_by.is_empty());
        assert_eq!(
            next.recurrence,
            weekly().recurrence,
            "and it keeps repeating"
        );
    }

    #[test]
    fn a_task_finished_late_does_not_come_back_overdue() {
        let due = end_of_day(day(2026, 11, 1));
        let (_, next_due) = next_occurrence(&weekly(), due, day(2026, 12, 2)).unwrap();
        assert_eq!(day_of(next_due.unwrap()), Some(day(2026, 12, 6)));
    }

    #[test]
    fn the_start_date_moves_with_the_due_date() {
        let mut content = weekly();
        content.start_at = start_of_day(day(2026, 12, 1));
        let due = end_of_day(day(2026, 12, 4));
        let (next, next_due) = next_occurrence(&content, due, day(2026, 12, 4)).unwrap();
        assert_eq!(day_of(next_due.unwrap()), Some(day(2026, 12, 11)));
        assert_eq!(next.start_at.and_then(day_of), Some(day(2026, 12, 8)));
    }

    #[test]
    fn with_no_dates_it_counts_from_today_and_gets_a_due_date() {
        let (next, next_due) = next_occurrence(&weekly(), None, day(2026, 12, 2)).unwrap();
        assert_eq!(day_of(next_due.unwrap()), Some(day(2026, 12, 9)));
        assert_eq!(next.start_at, None);
    }

    #[test]
    fn it_stops_after_its_end_date() {
        let mut content = weekly();
        content.recurrence = Some(Recurrence {
            until: Some(day(2026, 12, 5)),
            ..Recurrence::new(Repeat::Weekly, 1)
        });
        let due = end_of_day(day(2026, 12, 2));
        assert!(next_occurrence(&content, due, day(2026, 12, 2)).is_none());
    }
}
