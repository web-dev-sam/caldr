//! Deleting a type deletes its events with it, the way deleting one event does: the type and each of
//! its events get the same `deleted_at`, so undoing brings back exactly those (an event deleted on its
//! own before stays deleted), and all of them are purged after [`PURGE_AFTER`].

use std::collections::HashSet;

use automerge::transaction::Transactable;
use automerge::{ObjId, ObjType, ROOT, ReadDoc, Value, ValueRef};
use caldr_core::{EventId, TypeId};
use jiff::Timestamp;

use crate::events::{DELETED_AT, PURGE_AFTER, TYPE_ID, events_map, map_at, read_string};
use crate::{Store, StoreError, TYPES};

impl Store {
    /// How many events type `id` holds, deleted ones not counted: what deleting it takes along.
    pub fn type_event_count(&self, id: TypeId) -> Result<u32, StoreError> {
        self.require_type(id)?;
        Ok(u32::try_from(self.events_of(id, None)?.len()).unwrap_or(u32::MAX))
    }

    /// Whether [`Store::delete_type`] would delete type `id`: refused when there is no such type,
    /// or it is the last one, since every event needs one.
    pub fn may_delete_type(&self, id: TypeId) -> Result<(), StoreError> {
        self.require_type(id)?;
        if self.list_types()?.iter().all(|other| other.id == id) {
            return Err(StoreError::LastType);
        }
        Ok(())
    }

    /// Marks type `id` and every event in it deleted at `at` and saves; [`Store::restore_type`]
    /// undoes it. Refused as [`Store::may_delete_type`] says.
    pub fn delete_type(&mut self, id: TypeId, at: Timestamp) -> Result<(), StoreError> {
        self.may_delete_type(id)?;
        let (_, kind) = self.type_map(id, &id.to_string())?;
        let stamp = at.to_string();
        let events = self.events_of(id, None)?;
        self.doc.put(&kind, DELETED_AT, stamp.as_str())?;
        for (event_id, event) in events {
            self.doc.put(&event, DELETED_AT, stamp.as_str())?;
            self.index.remove(&event_id);
        }
        self.save()
    }

    /// Undoes [`Store::delete_type`] and saves: the type and the events deleted with it come back.
    /// A type that is not deleted is left as it is.
    pub fn restore_type(&mut self, id: TypeId) -> Result<(), StoreError> {
        self.undelete_type(id)?;
        self.save_if_changed()
    }

    /// [`Store::restore_type`] without saving; answers how many events came back with the type.
    pub(crate) fn undelete_type(&mut self, id: TypeId) -> Result<u32, StoreError> {
        let kind = self
            .types_map()?
            .and_then(|types| map_at(&self.doc, &types, &id.to_string()).transpose())
            .transpose()?
            .ok_or(StoreError::NoSuchType { id })?;
        let Some(stamp) = read_string(&self.doc, self.latest(), &kind, DELETED_AT)? else {
            return Ok(0);
        };
        let events = self.events_of(id, Some(&stamp))?;
        self.doc.delete(&kind, DELETED_AT)?;
        if let Some(map) = events_map(&self.doc)? {
            for (event_id, event) in &events {
                self.doc.delete(event, DELETED_AT)?;
                self.reindex(&map, *event_id)?;
            }
        }
        Ok(u32::try_from(events.len()).unwrap_or(u32::MAX))
    }

    /// Removes for good every type deleted more than [`PURGE_AFTER`] before `now`, without saving.
    /// Its events were deleted at the same time, so they go by the events' own purge.
    pub(crate) fn purge_deleted_types(&mut self, now: Timestamp) -> Result<(), StoreError> {
        let Some(types) = self.types_map()? else {
            return Ok(());
        };
        let Ok(cutoff) = now.checked_sub(PURGE_AFTER) else {
            return Ok(());
        };
        let mut purged = Vec::new();
        let latest = self.latest();
        for item in self.doc.map_range(&types, ..) {
            if matches!(item.value, ValueRef::Object(ObjType::Map))
                && read_string(&self.doc, latest, &item.id(), DELETED_AT)?
                    .and_then(|at| at.parse::<Timestamp>().ok())
                    .is_some_and(|at| at < cutoff)
            {
                purged.push(item.key.into_owned());
            }
        }
        for key in &purged {
            self.doc.delete(&types, key.as_str())?;
        }
        Ok(())
    }

    /// The `types` map, if the document has one.
    pub(crate) fn types_map(&self) -> Result<Option<ObjId>, StoreError> {
        match self.doc.get(ROOT, TYPES)? {
            Some((Value::Object(ObjType::Map), types)) => Ok(Some(types)),
            Some(_) => Err(StoreError::NotAMap { key: TYPES }),
            None => Ok(None),
        }
    }

    /// The ids of the deleted types, as their keys: an import takes their events for gone, so a
    /// calendar whose type was deleted comes in afresh.
    pub(crate) fn deleted_type_keys(&self) -> Result<HashSet<String>, StoreError> {
        let Some(types) = self.types_map()? else {
            return Ok(HashSet::new());
        };
        let mut keys = HashSet::new();
        for item in self.doc.map_range(&types, ..) {
            if matches!(item.value, ValueRef::Object(ObjType::Map))
                && self.doc.get(item.id(), DELETED_AT)?.is_some()
            {
                keys.insert(item.key.into_owned());
            }
        }
        Ok(keys)
    }

    /// Type `id`'s events with their maps: those not deleted (`deleted` is `None`), or those deleted
    /// at exactly `deleted`. Reads only each event's type and `deleted_at`.
    fn events_of(
        &self,
        id: TypeId,
        deleted: Option<&str>,
    ) -> Result<Vec<(EventId, ObjId)>, StoreError> {
        let Some(events) = events_map(&self.doc)? else {
            return Ok(Vec::new());
        };
        let type_key = id.to_string();
        let latest = self.latest();
        let mut found = Vec::new();
        for item in self.doc.map_range(&events, ..) {
            if !matches!(item.value, ValueRef::Object(ObjType::Map)) {
                continue;
            }
            let event = item.id();
            if read_string(&self.doc, latest, &event, TYPE_ID)?.as_deref()
                == Some(type_key.as_str())
                && read_string(&self.doc, latest, &event, DELETED_AT)?.as_deref() == deleted
                && let Ok(event_id) = EventId::parse(&item.key)
            {
                found.push((event_id, event));
            }
        }
        Ok(found)
    }
}
