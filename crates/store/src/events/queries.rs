//! What the calendar asks of the events: the occurrences in a range, those whose reminder can fire,
//! and the places they use. The index finds the events; only those are read from the document.

use std::collections::HashMap;

use automerge::ReadDoc;
use caldr_core::{
    DayRange, EventId, FoundOccurrence, Occurrence, OccurrenceKey, PastPlace, Place, Reminder,
    ReminderOccurrence, Timing, TypeId, occurrence_range, reminder_start,
};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use super::read::{deleted_at, read_event, read_location};
use super::{events_map, map_at};
use crate::{Store, StoreError};

impl Store {
    /// The occurrences showing on `range`'s days on the home zone's clock; `now` decides which were
    /// missed. The index finds them; only the events they belong to are read from the document.
    pub fn occurrences(
        &self,
        range: DayRange,
        home: &TimeZone,
        now: Timestamp,
    ) -> Result<Vec<Occurrence>, StoreError> {
        let Some(events) = events_map(&self.doc)? else {
            return Ok(Vec::new());
        };
        let window = range.window(home);
        let latest = self.latest();
        let mut found = Vec::new();
        for (id, indexed) in &self.index {
            let slots = indexed
                .schedule
                .slots(&window, now, self.zones.as_ref(), home);
            if slots.is_empty() {
                continue;
            }
            let event = read_event(&self.doc, latest, &events, *id)?;
            found.extend(slots.iter().map(|slot| Occurrence::new(&event, slot, home)));
        }
        Ok(found)
    }

    /// What became of the occurrence `key` of event `id`, on any day: where it shows now, deleted
    /// with its event, or gone. Reads that one event only.
    pub fn find_occurrence(
        &self,
        id: EventId,
        key: OccurrenceKey,
        home: &TimeZone,
        now: Timestamp,
    ) -> Result<FoundOccurrence, StoreError> {
        let Some(events) = events_map(&self.doc)? else {
            return Ok(FoundOccurrence::Gone);
        };
        let Some(object) = map_at(&self.doc, &events, &id.to_string())? else {
            return Ok(FoundOccurrence::Gone);
        };
        let latest = self.latest();
        if deleted_at(&self.doc, latest, &object).is_some() {
            return Ok(FoundOccurrence::Deleted);
        }
        let event = read_event(&self.doc, latest, &events, id)?;
        let found = event
            .schedule(self.zones.as_ref())
            .and_then(|schedule| schedule.occurrence(key, now, self.zones.as_ref(), home));
        Ok(
            found.map_or(FoundOccurrence::Gone, |slot| FoundOccurrence::Shown {
                occurrence: Occurrence::new(&event, &slot, home),
            }),
        )
    }

    /// Every occurrence whose reminder can fire in `[from, until)`: those starting in
    /// [`occurrence_range`], with what [`caldr_core::next_reminders`] needs. An override's title,
    /// type and place apply. `home` is the clock all-day occurrences start on; `now` decides which
    /// occurrence of a series repeating after completion is the pending one.
    pub fn reminder_occurrences(
        &self,
        from: Timestamp,
        until: Timestamp,
        home: &TimeZone,
        now: Timestamp,
    ) -> Result<Vec<ReminderOccurrence>, StoreError> {
        let Some(events) = events_map(&self.doc)? else {
            return Ok(Vec::new());
        };
        let (first, last) = occurrence_range(from, until);
        let latest = self.latest();
        let Some(range) = days_around(first, last, home) else {
            return Ok(Vec::new());
        };
        let window = range.window(home);
        let defaults: HashMap<TypeId, Option<Reminder>> = self
            .list_types()?
            .into_iter()
            .map(|kind| (kind.id, kind.default_reminder))
            .collect();
        let mut found = Vec::new();
        for (id, indexed) in &self.index {
            let slots: Vec<_> = indexed
                .schedule
                .slots(&window, now, self.zones.as_ref(), home)
                .into_iter()
                .filter_map(|slot| {
                    let start = reminder_start(&slot.timing, home)?;
                    (first <= start && start < last).then_some((slot, start))
                })
                .collect();
            if slots.is_empty() {
                continue;
            }
            let event = read_event(&self.doc, latest, &events, *id)?;
            found.extend(slots.into_iter().map(|(slot, start)| {
                let shown = Occurrence::new(&event, &slot, home);
                ReminderOccurrence {
                    event_id: event.id,
                    key: slot.key,
                    start,
                    all_day: matches!(slot.timing, Timing::AllDay { .. }),
                    title: shown.title,
                    location: shown.location,
                    setting: event.reminder,
                    type_default: defaults.get(&shown.type_id).copied().flatten(),
                    completed: slot.completed,
                }
            }));
        }
        Ok(found)
    }

    /// Every place the events that are not deleted use, keyed by label: how many use it, the latest
    /// start among them, and the coordinates of the latest one that has some. Reads only each event's
    /// `location`, in one walk over the events map; the index says which events count.
    pub fn past_places(&self) -> Result<Vec<PastPlace>, StoreError> {
        /// A place so far, and the start of the use its coordinates come from.
        struct Tally {
            past: PastPlace,
            located_at: Option<Timestamp>,
        }
        let Some(events) = events_map(&self.doc)? else {
            return Ok(Vec::new());
        };
        let latest = self.latest();
        let mut places: HashMap<String, Tally> = HashMap::new();
        for item in self.doc.map_range(&events, ..) {
            let Some(indexed) = EventId::parse(&item.key)
                .ok()
                .and_then(|id| self.index.get(&id))
            else {
                continue;
            };
            let Some(Place { label, lat_lon }) = read_location(&self.doc, latest, &item.id())?
            else {
                continue;
            };
            let start = indexed.start();
            let tally = places.entry(label).or_insert_with_key(|label| Tally {
                past: PastPlace {
                    place: Place {
                        label: label.clone(),
                        lat_lon: None,
                    },
                    uses: 0,
                    last_used: start,
                },
                located_at: None,
            });
            tally.past.uses = tally.past.uses.saturating_add(1);
            tally.past.last_used = tally.past.last_used.max(start);
            if lat_lon.is_some() && tally.located_at.is_none_or(|at| start > at) {
                tally.past.place.lat_lon = lat_lon;
                tally.located_at = Some(start);
            }
        }
        Ok(places.into_values().map(|tally| tally.past).collect())
    }
}

/// The home-zone days holding every instant in `[from, until)`, a day wider on each side so an
/// all-day occurrence starting at a midnight a zone moves is inside too. `None` outside the calendar.
fn days_around(from: Timestamp, until: Timestamp, home: &TimeZone) -> Option<DayRange> {
    let first: Date = home.to_datetime(from).date().yesterday().ok()?;
    let end: Date = home.to_datetime(until).date().tomorrow().ok()?;
    let days = first.until(end).ok()?.get_days();
    Some(DayRange {
        first,
        days: u32::try_from(days).ok()?,
    })
}
