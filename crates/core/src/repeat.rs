//! How an event repeats, when its series ends, and which original starts the series has in a window
//! of dates. Everything runs on civil dates at the event's own wall-clock time, so a daylight-saving
//! change never moves an occurrence: the zone is applied only when an occurrence is shown.

mod civil;
mod split;
mod types;
mod walk;

use std::ops::Range;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};

use civil::{END_DAY, date_of, day_number};
pub use split::{SeriesSplit, rekey, split_until};
pub use types::{ByWeekday, End, Freq, OccurrenceKey, Repeat, RepeatError, Rule, Weekday};
use walk::walk;

/// The original starts of a series that fall on a date in `window` (half-open), in order. `first` is
/// the event's start and, for a rule, always counts as the first occurrence, even on a day the rule
/// does not pick (RFC 5545); a cycle's first day follows its pattern. `Count` counts from the first
/// occurrence, not from the window; an `Until` date is inclusive. Dates a rule names but the calendar
/// lacks (Feb 30) are skipped. [`Repeat::AfterCompleted`] has no fixed starts: use
/// [`next_after_completed`]. Expects a checked repeat; an unchecked one never panics, but what it
/// yields is unspecified.
#[must_use]
pub fn starts(repeat: &Repeat, end: End, first: DateTime, window: Range<Date>) -> Vec<DateTime> {
    let mut found = Vec::new();
    walk(
        repeat,
        end,
        first.date(),
        day_number(window.start)..day_number(window.end),
        |day| {
            if let Some(date) = date_of(day) {
                found.push(date.to_datetime(first.time()));
            }
            true
        },
    );
    found
}

/// The start of a series' last occurrence; `None` when it has none (it never ends, or it repeats
/// after completion). The store turns a counted series into this date once when it indexes, so a
/// window query need not count from the series' start; [`starts`] gives the same answer with either
/// end. Walks the series once, at worst to the calendar's last date.
#[must_use]
pub fn last_start(repeat: &Repeat, end: End, first: DateTime) -> Option<DateTime> {
    match (repeat, end) {
        (Repeat::None, _) => return Some(first),
        (Repeat::AfterCompleted { .. }, _) | (_, End::Never) => return None,
        _ => {}
    }
    let mut last = None;
    walk(
        repeat,
        end,
        first.date(),
        day_number(first.date())..END_DAY,
        |day| {
            last = Some(day);
            true
        },
    );
    Some(date_of(last?)?.to_datetime(first.time()))
}

/// How far past its `from` a preview looks: a hundred years.
const PREVIEW_DAYS: i64 = 36_525;

/// Up to `count` starts at or after `from`, in order, for a preview. Looks a hundred years past
/// `from` at most, so a rule naming a date the calendar lacks (Feb 30) answers quickly with nothing.
/// A [`Repeat::AfterCompleted`] series has its one pending start, after `last_completion`, wherever
/// `from` is.
#[must_use]
pub fn next_starts(
    repeat: &Repeat,
    end: End,
    first: DateTime,
    from: DateTime,
    count: usize,
    last_completion: Option<Date>,
) -> Vec<DateTime> {
    if count == 0 {
        return Vec::new();
    }
    if let Repeat::AfterCompleted { days } = repeat {
        return next_after_completed(first, *days, last_completion)
            .into_iter()
            .collect();
    }
    let from_day = day_number(from.date());
    let horizon = from_day.saturating_add(PREVIEW_DAYS).min(END_DAY);
    let mut found = Vec::new();
    walk(repeat, end, first.date(), from_day..horizon, |day| {
        let Some(date) = date_of(day) else {
            return false;
        };
        let start = date.to_datetime(first.time());
        if start >= from {
            found.push(start);
        }
        found.len() < count
    });
    found
}

/// The one pending occurrence of a [`Repeat::AfterCompleted`] series: `first` until it is completed,
/// then `days` after the last completion's date at the same time of day. `None` past the calendar's
/// last date.
#[must_use]
pub fn next_after_completed(
    first: DateTime,
    days: u32,
    last_completion: Option<Date>,
) -> Option<DateTime> {
    let Some(completed) = last_completion else {
        return Some(first);
    };
    let date = date_of(day_number(completed) + i64::from(days))?;
    Some(date.to_datetime(first.time()))
}

/// Whether an occurrence of a completable event was missed: it has ended and was not completed.
#[must_use]
pub fn is_missed(occurrence_end: Timestamp, now: Timestamp, completed: bool) -> bool {
    !completed && occurrence_end <= now
}

#[cfg(test)]
mod tests;
