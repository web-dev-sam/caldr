//! The index: every event's timing, read once when the store opens and kept current on each change,
//! so a range's occurrences are found without reading the document.

use std::collections::{BTreeMap, HashMap};

use automerge::{AutoCommit, ObjId, ObjType, ReadDoc, ScalarValueRef, ValueRef};
use caldr_core::{End, EventId, Repeat, Schedule, Timing, Zones, settle_series};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::read::{parse_when, read_series_field};
use super::{COMPLETABLE, DELETED_AT, END, REPEAT, WHEN, events_map, map_at};
use crate::{Store, StoreError};

/// What the index keeps of an event: its timing fields (`when`, `repeat`, `end`, whether it is
/// completable, the overrides' cancelled flags and moves, the completions), resolved once.
pub(crate) struct Indexed {
    pub(super) schedule: Schedule,
}

impl Indexed {
    /// When the event starts; an all-day event at midnight UTC, close enough to order by.
    pub(super) fn start(&self) -> Timestamp {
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
    pub(crate) fn reindex(&mut self, events: &ObjId, id: EventId) -> Result<(), StoreError> {
        let entry = map_at(&self.doc, events, &id.to_string())?
            .and_then(|event| index_entry(&self.doc, &event, self.zones.as_ref()));
        match entry {
            Some(indexed) => self.index.insert(id, indexed),
            None => self.index.remove(&id),
        };
        Ok(())
    }
}
