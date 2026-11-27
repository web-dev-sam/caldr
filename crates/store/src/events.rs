//! Events: a flat `events` map of id → event at the document's root, so changing an event's type
//! rewrites one field. Every field is a scalar or a map (the last writer wins per field) except
//! `description`, an Automerge text that merges character by character.
//!
//! A series keeps its `repeat` and `end` as one value each (JSON text): a rule merged part by part
//! from two devices would be a rule nobody set. Each override field and each check-off is a key of
//! its own on the event, named after the occurrence's original start (`override/<start>/title`,
//! `completed/<start>`): two devices changing or checking off different occurrences, or different
//! fields of one, both keep their change, and no device ever creates a map another device could
//! create at the same time, of which a merge would keep one.
//!
//! Events are read and written with plain Automerge calls on their own keys: autosurgeon's whole-value
//! reconcile would rewrite unchanged fields and could not splice the description.

use std::collections::{BTreeMap, HashMap};

use automerge::transaction::Transactable;
use automerge::{
    AutoCommit, ObjId, ObjType, ROOT, ReadDoc, ScalarValue, ScalarValueRef, Value, ValueRef,
};
use caldr_core::{
    DayRange, Days, End, Event, EventChange, EventId, LatLon, Minutes, NewEvent, Occurrence,
    OccurrenceKey, Override, PastPlace, Place, Reminder, ReminderOccurrence, ReminderSetting,
    ReminderSettingInput, Repeat, Schedule, Scope, SeriesEdit, TimeZoneName, Timing, Title, TypeId,
    When, Zones, delete_scope, edit_scope, edit_series, occurrence_range, reminder_start,
    settle_series,
};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use uuid::Uuid;

use crate::{Store, StoreError};

/// The root key holding every event, keyed by id.
pub(crate) const EVENTS: &str = "events";
pub(crate) const TYPE_ID: &str = "type_id";
const TITLE: &str = "title";
const WHEN: &str = "when";
const REPEAT: &str = "repeat";
const END: &str = "end";
const COMPLETABLE: &str = "completable";
/// Prefixes of an override field's key and a check-off's key; see the module's notes.
const OVERRIDE: &str = "override/";
const COMPLETED: &str = "completed/";
const CANCELLED: &str = "cancelled";
const LOCATION: &str = "location";
const LABEL: &str = "label";
const LAT: &str = "lat";
const LON: &str = "lon";
const DESCRIPTION: &str = "description";
const DELETED_AT: &str = "deleted_at";
/// The event's own reminder setting as JSON text, like `repeat`; absent follows the type's default.
const REMINDER: &str = "reminder";
const KIND: &str = "kind";
const START: &str = "start";
const ZONE: &str = "zone";
const DURATION: &str = "duration";
const DAYS: &str = "days";
const TIMED: &str = "timed";
const ALL_DAY: &str = "allDay";

/// How long a deleted event stays in the document, so its delete can be undone and synced.
const PURGE_AFTER: SignedDuration = SignedDuration::from_hours(30 * 24);

/// What the index keeps of an event: its timing fields (`when`, `repeat`, `end`, whether it is
/// completable, the overrides' cancelled flags and moves, the completions), resolved once.
pub(crate) struct Indexed {
    schedule: Schedule,
}

impl Indexed {
    /// When the event starts; an all-day event at midnight UTC, close enough to order by.
    fn start(&self) -> Timestamp {
        match self.schedule.timing() {
            Timing::Timed { start, .. } => start,
            Timing::AllDay { first, .. } => first
                .to_zoned(TimeZone::UTC)
                .map_or(Timestamp::MIN, |zoned| zoned.timestamp()),
        }
    }
}

/// Reads the timing of every event that is not deleted. An event whose timing this build cannot read
/// (a kind a newer build added, a damaged field) is left out of the index and left as it is.
///
/// Each map is read in one pass (`map_range`) rather than key by key: on 10 000 events that cut
/// indexing from about 210 ms to 50 ms (release build).
pub(crate) fn build_index(
    doc: &AutoCommit,
    zones: &dyn Zones,
) -> Result<HashMap<EventId, Indexed>, StoreError> {
    let Some(events) = events_map(doc)? else {
        return Ok(HashMap::new());
    };
    let index = doc
        .map_range(&events, ..)
        .filter_map(|item| {
            let ValueRef::Object(ObjType::Map) = item.value else {
                return None;
            };
            let id = EventId::parse(&item.key).ok()?;
            Some((id, index_entry(doc, &item.id(), zones)?))
        })
        .collect();
    Ok(index)
}

