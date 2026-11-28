//! The latest edit wins. Two devices that change one field while apart both keep their value in the
//! document; the one that shows is the one edited last by the editing device's clock, the rule a
//! person expects, and the same on every device.

use jiff::{SignedDuration, Timestamp};

/// How far after the reading device's clock an edit may be dated and still count with its time.
/// A device whose clock is further ahead would otherwise win every conflict for as long as it is
/// ahead; skews of minutes or hours (a clock set by hand, a zone mistaken) stay well inside.
pub const EDIT_CLOCK_MARGIN: SignedDuration = SignedDuration::from_hours(24);

/// The time an edit dated `at` counts with when read at `now`: none when it is dated more than
/// [`EDIT_CLOCK_MARGIN`] after `now`, by a clock far ahead.
#[must_use]
pub fn counted_edit_time(at: Timestamp, now: Timestamp) -> Option<Timestamp> {
    let limit = now.checked_add(EDIT_CLOCK_MARGIN).unwrap_or(Timestamp::MAX);
    (at <= limit).then_some(at)
}

/// Which of one field's concurrent values shows, given when each was edited, in the order the
/// document keeps them (its own winner last): the index of the newest edit.
///
/// An edit with no time (written before edits were dated) or one that does not count at `now`
/// ([`counted_edit_time`]) loses to every edit with a time; equal times, and no times at all, go to
/// the later value in the document's order, so every device picks the same. `None` only for no
/// values.
#[must_use]
pub fn latest_edit(times: &[Option<Timestamp>], now: Timestamp) -> Option<usize> {
    times
        .iter()
        .map(|at| at.and_then(|at| counted_edit_time(at, now)))
        .enumerate()
        .max_by_key(|&(index, at)| (at, index))
        .map(|(index, _)| index)
}

#[cfg(test)]
mod tests;
