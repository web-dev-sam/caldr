//! The index: every event's timing, read once when the store opens and kept current on each change,
//! so a range's occurrences are found without reading the document.

use std::collections::{BTreeMap, HashMap};

use automerge::{AutoCommit, ObjId, ObjType, ReadDoc, ScalarValueRef, ValueRef};
use caldr_core::{End, EventId, Repeat, Schedule, Timing, Zones, settle_series};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::read::{parse_when, read_series_field};
use super::{COMPLETABLE, DELETED_AT, END, REPEAT, WHEN, events_map, map_at};
use crate::latest::Latest;
use crate::{Store, StoreError};

/// What the index keeps of an event: its timing fields (`when`, `repeat`, `end`, whether it is
/// completable, the overrides' cancelled flags and moves, the completions), resolved once.
pub(crate) struct Indexed {
    pub(super) schedule: Schedule,
    /// A key of the event holds concurrent values. A merge's patches follow Automerge's pick, so
    /// one that changes a value it does not pick (inside a time it does not show, say) names no
    /// change: such events are indexed again after every merge.
    pub(crate) conflicted: bool,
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
    latest: Latest<'_>,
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
            Some((id, index_entry(doc, latest, &item.id(), zones)?))
        })
        .collect();
    Ok(index)
}

fn index_entry(
    doc: &AutoCommit,
    latest: Latest<'_>,
    event: &ObjId,
    zones: &dyn Zones,
) -> Option<Indexed> {
    let (mut when, mut repeat, mut end, mut completable) = (None, None, None, false);
    let (mut overrides, mut completions) = (BTreeMap::new(), BTreeMap::new());
    let mut conflicted = false;
    for field in latest.fields(doc, event) {
        conflicted |= field.conflicted();
        match (field.key(), field.value()) {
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
            _ => read_series_field(doc, latest, &field, false, &mut overrides, &mut completions),
        }
    }
    let repeat = repeat.unwrap_or_default();
    let (end, completable) = settle_series(&repeat, end.unwrap_or_default(), completable);
    repeat.check(end).ok()?;
    let schedule = Schedule::new(
        parse_when(doc, latest, &when?)?,
        repeat,
        end,
        completable,
        overrides,
        completions,
        zones,
    )?;
    Some(Indexed {
        schedule,
        conflicted,
    })
}

impl Store {
    pub(crate) fn reindex(&mut self, events: &ObjId, id: EventId) -> Result<(), StoreError> {
        let entry = map_at(&self.doc, events, &id.to_string())?
            .and_then(|event| index_entry(&self.doc, self.latest(), &event, self.zones.as_ref()));
        match entry {
            Some(indexed) => self.index.insert(id, indexed),
            None => self.index.remove(&id),
        };
        Ok(())
    }
}
