//! Writing events into the document: a new event whole, a change only where it differs from what is
//! shown, so a concurrent edit of another field on another device merges instead of being
//! overwritten. What is shown is each field's latest edit, so a value that lost a conflict can be
//! put back.

use automerge::transaction::Transactable;
use automerge::{AutoCommit, ObjId, ObjType, ReadDoc};
use caldr_core::{
    End, EventChange, EventId, NewEvent, OccurrenceKey, Override, Place, ReminderSetting, Repeat,
    When,
};

use super::read::{parse_when, read_flag, read_number, read_place, read_string};
use super::{
    ALL_DAY, CANCELLED, COMPLETABLE, DAYS, DESCRIPTION, DURATION, END, KIND, LABEL, LAT, LOCATION,
    LON, REMINDER, REPEAT, START, TIMED, TITLE, TYPE_ID, WHEN, ZONE, completion_field,
    override_field,
};
use crate::StoreError;
use crate::latest::Latest;
use description::update_description;

pub(super) mod description;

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
        write_override(doc, Latest::untimed(), &event, *key, changed)?;
    }
    for (key, at) in &new.completions {
        doc.put(&event, completion_field(*key), at.to_string())?;
    }
    Ok(())
}

/// Writes the event's own fields that `change` names, each only where it differs.
pub(crate) fn write_change(
    doc: &mut AutoCommit,
    latest: Latest<'_>,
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
        put_changed(doc, latest, event, TYPE_ID, &type_id.to_string())?;
    }
    if let Some(title) = title {
        put_changed(doc, latest, event, TITLE, title.as_str())?;
    }
    if let Some(when) = when {
        update_when(doc, latest, event, WHEN, &when)?;
    }
    if let Some(repeat) = repeat {
        put_changed(doc, latest, event, REPEAT, &serde_json::to_string(&repeat)?)?;
    }
    if let Some(end) = end {
        put_changed(doc, latest, event, END, &serde_json::to_string(&end)?)?;
    }
    if let Some(completable) = completable {
        put_flag_changed(doc, latest, event, COMPLETABLE, completable)?;
    }
    if let Some(location) = location {
        update_location(doc, latest, event, LOCATION, location.as_ref())?;
    }
    if let Some(description) = description {
        update_description(doc, event, &description)?;
    }
    if let Some(reminder) = reminder {
        put_changed(
            doc,
            latest,
            event,
            REMINDER,
            &serde_json::to_string(&reminder)?,
        )?;
    }
    Ok(())
}

/// Writes the fields `changed` sets into the override at `key` on `event`, each only where it
/// differs, and `cancelled` only when set: the other fields stay as they are.
pub(crate) fn write_override(
    doc: &mut AutoCommit,
    latest: Latest<'_>,
    event: &ObjId,
    key: OccurrenceKey,
    changed: &Override,
) -> Result<(), StoreError> {
    let field = |name| override_field(key, name);
    if changed.cancelled {
        put_flag_changed(doc, latest, event, &field(CANCELLED), true)?;
    }
    if let Some(title) = &changed.title {
        put_changed(doc, latest, event, &field(TITLE), title.as_str())?;
    }
    if let Some(type_id) = changed.type_id {
        put_changed(doc, latest, event, &field(TYPE_ID), &type_id.to_string())?;
    }
    if let Some(when) = &changed.when {
        update_when(doc, latest, event, &field(WHEN), when)?;
    }
    match &changed.location {
        Some(Some(place)) => update_location(doc, latest, event, &field(LOCATION), Some(place))?,
        // No place on this occurrence: a location with a blank label, as no location at all means
        // the series' place.
        Some(None) => {
            let location = field(LOCATION);
            let removed = latest
                .map(doc, event, &location)?
                .map(|map| read_string(doc, latest, &map, LABEL))
                .transpose()?
                .flatten()
                .is_some_and(|label| label.is_empty());
            if !removed {
                write_no_place(doc, event, &location)?;
            }
        }
        None => {}
    }
    if let Some(description) = &changed.description {
        put_changed(doc, latest, event, &field(DESCRIPTION), description)?;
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
    latest: Latest<'_>,
    parent: &ObjId,
    key: &str,
    when: &When,
) -> Result<(), StoreError> {
    let map = latest.map(doc, parent, key)?;
    let current = map.as_ref().and_then(|map| parse_when(doc, latest, map));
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
            put_changed(doc, latest, &map, START, &start.to_string())?;
            put_changed(doc, latest, &map, ZONE, zone.as_str())?;
            put_number_changed(doc, latest, &map, DURATION, duration.get())?;
        }
        (When::AllDay { start, days }, Some(When::AllDay { .. }), Some(map)) => {
            put_changed(doc, latest, &map, START, &start.to_string())?;
            put_number_changed(doc, latest, &map, DAYS, days.get())?;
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

/// A location with a blank label under `key` in `parent`: no place, which every build reads so.
fn write_no_place(doc: &mut AutoCommit, parent: &ObjId, key: &str) -> Result<(), StoreError> {
    let map = doc.put_object(parent, key, ObjType::Map)?;
    doc.put(&map, LABEL, "")?;
    Ok(())
}

/// A different place replaces the whole location map: its label and coordinates belong together, so
/// a concurrent edit on another device wins or loses as one place instead of mixing two. Removing
/// the place writes a blank one rather than deleting the key: a delete would lose to a place set on
/// another device at any time, a value loses only to a later edit.
fn update_location(
    doc: &mut AutoCommit,
    latest: Latest<'_>,
    parent: &ObjId,
    key: &str,
    place: Option<&Place>,
) -> Result<(), StoreError> {
    let current = latest
        .map(doc, parent, key)?
        .and_then(|map| read_place(doc, latest, &map));
    match place {
        Some(place) if current.as_ref() != Some(place) => write_location(doc, parent, key, place),
        None if current.is_some() => write_no_place(doc, parent, key),
        Some(_) | None => Ok(()),
    }
}

pub(crate) fn put_changed(
    doc: &mut AutoCommit,
    latest: Latest<'_>,
    map: &ObjId,
    key: &str,
    value: &str,
) -> Result<(), StoreError> {
    if read_string(doc, latest, map, key)?.as_deref() != Some(value) {
        doc.put(map, key, value)?;
    }
    Ok(())
}

pub(crate) fn put_number_changed(
    doc: &mut AutoCommit,
    latest: Latest<'_>,
    map: &ObjId,
    key: &str,
    value: u32,
) -> Result<(), StoreError> {
    if read_number(doc, latest, map, key)? != Some(value) {
        doc.put(map, key, u64::from(value))?;
    }
    Ok(())
}

fn put_flag_changed(
    doc: &mut AutoCommit,
    latest: Latest<'_>,
    map: &ObjId,
    key: &str,
    value: bool,
) -> Result<(), StoreError> {
    if read_flag(doc, latest, map, key)? != Some(value) {
        doc.put(map, key, value)?;
    }
    Ok(())
}
