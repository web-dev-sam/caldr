//! Writing events into the document: a new event whole, a change only where it differs from what is
//! stored, so a concurrent edit of another field on another device merges instead of being overwritten.

use automerge::transaction::Transactable;
use automerge::{AutoCommit, ObjId, ObjType, ReadDoc, Value};
use caldr_core::{
    End, EventChange, EventId, NewEvent, OccurrenceKey, Override, Place, ReminderSetting, Repeat,
    When,
};

use super::read::{parse_when, read_flag, read_number, read_place, read_string};
use super::{
    ALL_DAY, CANCELLED, COMPLETABLE, DAYS, DESCRIPTION, DURATION, END, KIND, LABEL, LAT, LOCATION,
    LON, REMINDER, REPEAT, START, TIMED, TITLE, TYPE_ID, WHEN, ZONE, completion_field, delete_key,
    map_at, override_field,
};
use crate::StoreError;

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
pub(super) fn remove_override(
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
