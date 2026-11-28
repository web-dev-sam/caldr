//! Events: a flat `events` map of id → event at the document's root, so changing an event's type
//! rewrites one field. Every field is a scalar or a map (the latest edit wins per field, see
//! [`crate::latest`]) except `description`, an Automerge text that merges character by character.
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

mod index;
mod queries;
mod read;
mod write;

use automerge::transaction::Transactable;
use automerge::{AutoCommit, ObjId, ObjType, ROOT, ReadDoc, Value, ValueRef};
use caldr_core::{
    Event, EventChange, EventId, NewEvent, OccurrenceKey, Scope, SeriesEdit, delete_scope,
    edit_scope, edit_series,
};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use uuid::Uuid;

pub(crate) use index::{Indexed, build_index};
use read::deleted_at;
pub(crate) use read::{read_event, read_number, read_string, whole_number};
pub(crate) use write::{put_changed, put_number_changed, write_new_event, write_override};
use write::{remove_override, write_change};

use crate::latest::Latest;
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
pub(crate) const OVERRIDE: &str = "override/";
pub(crate) const COMPLETED: &str = "completed/";
const CANCELLED: &str = "cancelled";
const LOCATION: &str = "location";
const LABEL: &str = "label";
const LAT: &str = "lat";
const LON: &str = "lon";
const DESCRIPTION: &str = "description";
pub(crate) const DELETED_AT: &str = "deleted_at";
/// The event's own reminder setting as JSON text, like `repeat`; absent follows the type's default.
const REMINDER: &str = "reminder";
const KIND: &str = "kind";
const START: &str = "start";
const ZONE: &str = "zone";
const DURATION: &str = "duration";
const DAYS: &str = "days";
const TIMED: &str = "timed";
const ALL_DAY: &str = "allDay";

/// How long a deleted event (or type) stays in the document, so its delete can be undone and synced.
pub(crate) const PURGE_AFTER: SignedDuration = SignedDuration::from_hours(30 * 24);

impl Store {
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
        let event = read_event(&self.doc, self.latest(), &events, id)?;
        self.apply(id, edit_series(&event, change)?)?;
        let updated = read_event(&self.doc, self.latest(), &events, id)?;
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
        let event = read_event(&self.doc, self.latest(), &events, id)?;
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
        let event = read_event(&self.doc, self.latest(), &events, id)?;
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
            deleted_at: edit_deleted_at,
        } = edit;
        if let Some(type_id) = change.type_id {
            self.require_type(type_id)?;
        }
        if let Some((_, new)) = &split_off {
            self.require_type(new.type_id)?;
        }
        let (events, event) = self.event_map(id)?;
        let latest = Latest::new(&self.times, (self.clock)());
        let doc = &mut self.doc;
        write_change(doc, latest, &event, change)?;
        for key in removed_overrides {
            remove_override(doc, &event, key)?;
        }
        for (key, changed) in &overrides {
            write_override(doc, latest, &event, *key, changed)?;
        }
        for key in removed_completions {
            delete_key(doc, &event, &completion_field(key))?;
        }
        for (key, at) in completions {
            doc.put(&event, completion_field(key), at.to_string())?;
        }
        // A series deleted on another device while it was open here splits into a part that is
        // deleted too: "this and following" must not bring its occurrences back.
        if let Some((new_id, new)) = &split_off {
            write_new_event(doc, &events, *new_id, new)?;
            if let Some(at) = deleted_at(doc, latest, &event) {
                let split = map_at(doc, &events, &new_id.to_string())?
                    .ok_or(StoreError::NoSuchEvent { id: *new_id })?;
                doc.put(&split, DELETED_AT, at.to_string())?;
            }
        }
        if let Some(at) = &edit_deleted_at {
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
        let (doc, latest) = (&self.doc, self.latest());
        let purged: Vec<String> = doc
            .map_range(&events, ..)
            .filter(|item| {
                matches!(item.value, ValueRef::Object(ObjType::Map))
                    && deleted_at(doc, latest, &item.id()).is_some_and(|at| at < cutoff)
            })
            .map(|item| item.key.into_owned())
            .collect();
        for key in &purged {
            self.doc.delete(&events, key.as_str())?;
        }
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

#[cfg(test)]
mod tests;
