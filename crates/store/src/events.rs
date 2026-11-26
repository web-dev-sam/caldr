//! Events: a flat `events` map of id → event at the document's root, so changing an event's type
//! rewrites one field. Every field is a scalar or a map (the last writer wins per field) except
//! `description`, an Automerge text that merges character by character.
//!
//! Events are read and written with plain Automerge calls on their own keys: autosurgeon's whole-value
//! reconcile would rewrite unchanged fields and could not splice the description.

use std::collections::HashMap;

use automerge::transaction::Transactable;
use automerge::{
    AutoCommit, ObjId, ObjType, ROOT, ReadDoc, ScalarValue, ScalarValueRef, Value, ValueRef,
};
use caldr_core::{
    DayRange, Days, Event, EventChange, EventId, Minutes, NewEvent, Occurrence, Place,
    TimeZoneName, Timing, Title, TypeId, When, Zones,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use uuid::Uuid;

use crate::{Store, StoreError};

/// The root key holding every event, keyed by id.
pub(crate) const EVENTS: &str = "events";
const TYPE_ID: &str = "type_id";
const TITLE: &str = "title";
const WHEN: &str = "when";
const LOCATION: &str = "location";
const LABEL: &str = "label";
const DESCRIPTION: &str = "description";
const DELETED_AT: &str = "deleted_at";
const KIND: &str = "kind";
const START: &str = "start";
const ZONE: &str = "zone";
const DURATION: &str = "duration";
const DAYS: &str = "days";
const TIMED: &str = "timed";
const ALL_DAY: &str = "allDay";

/// What the index keeps of an event: its timing fields, resolved once.
pub(crate) struct Indexed {
    timing: Timing,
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
    let mut when = None;
    for field in doc.map_range(event, ..) {
        match (field.key.as_ref(), &field.value) {
            (DELETED_AT, _) => return None,
            (WHEN, ValueRef::Object(ObjType::Map)) => when = Some(field.id()),
            _ => {}
        }
    }
    let timing = parse_when(doc, &when?)?.timing(zones)?;
    Some(Indexed { timing })
}

impl Store {
    /// The events showing on `range`'s days on the home zone's clock. The index picks them; only those
    /// are read from the document.
    pub fn occurrences(
        &self,
        range: DayRange,
        home: &TimeZone,
    ) -> Result<Vec<Occurrence>, StoreError> {
        let Some(events) = events_map(&self.doc)? else {
            return Ok(Vec::new());
        };
        let window = range.window(home);
        self.index
            .iter()
            .filter(|(_, indexed)| window.holds(&indexed.timing))
            .map(|(id, indexed)| {
                let event = read_event(&self.doc, &events, *id)?;
                Ok(Occurrence::new(event, &indexed.timing, home))
            })
            .collect()
    }

    /// Adds an event under a fresh id and saves the document. Its type must exist.
    pub fn add_event(&mut self, new: NewEvent) -> Result<Event, StoreError> {
        self.require_type(new.type_id)?;
        let id = EventId::new(Uuid::new_v4());
        let events = self.map_at_root(EVENTS)?;
        write_new_event(&mut self.doc, &events, id, &new)?;
        self.reindex(&events, id)?;
        self.save()?;
        Ok(Event {
            id,
            type_id: new.type_id,
            title: new.title,
            when: new.when,
            location: new.location,
            description: new.description,
            deleted_at: None,
        })
    }

    /// Writes only the fields `change` names, and of those only what differs from the document: a
    /// concurrent edit of another field on another device merges instead of being overwritten. A new
    /// description is spliced into the stored text, so concurrent typing merges too.
    pub fn update_event(&mut self, id: EventId, change: EventChange) -> Result<Event, StoreError> {
        let EventChange {
            type_id,
            title,
            when,
            location,
            description,
        } = change;
        let (events, event) = self.event_map(id)?;
        if let Some(type_id) = type_id {
            self.require_type(type_id)?;
        }
        let doc = &mut self.doc;
        if let Some(type_id) = type_id {
            put_changed(doc, &event, TYPE_ID, &type_id.to_string())?;
        }
        if let Some(title) = title {
            put_changed(doc, &event, TITLE, title.as_str())?;
        }
        if let Some(when) = when {
            update_when(doc, &event, &when)?;
        }
        if let Some(location) = location {
            update_location(doc, &event, location.as_ref())?;
        }
        if let Some(description) = description {
            update_description(doc, &event, &description)?;
        }
        self.reindex(&events, id)?;
        let updated = read_event(&self.doc, &events, id)?;
        self.save()?;
        Ok(updated)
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

    fn reindex(&mut self, events: &ObjId, id: EventId) -> Result<(), StoreError> {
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

fn events_map(doc: &AutoCommit) -> Result<Option<ObjId>, StoreError> {
    match doc.get(ROOT, EVENTS)? {
        Some((Value::Object(ObjType::Map), events)) => Ok(Some(events)),
        Some(_) => Err(StoreError::NotAMap { key: EVENTS }),
        None => Ok(None),
    }
}

fn map_at(doc: &AutoCommit, parent: &ObjId, key: &str) -> Result<Option<ObjId>, StoreError> {
    Ok(match doc.get(parent, key)? {
        Some((Value::Object(ObjType::Map), map)) => Some(map),
        _ => None,
    })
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
    write_when(doc, &event, &new.when)?;
    if let Some(place) = &new.location {
        write_location(doc, &event, place)?;
    }
    let description = doc.put_object(&event, DESCRIPTION, ObjType::Text)?;
    doc.splice_text(&description, 0, 0, &new.description)?;
    Ok(())
}

fn write_when(doc: &mut AutoCommit, event: &ObjId, when: &When) -> Result<(), StoreError> {
    let map = doc.put_object(event, WHEN, ObjType::Map)?;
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
fn update_when(doc: &mut AutoCommit, event: &ObjId, when: &When) -> Result<(), StoreError> {
    let current = read_when(doc, event)?;
    let map = map_at(doc, event, WHEN)?;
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
        _ => write_when(doc, event, when)?,
    }
    Ok(())
}

fn write_location(doc: &mut AutoCommit, event: &ObjId, place: &Place) -> Result<(), StoreError> {
    let map = doc.put_object(event, LOCATION, ObjType::Map)?;
    doc.put(&map, LABEL, place.label.as_str())?;
    Ok(())
}

fn update_location(
    doc: &mut AutoCommit,
    event: &ObjId,
    place: Option<&Place>,
) -> Result<(), StoreError> {
    match (place, map_at(doc, event, LOCATION)?) {
        (Some(place), Some(map)) => put_changed(doc, &map, LABEL, &place.label),
        (Some(place), None) => write_location(doc, event, place),
        (None, _) => {
            if doc.get(event, LOCATION)?.is_some() {
                doc.delete(event, LOCATION)?;
            }
            Ok(())
        }
    }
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

fn read_string(doc: &AutoCommit, map: &ObjId, key: &str) -> Result<Option<String>, StoreError> {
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

/// The event's `when`, or `None` when this build cannot read it.
fn read_when(doc: &AutoCommit, event: &ObjId) -> Result<Option<When>, StoreError> {
    Ok(map_at(doc, event, WHEN)?.and_then(|map| parse_when(doc, &map)))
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

fn read_event(doc: &AutoCommit, events: &ObjId, id: EventId) -> Result<Event, StoreError> {
    let key = id.to_string();
    let invalid = |reason: &str| StoreError::InvalidEvent {
        key: key.clone(),
        reason: reason.to_owned(),
    };
    let event = map_at(doc, events, &key)?.ok_or(StoreError::NoSuchEvent { id })?;
    let type_id = read_string(doc, &event, TYPE_ID)?
        .and_then(|text| TypeId::parse(&text).ok())
        .ok_or_else(|| invalid("no type"))?;
    let title = read_string(doc, &event, TITLE)?.unwrap_or_default();
    let title = Title::parse(&title).map_err(|error| invalid(&error.to_string()))?;
    let when = read_when(doc, &event)?.ok_or_else(|| invalid("no readable time"))?;
    let location = match map_at(doc, &event, LOCATION)? {
        Some(map) => read_string(doc, &map, LABEL)?.and_then(|label| Place::parse(&label)),
        None => None,
    };
    let description = match doc.get(&event, DESCRIPTION)? {
        Some((Value::Object(ObjType::Text), text)) => doc.text(&text)?,
        _ => String::new(),
    };
    let deleted_at = read_string(doc, &event, DELETED_AT)?.and_then(|at| at.parse().ok());
    Ok(Event {
        id,
        type_id,
        title,
        when,
        location,
        description,
        deleted_at,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{Duration, Instant};

    use automerge::ActorId;
    use caldr_core::{EventInput, EventPatch, GridView, TypeName, WhenInput};
    use jiff::civil::{Date, DateTime, Weekday, date};

    use super::*;
    use crate::tests::{TestZones, open};

    const HOME: &str = "Europe/Amsterdam";

    fn home() -> TimeZone {
        TestZones.get(&TimeZoneName::new(HOME)).unwrap()
    }

    fn input(type_id: TypeId, title: &str, when: WhenInput) -> NewEvent {
        EventInput {
            type_id: Some(type_id),
            title: title.to_owned(),
            when,
            location: String::new(),
            description: String::new(),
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
            .occurrences(range, &home())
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
        new.location = Place::parse("Main street 1");
        new.description = "Bring the card".to_owned();
        let added = store.add_event(new).unwrap();

        let reopened = open(&path);
        let found = reopened
            .occurrences(week_of(date(2026, 11, 23)), &home())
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
                    description: Some("Ask about the bill".to_owned()),
                }),
            )
            .unwrap();
        assert_eq!(updated.type_id, home_type.id);
        assert_eq!(updated.location, Place::parse("Clinic"));

        let reopened = open(&path);
        assert_eq!(
            titles(&reopened, week_of(date(2026, 11, 23))),
            Vec::<String>::new()
        );
        let found = reopened
            .occurrences(week_of(date(2026, 11, 30)), &home())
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
                    description: Some("Bring the card, 10 min early".to_owned()),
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
        let found = reopened.occurrences(week, &home()).unwrap();
        let asked = asking.elapsed();
        println!(
            "10k events ({} KiB): open {opened:?} (of which index {indexed:?}), week query {asked:?} ({} events)",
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
        // Generous for a debug build on a busy machine (about 0.5 s and 3 ms here); a release build
        // opens in about 0.2 s and answers in about 1.5 ms.
        assert!(opened < Duration::from_secs(10), "open took {opened:?}");
        assert!(
            asked < Duration::from_millis(100),
            "week query took {asked:?}"
        );
    }
}
