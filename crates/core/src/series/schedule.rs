//! Finding a series' occurrences: the schedule the store indexes, and where each occurrence lands.

use std::collections::BTreeMap;

use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};

use super::{Override, key_of, settle_series, when_at};
use crate::event::{Event, EventError, Timing, When, Zones};
use crate::grid::{Occurrence, Window};
use crate::repeat::{
    End, OccurrenceKey, Repeat, is_missed, last_start, next_after_completed, starts,
};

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

    /// Where the occurrence `key` shows now, on any day: moved where it moved to. An event that does
    /// not repeat has one occurrence whatever `key` says, so one moved since is still found. `None`
    /// once it is cancelled or no longer an occurrence of the series.
    #[must_use]
    pub fn occurrence(
        &self,
        key: OccurrenceKey,
        now: Timestamp,
        zones: &(impl Zones + ?Sized),
        home: &TimeZone,
    ) -> Option<Slot> {
        let key = match self.repeat {
            Repeat::None => key_of(&self.when),
            _ => key,
        };
        if !self.has_occurrence(key, zones, home) {
            return None;
        }
        let everywhere = Window {
            from: Timestamp::MIN,
            to: Timestamp::MAX,
            first: Date::MIN,
            end: Date::MAX,
        };
        self.slot(key, &everywhere, now, zones, home)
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

    pub(super) fn start(&self) -> DateTime {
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

/// How many days after its start an occurrence of `when` can still show.
fn span_days(when: &When) -> i64 {
    match when {
        When::Timed { duration, .. } => i64::from(duration.get().div_ceil(24 * 60)),
        When::AllDay { days, .. } => i64::from(days.get()),
    }
}
