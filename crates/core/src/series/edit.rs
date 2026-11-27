//! Changing or deleting one occurrence of a series, it and the ones after it, or all of them.

use std::collections::BTreeMap;

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use serde::Deserialize;

use super::{Override, check_series, key_of, when_at};
use crate::event::{Event, EventChange, EventError, EventId, NewEvent, When, Zones};
use crate::repeat::{ByWeekday, End, OccurrenceKey, Repeat, Rule, SeriesSplit, rekey, split_until};

/// Which occurrences of a series a change or a delete is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    This,
    Following,
    All,
}

/// What a change to a series writes. The store applies it in this order: the event's own fields, the
/// removed overrides and completions, the written ones, the event split off, the delete.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeriesEdit {
    /// The event's own fields; one left `None` is not written.
    pub change: EventChange,
    pub removed_overrides: Vec<OccurrenceKey>,
    /// Written field by field: only the fields set, and `cancelled` only when true.
    pub overrides: Vec<(OccurrenceKey, Override)>,
    pub removed_completions: Vec<OccurrenceKey>,
    pub completions: Vec<(OccurrenceKey, Timestamp)>,
    /// The series "this and following" starts, under the id passed in.
    pub split_off: Option<(EventId, NewEvent)>,
    /// Set when the whole event goes.
    pub deleted_at: Option<Timestamp>,
}

/// Changes the occurrence `key` of `event`, the ones after it too, or all of them:
/// - this one: an override with the changed fields; a changed repeat is refused;
/// - this and following: the series ends before `key`, and a new one under `new_id` starts there with
///   the edited fields, taking the overrides and completions from `key` on;
/// - all: the series changes, and a new time moves it as far as this occurrence moved, its overrides
///   and completions with it (onto the same dates at the new time; ones that no longer land are
///   dropped).
///
/// An event that happens once has only "all", and so has "this and following" from the first
/// occurrence or on a series repeating after completion.
pub fn edit_scope(
    event: &Event,
    key: OccurrenceKey,
    scope: Scope,
    change: EventChange,
    new_id: EventId,
    zones: &(impl Zones + ?Sized),
    home: &TimeZone,
) -> Result<SeriesEdit, EventError> {
    let start = require_occurrence(event, key, zones, home)?;
    match scope_for(&event.repeat, scope) {
        Scope::This => {
            let series_changed = change.repeat.as_ref().is_some_and(|r| *r != event.repeat)
                || change.end.is_some_and(|end| end != event.end)
                || change
                    .completable
                    .is_some_and(|completable| completable != event.completable);
            if series_changed {
                return Err(EventError::RepeatForOne);
            }
            // The reminder is the event's, so it changes for the whole series.
            Ok(SeriesEdit {
                change: EventChange {
                    reminder: change.reminder,
                    ..EventChange::default()
                },
                overrides: vec![(key, Override::of_change(change))],
                ..SeriesEdit::default()
            })
        }
        Scope::Following => match split_until(&event.repeat, event.end, start, key) {
            SeriesSplit {
                old: Some(old_end),
                new,
                repeat,
            } => split(event, key, change, old_end, (repeat, new), new_id),
            SeriesSplit { old: None, .. } => edit_all(event, key, change),
        },
        Scope::All => edit_all(event, key, change),
    }
}

/// Deletes the occurrence `key` of `event` (an override that cancels it), the ones after it too (the
/// series ends before it), or the whole event (deleted at `at`, so it can be restored).
pub fn delete_scope(
    event: &Event,
    key: OccurrenceKey,
    scope: Scope,
    at: Timestamp,
    zones: &(impl Zones + ?Sized),
    home: &TimeZone,
) -> Result<SeriesEdit, EventError> {
    let start = require_occurrence(event, key, zones, home)?;
    let delete = SeriesEdit {
        deleted_at: Some(at),
        ..SeriesEdit::default()
    };
    Ok(match scope_for(&event.repeat, scope) {
        Scope::This => SeriesEdit {
            overrides: vec![(
                key,
                Override {
                    cancelled: true,
                    ..Override::default()
                },
            )],
            ..SeriesEdit::default()
        },
        Scope::Following => match split_until(&event.repeat, event.end, start, key).old {
            Some(end) => SeriesEdit {
                change: EventChange {
                    end: Some(end),
                    ..EventChange::default()
                },
                ..SeriesEdit::default()
            },
            None => delete,
        },
        Scope::All => delete,
    })
}

/// Changes the whole series as the event's own fields: `change.when` is the new first occurrence. A new
/// start moves the overrides and completions with it, as [`edit_scope`] does for "all".
pub fn edit_series(event: &Event, change: EventChange) -> Result<SeriesEdit, EventError> {
    edit_series_touching(event, change, None)
}

fn scope_for(repeat: &Repeat, scope: Scope) -> Scope {
    match (repeat, scope) {
        (Repeat::None, _) | (Repeat::AfterCompleted { .. }, Scope::Following) => Scope::All,
        _ => scope,
    }
}

