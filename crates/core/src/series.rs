//! A series as the calendar shows it: the occurrences an event has on some days, with its overrides and
//! completions applied, and what changing or deleting one occurrence, it and the ones after it, or all
//! of them writes. Pure: the clock, the zones and a new event's id are passed in.

mod edit;
mod schedule;

use jiff::civil::{Date, DateTime};

pub use edit::{Scope, SeriesEdit, delete_scope, edit_scope, edit_series};
pub use schedule::{Schedule, Slot, expand};

use crate::TypeId;
use crate::event::{EventChange, EventError, Title, When};
use crate::place::Place;
use crate::repeat::{End, OccurrenceKey, Repeat, next_starts};

/// One occurrence's own changes, keyed by its original start. Each field is a value of its own, so a
/// move on one device and a rename on another both survive a merge.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Override {
    /// Skipped: the occurrence is not shown.
    pub cancelled: bool,
    pub title: Option<Title>,
    pub type_id: Option<TypeId>,
    /// Moved or resized: when it happens instead.
    pub when: Option<When>,
    /// `Some(None)` removes the place from this occurrence.
    pub location: Option<Option<Place>>,
    pub description: Option<String>,
}

impl Override {
    /// The parts that decide whether and where the occurrence shows: what the store's index keeps.
    #[must_use]
    pub fn timing_part(&self) -> Self {
        Self {
            cancelled: self.cancelled,
            when: self.when.clone(),
            ..Self::default()
        }
    }

    /// Changes nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The fields an edit of this one occurrence sets.
    fn of_change(change: EventChange) -> Self {
        Self {
            cancelled: false,
            title: change.title,
            type_id: change.type_id,
            when: change.when,
            location: change.location,
            description: change.description,
        }
    }

    /// `other`'s fields over these.
    fn apply(&mut self, other: Self) {
        self.cancelled |= other.cancelled;
        if other.title.is_some() {
            self.title = other.title;
        }
        if other.type_id.is_some() {
            self.type_id = other.type_id;
        }
        if other.when.is_some() {
            self.when = other.when;
        }
        if other.location.is_some() {
            self.location = other.location;
        }
        if other.description.is_some() {
            self.description = other.description;
        }
    }

    /// Stops overriding what `change` sets.
    fn clear(&mut self, change: &EventChange) {
        if change.title.is_some() {
            self.title = None;
        }
        if change.type_id.is_some() {
            self.type_id = None;
        }
        if change.when.is_some() {
            self.when = None;
        }
        if change.location.is_some() {
            self.location = None;
        }
        if change.description.is_some() {
            self.description = None;
        }
    }
}

/// How many dates the repeat editor's preview shows.
pub const PREVIEW_COUNT: usize = 5;

/// The first [`PREVIEW_COUNT`] starts from `from` on of a series beginning at `first`, for the
/// repeat editor; a repeat after completion has its one pending start, after `last_completion`.
/// Refuses a repeat that does not go with its end, as saving it would.
pub fn preview_starts(
    repeat: &Repeat,
    end: End,
    first: DateTime,
    from: DateTime,
    last_completion: Option<Date>,
) -> Result<Vec<DateTime>, EventError> {
    let (repeat, end, _) = check_series(repeat.clone(), end, false)?;
    Ok(next_starts(
        &repeat,
        end,
        first,
        from.max(first),
        PREVIEW_COUNT,
        last_completion,
    ))
}

/// Checks a repeat with its end, and settles what follows from it (see [`settle_series`]).
pub(crate) fn check_series(
    repeat: Repeat,
    end: End,
    completable: bool,
) -> Result<(Repeat, End, bool), EventError> {
    let (end, completable) = settle_series(&repeat, end, completable);
    repeat
        .check(end)
        .map_err(|reason| EventError::InvalidRepeat { reason })?;
    Ok((repeat, end, completable))
}

/// What a repeat settles of the rest: an event that happens once and a repeat after completion have
/// no end, and a repeat after completion is completable. Applied to what is read too, so a merge of
/// two devices' edits (one set an end, the other a repeat after completion) never hides an event.
#[must_use]
pub fn settle_series(repeat: &Repeat, end: End, completable: bool) -> (End, bool) {
    match repeat {
        Repeat::None => (End::Never, completable),
        Repeat::AfterCompleted { .. } => (End::Never, true),
        Repeat::Rule(_) | Repeat::Cycle { .. } => (end, completable),
    }
}

/// The key of the occurrence `when` starts: its start, midnight for an all-day event.
#[must_use]
pub(crate) fn key_of(when: &When) -> OccurrenceKey {
    match when {
        When::Timed { start, .. } => OccurrenceKey::new(*start),
        When::AllDay { start, .. } => OccurrenceKey::all_day(*start),
    }
}

/// `when`'s kind and length, starting at `start` (on its date, for an all-day event).
fn when_at(when: &When, start: DateTime) -> When {
    match when {
        When::Timed { zone, duration, .. } => When::Timed {
            start,
            zone: zone.clone(),
            duration: *duration,
        },
        When::AllDay { days, .. } => When::AllDay {
            start: start.date(),
            days: *days,
        },
    }
}

#[cfg(test)]
mod tests;
