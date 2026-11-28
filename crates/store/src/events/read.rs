//! Reading an event's fields from the document, each map in one pass (`map_range`). A field this
//! build cannot read is left out, or makes the event unreadable when the event cannot do without it.
//! Every field reads as its latest edit ([`Latest`]).

use std::collections::BTreeMap;

use automerge::{
    AutoCommit, ObjId, ObjType, ReadDoc, ScalarValue, ScalarValueRef, Value, ValueRef,
};
use caldr_core::{
    Days, End, Event, EventId, LatLon, Minutes, OccurrenceKey, Override, Place, ReminderSetting,
    ReminderSettingInput, Repeat, TimeZoneName, Title, TypeId, When, settle_series,
};
use jiff::Timestamp;

use super::{
    ALL_DAY, CANCELLED, COMPLETABLE, COMPLETED, DAYS, DELETED_AT, DESCRIPTION, DURATION, END, KIND,
    LABEL, LAT, LOCATION, LON, OVERRIDE, REMINDER, REPEAT, START, TIMED, TITLE, TYPE_ID, WHEN,
    ZONE, map_at, read_key,
};
use crate::StoreError;
use crate::latest::{Field, Latest};

/// When `event` was deleted; `None` for one that is not, or whose time this build cannot read.
pub(super) fn deleted_at(doc: &AutoCommit, latest: Latest<'_>, event: &ObjId) -> Option<Timestamp> {
    match latest.get(doc, event, DELETED_AT).ok()?? {
        (Value::Scalar(scalar), _) => match scalar.as_ref() {
            ScalarValue::Str(at) => at.parse().ok(),
            _ => None,
        },
        _ => None,
    }
}

/// Reads one of an event's fields into its overrides or check-offs, when it is an override field or
/// a check-off; with `full` false only what the index needs (see [`Override::timing_part`]). A
/// field this build cannot read is left out.
pub(super) fn read_series_field(
    doc: &AutoCommit,
    latest: Latest<'_>,
    item: &Field<'_>,
    full: bool,
    overrides: &mut BTreeMap<OccurrenceKey, Override>,
    completions: &mut BTreeMap<OccurrenceKey, Timestamp>,
) {
    if let Some(key) = item.key().strip_prefix(COMPLETED) {
        if let (Some(key), ValueRef::Scalar(ScalarValueRef::Str(at))) =
            (read_key(key), item.value())
            && let Ok(at) = at.parse()
        {
            completions.insert(key, at);
        }
        return;
    }
    let Some((key, field)) = item
        .key()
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
    match (field, item.value()) {
        (CANCELLED, ValueRef::Scalar(ScalarValueRef::Boolean(cancelled))) => {
            changed.cancelled = *cancelled;
        }
        (WHEN, ValueRef::Object(ObjType::Map)) => {
            changed.when = parse_when(doc, latest, &item.id());
        }
        (TITLE, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
            changed.title = Title::parse(text).ok();
        }
        (TYPE_ID, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
            changed.type_id = TypeId::parse(text).ok();
        }
        (LOCATION, ValueRef::Object(ObjType::Map)) => {
            changed.location = Some(read_place(doc, latest, &item.id()));
        }
        (DESCRIPTION, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
            changed.description = Some(text.to_string());
        }
        _ => {}
    }
}

/// The event's place, read in one pass over its `location`; `None` when it has none or no label.
pub(super) fn read_location(
    doc: &AutoCommit,
    latest: Latest<'_>,
    event: &ObjId,
) -> Result<Option<Place>, StoreError> {
    Ok(latest
        .map(doc, event, LOCATION)?
        .and_then(|map| read_place(doc, latest, &map)))
}

/// A `location` map read in one pass; `None` when it has no label.
pub(super) fn read_place(doc: &AutoCommit, latest: Latest<'_>, map: &ObjId) -> Option<Place> {
    let (mut label, mut lat, mut lon) = (None, None, None);
    for field in latest.fields(doc, map) {
        let ValueRef::Scalar(value) = field.value() else {
            continue;
        };
        match (field.key(), value) {
            (LABEL, ScalarValueRef::Str(text)) => label = Some(text.clone()),
            (LAT, ScalarValueRef::F64(number)) => lat = Some(*number),
            (LON, ScalarValueRef::F64(number)) => lon = Some(*number),
            _ => {}
        }
    }
    let lat_lon = lat.zip(lon).and_then(|(lat, lon)| LatLon::new(lat, lon));
    label.and_then(|label| Place::parse(&label, lat_lon))
}

