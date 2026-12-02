// SPDX-License-Identifier: MIT OR Apache-2.0
//! Planning arithmetic shared by every client: blocked tasks, the span a task covers on the
//! timeline, and the figures behind the project insights (burndown, workload, velocity).
//!
//! Nothing here does I/O, and nothing needs the task text: the server never sees estimates or
//! dependencies (they are sealed with the task), so clients compute all of this after opening.

use crate::{Status, TaskId};

/// One day, in milliseconds.
pub const DAY_MS: i64 = 86_400_000;

/// A task is blocked while at least one task it waits for is not done. A blocker that is not in
/// the list (deleted, or in a project this device has not loaded) does not block.
pub fn is_blocked(blockers: &[TaskId], status_of: impl Fn(TaskId) -> Option<Status>) -> bool {
    blockers
        .iter()
        .any(|b| status_of(*b).is_some_and(|s| !s.is_done()))
}

/// Whether making `from` wait for `to` would close a loop (`to` already waits, directly or not,
/// for `from`), or is the task waiting for itself. `waits_for` lists what a task waits for.
pub fn would_cycle(from: TaskId, to: TaskId, waits_for: impl Fn(TaskId) -> Vec<TaskId>) -> bool {
    if from == to {
        return true;
    }
    let mut seen: Vec<TaskId> = vec![to];
    let mut stack = vec![to];
    // Bounded: a project holds at most a few thousand tasks, and each is visited once.
    while let Some(t) = stack.pop() {
        for next in waits_for(t) {
            if next == from {
                return true;
            }
            if !seen.contains(&next) {
                seen.push(next);
                stack.push(next);
            }
        }
        if seen.len() > 10_000 {
            return true;
        }
    }
    false
}

/// The days a task covers on the timeline, as `(start, end)` in milliseconds with `end >= start`.
///
/// It starts on its start date, else when it was created; it ends on its due date, else one
/// week after it starts (a bar a person can still grab). A due date before the start pulls the
/// start back so a bar never has a negative length.
pub fn span(start_at: Option<i64>, due_at: Option<i64>, created_at: i64) -> (i64, i64) {
    let start = start_at.unwrap_or(created_at);
    let end = due_at.unwrap_or_else(|| start.saturating_add(7 * DAY_MS));
    if end < start {
        (end, end)
    } else {
        (start, end)
    }
}

/// Tasks still open at the end of each of `days` consecutive days ending with the day that holds
/// `now`: a task counts from the day it was created until the day it was completed. `tz_offset_ms`
/// is the computer's offset from UTC, so days begin at local midnight.
pub fn open_by_day(
    tasks: &[(i64, Option<i64>)],
    now: i64,
    days: usize,
    tz_offset_ms: i64,
) -> Vec<u32> {
    let today = (now.saturating_add(tz_offset_ms)).div_euclid(DAY_MS);
    (0..days)
        .map(|i| {
            let day = today - (days.saturating_sub(1 + i)) as i64;
            let end = (day + 1)
                .saturating_mul(DAY_MS)
                .saturating_sub(tz_offset_ms);
            let open = tasks
                .iter()
                .filter(|(created, completed)| *created < end && completed.is_none_or(|c| c >= end))
                .count();
            u32::try_from(open).unwrap_or(u32::MAX)
        })
        .collect()
}

/// Tasks completed in each of `weeks` consecutive 7-day windows ending at `now`, oldest first.
pub fn completed_per_week(completed: &[i64], now: i64, weeks: usize) -> Vec<u32> {
    (0..weeks)
        .map(|i| {
            let back = (weeks - 1 - i) as i64;
            let end = now.saturating_sub(back * 7 * DAY_MS);
            let start = end.saturating_sub(7 * DAY_MS);
            let n = completed
                .iter()
                .filter(|c| **c > start && **c <= end)
                .count();
            u32::try_from(n).unwrap_or(u32::MAX)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: TaskId = TaskId(1);
    const B: TaskId = TaskId(2);
    const C: TaskId = TaskId(3);

    #[test]
    fn a_task_is_blocked_only_by_open_tasks_it_can_see() {
        let status = |id| match id {
            A => Some(Status::Done),
            B => Some(Status::InProgress),
            _ => None,
        };
        assert!(!is_blocked(&[], status));
        assert!(!is_blocked(&[A], status));
        assert!(is_blocked(&[A, B], status));
        assert!(!is_blocked(&[C], status));
    }

    #[test]
    fn waiting_loops_are_found_however_long() {
        // B waits for C, C waits for A: A may not wait for B.
        let waits = |t| match t {
            B => vec![C],
            C => vec![A],
            _ => vec![],
        };
        assert!(would_cycle(A, B, waits));
        assert!(would_cycle(A, A, waits));
        assert!(!would_cycle(B, A, waits));
        // A loop that does not include `from` still ends.
        let looped = |t| match t {
            B => vec![C],
            C => vec![B],
            _ => vec![],
        };
        assert!(!would_cycle(A, B, looped));
    }

    #[test]
    fn a_span_never_runs_backwards() {
        let created = 10 * DAY_MS;
        assert_eq!(span(None, None, created), (created, created + 7 * DAY_MS));
        assert_eq!(
            span(Some(created), Some(created + DAY_MS), 0),
            (created, created + DAY_MS)
        );
        assert_eq!(
            span(Some(created), Some(created - DAY_MS), 0),
            (created - DAY_MS, created - DAY_MS)
        );
    }

    #[test]
    fn the_burndown_counts_a_task_from_its_creation_to_its_completion() {
        let now = 10 * DAY_MS + 5;
        // Created on day 8, done on day 9; another created on day 9 and still open.
        let tasks = [
            (8 * DAY_MS + 1, Some(9 * DAY_MS + 1)),
            (9 * DAY_MS + 1, None),
        ];
        assert_eq!(open_by_day(&tasks, now, 4, 0), vec![0, 1, 1, 1]);
        // Day boundaries follow the local zone.
        let late = [(9 * DAY_MS + 23 * 3_600_000, None)];
        assert_eq!(open_by_day(&late, now, 2, 2 * 3_600_000), vec![0, 1]);
    }

    #[test]
    fn velocity_buckets_by_week_and_ignores_the_future() {
        let now = 30 * DAY_MS;
        let done = [
            now - DAY_MS,
            now - 2 * DAY_MS,
            now - 9 * DAY_MS,
            now + DAY_MS,
        ];
        assert_eq!(completed_per_week(&done, now, 3), vec![0, 1, 2]);
    }
}
