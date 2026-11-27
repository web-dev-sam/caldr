//! A series as the calendar shows it: the occurrences an event has on some days, with its overrides and
//! completions applied, and what changing or deleting one occurrence, it and the ones after it, or all
//! of them writes. Pure: the clock, the zones and a new event's id are passed in.

use std::collections::BTreeMap;

use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use serde::Deserialize;

use crate::TypeId;
use crate::event::{Event, EventChange, EventError, EventId, NewEvent, Timing, Title, When, Zones};
use crate::grid::{Occurrence, Window};
use crate::place::Place;
use crate::repeat::{
    ByWeekday, End, OccurrenceKey, Repeat, Rule, SeriesSplit, is_missed, last_start,
    next_after_completed, next_starts, rekey, split_until, starts,
};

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

/// Where one occurrence lands, before its display fields are read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub key: OccurrenceKey,
    /// As it happens, moved or not.
    pub when: When,
    pub timing: Timing,
    pub completed: bool,
    pub missed: bool,
}

/// What finding an event's occurrences needs: its timing fields, without its display fields. The store
/// keeps one per event in its index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    when: When,
    repeat: Repeat,
    /// The end, a count turned once into the date of its last occurrence so that a window far from
    /// the first occurrence need not count from there.
    until: End,
    completable: bool,
    /// Only the cancelled flag and the moved `when` of each override.
    overrides: BTreeMap<OccurrenceKey, Override>,
    completions: BTreeMap<OccurrenceKey, Timestamp>,
    /// The first occurrence, resolved once.
    first: Timing,
    /// No occurrence shows before this date or, when set, after `last`: whole windows are skipped
    /// without expanding.
    from: Date,
    last: Option<Date>,
}

impl Schedule {
    /// `None` when the first occurrence is outside the calendar.
    #[must_use]
    pub fn new(
        when: When,
        repeat: Repeat,
        end: End,
        completable: bool,
        overrides: BTreeMap<OccurrenceKey, Override>,
        completions: BTreeMap<OccurrenceKey, Timestamp>,
        zones: &(impl Zones + ?Sized),
    ) -> Option<Self> {
        let first = when.timing(zones)?;
        let (end, completable) = settle_series(&repeat, end, completable);
        let start = key_of(&when).start();
        let until = match end {
            End::Count { .. } => {
                last_start(&repeat, end, start).map_or(end, |last| End::Until { date: last.date() })
            }
            End::Never | End::Until { .. } => end,
        };
        let reach = span_days(&when);
        let mut last = match (&repeat, until) {
            (Repeat::None, _) => Some(start.date()),
            (Repeat::Rule(_) | Repeat::Cycle { .. }, End::Until { date }) => Some(date),
            _ => None,
        }
        .map(|date| date.saturating_add(Span::new().days(reach + 1)));
        let mut from = start.date();
        for moved in overrides
            .values()
            .filter_map(|changed| changed.when.as_ref())
        {
            let date = key_of(moved).date();
            from = from.min(date);
            last = last
                .map(|last| last.max(date.saturating_add(Span::new().days(span_days(moved) + 1))));
        }
        Some(Self {
            completable,
            when,
            repeat,
            until,
            overrides,
            completions,
            first,
            from: from.saturating_sub(Span::new().days(1)),
            last,
        })
    }

    /// The first occurrence on the time line.
    #[must_use]
    pub fn timing(&self) -> Timing {
        self.first
    }

    /// The occurrences showing in `window`, each where it shows: moved ones where they moved to, even
    /// from a day outside the window, and cancelled ones not at all. A series repeating after
    /// completion shows its completed occurrences and the one pending. `now` decides which were missed.
    #[must_use]
    pub fn slots(
        &self,
        window: &Window,
        now: Timestamp,
        zones: &(impl Zones + ?Sized),
        home: &TimeZone,
    ) -> Vec<Slot> {
        if window.end <= self.from || self.last.is_some_and(|last| last < window.first) {
            return Vec::new();
        }
        match &self.repeat {
            Repeat::None if self.overrides.is_empty() => {
                if !window.holds(&self.first) {
                    return Vec::new();
                }
                let key = key_of(&self.when);
                vec![self.slot_at(key, self.when.clone(), self.first, now, home)]
            }
            Repeat::None => self
                .slot(key_of(&self.when), window, now, zones, home)
                .into_iter()
                .collect(),
            Repeat::Rule(_) | Repeat::Cycle { .. } => {
                // An occurrence starting a few days before the window can last into it, and the
                // event's zone can put a start on the day before or after the home zone's date.
                let reach = span_days(&self.when) + 1;
                let from = window.first.saturating_sub(Span::new().days(reach));
                let to = window.end.saturating_add(Span::new().days(1));
                let in_place = starts(&self.repeat, self.until, self.start(), from..to)
                    .into_iter()
                    .map(OccurrenceKey::new)
                    .filter(|key| {
                        !self
                            .overrides
                            .get(key)
                            .is_some_and(|changed| changed.cancelled || changed.when.is_some())
                    });
                let moved = self
                    .overrides
                    .iter()
                    .filter(|(_, changed)| !changed.cancelled && changed.when.is_some())
                    .map(|(key, _)| *key);
                let mut slots: Vec<Slot> = in_place
                    .filter_map(|key| self.slot(key, window, now, zones, home))
                    .collect();
                slots.extend(
                    moved
                        .filter_map(|key| self.slot(key, window, now, zones, home))
                        .filter(|slot| self.repeats_on(slot.key)),
                );
                slots
            }
            Repeat::AfterCompleted { days } => {
                let pending = self.pending(*days, zones, home);
                self.completions
                    .keys()
                    .copied()
                    .chain(pending)
                    .filter_map(|key| self.slot(key, window, now, zones, home))
                    .collect()
            }
        }
    }

