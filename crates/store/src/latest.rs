//! The latest edit wins. Two devices that write one key while apart both keep their value: Automerge
//! holds them all and shows one picked by its own counters, which from the user's side is arbitrary.
//! Every read of a key here shows instead the value edited last, as [`latest_edit`] decides.
//!
//! An edit's time is its Automerge change's timestamp (milliseconds since 1970), set when the store
//! commits ([`Store::commit`]); changes written before that, or by an older build, have none. The
//! document's format does not change: an older build reads the same keys and shows Automerge's
//! pick. A map's time is the newest of its own and its fields' edits, so a `when` replaced on one
//! device and moved on another goes to the later of the two.
//!
//! Only a key that holds concurrent values costs more to read; Automerge's change metadata is read
//! once on open ([`EditTimes`]) and kept current as changes are made and merged.

use std::collections::HashMap;

use automerge::iter::MapRangeItem;
use automerge::{AutoCommit, ChangeHash, ObjId, ObjType, ReadDoc, Value, ValueRef};
use caldr_core::{counted_edit_time, latest_edit};
use jiff::Timestamp;

use crate::StoreError;

/// When each change of the document was made, for those that say.
#[derive(Default)]
pub(crate) struct EditTimes {
    by_change: HashMap<ChangeHash, Timestamp>,
}

impl EditTimes {
    /// The times of all of `doc`'s changes.
    pub(crate) fn of(doc: &mut AutoCommit) -> Self {
        let mut times = Self::default();
        times.add_since(doc, &[]);
        times
    }

    /// Adds the times of `doc`'s changes that `heads` do not include.
    pub(crate) fn add_since(&mut self, doc: &mut AutoCommit, heads: &[ChangeHash]) {
        for change in doc.get_changes_meta(heads) {
            self.insert(change.hash, change.timestamp);
        }
    }

    /// Records change `hash` as made at `millisecond`; 0 is a change with no time.
    pub(crate) fn insert(&mut self, hash: ChangeHash, millisecond: i64) {
        if millisecond != 0
            && let Ok(at) = Timestamp::from_millisecond(millisecond)
        {
            self.by_change.insert(hash, at);
        }
    }
}

/// How a key's value is read: its latest edit, judged by the reader's clock `now`.
#[derive(Clone, Copy)]
pub(crate) struct Latest<'a> {
    times: Option<&'a EditTimes>,
    now: Timestamp,
}

impl<'a> Latest<'a> {
    pub(crate) fn new(times: &'a EditTimes, now: Timestamp) -> Self {
        Self {
            times: Some(times),
            now,
        }
    }

    /// Automerge's own pick: for a document whose changes' times were not read (another device's,
    /// being adopted).
    pub(crate) fn untimed() -> Self {
        Self {
            times: None,
            now: Timestamp::UNIX_EPOCH,
        }
    }

    /// The value under `key` in `map` as it shows.
    pub(crate) fn get<'d>(
        self,
        doc: &'d AutoCommit,
        map: &ObjId,
        key: &str,
    ) -> Result<Option<(Value<'d>, ObjId)>, StoreError> {
        Ok(self.pick(doc, doc.get_all(map, key)?))
    }

    /// The map under `key` in `parent` as it shows; `None` when it is missing or no map.
    pub(crate) fn map(
        self,
        doc: &AutoCommit,
        parent: &ObjId,
        key: &str,
    ) -> Result<Option<ObjId>, StoreError> {
        Ok(match self.get(doc, parent, key)? {
            Some((Value::Object(ObjType::Map), map)) => Some(map),
            _ => None,
        })
    }

    /// The fields of `map` in one pass, each as it shows.
    pub(crate) fn fields<'d>(
        self,
        doc: &'d AutoCommit,
        map: &'d ObjId,
    ) -> impl Iterator<Item = Field<'d>> + use<'d, 'a> {
        doc.map_range(map, ..).map(move |item| {
            let shown = if item.conflict {
                self.get(doc, map, &item.key)
                    .ok()
                    .flatten()
                    .map(|(value, id)| (owned_ref(value), id))
            } else {
                None
            };
            Field { item, shown }
        })
    }

    fn pick<'d>(
        self,
        doc: &'d AutoCommit,
        mut values: Vec<(Value<'d>, ObjId)>,
    ) -> Option<(Value<'d>, ObjId)> {
        if values.len() < 2 || self.times.is_none() {
            return values.pop();
        }
        let times: Vec<Option<Timestamp>> = values
            .iter()
            .map(|(value, id)| self.value_time(doc, value, id))
            .collect();
        let shown = latest_edit(&times, self.now)?;
        Some(values.swap_remove(shown))
    }

    /// When the value `id` was edited: a map, the newest of its own creation and its fields' edits,
    /// each bounded first, so one field dated far ahead does not leave the whole map undated.
    fn value_time(self, doc: &AutoCommit, value: &Value<'_>, id: &ObjId) -> Option<Timestamp> {
        let own = self.edit_time(doc, id);
        match value {
            Value::Object(ObjType::Map) => doc
                .map_range(id, ..)
                .map(|field| self.edit_time(doc, &field.id()))
                .fold(own, Option::max),
            _ => own,
        }
    }

    /// The time op `id` counts with. One in no change yet, written by the operation under way, is
    /// made now: its change is dated when it commits.
    fn edit_time(self, doc: &AutoCommit, id: &ObjId) -> Option<Timestamp> {
        let times = self.times?;
        let at = match doc.hash_for_opid(id) {
            Some(hash) => *times.by_change.get(&hash)?,
            None => self.now,
        };
        counted_edit_time(at, self.now)
    }
}

/// One field of a map as it shows: Automerge's value, or of concurrent values the latest edit.
pub(crate) struct Field<'a> {
    item: MapRangeItem<'a>,
    shown: Option<(ValueRef<'static>, ObjId)>,
}

impl<'a> Field<'a> {
    pub(crate) fn key(&self) -> &str {
        &self.item.key
    }

    /// Whether the key holds concurrent values.
    pub(crate) fn conflicted(&self) -> bool {
        self.item.conflict
    }

    pub(crate) fn value(&self) -> &ValueRef<'a> {
        match &self.shown {
            Some((value, _)) => value,
            None => &self.item.value,
        }
    }

    /// The field's object, when its value is one.
    pub(crate) fn id(&self) -> ObjId {
        match &self.shown {
            Some((_, id)) => id.clone(),
            None => self.item.id(),
        }
    }
}

fn owned_ref(value: Value<'_>) -> ValueRef<'static> {
    match value {
        Value::Object(kind) => ValueRef::Object(kind),
        Value::Scalar(scalar) => ValueRef::Scalar(scalar.into_owned().into()),
    }
}

#[cfg(test)]
pub(crate) mod tests;