/// The series' first start, once `key` is known to be one of its occurrences.
fn require_occurrence(
    event: &Event,
    key: OccurrenceKey,
    zones: &(impl Zones + ?Sized),
    home: &TimeZone,
) -> Result<DateTime, EventError> {
    let schedule = event.schedule(zones).ok_or(EventError::OutOfRange)?;
    if !schedule.has_occurrence(key, zones, home) {
        return Err(EventError::NoSuchOccurrence);
    }
    Ok(schedule.start())
}

/// Where the occurrence `key` of `event` shows: moved by its override, or at its original start.
fn shown_at(event: &Event, key: OccurrenceKey) -> When {
    event
        .overrides
        .get(&key)
        .and_then(|changed| changed.when.clone())
        .unwrap_or_else(|| when_at(&event.when, key.start()))
}

/// "All" from the occurrence `key`: the series moves as far as this occurrence moved, and on this
/// occurrence a field it overrides takes the new value too, so the edit shows where it was made. A
/// series repeating after completion keeps its dates (its check-offs stay on their days): it takes
/// only the new time of day, and a move to another day stays on this occurrence.
fn edit_all(
    event: &Event,
    key: OccurrenceKey,
    mut change: EventChange,
) -> Result<SeriesEdit, EventError> {
    let existing = event.overrides.get(&key);
    let mut touched = existing.map_or_default(|existing| Override {
        cancelled: false,
        title: existing.title.as_ref().and(change.title.clone()),
        type_id: existing.type_id.and(change.type_id),
        when: existing.when.as_ref().and(change.when.clone()),
        location: existing.location.as_ref().and(change.location.clone()),
        description: existing
            .description
            .as_ref()
            .and(change.description.clone()),
    });
    if let Some(to) = change.when.clone() {
        let mut series = shift(&event.when, &shown_at(event, key), &to)?;
        if matches!(event.repeat, Repeat::AfterCompleted { .. }) {
            let time = key_of(&series).start().time();
            series = when_at(&series, key_of(&event.when).date().to_datetime(time));
            if key_of(&to).date() != key.date() {
                touched.when = Some(to);
            }
        }
        change.when = Some(series);
    }
    let touched = (!touched.is_empty()).then_some((key, touched));
    edit_series_touching(event, change, touched)
}

/// `first` moved by as much as `shown` was moved to `to`, in `to`'s kind and length.
fn shift(first: &When, shown: &When, to: &When) -> Result<When, EventError> {
    let moved = key_of(to).start().duration_since(key_of(shown).start());
    let start = key_of(first)
        .start()
        .checked_add(moved)
        .map_err(|_| EventError::OutOfRange)?;
    Ok(when_at(to, start))
}

/// How many days from `from`'s date to `to`'s.
fn days_between(from: OccurrenceKey, to: OccurrenceKey) -> Result<i32, EventError> {
    from.date()
        .until(to.date())
        .map(|span| span.get_days())
        .map_err(|_| EventError::OutOfRange)
}

/// `repeat` for a series whose first date moved `days` days: chosen weekdays move along, so the
/// series keeps its rhythm. Parts a move by days cannot carry (a weekday's ordinal, days of the
/// month, months, positions) are refused: the person picks new repeat days.
fn shift_repeat(repeat: &Repeat, days: i32) -> Result<Repeat, EventError> {
    let Repeat::Rule(rule) = repeat else {
        return Ok(repeat.clone());
    };
    let picks_days = !rule.by_weekday.is_empty()
        || !rule.by_month_day.is_empty()
        || !rule.by_month.is_empty()
        || !rule.by_set_pos.is_empty();
    if days == 0 || !picks_days {
        return Ok(repeat.clone());
    }
    let only_weekdays = rule.by_month_day.is_empty()
        && rule.by_month.is_empty()
        && rule.by_set_pos.is_empty()
        && rule
            .by_weekday
            .iter()
            .all(|picked| picked.ordinal.is_none());
    if !only_weekdays {
        return Err(EventError::MoveNeedsNewDays);
    }
    let by_weekday = rule
        .by_weekday
        .iter()
        .map(|picked| ByWeekday {
            ordinal: None,
            weekday: jiff::civil::Weekday::from(picked.weekday)
                .wrapping_add(days)
                .into(),
        })
        .collect();
    Ok(Repeat::Rule(Rule {
        by_weekday,
        ..rule.clone()
    }))
}