fn index_entry(doc: &AutoCommit, event: &ObjId, zones: &dyn Zones) -> Option<Indexed> {
    let (mut when, mut repeat, mut end, mut completable) = (None, None, None, false);
    let (mut overrides, mut completions) = (BTreeMap::new(), BTreeMap::new());
    for field in doc.map_range(event, ..) {
        match (field.key.as_ref(), &field.value) {
            (DELETED_AT, _) => return None,
            (WHEN, ValueRef::Object(ObjType::Map)) => when = Some(field.id()),
            (REPEAT, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
                repeat = Some(serde_json::from_str::<Repeat>(text).ok()?);
            }
            (END, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
                end = Some(serde_json::from_str::<End>(text).ok()?);
            }
            (COMPLETABLE, ValueRef::Scalar(ScalarValueRef::Boolean(value))) => {
                completable = *value;
            }
            _ => read_series_field(doc, &field, false, &mut overrides, &mut completions),
        }
    }
    let repeat = repeat.unwrap_or_default();
    let (end, completable) = settle_series(&repeat, end.unwrap_or_default(), completable);
    repeat.check(end).ok()?;
    let schedule = Schedule::new(
        parse_when(doc, &when?)?,
        repeat,
        end,
        completable,
        overrides,
        completions,
        zones,
    )?;
    Some(Indexed { schedule })
}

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
        let mut found = Vec::new();
        for (id, indexed) in &self.index {
            let slots = indexed
                .schedule
                .slots(&window, now, self.zones.as_ref(), home);
            if slots.is_empty() {
                continue;
            }
            let event = read_event(&self.doc, &events, *id)?;
            found.extend(slots.iter().map(|slot| Occurrence::new(&event, slot, home)));
        }
        Ok(found)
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
            let event = read_event(&self.doc, &events, *id)?;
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
        let mut places: HashMap<String, Tally> = HashMap::new();
        for item in self.doc.map_range(&events, ..) {
            let Some(indexed) = EventId::parse(&item.key)
                .ok()
                .and_then(|id| self.index.get(&id))
            else {
                continue;
            };
            let Some(Place { label, lat_lon }) = read_location(&self.doc, &item.id())? else {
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

    /// Adds an event under a fresh id and saves the document. Its type must exist.
    pub fn add_event(&mut self, new: NewEvent) -> Result<Event, StoreError> {
        self.require_type(new.type_id)?;
        let id = EventId::new(Uuid::new_v4());
        let events = self.map_at_root(EVENTS)?;
        write_new_event(&mut self.doc, &events, id, &new)?;
        self.reindex(&events, id)?;
        self.save()?;
        Ok(new.into_event(id))
    }

    /// Changes the whole event, a series as a whole: a new start moves its overrides and completions
    /// along. Writes only the fields `change` names, and of those only what differs from the
    /// document: a concurrent edit of another field on another device merges instead of being
    /// overwritten. A new description is spliced into the stored text, so concurrent typing merges
    /// too.
    pub fn update_event(&mut self, id: EventId, change: EventChange) -> Result<Event, StoreError> {
        let (events, _) = self.event_map(id)?;
        let event = read_event(&self.doc, &events, id)?;
        self.apply(id, edit_series(&event, change)?)?;
        let updated = read_event(&self.doc, &events, id)?;
        self.save()?;
        Ok(updated)
    }

    /// Changes the occurrence `key` of event `id`, the ones after it too, or all of them (see
    /// [`edit_scope`]); "this and following" adds the rest of the series as a new event. `home` is
    /// the clock a series repeating after completion counts its days on for an all-day event.
    pub fn edit_occurrence(
        &mut self,
        id: EventId,
        key: OccurrenceKey,
        scope: Scope,
        change: EventChange,
        home: &TimeZone,
    ) -> Result<(), StoreError> {
        let (events, _) = self.event_map(id)?;
        let event = read_event(&self.doc, &events, id)?;
        let new_id = EventId::new(Uuid::new_v4());
        let edit = edit_scope(
            &event,
            key,
            scope,
            change,
            new_id,
            self.zones.as_ref(),
            home,
        )?;
        self.apply(id, edit)?;
        self.save()
    }

    /// Skips the occurrence `key` of event `id`, ends the series before it, or deletes the whole
    /// event at `at` (see [`delete_scope`]).
    pub fn delete_occurrence(
        &mut self,
        id: EventId,
        key: OccurrenceKey,
        scope: Scope,
        at: Timestamp,
        home: &TimeZone,
    ) -> Result<(), StoreError> {
        let (events, _) = self.event_map(id)?;
        let event = read_event(&self.doc, &events, id)?;
        let edit = delete_scope(&event, key, scope, at, self.zones.as_ref(), home)?;
        self.apply(id, edit)?;
        self.save()
    }

    /// Undoes skipping the occurrence `key`: clears its override's cancelled flag and saves.
    pub fn restore_occurrence(
        &mut self,
        id: EventId,
        key: OccurrenceKey,
    ) -> Result<(), StoreError> {
        let (events, event) = self.event_map(id)?;
        delete_key(&mut self.doc, &event, &override_field(key, CANCELLED))?;
        self.reindex(&events, id)?;
        self.save()
    }

    /// Checks off the occurrence `key` of event `id` at `at` and saves; one already checked off keeps
    /// its time. Writes only that occurrence's entry, so another device checking off another
    /// occurrence merges. Refused unless the event is completable and `key` is one of its
    /// occurrences; `home` as for [`Store::edit_occurrence`].
    pub fn complete_occurrence(
        &mut self,
        id: EventId,
        key: OccurrenceKey,
        at: Timestamp,
        home: &TimeZone,
    ) -> Result<(), StoreError> {
        let indexed = self.index.get(&id).ok_or(StoreError::NoSuchEvent { id })?;
        indexed
            .schedule
            .check_completion(key, self.zones.as_ref(), home)?;
        let (events, event) = self.event_map(id)?;
        let field = completion_field(key);
        if self.doc.get(&event, field.as_str())?.is_none() {
            self.doc.put(&event, field, at.to_string())?;
        }
        self.reindex(&events, id)?;
        self.save()
    }

    /// Unchecks the occurrence `key` of event `id` and saves.
    pub fn uncomplete_occurrence(
        &mut self,
        id: EventId,
        key: OccurrenceKey,
    ) -> Result<(), StoreError> {
        let (events, event) = self.event_map(id)?;
        delete_key(&mut self.doc, &event, &completion_field(key))?;
        self.reindex(&events, id)?;
        self.save()
    }

    /// Writes `edit` on event `id`, each part on its own path (see [`SeriesEdit`] for the order),
    /// and updates the index; the caller saves.
    pub(crate) fn apply(&mut self, id: EventId, edit: SeriesEdit) -> Result<(), StoreError> {
        let SeriesEdit {
            change,
            removed_overrides,
            overrides,
            removed_completions,
            completions,
            split_off,
            deleted_at,
        } = edit;
        if let Some(type_id) = change.type_id {
            self.require_type(type_id)?;
        }
        if let Some((_, new)) = &split_off {
            self.require_type(new.type_id)?;
        }
        let (events, event) = self.event_map(id)?;
        let doc = &mut self.doc;
        write_change(doc, &event, change)?;
        for key in removed_overrides {
            remove_override(doc, &event, key)?;
        }
        for (key, changed) in &overrides {
            write_override(doc, &event, *key, changed)?;
        }
        for key in removed_completions {
            delete_key(doc, &event, &completion_field(key))?;
        }
        for (key, at) in completions {
            doc.put(&event, completion_field(key), at.to_string())?;
        }
        if let Some((new_id, new)) = &split_off {
            write_new_event(doc, &events, *new_id, new)?;
        }
        if let Some(at) = deleted_at {
            doc.put(&event, DELETED_AT, at.to_string())?;
        }
        self.reindex(&events, id)?;
        if let Some((new_id, _)) = split_off {
            self.reindex(&events, new_id)?;
        }
        Ok(())
    }

    /// Marks the event deleted at `at` and saves; it stays in the document so the delete can be undone.
    pub fn delete_event(&mut self, id: EventId, at: Timestamp) -> Result<(), StoreError> {
        let (_, event) = self.event_map(id)?;
        self.doc.put(&event, DELETED_AT, at.to_string())?;
        self.index.remove(&id);
        self.save()
    }

    /// Undoes a delete and saves.
    pub fn restore_event(&mut self, id: EventId) -> Result<(), StoreError> {
        let (events, event) = self.event_map(id)?;
        if self.doc.get(&event, DELETED_AT)?.is_some() {
            self.doc.delete(&event, DELETED_AT)?;
        }
        self.reindex(&events, id)?;
        self.save()
    }

    /// Removes for good every event deleted more than [`PURGE_AFTER`] before `now`, each by its own
    /// key, without saving: the next change saves it with that change. An event deleted at a time
    /// this build cannot read is kept.
    pub(crate) fn purge_deleted(&mut self, now: Timestamp) -> Result<(), StoreError> {
        let Some(events) = events_map(&self.doc)? else {
            return Ok(());
        };
        let Ok(cutoff) = now.checked_sub(PURGE_AFTER) else {
            return Ok(());
        };
        let doc = &self.doc;
        let purged: Vec<String> = doc
            .map_range(&events, ..)
            .filter(|item| {
                matches!(item.value, ValueRef::Object(ObjType::Map))
                    && deleted_at(doc, &item.id()).is_some_and(|at| at < cutoff)
            })
            .map(|item| item.key.into_owned())
            .collect();
        for key in &purged {
            self.doc.delete(&events, key.as_str())?;
        }
        Ok(())
    }

    pub(crate) fn reindex(&mut self, events: &ObjId, id: EventId) -> Result<(), StoreError> {
        let entry = map_at(&self.doc, events, &id.to_string())?
            .and_then(|event| index_entry(&self.doc, &event, self.zones.as_ref()));
        match entry {
            Some(indexed) => self.index.insert(id, indexed),
            None => self.index.remove(&id),
        };
        Ok(())
    }

    /// The `events` map and, inside it, the map holding event `id`'s fields.
    fn event_map(&self, id: EventId) -> Result<(ObjId, ObjId), StoreError> {
        let events = events_map(&self.doc)?.ok_or(StoreError::NoSuchEvent { id })?;
        let event =
            map_at(&self.doc, &events, &id.to_string())?.ok_or(StoreError::NoSuchEvent { id })?;
        Ok((events, event))
    }
}

pub(crate) fn events_map(doc: &AutoCommit) -> Result<Option<ObjId>, StoreError> {
    match doc.get(ROOT, EVENTS)? {
        Some((Value::Object(ObjType::Map), events)) => Ok(Some(events)),
        Some(_) => Err(StoreError::NotAMap { key: EVENTS }),
        None => Ok(None),
    }
}

pub(crate) fn map_at(
    doc: &AutoCommit,
    parent: &ObjId,
    key: &str,
) -> Result<Option<ObjId>, StoreError> {
    Ok(match doc.get(parent, key)? {
        Some((Value::Object(ObjType::Map), map)) => Some(map),
        _ => None,
    })
}

/// When `event` was deleted; `None` for one that is not, or whose time this build cannot read.
fn deleted_at(doc: &AutoCommit, event: &ObjId) -> Option<Timestamp> {
    match doc.get(event, DELETED_AT).ok()?? {
        (Value::Scalar(scalar), _) => match scalar.as_ref() {
            ScalarValue::Str(at) => at.parse().ok(),
            _ => None,
        },
        _ => None,
    }
}

fn delete_key(doc: &mut AutoCommit, map: &ObjId, key: &str) -> Result<(), StoreError> {
    if doc.get(map, key)?.is_some() {
        doc.delete(map, key)?;
    }
    Ok(())
}

/// An occurrence as named in a key: its original start, `2026-11-26T09:00:00`.
fn key_text(key: OccurrenceKey) -> String {
    key.start().to_string()
}

fn read_key(text: &str) -> Option<OccurrenceKey> {
    text.parse().ok().map(OccurrenceKey::new)
}

/// The key of an override field: `override/2026-11-26T09:00:00/title`.
fn override_field(key: OccurrenceKey, field: &str) -> String {
    format!("{OVERRIDE}{}/{field}", key_text(key))
}

/// The key of a check-off, holding when it was checked off: `completed/2026-11-26T09:00:00`.
fn completion_field(key: OccurrenceKey) -> String {
    format!("{COMPLETED}{}", key_text(key))
}

pub(crate) fn write_new_event(
    doc: &mut AutoCommit,
    events: &ObjId,
    id: EventId,
    new: &NewEvent,
) -> Result<(), StoreError> {
    let event = doc.put_object(events, id.to_string(), ObjType::Map)?;
    doc.put(&event, TYPE_ID, new.type_id.to_string())?;
    doc.put(&event, TITLE, new.title.as_str())?;
    write_when(doc, &event, WHEN, &new.when)?;
    if new.repeat != Repeat::None {
        doc.put(&event, REPEAT, serde_json::to_string(&new.repeat)?)?;
    }
    if new.end != End::Never {
        doc.put(&event, END, serde_json::to_string(&new.end)?)?;
    }
    if new.completable {
        doc.put(&event, COMPLETABLE, true)?;
    }
    if let Some(place) = &new.location {
        write_location(doc, &event, LOCATION, place)?;
    }
    if new.reminder != ReminderSetting::TypeDefault {
        doc.put(&event, REMINDER, serde_json::to_string(&new.reminder)?)?;
    }
    let description = doc.put_object(&event, DESCRIPTION, ObjType::Text)?;
    doc.splice_text(&description, 0, 0, &new.description)?;
    for (key, changed) in &new.overrides {
        write_override(doc, &event, *key, changed)?;
    }
    for (key, at) in &new.completions {
        doc.put(&event, completion_field(*key), at.to_string())?;
    }
    Ok(())
}

/// Writes the event's own fields that `change` names, each only where it differs.
pub(crate) fn write_change(
    doc: &mut AutoCommit,
    event: &ObjId,
    change: EventChange,
) -> Result<(), StoreError> {
    let EventChange {
        type_id,
        title,
        when,
        repeat,
        end,
        completable,
        location,
        description,
        reminder,
    } = change;
    if let Some(type_id) = type_id {
        put_changed(doc, event, TYPE_ID, &type_id.to_string())?;
    }
    if let Some(title) = title {
        put_changed(doc, event, TITLE, title.as_str())?;
    }
    if let Some(when) = when {
        update_when(doc, event, WHEN, &when)?;
    }
    if let Some(repeat) = repeat {
        put_changed(doc, event, REPEAT, &serde_json::to_string(&repeat)?)?;
    }
    if let Some(end) = end {
        put_changed(doc, event, END, &serde_json::to_string(&end)?)?;
    }
    if let Some(completable) = completable {
        put_flag_changed(doc, event, COMPLETABLE, completable)?;
    }
    if let Some(location) = location {
        update_location(doc, event, LOCATION, location.as_ref())?;
    }
    if let Some(description) = description {
        update_description(doc, event, &description)?;
    }
    if let Some(reminder) = reminder {
        put_changed(doc, event, REMINDER, &serde_json::to_string(&reminder)?)?;
    }
    Ok(())
}

/// Writes the fields `changed` sets into the override at `key` on `event`, each only where it
/// differs, and `cancelled` only when set: the other fields stay as they are.
pub(crate) fn write_override(
    doc: &mut AutoCommit,
    event: &ObjId,
    key: OccurrenceKey,
    changed: &Override,
) -> Result<(), StoreError> {
    let field = |name| override_field(key, name);
    if changed.cancelled {
        put_flag_changed(doc, event, &field(CANCELLED), true)?;
    }
    if let Some(title) = &changed.title {
        put_changed(doc, event, &field(TITLE), title.as_str())?;
    }
    if let Some(type_id) = changed.type_id {
        put_changed(doc, event, &field(TYPE_ID), &type_id.to_string())?;
    }
    if let Some(when) = &changed.when {
        update_when(doc, event, &field(WHEN), when)?;
    }
    match &changed.location {
        Some(Some(place)) => update_location(doc, event, &field(LOCATION), Some(place))?,
        // No place on this occurrence: a location with a blank label, as no location at all means
        // the series' place.
        Some(None) => {
            let location = field(LOCATION);
            let removed = map_at(doc, event, &location)?
                .map(|map| read_string(doc, &map, LABEL))
                .transpose()?
                .flatten()
                .is_some_and(|label| label.is_empty());
            if !removed {
                let map = doc.put_object(event, location, ObjType::Map)?;
                doc.put(&map, LABEL, "")?;
            }
        }
        None => {}
    }
    if let Some(description) = &changed.description {
        put_changed(doc, event, &field(DESCRIPTION), description)?;
    }
    Ok(())
}

/// Deletes every field of the override at `key` on `event`.
fn remove_override(
    doc: &mut AutoCommit,
    event: &ObjId,
    key: OccurrenceKey,
) -> Result<(), StoreError> {
    let prefix = override_field(key, "");
    let fields: Vec<String> = doc
        .map_range(event, prefix.clone()..)
        .map(|item| item.key.to_string())
        .take_while(|field| field.starts_with(&prefix))
        .collect();
    for field in fields {
        doc.delete(event, field)?;
    }
    Ok(())
}

/// Reads one of an event's fields into its overrides or check-offs, when it is an override field or
/// a check-off; with `full` false only what the index needs (see [`Override::timing_part`]). A
/// field this build cannot read is left out.
fn read_series_field(
    doc: &AutoCommit,
    item: &automerge::iter::MapRangeItem<'_>,
    full: bool,
    overrides: &mut BTreeMap<OccurrenceKey, Override>,
    completions: &mut BTreeMap<OccurrenceKey, Timestamp>,
) {
    if let Some(key) = item.key.strip_prefix(COMPLETED) {
        if let (Some(key), ValueRef::Scalar(ScalarValueRef::Str(at))) = (read_key(key), &item.value)
            && let Ok(at) = at.parse()
        {
            completions.insert(key, at);
        }
        return;
    }
    let Some((key, field)) = item
        .key
        .strip_prefix(OVERRIDE)
        .and_then(|rest| rest.split_once('/'))
    else {
        return;
    };
    if !full && field != CANCELLED && field != WHEN {
        return;
    }
    let Some(key) = read_key(key) else {
        return;
    };
    let changed = overrides.entry(key).or_default();
    match (field, &item.value) {
        (CANCELLED, ValueRef::Scalar(ScalarValueRef::Boolean(cancelled))) => {
            changed.cancelled = *cancelled;
        }
        (WHEN, ValueRef::Object(ObjType::Map)) => changed.when = parse_when(doc, &item.id()),
        (TITLE, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
            changed.title = Title::parse(text).ok();
        }
        (TYPE_ID, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
            changed.type_id = TypeId::parse(text).ok();
        }
        (LOCATION, ValueRef::Object(ObjType::Map)) => {
            changed.location = Some(read_place(doc, &item.id()));
        }
        (DESCRIPTION, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
            changed.description = Some(text.to_string());
        }
        _ => {}
    }
}

/// Writes `when` as a new map under `key` in `parent`.
fn write_when(
    doc: &mut AutoCommit,
    parent: &ObjId,
    key: &str,
    when: &When,
) -> Result<(), StoreError> {
    let map = doc.put_object(parent, key, ObjType::Map)?;
    match when {
        When::Timed {
            start,
            zone,
            duration,
        } => {
            doc.put(&map, KIND, TIMED)?;
            doc.put(&map, START, start.to_string())?;
            doc.put(&map, ZONE, zone.as_str())?;
            doc.put(&map, DURATION, u64::from(duration.get()))?;
        }
        When::AllDay { start, days } => {
            doc.put(&map, KIND, ALL_DAY)?;
            doc.put(&map, START, start.to_string())?;
            doc.put(&map, DAYS, u64::from(days.get()))?;
        }
    }
    Ok(())
}

/// Within the same kind, writes only the parts that changed, so a resize on one device and a move on
/// another both survive. A change of kind replaces the whole `when`.
fn update_when(
    doc: &mut AutoCommit,
    parent: &ObjId,
    key: &str,
    when: &When,
) -> Result<(), StoreError> {
    let map = map_at(doc, parent, key)?;
    let current = map.as_ref().and_then(|map| parse_when(doc, map));
    match (when, current, map) {
        (
            When::Timed {
                start,
                zone,
                duration,
            },
            Some(When::Timed { .. }),
            Some(map),
        ) => {
            put_changed(doc, &map, START, &start.to_string())?;
            put_changed(doc, &map, ZONE, zone.as_str())?;
            put_number_changed(doc, &map, DURATION, duration.get())?;
        }
        (When::AllDay { start, days }, Some(When::AllDay { .. }), Some(map)) => {
            put_changed(doc, &map, START, &start.to_string())?;
            put_number_changed(doc, &map, DAYS, days.get())?;
        }
        _ => write_when(doc, parent, key, when)?,
    }
    Ok(())
}

/// Writes `place` as a new map under `key` in `parent`.
fn write_location(
    doc: &mut AutoCommit,
    parent: &ObjId,
    key: &str,
    place: &Place,
) -> Result<(), StoreError> {
    let map = doc.put_object(parent, key, ObjType::Map)?;
    doc.put(&map, LABEL, place.label.as_str())?;
    if let Some(lat_lon) = place.lat_lon {
        doc.put(&map, LAT, lat_lon.lat())?;
        doc.put(&map, LON, lat_lon.lon())?;
    }
    Ok(())
}

/// A different place replaces the whole location map: its label and coordinates belong together, so
/// a concurrent edit on another device wins or loses as one place instead of mixing two.
fn update_location(
    doc: &mut AutoCommit,
    parent: &ObjId,
    key: &str,
    place: Option<&Place>,
) -> Result<(), StoreError> {
    match place {
        Some(place) => {
            let current = map_at(doc, parent, key)?.and_then(|map| read_place(doc, &map));
            if current.as_ref() != Some(place) {
                write_location(doc, parent, key, place)?;
            }
        }
        None => delete_key(doc, parent, key)?,
    }
    Ok(())
}

/// The event's place, read in one pass over its `location`; `None` when it has none or no label.
fn read_location(doc: &AutoCommit, event: &ObjId) -> Result<Option<Place>, StoreError> {
    Ok(map_at(doc, event, LOCATION)?.and_then(|map| read_place(doc, &map)))
}

/// A `location` map read in one pass; `None` when it has no label.
fn read_place(doc: &AutoCommit, map: &ObjId) -> Option<Place> {
    let (mut label, mut lat, mut lon) = (None, None, None);
    for field in doc.map_range(map, ..) {
        let ValueRef::Scalar(value) = field.value else {
            continue;
        };
        match (field.key.as_ref(), value) {
            (LABEL, ScalarValueRef::Str(text)) => label = Some(text),
            (LAT, ScalarValueRef::F64(number)) => lat = Some(number),
            (LON, ScalarValueRef::F64(number)) => lon = Some(number),
            _ => {}
        }
    }
    let lat_lon = lat.zip(lon).and_then(|(lat, lon)| LatLon::new(lat, lon));
    label.and_then(|label| Place::parse(&label, lat_lon))
}

fn update_description(
    doc: &mut AutoCommit,
    event: &ObjId,
    description: &str,
) -> Result<(), StoreError> {
    let text = match doc.get(event, DESCRIPTION)? {
        Some((Value::Object(ObjType::Text), text)) => text,
        _ => doc.put_object(event, DESCRIPTION, ObjType::Text)?,
    };
    if doc.text(&text)? != description {
        doc.update_text(&text, description)?;
    }
    Ok(())
}

fn put_changed(
    doc: &mut AutoCommit,
    map: &ObjId,
    key: &str,
    value: &str,
) -> Result<(), StoreError> {
    if read_string(doc, map, key)?.as_deref() != Some(value) {
        doc.put(map, key, value)?;
    }
    Ok(())
}

fn put_number_changed(
    doc: &mut AutoCommit,
    map: &ObjId,
    key: &str,
    value: u32,
) -> Result<(), StoreError> {
    if read_number(doc, map, key)? != Some(value) {
        doc.put(map, key, u64::from(value))?;
    }
    Ok(())
}

fn put_flag_changed(
    doc: &mut AutoCommit,
    map: &ObjId,
    key: &str,
    value: bool,
) -> Result<(), StoreError> {
    if read_flag(doc, map, key)? != Some(value) {
        doc.put(map, key, value)?;
    }
    Ok(())
}

fn read_flag(doc: &AutoCommit, map: &ObjId, key: &str) -> Result<Option<bool>, StoreError> {
    Ok(match doc.get(map, key)? {
        Some((Value::Scalar(scalar), _)) => match *scalar.as_ref() {
            ScalarValue::Boolean(flag) => Some(flag),
            _ => None,
        },
        _ => None,
    })
}

pub(crate) fn read_string(
    doc: &AutoCommit,
    map: &ObjId,
    key: &str,
) -> Result<Option<String>, StoreError> {
    Ok(match doc.get(map, key)? {
        Some((Value::Scalar(scalar), _)) => match scalar.as_ref() {
            ScalarValue::Str(text) => Some(text.to_string()),
            _ => None,
        },
        _ => None,
    })
}

fn read_number(doc: &AutoCommit, map: &ObjId, key: &str) -> Result<Option<u32>, StoreError> {
    Ok(match doc.get(map, key)? {
        Some((Value::Scalar(scalar), _)) => match *scalar.as_ref() {
            ScalarValue::Uint(number) => u32::try_from(number).ok(),
            ScalarValue::Int(number) => u32::try_from(number).ok(),
            _ => None,
        },
        _ => None,
    })
}

/// A `when` map read in one pass, or `None` when this build cannot read it.
fn parse_when(doc: &AutoCommit, map: &ObjId) -> Option<When> {
    let (mut kind, mut start, mut zone, mut duration, mut days) = (None, None, None, None, None);
    for field in doc.map_range(map, ..) {
        let ValueRef::Scalar(value) = field.value else {
            continue;
        };
        match (field.key.as_ref(), value) {
            (KIND, ScalarValueRef::Str(text)) => kind = Some(text),
            (START, ScalarValueRef::Str(text)) => start = Some(text),
            (ZONE, ScalarValueRef::Str(text)) => zone = Some(text),
            (DURATION, number) => duration = whole_number(&number),
            (DAYS, number) => days = whole_number(&number),
            _ => {}
        }
    }
    match kind?.as_ref() {
        TIMED => Some(When::Timed {
            start: start?.parse().ok()?,
            zone: TimeZoneName::new(zone?.into_owned()),
            duration: Minutes::new(duration?).ok()?,
        }),
        ALL_DAY => Some(When::AllDay {
            start: start?.parse().ok()?,
            days: Days::new(days?).ok()?,
        }),
        _ => None,
    }
}

fn whole_number(value: &ScalarValueRef<'_>) -> Option<u32> {
    match *value {
        ScalarValueRef::Uint(number) => u32::try_from(number).ok(),
        ScalarValueRef::Int(number) => u32::try_from(number).ok(),
        _ => None,
    }
}

/// Event `id`, its fields read in one pass (`map_range`): a week of a thousand series reads a
/// thousand events, and key-by-key reads took about twice as long.
pub(crate) fn read_event(
    doc: &AutoCommit,
    events: &ObjId,
    id: EventId,
) -> Result<Event, StoreError> {
    let key = id.to_string();
    let invalid = |reason: &str| StoreError::InvalidEvent {
        key: key.clone(),
        reason: reason.to_owned(),
    };
    let event = map_at(doc, events, &key)?.ok_or(StoreError::NoSuchEvent { id })?;
    let (mut type_id, mut title, mut when, mut location) = (None, None, None, None);
    let (mut repeat, mut end, mut completable) = (Ok(Repeat::None), Ok(End::Never), false);
    let (mut description, mut deleted_at) = (String::new(), None);
    let mut reminder = ReminderSetting::TypeDefault;
    let (mut overrides, mut completions) = (BTreeMap::new(), BTreeMap::new());
    for field in doc.map_range(&event, ..) {
        match (field.key.as_ref(), &field.value) {
            (TYPE_ID, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
                type_id = TypeId::parse(text).ok();
            }
            (TITLE, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
                title = Some(Title::parse(text));
            }
            (WHEN, ValueRef::Object(ObjType::Map)) => when = parse_when(doc, &field.id()),
            (REPEAT, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
                repeat = serde_json::from_str(text);
            }
            (END, ValueRef::Scalar(ScalarValueRef::Str(text))) => end = serde_json::from_str(text),
            (COMPLETABLE, ValueRef::Scalar(ScalarValueRef::Boolean(value))) => {
                completable = *value;
            }
            (LOCATION, ValueRef::Object(ObjType::Map)) => location = read_place(doc, &field.id()),
            (DESCRIPTION, ValueRef::Object(ObjType::Text)) => description = doc.text(field.id())?,
            (DELETED_AT, ValueRef::Scalar(ScalarValueRef::Str(at))) => deleted_at = at.parse().ok(),
            (REMINDER, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
                reminder = read_reminder(text);
            }
            _ => read_series_field(doc, &field, true, &mut overrides, &mut completions),
        }
    }
    let repeat: Repeat = repeat.map_err(|_| invalid("no readable repeat"))?;
    let end = end.map_err(|_| invalid("no readable end"))?;
    let (end, completable) = settle_series(&repeat, end, completable);
    Ok(Event {
        id,
        type_id: type_id.ok_or_else(|| invalid("no type"))?,
        title: title
            .unwrap_or_else(|| Title::parse(""))
            .map_err(|error| invalid(&error.to_string()))?,
        when: when.ok_or_else(|| invalid("no readable time"))?,
        repeat,
        end,
        completable,
        location,
        description,
        reminder,
        overrides,
        completions,
        deleted_at,
    })
}

/// A stored reminder setting; one this build cannot read (a kind a newer build added) follows the
/// type's default here, and is left as it is in the document.
fn read_reminder(text: &str) -> ReminderSetting {
    serde_json::from_str::<ReminderSettingInput>(text)
        .ok()
        .and_then(|input| input.check().ok())
        .unwrap_or_default()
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{Duration, Instant};

    use automerge::ActorId;
    use caldr_core::{
        ByWeekday, EventError, EventInput, EventPatch, Freq, GridView, Rule, TypeName,
        Weekday as RuleWeekday, WhenInput,
    };
    use jiff::civil::{Date, DateTime, Weekday, date};

    use super::*;
    use crate::tests::{TestZones, open};

    const HOME: &str = "Europe/Amsterdam";

    /// Long before every event in these tests: nothing is missed.
    const NOW: Timestamp = Timestamp::UNIX_EPOCH;

    fn home() -> TimeZone {
        TestZones.get(&TimeZoneName::new(HOME)).unwrap()
    }

    fn input(type_id: TypeId, title: &str, when: WhenInput) -> NewEvent {
        EventInput {
            type_id: Some(type_id),
            title: title.to_owned(),
            when,
            repeat: None,
            end: None,
            completable: None,
            location: String::new(),
            location_lat_lon: None,
            description: String::new(),
            reminder: None,
        }
        .check(&TestZones)
        .unwrap()
    }

    fn at(start: DateTime, duration: u32) -> WhenInput {
        WhenInput::Timed {
            date: start.date().to_string(),
            time: start.strftime("%H:%M").to_string(),
            zone: HOME.to_owned(),
            duration,
        }
    }

    fn patch(patch: EventPatch) -> EventChange {
        patch.check(&TestZones).unwrap()
    }

    fn week_of(day: Date) -> DayRange {
        GridView::Week.range(day, Weekday::Monday)
    }

    fn titles(store: &Store, range: DayRange) -> Vec<String> {
        let mut titles: Vec<_> = store
            .occurrences(range, &home(), NOW)
            .unwrap()
            .into_iter()
            .map(|occurrence| occurrence.title.as_str().to_owned())
            .collect();
        titles.sort();
        titles
    }

    fn stored(store: &Store, id: EventId, path: &[&str]) -> Option<String> {
        let mut obj = map_at(
            &store.doc,
            &events_map(&store.doc).unwrap()?,
            &id.to_string(),
        )
        .unwrap()?;
        let (last, parents) = path.split_last()?;
        for key in parents {
            obj = map_at(&store.doc, &obj, key).unwrap()?;
        }
        match store.doc.get(&obj, *last).unwrap()? {
            (Value::Object(ObjType::Text), text) => Some(store.doc.text(&text).unwrap()),
            (Value::Scalar(scalar), _) => Some(scalar.to_string()),
            _ => None,
        }
    }

    #[test]
    fn an_added_event_shows_in_its_week_after_reopening() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let mut new = input(
            work.id,
            "Dentist",
            at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
        );
        new.location = Place::parse("Main street 1", LatLon::new(52.37, 4.89));
        new.description = "Bring the card".to_owned();
        let added = store.add_event(new).unwrap();

        let reopened = open(&path);
        let found = reopened
            .occurrences(week_of(date(2026, 11, 23)), &home(), NOW)
            .unwrap();
        assert_eq!(found.len(), 1);
        let occurrence = &found[0];
        assert_eq!(occurrence.event_id, added.id);
        assert_eq!(occurrence.type_id, work.id);
        assert_eq!(occurrence.title.as_str(), "Dentist");
        assert_eq!(occurrence.when, added.when);
        assert_eq!(occurrence.location, added.location);
        assert_eq!(occurrence.description, "Bring the card");
        assert_eq!(
            (occurrence.start, occurrence.end),
            (
                date(2026, 11, 26).at(9, 0, 0, 0),
                date(2026, 11, 26).at(9, 20, 0, 0)
            )
        );
        assert_eq!(
            titles(&reopened, week_of(date(2026, 11, 30))),
            Vec::<String>::new()
        );
    }

    #[test]
    fn an_event_of_a_type_that_does_not_exist_is_refused_and_writes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let missing = TypeId::new(Uuid::from_u128(9));
        let new = input(
            missing,
            "Dentist",
            at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
        );
        assert!(matches!(
            store.add_event(new),
            Err(StoreError::NoSuchType { id }) if id == missing
        ));
        assert!(!path.exists());
    }

    #[test]
    fn an_update_moves_the_event_and_persists() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let home_type = store.add_type(TypeName::parse("Home").unwrap()).unwrap();
        let added = store
            .add_event(input(
                work.id,
                "Dentist",
                at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
            ))
            .unwrap();

        let updated = store
            .update_event(
                added.id,
                patch(EventPatch {
                    type_id: Some(home_type.id),
                    title: Some("Dentist (moved)".to_owned()),
                    when: Some(WhenInput::AllDay {
                        date: "2026-12-02".to_owned(),
                        days: 2,
                    }),
                    location: Some("Clinic".to_owned()),
                    location_lat_lon: None,
                    description: Some("Ask about the bill".to_owned()),
                    ..EventPatch::default()
                }),
            )
            .unwrap();
        assert_eq!(updated.type_id, home_type.id);
        assert_eq!(updated.location, Place::parse("Clinic", None));

        let reopened = open(&path);
        assert_eq!(
            titles(&reopened, week_of(date(2026, 11, 23))),
            Vec::<String>::new()
        );
        let found = reopened
            .occurrences(week_of(date(2026, 11, 30)), &home(), NOW)
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title.as_str(), "Dentist (moved)");
        assert_eq!(found[0].description, "Ask about the bill");
        assert_eq!(found[0].when, updated.when);

        let mut store = reopened;
        store
            .update_event(
                added.id,
                patch(EventPatch {
                    location: Some(String::new()),
                    ..EventPatch::default()
                }),
            )
            .unwrap();
        assert_eq!(stored(&store, added.id, &[LOCATION]), None);
    }

    #[test]
    fn updating_or_deleting_an_event_that_does_not_exist_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        let missing = EventId::new(Uuid::from_u128(7));
        let change = patch(EventPatch {
            title: Some("Lunch".to_owned()),
            ..EventPatch::default()
        });
        assert!(matches!(
            store.update_event(missing, change),
            Err(StoreError::NoSuchEvent { id }) if id == missing
        ));
        assert!(matches!(
            store.delete_event(missing, Timestamp::UNIX_EPOCH),
            Err(StoreError::NoSuchEvent { .. })
        ));
        assert!(matches!(
            store.restore_event(missing),
            Err(StoreError::NoSuchEvent { .. })
        ));
    }

    #[test]
    fn a_deleted_event_is_hidden_kept_and_can_be_restored() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let week = week_of(date(2026, 11, 23));
        let added = store
            .add_event(input(
                work.id,
                "Dentist",
                at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
            ))
            .unwrap();
        let at: Timestamp = "2026-11-26T10:00:00Z".parse().unwrap();
        store.delete_event(added.id, at).unwrap();
        assert_eq!(titles(&store, week), Vec::<String>::new());

        let mut reopened = open(&path);
        assert_eq!(titles(&reopened, week), Vec::<String>::new());
        assert_eq!(
            stored(&reopened, added.id, &[DELETED_AT]).as_deref(),
            Some("\"2026-11-26T10:00:00Z\"")
        );
        reopened.restore_event(added.id).unwrap();
        assert_eq!(titles(&reopened, week), ["Dentist"]);
        assert_eq!(titles(&open(&path), week), ["Dentist"]);
    }

    /// Opening purges what was deleted more than 30 days before, by its own key: the other events,
    /// the types and a recent delete stay as they were.
    #[test]
    fn opening_purges_events_deleted_more_than_30_days_before() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let week = week_of(date(2026, 11, 23));
        let event = |store: &mut Store, title: &str| {
            store
                .add_event(input(
                    work.id,
                    title,
                    at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
                ))
                .unwrap()
        };
        let old = event(&mut store, "Old");
        let recent = event(&mut store, "Recent");
        event(&mut store, "Kept");
        let now: Timestamp = "2026-12-31T12:00:00Z".parse().unwrap();
        store
            .delete_event(old.id, now - SignedDuration::from_hours(31 * 24))
            .unwrap();
        store
            .delete_event(recent.id, now - SignedDuration::from_hours(29 * 24))
            .unwrap();
        drop(store);
        let saved = fs::read(&path).unwrap();

        let mut purged = Store::open(&path, TestZones, now).unwrap();
        let events = events_map(&purged.doc).unwrap().unwrap();
        assert!(
            map_at(&purged.doc, &events, &old.id.to_string())
                .unwrap()
                .is_none()
        );
        assert!(stored(&purged, recent.id, &[DELETED_AT]).is_some());
        assert_eq!(titles(&purged, week), ["Kept"]);
        assert_eq!(purged.list_types().unwrap(), [work]);
        assert_eq!(fs::read(&path).unwrap(), saved, "opening writes nothing");

        purged.add_type(TypeName::parse("Home").unwrap()).unwrap();
        drop(purged);
        let reopened = open(&path);
        let events = events_map(&reopened.doc).unwrap().unwrap();
        assert!(
            map_at(&reopened.doc, &events, &old.id.to_string())
                .unwrap()
                .is_none()
        );
        assert!(stored(&reopened, recent.id, &[DELETED_AT]).is_some());
    }

    /// A rename on one device and a resize plus typing in the description on another all survive the
    /// merge. Were `update_event` to rewrite unchanged fields, the side with the higher actor id would
    /// win them and the other side's edits would be lost.
    #[test]
    fn an_update_writes_only_what_changed_and_merges_with_another_device() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let mut new = input(
            work.id,
            "Dentist",
            at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
        );
        new.description = "Bring the card".to_owned();
        let added = store.add_event(new).unwrap();
        let other = store
            .add_event(input(
                work.id,
                "Lunch",
                at(date(2026, 11, 26).at(12, 0, 0, 0), 60),
            ))
            .unwrap();
        store.doc.set_actor(ActorId::from([0xFF; 16]));
        let mut elsewhere = Store {
            path: folder.path().join("elsewhere.automerge"),
            doc: store.doc.fork().with_actor(ActorId::from([0x00; 16])),
            zones: Box::new(TestZones),
            index: HashMap::new(),
            saved_heads: Vec::new(),
        };
        elsewhere
            .update_event(
                added.id,
                patch(EventPatch {
                    title: Some("Dentist (Dr. Bos)".to_owned()),
                    description: Some("Bring the insurance card".to_owned()),
                    ..EventPatch::default()
                }),
            )
            .unwrap();

        // Sends every field, as the panel does after a resize and a note; only two differ.
        store
            .update_event(
                added.id,
                patch(EventPatch {
                    type_id: Some(work.id),
                    title: Some("Dentist".to_owned()),
                    when: Some(at(date(2026, 11, 26).at(9, 0, 0, 0), 45)),
                    location: Some(String::new()),
                    location_lat_lon: None,
                    description: Some("Bring the card, 10 min early".to_owned()),
                    ..EventPatch::default()
                }),
            )
            .unwrap();
        store.doc.merge(&mut elsewhere.doc).unwrap();

        assert_eq!(
            stored(&store, added.id, &[TITLE]).as_deref(),
            Some("\"Dentist (Dr. Bos)\"")
        );
        assert_eq!(
            stored(&store, added.id, &[WHEN, DURATION]).as_deref(),
            Some("45")
        );
        assert_eq!(
            stored(&store, added.id, &[DESCRIPTION]).as_deref(),
            Some("Bring the insurance card, 10 min early")
        );
        assert_eq!(
            stored(&store, other.id, &[TITLE]).as_deref(),
            Some("\"Lunch\"")
        );
    }

    #[test]
    fn fields_and_events_this_build_does_not_know_survive_its_changes() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        fs::write(&path, store.doc.save()).unwrap();
        let mut newer = AutoCommit::load(&fs::read(&path).unwrap()).unwrap();
        let events = newer.put_object(ROOT, EVENTS, ObjType::Map).unwrap();
        let known = "00000000-0000-4000-8000-000000000001";
        let event = newer.put_object(&events, known, ObjType::Map).unwrap();
        newer.put(&event, TYPE_ID, work.id.to_string()).unwrap();
        newer.put(&event, TITLE, "Water the plants").unwrap();
        let when = newer.put_object(&event, WHEN, ObjType::Map).unwrap();
        newer.put(&when, KIND, ALL_DAY).unwrap();
        newer.put(&when, START, "2026-11-26").unwrap();
        newer.put(&when, DAYS, 1_u64).unwrap();
        newer.put(&event, "completable", true).unwrap();
        // A kind this build does not know: left out of the week, and left in the document.
        let unknown = "00000000-0000-4000-8000-000000000002";
        let floating = newer.put_object(&events, unknown, ObjType::Map).unwrap();
        newer.put(&floating, TITLE, "Someday").unwrap();
        let when = newer.put_object(&floating, WHEN, ObjType::Map).unwrap();
        newer.put(&when, KIND, "floating").unwrap();
        newer.put(&when, START, "2026-11-26").unwrap();
        fs::write(&path, newer.save()).unwrap();

        let mut store = open(&path);
        let week = week_of(date(2026, 11, 23));
        assert_eq!(titles(&store, week), ["Water the plants"]);
        let known = EventId::parse(known).unwrap();
        store
            .update_event(
                known,
                patch(EventPatch {
                    title: Some("Water the ferns".to_owned()),
                    ..EventPatch::default()
                }),
            )
            .unwrap();
        store
            .add_event(input(
                work.id,
                "Lunch",
                at(date(2026, 11, 26).at(12, 0, 0, 0), 60),
            ))
            .unwrap();

        let reopened = open(&path);
        assert_eq!(titles(&reopened, week), ["Lunch", "Water the ferns"]);
        assert_eq!(
            stored(&reopened, known, &["completable"]).as_deref(),
            Some("true")
        );
        let unknown = EventId::parse(unknown).unwrap();
        assert_eq!(
            stored(&reopened, unknown, &[WHEN, KIND]).as_deref(),
            Some("\"floating\"")
        );
    }

    fn add_at(store: &mut Store, type_id: TypeId, start: DateTime, place: Option<Place>) -> Event {
        let mut new = input(type_id, "Visit", at(start, 30));
        new.location = place;
        store.add_event(new).unwrap()
    }

    fn instant(at: DateTime) -> Timestamp {
        at.to_zoned(home()).unwrap().timestamp()
    }

    #[test]
    fn past_places_count_the_uses_of_events_that_are_not_deleted() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap().id;
        let dam = LatLon::new(52.373, 4.893);
        let latest = date(2026, 11, 20).at(12, 0, 0, 0);
        add_at(
            &mut store,
            work,
            date(2026, 11, 2).at(9, 0, 0, 0),
            Place::parse("Dam", None),
        );
        add_at(
            &mut store,
            work,
            date(2026, 11, 10).at(9, 0, 0, 0),
            Place::parse("Dam", dam),
        );
        add_at(&mut store, work, latest, Place::parse("Dam", None));
        add_at(
            &mut store,
            work,
            date(2026, 11, 3).at(7, 0, 0, 0),
            Place::parse("Gym", None),
        );
        add_at(&mut store, work, date(2026, 11, 4).at(7, 0, 0, 0), None);
        let gone = add_at(
            &mut store,
            work,
            date(2026, 11, 5).at(7, 0, 0, 0),
            Place::parse("Clinic", None),
        );
        store.delete_event(gone.id, Timestamp::UNIX_EPOCH).unwrap();

        let mut past = store.past_places().unwrap();
        past.sort_by(|a, b| a.place.label.cmp(&b.place.label));
        assert_eq!(
            past,
            [
                PastPlace {
                    place: Place::parse("Dam", dam).unwrap(),
                    uses: 3,
                    last_used: instant(latest),
                },
                PastPlace {
                    place: Place::parse("Gym", None).unwrap(),
                    uses: 1,
                    last_used: instant(date(2026, 11, 3).at(7, 0, 0, 0)),
                },
            ]
        );
    }

    #[test]
    fn past_place_coordinates_come_from_its_newest_located_use() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap().id;
        let older = LatLon::new(52.0, 4.0);
        let newer = LatLon::new(52.373, 4.893);
        let typed = date(2026, 11, 20).at(12, 0, 0, 0);
        add_at(&mut store, work, typed, Place::parse("Dam", None));
        add_at(
            &mut store,
            work,
            date(2026, 11, 2).at(9, 0, 0, 0),
            Place::parse("Dam", older),
        );
        add_at(
            &mut store,
            work,
            date(2026, 11, 10).at(9, 0, 0, 0),
            Place::parse("Dam", newer),
        );
        assert_eq!(
            store.past_places().unwrap(),
            [PastPlace {
                place: Place::parse("Dam", newer).unwrap(),
                uses: 3,
                last_used: instant(typed),
            }]
        );
    }

    /// Past places read only `location`: an event whose other fields this build cannot read, so that
    /// its week fails to load, still counts.
    #[test]
    fn past_places_read_only_each_events_location() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut doc = AutoCommit::new();
        let events = doc.put_object(ROOT, EVENTS, ObjType::Map).unwrap();
        let id = "00000000-0000-4000-8000-000000000001";
        let event = doc.put_object(&events, id, ObjType::Map).unwrap();
        doc.put(&event, TITLE, 7_u64).unwrap();
        doc.put_object(&event, DESCRIPTION, ObjType::List).unwrap();
        let when = doc.put_object(&event, WHEN, ObjType::Map).unwrap();
        doc.put(&when, KIND, ALL_DAY).unwrap();
        doc.put(&when, START, "2026-11-26").unwrap();
        doc.put(&when, DAYS, 1_u64).unwrap();
        let location = doc.put_object(&event, LOCATION, ObjType::Map).unwrap();
        doc.put(&location, LABEL, "Library").unwrap();
        // Half a coordinate pair is no coordinates.
        doc.put(&location, LAT, 52.0).unwrap();
        fs::write(&path, doc.save()).unwrap();

        let store = open(&path);
        assert!(matches!(
            store.occurrences(week_of(date(2026, 11, 23)), &home(), NOW),
            Err(StoreError::InvalidEvent { .. })
        ));
        let past = store.past_places().unwrap();
        assert_eq!(past.len(), 1);
        assert_eq!(past[0].place, Place::parse("Library", None).unwrap());
        assert_eq!(past[0].uses, 1);
        assert_eq!(past[0].last_used, "2026-11-26T00:00:00Z".parse().unwrap());
    }

    #[test]
    fn a_picked_place_keeps_its_coordinates_until_it_is_retyped() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap().id;
        let added = add_at(&mut store, work, date(2026, 11, 26).at(9, 0, 0, 0), None);
        let dam = LatLon::new(52.373, 4.893);
        store
            .update_event(
                added.id,
                patch(EventPatch {
                    location: Some("Dam".to_owned()),
                    location_lat_lon: dam,
                    ..EventPatch::default()
                }),
            )
            .unwrap();
        let reopened = open(&path);
        let found = reopened
            .occurrences(week_of(date(2026, 11, 23)), &home(), NOW)
            .unwrap();
        assert_eq!(found[0].location, Place::parse("Dam", dam));

        let mut store = reopened;
        let updated = store
            .update_event(
                added.id,
                patch(EventPatch {
                    location: Some("Dam".to_owned()),
                    ..EventPatch::default()
                }),
            )
            .unwrap();
        assert_eq!(updated.location, Place::parse("Dam", None));
        assert_eq!(stored(&store, added.id, &[LOCATION, LAT]), None);
    }

    /// 10 000 events over four years, about 50 a week: open and index the file, then ask for a week.
    #[test]
    fn ten_thousand_events_open_and_answer_a_week_quickly() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let events = store.map_at_root(EVENTS).unwrap();
        let first = date(2024, 1, 1).at(8, 0, 0, 0);
        for number in 0..10_000_u32 {
            let start = first
                .checked_add(jiff::Span::new().hours(i64::from(number) * 7 / 2))
                .unwrap();
            let mut new = input(
                work.id,
                &format!("Event {number}"),
                at(start, 30 + number % 90),
            );
            new.location = Place::parse(&format!("Room {}", number % 200), None);
            new.description = format!("Notes for event {number}");
            write_new_event(
                &mut store.doc,
                &events,
                EventId::new(Uuid::from_u128(u128::from(number) + 1)),
                &new,
            )
            .unwrap();
        }
        store.save().unwrap();
        let size = fs::metadata(&path).unwrap().len();

        let opening = Instant::now();
        let reopened = open(&path);
        let opened = opening.elapsed();
        let indexing = Instant::now();
        let index = build_index(&reopened.doc, &TestZones).unwrap();
        let indexed = indexing.elapsed();
        let week = week_of(date(2025, 6, 12));
        let asking = Instant::now();
        let found = reopened.occurrences(week, &home(), NOW).unwrap();
        let asked = asking.elapsed();
        let tallying = Instant::now();
        let past = reopened.past_places().unwrap();
        let tallied = tallying.elapsed();
        println!(
            "10k events ({} KiB): open {opened:?} (of which index {indexed:?}), week query {asked:?} ({} events), past places {tallied:?}",
            size / 1024,
            found.len()
        );
        assert_eq!(index.len(), 10_000);
        assert_eq!(reopened.index.len(), 10_000);
        assert!(
            (40..=60).contains(&found.len()),
            "{} events in the week",
            found.len()
        );
        assert_eq!(past.len(), 200);
        // Generous for a debug build on a busy machine (about 0.5 s, 3 ms and 140 ms here); a release
        // build opens in about 0.2 s, answers in about 1.5 ms and tallies past places in about 60 ms.
        assert!(opened < Duration::from_secs(10), "open took {opened:?}");
        assert!(
            asked < Duration::from_millis(100),
            "week query took {asked:?}"
        );
        assert!(
            tallied < Duration::from_secs(2),
            "past places took {tallied:?}"
        );
    }

    fn series(type_id: TypeId, title: &str, start: DateTime, repeat: Repeat, end: End) -> NewEvent {
        NewEvent {
            repeat,
            end,
            ..input(type_id, title, at(start, 30))
        }
    }

    fn every(freq: Freq, interval: u32) -> Repeat {
        Repeat::Rule(Rule::every(freq, interval))
    }

    fn key(at: DateTime) -> OccurrenceKey {
        OccurrenceKey::new(at)
    }

    /// Each occurrence in the week holding `day`, in order: its start, title and whether it is
    /// checked off.
    fn week(store: &Store, day: Date) -> Vec<(DateTime, String, bool)> {
        let mut found: Vec<_> = store
            .occurrences(week_of(day), &home(), NOW)
            .unwrap()
            .into_iter()
            .map(|found| {
                (
                    found.start,
                    found.title.as_str().to_owned(),
                    found.completed,
                )
            })
            .collect();
        found.sort_by_key(|(start, ..)| *start);
        found
    }

    /// A second device holding a copy of `store`'s document; the two merge by actor id.
    fn elsewhere(store: &mut Store, folder: &std::path::Path) -> Store {
        store.doc.set_actor(ActorId::from([0xFF; 16]));
        Store {
            path: folder.join("elsewhere.automerge"),
            doc: store.doc.fork().with_actor(ActorId::from([0x00; 16])),
            zones: Box::new(TestZones),
            index: build_index(&store.doc, &TestZones).unwrap(),
            saved_heads: Vec::new(),
        }
    }

    #[test]
    fn a_series_persists_its_fields_and_an_older_event_opens_with_defaults() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let mut new = series(
            work.id,
            "Run",
            date(2026, 11, 2).at(7, 0, 0, 0),
            every(Freq::Week, 1),
            End::Count { count: 3 },
        );
        new.completable = true;
        let added = store.add_event(new).unwrap();
        assert_eq!(added.repeat, every(Freq::Week, 1));

        let reopened = open(&path);
        let found = reopened
            .occurrences(week_of(date(2026, 11, 9)), &home(), NOW)
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].key, key(date(2026, 11, 9).at(7, 0, 0, 0)));
        assert!(found[0].series && found[0].completable && !found[0].completed);
        assert_eq!(found[0].repeat, every(Freq::Week, 1));
        assert_eq!(found[0].repeat_end, End::Count { count: 3 });
        assert_eq!(week(&reopened, date(2026, 11, 16)).len(), 1);
        assert_eq!(week(&reopened, date(2026, 11, 23)).len(), 0);

        // An event as the build before series wrote it: no repeat, end, completable, overrides or
        // completions.
        let mut doc = AutoCommit::load(&fs::read(&path).unwrap()).unwrap();
        let events = events_map(&doc).unwrap().unwrap();
        let older = "00000000-0000-4000-8000-000000000001";
        let event = doc.put_object(&events, older, ObjType::Map).unwrap();
        doc.put(&event, TYPE_ID, work.id.to_string()).unwrap();
        doc.put(&event, TITLE, "Dentist").unwrap();
        let when = doc.put_object(&event, WHEN, ObjType::Map).unwrap();
        doc.put(&when, KIND, ALL_DAY).unwrap();
        doc.put(&when, START, "2026-11-10").unwrap();
        doc.put(&when, DAYS, 1_u64).unwrap();
        fs::write(&path, doc.save()).unwrap();

        let mut store = open(&path);
        let older = EventId::parse(older).unwrap();
        let dentist = || {
            open(&path)
                .occurrences(week_of(date(2026, 11, 9)), &home(), NOW)
                .unwrap()
                .into_iter()
                .find(|found| found.event_id == older)
                .unwrap()
        };
        let found = dentist();
        assert_eq!(
            (
                &found.repeat,
                found.repeat_end,
                found.series,
                found.completable
            ),
            (&Repeat::None, End::Never, false, false)
        );
        let day = OccurrenceKey::all_day(date(2026, 11, 10));
        assert!(matches!(
            store.complete_occurrence(older, day, NOW, &home()),
            Err(StoreError::Refused(EventError::NotCompletable))
        ));
        store
            .update_event(
                older,
                patch(EventPatch {
                    completable: Some(true),
                    ..EventPatch::default()
                }),
            )
            .unwrap();
        store.complete_occurrence(older, day, NOW, &home()).unwrap();
        assert!(dentist().completed);
    }

    /// Two devices' edits can merge into a repeat after completion with an end, or a one-off with an
    /// end (one set the end, the other the repeat): the event still shows, its fields settled.
    #[test]
    fn a_merged_series_that_no_device_wrote_still_shows_settled() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let plants = store
            .add_event(series(
                work.id,
                "Water the plants",
                date(2026, 11, 23).at(9, 0, 0, 0),
                every(Freq::Week, 1),
                End::Count { count: 3 },
            ))
            .unwrap();
        let once = store
            .add_event(input(
                work.id,
                "Dentist",
                at(date(2026, 11, 24).at(9, 0, 0, 0), 30),
            ))
            .unwrap();
        let events = events_map(&store.doc).unwrap().unwrap();
        let (plants_map, once_map) = (
            map_at(&store.doc, &events, &plants.id.to_string())
                .unwrap()
                .unwrap(),
            map_at(&store.doc, &events, &once.id.to_string())
                .unwrap()
                .unwrap(),
        );
        store
            .doc
            .put(&plants_map, REPEAT, r#"{"kind":"afterCompleted","days":3}"#)
            .unwrap();
        store
            .doc
            .put(&once_map, END, r#"{"kind":"count","count":2}"#)
            .unwrap();
        store.save().unwrap();

        let reopened = open(&path);
        let mut found = reopened
            .occurrences(week_of(date(2026, 11, 23)), &home(), NOW)
            .unwrap();
        found.sort_by_key(|found| found.start);
        assert_eq!(
            found
                .iter()
                .map(|found| (found.title.as_str(), found.repeat_end, found.completable))
                .collect::<Vec<_>>(),
            [
                ("Water the plants", End::Never, true),
                ("Dentist", End::Never, false),
            ]
        );
    }

    /// Each check-off is a key of its own on the event: two devices checking off different
    /// occurrences both keep theirs.
    #[test]
    fn two_devices_checking_off_different_occurrences_both_keep_theirs() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let mut new = series(
            work.id,
            "Stretch",
            date(2026, 11, 2).at(7, 0, 0, 0),
            every(Freq::Day, 1),
            End::Never,
        );
        new.completable = true;
        let added = store.add_event(new).unwrap();
        let mut other = elsewhere(&mut store, folder.path());
        let monday = key(date(2026, 11, 2).at(7, 0, 0, 0));
        let tuesday = key(date(2026, 11, 3).at(7, 0, 0, 0));
        let at: Timestamp = "2026-11-03T08:00:00Z".parse().unwrap();
        store
            .complete_occurrence(added.id, monday, at, &home())
            .unwrap();
        other
            .complete_occurrence(added.id, tuesday, at, &home())
            .unwrap();
        store.doc.merge(&mut other.doc).unwrap();
        store.save().unwrap();

        let mut store = open(&path);
        let done: Vec<bool> = week(&store, date(2026, 11, 2))
            .into_iter()
            .map(|(.., completed)| completed)
            .collect();
        assert_eq!(done, [true, true, false, false, false, false, false]);

        assert!(matches!(
            store.complete_occurrence(added.id, key(date(2026, 11, 4).at(8, 0, 0, 0)), at, &home()),
            Err(StoreError::Refused(EventError::NoSuchOccurrence))
        ));
        store.uncomplete_occurrence(added.id, monday).unwrap();
        let entry = |store: &Store, day| stored(store, added.id, &[&completion_field(day)]);
        assert_eq!(entry(&store, monday), None);
        assert_eq!(
            entry(&open(&path), tuesday).as_deref(),
            Some("\"2026-11-03T08:00:00Z\"")
        );
    }

    /// Each override field is its own entry: a move on one device and a rename on another of the
    /// same occurrence, both its first change, merge.
    #[test]
    fn a_move_and_a_rename_of_one_occurrence_on_two_devices_both_survive() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let added = store
            .add_event(series(
                work.id,
                "Run",
                date(2026, 11, 2).at(7, 0, 0, 0),
                every(Freq::Week, 1),
                End::Never,
            ))
            .unwrap();
        let mut other = elsewhere(&mut store, folder.path());
        let monday = key(date(2026, 11, 9).at(7, 0, 0, 0));
        store
            .edit_occurrence(
                added.id,
                monday,
                Scope::This,
                patch(EventPatch {
                    when: Some(at(date(2026, 11, 10).at(18, 0, 0, 0), 30)),
                    ..EventPatch::default()
                }),
                &home(),
            )
            .unwrap();
        other
            .edit_occurrence(
                added.id,
                monday,
                Scope::This,
                patch(EventPatch {
                    title: Some("Long run".to_owned()),
                    ..EventPatch::default()
                }),
                &home(),
            )
            .unwrap();
        store.doc.merge(&mut other.doc).unwrap();
        store.save().unwrap();

        let mut store = open(&path);
        assert_eq!(
            week(&store, date(2026, 11, 9)),
            [(
                date(2026, 11, 10).at(18, 0, 0, 0),
                "Long run".to_owned(),
                false
            )]
        );

        // Skipping one, and undoing it.
        let next = key(date(2026, 11, 16).at(7, 0, 0, 0));
        store
            .delete_occurrence(added.id, next, Scope::This, NOW, &home())
            .unwrap();
        assert_eq!(week(&open(&path), date(2026, 11, 16)).len(), 0);
        store.restore_occurrence(added.id, next).unwrap();
        assert_eq!(week(&open(&path), date(2026, 11, 16)).len(), 1);
    }

    #[test]
    fn this_and_following_ends_the_series_and_adds_the_rest_as_a_new_event() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let mut new = series(
            work.id,
            "Run",
            date(2026, 11, 2).at(7, 0, 0, 0),
            every(Freq::Week, 1),
            End::Never,
        );
        new.completable = true;
        let added = store.add_event(new).unwrap();
        let later = key(date(2026, 11, 23).at(7, 0, 0, 0));
        store
            .complete_occurrence(added.id, later, NOW, &home())
            .unwrap();
        store
            .edit_occurrence(
                added.id,
                key(date(2026, 11, 16).at(7, 0, 0, 0)),
                Scope::Following,
                patch(EventPatch {
                    title: Some("Early run".to_owned()),
                    when: Some(at(date(2026, 11, 16).at(6, 30, 0, 0), 30)),
                    ..EventPatch::default()
                }),
                &home(),
            )
            .unwrap();

        let reopened = open(&path);
        assert_eq!(
            week(&reopened, date(2026, 11, 9)),
            [(date(2026, 11, 9).at(7, 0, 0, 0), "Run".to_owned(), false)]
        );
        assert_eq!(
            week(&reopened, date(2026, 11, 16)),
            [(
                date(2026, 11, 16).at(6, 30, 0, 0),
                "Early run".to_owned(),
                false
            )]
        );
        assert_eq!(
            week(&reopened, date(2026, 11, 23)),
            [(
                date(2026, 11, 23).at(6, 30, 0, 0),
                "Early run".to_owned(),
                true
            )]
        );
        assert_eq!(
            stored(&reopened, added.id, &[END]).as_deref(),
            Some(r#""{"kind":"until","date":"2026-11-15"}""#)
        );
        assert_eq!(
            stored(&reopened, added.id, &[&completion_field(later)]),
            None
        );
        assert_eq!(reopened.index.len(), 2);
    }

    #[test]
    fn all_at_a_new_time_moves_the_check_offs_and_deleting_ends_or_removes_the_series() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let mut new = series(
            work.id,
            "Run",
            date(2026, 11, 2).at(7, 0, 0, 0),
            every(Freq::Week, 1),
            End::Never,
        );
        new.completable = true;
        let added = store.add_event(new).unwrap();
        store
            .complete_occurrence(
                added.id,
                key(date(2026, 11, 9).at(7, 0, 0, 0)),
                NOW,
                &home(),
            )
            .unwrap();
        store
            .edit_occurrence(
                added.id,
                key(date(2026, 11, 16).at(7, 0, 0, 0)),
                Scope::All,
                patch(EventPatch {
                    when: Some(at(date(2026, 11, 16).at(8, 15, 0, 0), 30)),
                    ..EventPatch::default()
                }),
                &home(),
            )
            .unwrap();
        let reopened = open(&path);
        assert_eq!(
            week(&reopened, date(2026, 11, 2)),
            [(date(2026, 11, 2).at(8, 15, 0, 0), "Run".to_owned(), false)]
        );
        assert_eq!(
            week(&reopened, date(2026, 11, 9)),
            [(date(2026, 11, 9).at(8, 15, 0, 0), "Run".to_owned(), true)]
        );

        let mut store = reopened;
        let monday = key(date(2026, 11, 16).at(8, 15, 0, 0));
        store
            .delete_occurrence(added.id, monday, Scope::Following, NOW, &home())
            .unwrap();
        assert_eq!(week(&open(&path), date(2026, 11, 9)).len(), 1);
        assert_eq!(week(&open(&path), date(2026, 11, 16)).len(), 0);
        let at: Timestamp = "2026-11-20T12:00:00Z".parse().unwrap();
        store
            .delete_occurrence(
                added.id,
                key(date(2026, 11, 9).at(8, 15, 0, 0)),
                Scope::All,
                at,
                &home(),
            )
            .unwrap();
        assert_eq!(week(&open(&path), date(2026, 11, 9)).len(), 0);
        store.restore_event(added.id).unwrap();
        assert_eq!(week(&open(&path), date(2026, 11, 9)).len(), 1);
    }

    /// 1 000 series of every kind, begun over four years, some with overrides and check-offs: open
    /// and index the file, then ask for a week.
    #[test]
    fn a_thousand_series_open_and_answer_a_week_quickly() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let events = store.map_at_root(EVENTS).unwrap();
        let first = date(2022, 1, 3).at(7, 0, 0, 0);
        for number in 0..1_000_u32 {
            let start = first
                .checked_add(jiff::Span::new().days(i64::from(number) * 3 / 2))
                .unwrap()
                .checked_add(jiff::Span::new().hours(i64::from(number % 12)))
                .unwrap();
            let repeat = match number % 5 {
                0 => every(Freq::Day, 1 + number % 3),
                1 => Repeat::Rule(Rule {
                    by_weekday: vec![
                        ByWeekday {
                            ordinal: None,
                            weekday: RuleWeekday::Monday,
                        },
                        ByWeekday {
                            ordinal: None,
                            weekday: RuleWeekday::Thursday,
                        },
                    ],
                    ..Rule::every(Freq::Week, 1)
                }),
                2 => every(Freq::Day, 5),
                3 => Repeat::Cycle {
                    pattern: vec![true, true, false],
                },
                _ => every(Freq::Month, 1),
            };
            let end = match number % 3 {
                0 => End::Count { count: 400 },
                1 => End::Until {
                    date: date(2027, 6, 30),
                },
                _ => End::Never,
            };
            let mut new = series(work.id, &format!("Series {number}"), start, repeat, end);
            new.completable = number % 2 == 0;
            if number % 10 == 0 {
                let own = key(start);
                new.completions.insert(own, NOW);
                new.overrides.insert(
                    own,
                    Override {
                        title: Some(Title::parse("Changed").unwrap()),
                        ..Override::default()
                    },
                );
            }
            write_new_event(
                &mut store.doc,
                &events,
                EventId::new(Uuid::from_u128(u128::from(number) + 1)),
                &new,
            )
            .unwrap();
        }
        store.save().unwrap();

        let opening = Instant::now();
        let reopened = open(&path);
        let opened = opening.elapsed();
        let asking = Instant::now();
        let found = reopened
            .occurrences(week_of(date(2026, 3, 12)), &home(), NOW)
            .unwrap();
        let asked = asking.elapsed();
        println!(
            "1k series: open {opened:?}, week query {asked:?} ({} occurrences)",
            found.len()
        );
        assert_eq!(reopened.index.len(), 1_000);
        assert!(
            found.len() > 1_000,
            "{} occurrences in the week",
            found.len()
        );
        // Generous for a debug build on a busy machine.
        assert!(opened < Duration::from_secs(10), "open took {opened:?}");
        assert!(
            asked < Duration::from_millis(500),
            "week query took {asked:?}"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one document, read back through each part"
    )]
    fn reminders_come_from_the_events_own_setting_or_its_types_default() {
        use caldr_core::{ReminderSettingInput, next_reminders};

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        store
            .update_type(
                work.id,
                crate::TypeChange {
                    default_reminder: Some(Some(Reminder::new(10).unwrap())),
                    ..crate::TypeChange::default()
                },
            )
            .unwrap();
        let follows = store
            .add_event(input(
                work.id,
                "Standup",
                at(date(2026, 11, 26).at(9, 0, 0, 0), 15),
            ))
            .unwrap();
        let mut own = input(
            work.id,
            "Dentist",
            at(date(2026, 11, 26).at(14, 0, 0, 0), 30),
        );
        own.reminder = ReminderSetting::At(Reminder::new(60).unwrap());
        own.location = Place::parse("Main street 1", None);
        let own = store.add_event(own).unwrap();
        let mut silent = input(
            work.id,
            "Holiday",
            WhenInput::AllDay {
                date: "2026-11-27".to_owned(),
                days: 1,
            },
        );
        silent.reminder = ReminderSetting::None;
        let silent = store.add_event(silent).unwrap();
        store
            .add_event(input(
                work.id,
                "Later",
                at(date(2026, 12, 30).at(9, 0, 0, 0), 15),
            ))
            .unwrap();
        assert_eq!(stored(&store, follows.id, &[REMINDER]), None);
        assert_eq!(
            stored(&store, own.id, &[REMINDER]).as_deref(),
            Some(r#""{"kind":"at","minutesBefore":60}""#)
        );

        let mut store = open(&path);
        let utc = |day: i8, hour: i8, minute: i8| {
            date(2026, 11, day)
                .at(hour, minute, 0, 0)
                .to_zoned(TimeZone::UTC)
                .unwrap()
                .timestamp()
        };
        let (from, until) = (utc(26, 0, 0), utc(28, 0, 0));
        let mut found = store
            .reminder_occurrences(from, until, &home(), NOW)
            .unwrap();
        found.sort_by_key(|occurrence| occurrence.start);
        let summary: Vec<_> = found
            .iter()
            .map(|occurrence| (occurrence.event_id, occurrence.start, occurrence.all_day))
            .collect();
        assert_eq!(
            summary,
            [
                (follows.id, utc(26, 8, 0), false),
                (own.id, utc(26, 13, 0), false),
                // Midnight on Amsterdam's clock.
                (silent.id, utc(26, 23, 0), true),
            ],
            "the event a month on is outside the range"
        );
        let due = next_reminders(found, from, until);
        let fired: Vec<_> = due
            .iter()
            .map(|reminder| {
                (
                    reminder.title.as_str().to_owned(),
                    reminder.fire_at,
                    reminder.location.as_ref().map(|place| place.label.clone()),
                )
            })
            .collect();
        assert_eq!(
            fired,
            [
                ("Standup".to_owned(), utc(26, 7, 50), None),
                (
                    "Dentist".to_owned(),
                    utc(26, 12, 0),
                    Some("Main street 1".to_owned())
                ),
            ]
        );

        store
            .update_event(
                follows.id,
                patch(EventPatch {
                    reminder: Some(ReminderSettingInput::None),
                    ..EventPatch::default()
                }),
            )
            .unwrap();
        let after = open(&path)
            .reminder_occurrences(from, until, &home(), NOW)
            .unwrap();
        let standup = after
            .iter()
            .find(|occurrence| occurrence.event_id == follows.id)
            .unwrap();
        assert_eq!(standup.setting, ReminderSetting::None);
    }
}