pub(super) fn read_flag(
    doc: &AutoCommit,
    latest: Latest<'_>,
    map: &ObjId,
    key: &str,
) -> Result<Option<bool>, StoreError> {
    Ok(match latest.get(doc, map, key)? {
        Some((Value::Scalar(scalar), _)) => match *scalar.as_ref() {
            ScalarValue::Boolean(flag) => Some(flag),
            _ => None,
        },
        _ => None,
    })
}

pub(crate) fn read_string(
    doc: &AutoCommit,
    latest: Latest<'_>,
    map: &ObjId,
    key: &str,
) -> Result<Option<String>, StoreError> {
    Ok(match latest.get(doc, map, key)? {
        Some((Value::Scalar(scalar), _)) => match scalar.as_ref() {
            ScalarValue::Str(text) => Some(text.to_string()),
            _ => None,
        },
        _ => None,
    })
}

/// A whole number under `key`, or `None` for none or one this build cannot read (a shape a newer
/// build wrote, or the null a cleared value holds).
pub(crate) fn read_number(
    doc: &AutoCommit,
    latest: Latest<'_>,
    map: &ObjId,
    key: &str,
) -> Result<Option<u32>, StoreError> {
    Ok(match latest.get(doc, map, key)? {
        Some((Value::Scalar(scalar), _)) => match *scalar.as_ref() {
            ScalarValue::Uint(number) => u32::try_from(number).ok(),
            ScalarValue::Int(number) => u32::try_from(number).ok(),
            _ => None,
        },
        _ => None,
    })
}

/// A `when` map read in one pass, or `None` when this build cannot read it.
pub(super) fn parse_when(doc: &AutoCommit, latest: Latest<'_>, map: &ObjId) -> Option<When> {
    let (mut kind, mut start, mut zone, mut duration, mut days) = (None, None, None, None, None);
    for field in latest.fields(doc, map) {
        let ValueRef::Scalar(value) = field.value() else {
            continue;
        };
        match (field.key(), value) {
            (KIND, ScalarValueRef::Str(text)) => kind = Some(text.clone()),
            (START, ScalarValueRef::Str(text)) => start = Some(text.clone()),
            (ZONE, ScalarValueRef::Str(text)) => zone = Some(text.clone()),
            (DURATION, number) => duration = whole_number(number),
            (DAYS, number) => days = whole_number(number),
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

pub(crate) fn whole_number(value: &ScalarValueRef<'_>) -> Option<u32> {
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
    latest: Latest<'_>,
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
    for field in latest.fields(doc, &event) {
        match (field.key(), field.value()) {
            (TYPE_ID, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
                type_id = TypeId::parse(text).ok();
            }
            (TITLE, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
                title = Some(Title::parse(text));
            }
            (WHEN, ValueRef::Object(ObjType::Map)) => when = parse_when(doc, latest, &field.id()),
            (REPEAT, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
                repeat = serde_json::from_str(text);
            }
            (END, ValueRef::Scalar(ScalarValueRef::Str(text))) => end = serde_json::from_str(text),
            (COMPLETABLE, ValueRef::Scalar(ScalarValueRef::Boolean(value))) => {
                completable = *value;
            }
            (LOCATION, ValueRef::Object(ObjType::Map)) => {
                location = read_place(doc, latest, &field.id());
            }
            (DESCRIPTION, ValueRef::Object(ObjType::Text)) => description = doc.text(field.id())?,
            (DELETED_AT, ValueRef::Scalar(ScalarValueRef::Str(at))) => deleted_at = at.parse().ok(),
            (REMINDER, ValueRef::Scalar(ScalarValueRef::Str(text))) => {
                reminder = read_reminder(text);
            }
            _ => read_series_field(doc, latest, &field, true, &mut overrides, &mut completions),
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