    /// Whether `key` names an occurrence of the series: one of its starts, or for a series repeating
    /// after completion a completed one or the one pending.
    #[must_use]
    pub fn has_occurrence(
        &self,
        key: OccurrenceKey,
        zones: &(impl Zones + ?Sized),
        home: &TimeZone,
    ) -> bool {
        match &self.repeat {
            Repeat::None => key == key_of(&self.when),
            Repeat::Rule(_) | Repeat::Cycle { .. } => self.repeats_on(key),
            Repeat::AfterCompleted { days } => {
                self.completions.contains_key(&key) || self.pending(*days, zones, home) == Some(key)
            }
        }
    }

    /// Refuses checking off `key` unless it is an occurrence of a completable event.
    pub fn check_completion(
        &self,
        key: OccurrenceKey,
        zones: &(impl Zones + ?Sized),
        home: &TimeZone,
    ) -> Result<(), EventError> {
        if !self.completable {
            return Err(EventError::NotCompletable);
        }
        if !self.has_occurrence(key, zones, home) {
            return Err(EventError::NoSuchOccurrence);
        }
        Ok(())
    }

    fn start(&self) -> DateTime {
        key_of(&self.when).start()
    }

    /// Whether a rule or cycle has an occurrence starting at `key`.
    fn repeats_on(&self, key: OccurrenceKey) -> bool {
        let date = key.date();
        let Ok(next) = date.tomorrow() else {
            return false;
        };
        starts(&self.repeat, self.until, self.start(), date..next).contains(&key.start())
    }

    /// The one pending occurrence of a series repeating `days` after completion: counted from the
    /// later of the last completed occurrence's date and the date it was checked off (on the event's
    /// clock; the home zone's for an all-day event). A skipped occurrence counts as done.
    fn pending(
        &self,
        days: u32,
        zones: &(impl Zones + ?Sized),
        home: &TimeZone,
    ) -> Option<OccurrenceKey> {
        let zone = match &self.when {
            When::Timed { zone, .. } => zones.get(zone).unwrap_or(TimeZone::UTC),
            When::AllDay { .. } => home.clone(),
        };
        let completed = self
            .completions
            .iter()
            .map(|(key, at)| key.date().max(zone.to_datetime(*at).date()));
        let skipped = self
            .overrides
            .iter()
            .filter(|(_, changed)| changed.cancelled)
            .map(|(key, _)| key.date());
        next_after_completed(self.start(), days, completed.chain(skipped).max())
            .map(OccurrenceKey::new)
    }

    /// The one pending occurrence of a series repeating after completion; `None` for any other
    /// repeat, or past the calendar's last date.
    #[must_use]
    pub fn pending_occurrence(
        &self,
        zones: &(impl Zones + ?Sized),
        home: &TimeZone,
    ) -> Option<OccurrenceKey> {
        match self.repeat {
            Repeat::AfterCompleted { days } => self.pending(days, zones, home),
            _ => None,
        }
    }

    /// The occurrence at `key` if it shows in `window`, moved by its override.
    fn slot(
        &self,
        key: OccurrenceKey,
        window: &Window,
        now: Timestamp,
        zones: &(impl Zones + ?Sized),
        home: &TimeZone,
    ) -> Option<Slot> {
        let changed = self.overrides.get(&key);
        if changed.is_some_and(|changed| changed.cancelled) {
            return None;
        }
        let when = changed
            .and_then(|changed| changed.when.clone())
            .unwrap_or_else(|| when_at(&self.when, key.start()));
        let timing = when.timing(zones)?;
        window
            .holds(&timing)
            .then(|| self.slot_at(key, when, timing, now, home))
    }

    fn slot_at(
        &self,
        key: OccurrenceKey,
        when: When,
        timing: Timing,
        now: Timestamp,
        home: &TimeZone,
    ) -> Slot {
        let completed = self.completions.contains_key(&key);
        let ended = match timing {
            Timing::Timed { end, .. } => Some(end),
            Timing::AllDay { end, .. } => home
                .to_ambiguous_timestamp(end.to_datetime(Time::midnight()))
                .compatible()
                .ok(),
        };
        Slot {
            key,
            when,
            timing,
            completed,
            missed: self.completable && ended.is_some_and(|end| is_missed(end, now, completed)),
        }
    }
}

impl Event {
    /// What the index keeps of this event; `None` when its first occurrence is outside the calendar.
    #[must_use]
    pub fn schedule(&self, zones: &(impl Zones + ?Sized)) -> Option<Schedule> {
        Schedule::new(
            self.when.clone(),
            self.repeat.clone(),
            self.end,
            self.completable,
            self.overrides
                .iter()
                .map(|(key, changed)| (*key, changed.timing_part()))
                .collect(),
            self.completions.clone(),
            zones,
        )
    }
}

/// The occurrences of `event` showing in `window`, overrides applied; see [`Schedule::slots`].
#[must_use]
pub fn expand(
    event: &Event,
    window: &Window,
    now: Timestamp,
    zones: &(impl Zones + ?Sized),
    home: &TimeZone,
) -> Vec<Occurrence> {
    event.schedule(zones).map_or_else(Vec::new, |schedule| {
        schedule
            .slots(window, now, zones, home)
            .iter()
            .map(|slot| Occurrence::new(event, slot, home))
            .collect()
    })
}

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

/// How many days after its start an occurrence of `when` can still show.
fn span_days(when: &When) -> i64 {
    match when {
        When::Timed { duration, .. } => i64::from(duration.get().div_ceil(24 * 60)),
        When::AllDay { days, .. } => i64::from(days.get()),
    }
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

#[cfg(test)]
mod tests;
