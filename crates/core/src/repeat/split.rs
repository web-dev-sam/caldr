//! Splitting a series for "this and following", and moving its keys when its time of day changes.

use jiff::civil::DateTime;

use super::civil::{date_of, day_number};
use super::walk::walk;
use super::{End, OccurrenceKey, Repeat};

/// The two series that "this and following" makes from one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeriesSplit {
    /// The old series' end: `None` when no occurrence comes before the split, so nothing of it is
    /// left. A counted series keeps a count, the occurrences before the split; any other ends on the
    /// day before.
    pub old: Option<End>,
    /// The end of the new series starting at the split: a count keeps what remains, any other end is
    /// kept.
    pub new: End,
    /// How the new series repeats: a cycle is turned so the split day is its first, keeping its
    /// phase; anything else repeats as before.
    pub repeat: Repeat,
}

/// Splits a series at the occurrence `at` for "this and following". `at` must be one of the
/// series' occurrences.
#[must_use]
pub fn split_until(repeat: &Repeat, end: End, first: DateTime, at: OccurrenceKey) -> SeriesSplit {
    let mut earlier: u32 = 0;
    walk(
        repeat,
        end,
        first.date(),
        day_number(first.date())..day_number(at.date()),
        |_| {
            earlier = earlier.saturating_add(1);
            true
        },
    );
    let old = if earlier == 0 {
        None
    } else {
        match end {
            End::Count { .. } => Some(End::Count { count: earlier }),
            End::Never | End::Until { .. } => {
                date_of(day_number(at.date()) - 1).map(|date| End::Until { date })
            }
        }
    };
    let new = match end {
        End::Count { count } => End::Count {
            count: count.saturating_sub(earlier).max(1),
        },
        other => other,
    };
    let repeat = match repeat {
        Repeat::Cycle { pattern } if !pattern.is_empty() => {
            let mut pattern = pattern.clone();
            let shift = usize::try_from(day_number(at.date()) - day_number(first.date()))
                .map_or(0, |days| days % pattern.len());
            pattern.rotate_left(shift);
            Repeat::Cycle { pattern }
        }
        other => other.clone(),
    };
    SeriesSplit { old, new, repeat }
}

/// Moves a series' overrides or completions after its time of day changed: each key goes to the same
/// date at `first`'s time, and one whose date is no longer an occurrence of the series (`repeat`,
/// `end`, starting at `first`) is dropped. An [`Repeat::AfterCompleted`] series keeps all of them.
pub fn rekey<V>(
    entries: impl IntoIterator<Item = (OccurrenceKey, V)>,
    repeat: &Repeat,
    end: End,
    first: DateTime,
) -> Vec<(OccurrenceKey, V)> {
    let moved: Vec<(OccurrenceKey, V)> = entries
        .into_iter()
        .map(|(key, value)| (OccurrenceKey(key.date().to_datetime(first.time())), value))
        .collect();
    if matches!(repeat, Repeat::AfterCompleted { .. }) {
        return moved;
    }
    let days = moved.iter().map(|(key, _)| day_number(key.date()));
    let (Some(from), Some(last)) = (days.clone().min(), days.max()) else {
        return moved;
    };
    let mut occurring = Vec::new();
    walk(repeat, end, first.date(), from..last + 1, |day| {
        occurring.push(day);
        true
    });
    moved
        .into_iter()
        .filter(|(key, _)| occurring.binary_search(&day_number(key.date())).is_ok())
        .collect()
}