fn edit_series_touching(
    event: &Event,
    change: EventChange,
    touched: Option<(OccurrenceKey, Override)>,
) -> Result<SeriesEdit, EventError> {
    let old_first = key_of(&event.when);
    let new_first = change.when.as_ref().map_or(old_first, key_of);
    let repeat = match &change.repeat {
        Some(repeat) => repeat.clone(),
        None => shift_repeat(&event.repeat, days_between(old_first, new_first)?)?,
    };
    let (repeat, end, completable) = check_series(
        repeat,
        change.end.unwrap_or(event.end),
        change.completable.unwrap_or(event.completable),
    )?;
    let mut edit = SeriesEdit {
        change: EventChange {
            repeat: (repeat != event.repeat).then(|| repeat.clone()),
            end: (end != event.end).then_some(end),
            completable: (completable != event.completable).then_some(completable),
            ..change
        },
        ..SeriesEdit::default()
    };
    if new_first == old_first {
        if repeat != event.repeat {
            // Overrides and check-offs of occurrences the new repeat no longer has go.
            let gone = |keys: Vec<OccurrenceKey>| {
                let kept: Vec<OccurrenceKey> = rekey(
                    keys.iter().map(|key| (*key, ())),
                    &repeat,
                    end,
                    old_first.start(),
                )
                .into_iter()
                .map(|(key, ())| key)
                .collect();
                keys.into_iter().filter(|key| !kept.contains(key)).collect()
            };
            edit.removed_overrides = gone(event.overrides.keys().copied().collect());
            edit.removed_completions = gone(event.completions.keys().copied().collect());
        }
        edit.overrides.extend(touched);
        return Ok(edit);
    }
    // A series repeating after completion keeps its check-offs' dates; any other moves them along.
    let from = if matches!(repeat, Repeat::AfterCompleted { .. }) {
        OccurrenceKey::new(new_first.date().to_datetime(old_first.start().time()))
    } else {
        old_first
    };
    let mut overrides = event.overrides.clone();
    if let Some((key, touched)) = touched {
        overrides.entry(key).or_default().apply(touched);
    }
    edit.removed_overrides = event.overrides.keys().copied().collect();
    edit.overrides = slide(overrides, from, new_first, &repeat, end);
    edit.removed_completions = event.completions.keys().copied().collect();
    edit.completions = slide(event.completions.clone(), from, new_first, &repeat, end);
    Ok(edit)
}

/// "This and following" from `key`: the old series ends with `old_end`, and a new one starting at
/// `key`, moved as far as the edit moves that occurrence, takes the edited fields and the overrides
/// and completions from `key` on.
fn split(
    event: &Event,
    key: OccurrenceKey,
    change: EventChange,
    old_end: End,
    (split_repeat, split_end): (Repeat, End),
    new_id: EventId,
) -> Result<SeriesEdit, EventError> {
    let original = when_at(&event.when, key.start());
    let when = match &change.when {
        Some(to) => shift(&original, &shown_at(event, key), to)?,
        None => original,
    };
    let first = key_of(&when);
    let repeat = match &change.repeat {
        Some(repeat) => repeat.clone(),
        None => shift_repeat(&split_repeat, days_between(key, first)?)?,
    };
    let (repeat, end, completable) = check_series(
        repeat,
        change.end.unwrap_or(split_end),
        change.completable.unwrap_or(event.completable),
    )?;
    let mut overrides: BTreeMap<OccurrenceKey, Override> = event
        .overrides
        .range(key..)
        .map(|(key, changed)| (*key, changed.clone()))
        .collect();
    // The edited occurrence starts the new series as the edit leaves it: where the edit put it.
    if let Some(edited) = overrides.get_mut(&key) {
        edited.clear(&change);
        if let Some(to) = change.when.as_ref().filter(|to| **to != when) {
            edited.when = Some(to.clone());
        }
        if edited.is_empty() {
            overrides.remove(&key);
        }
    }
    let completions = event.completions.range(key..).map(|(key, at)| (*key, *at));
    let new = NewEvent {
        type_id: change.type_id.unwrap_or(event.type_id),
        title: change.title.unwrap_or_else(|| event.title.clone()),
        location: change.location.unwrap_or_else(|| event.location.clone()),
        description: change
            .description
            .unwrap_or_else(|| event.description.clone()),
        overrides: slide(overrides, key, first, &repeat, end)
            .into_iter()
            .collect(),
        completions: slide(completions, key, first, &repeat, end)
            .into_iter()
            .collect(),
        when,
        repeat,
        end,
        completable,
        reminder: change.reminder.unwrap_or(event.reminder),
    };
    Ok(SeriesEdit {
        change: EventChange {
            end: Some(old_end),
            ..EventChange::default()
        },
        removed_overrides: event.overrides.range(key..).map(|(key, _)| *key).collect(),
        removed_completions: event
            .completions
            .range(key..)
            .map(|(key, _)| *key)
            .collect(),
        split_off: Some((new_id, new)),
        ..SeriesEdit::default()
    })
}

/// Entries keyed by occurrences of a series starting at `from`, moved for one starting at `to`: the
/// same number of days on, at `to`'s time of day. Ones that land on no occurrence of the new series
/// (`repeat`, `end`) are dropped.
fn slide<V>(
    entries: impl IntoIterator<Item = (OccurrenceKey, V)>,
    from: OccurrenceKey,
    to: OccurrenceKey,
    repeat: &Repeat,
    end: End,
) -> Vec<(OccurrenceKey, V)> {
    let Ok(days) = from.date().until(to.date()) else {
        return Vec::new();
    };
    let shifted = entries.into_iter().filter_map(|(key, value)| {
        let date = key.date().checked_add(days).ok()?;
        Some((
            OccurrenceKey::new(date.to_datetime(key.start().time())),
            value,
        ))
    });
    rekey(shifted, repeat, end, to.start())
}
