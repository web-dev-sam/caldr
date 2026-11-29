//! What backups need of the document: the backup key's public half, the backup device, the key the
//! person said they saved, a backup device's note that it has no folder, and the two ways back
//! from a backup. Encrypting and the backup files are `caldr-backup`'s.
//!
//! Each is a string at the document's root, a key of its own, so they sync like any field (the
//! latest edit wins) and a build that does not know them leaves them alone.
//!
//! Automerge never forgets: merging an old copy into the document changes nothing. Bringing back
//! what a backup has is therefore done with new changes (un-deleting, re-adding), which sync to every
//! device like any edit.

use std::mem;

use automerge::transaction::Transactable;
use automerge::{AutoCommit, ObjId, ROOT, ReadDoc, Value, ValueRef};
use caldr_core::TypeId;

use crate::chunks::{MAX_INFLATED, check_chunks};
use crate::events::{DELETED_AT, EVENTS, events_map, map_at, put_changed, read_string};
use crate::latest::{EditTimes, Latest};
use crate::sync::copy_entry;
use crate::{Store, StoreError, TYPES};

/// The root key holding the backup key's public half (an `age1…` recipient).
const BACKUP_KEY: &str = "backup_key";
/// The root key naming the device that makes the backups (its sync public key in hex).
const BACKUP_DEVICE: &str = "backup_device";
/// The root key holding the public half of the backup key the person said they saved: while it
/// differs from [`BACKUP_KEY`], caldr reminds them to save the key. Synced: saving it once is enough
/// for every device.
const BACKUP_KEY_SAVED: &str = "backup_key_saved";
/// The root key naming a backup device that has no folder to write to (a phone before it picks
/// one), written by that device itself: the other devices can then say no backups are made.
const BACKUP_DEVICE_WITHOUT_FOLDER: &str = "backup_device_without_folder";

/// What [`Store::bring_back`] brought back: types and events un-deleted or added again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BroughtBack {
    pub types: u32,
    pub events: u32,
}

/// What a backup holds, deleted types and events not counted: for the person to recognise it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackupSummary {
    pub types: u32,
    pub events: u32,
}

impl Store {
    /// The backup key's public half, once one was made on any device.
    pub fn backup_key(&self) -> Result<Option<String>, StoreError> {
        read_string(&self.doc, self.latest(), &ROOT, BACKUP_KEY)
    }

    /// Stores the backup key's public half, replacing the one before, and saves.
    pub fn set_backup_key(&mut self, key: &str) -> Result<(), StoreError> {
        self.put_root(BACKUP_KEY, key)
    }

    /// The device that makes the backups, as its sync public key in hex; `None` until one is chosen.
    pub fn backup_device(&self) -> Result<Option<String>, StoreError> {
        read_string(&self.doc, self.latest(), &ROOT, BACKUP_DEVICE)
    }

    /// Makes the device `device` (its sync public key in hex) the one that makes the backups, and
    /// saves.
    pub fn set_backup_device(&mut self, device: &str) -> Result<(), StoreError> {
        self.put_root(BACKUP_DEVICE, device)
    }

    /// Whether the person said they saved the current backup key; a new key is unsaved until then.
    pub fn backup_key_saved(&self) -> Result<bool, StoreError> {
        let Some(key) = self.backup_key()? else {
            return Ok(false);
        };
        let saved = read_string(&self.doc, self.latest(), &ROOT, BACKUP_KEY_SAVED)?;
        Ok(saved.as_deref() == Some(key.as_str()))
    }

    /// Notes that the person saved the backup key `key` (its public half), and saves; nothing when
    /// the calendar's key is another by now: a key made meanwhile was not the one they saw.
    pub fn mark_backup_key_saved(&mut self, key: &str) -> Result<(), StoreError> {
        if self.backup_key()?.as_deref() == Some(key) {
            self.put_root(BACKUP_KEY_SAVED, key)
        } else {
            Ok(())
        }
    }

    /// The backup device (its sync public key in hex) that last said it has no folder to write to;
    /// the empty string once it has one.
    pub fn backup_device_without_folder(&self) -> Result<Option<String>, StoreError> {
        read_string(
            &self.doc,
            self.latest(),
            &ROOT,
            BACKUP_DEVICE_WITHOUT_FOLDER,
        )
    }

    /// Notes that the device `device` has no folder (`""`: none lacks one), and saves when it
    /// changed.
    pub fn set_backup_device_without_folder(&mut self, device: &str) -> Result<(), StoreError> {
        self.put_root(BACKUP_DEVICE_WITHOUT_FOLDER, device)
    }

    /// Puts `value` under the root's `key` unless it already shows there, and saves when it changed.
    pub(crate) fn put_root(&mut self, key: &str, value: &str) -> Result<(), StoreError> {
        let latest = Latest::new(&self.times, (self.clock)());
        put_changed(&mut self.doc, latest, &ROOT, key, value)?;
        self.save_if_changed()
    }

    /// The whole document as the file holds it: what a backup keeps.
    pub fn document_bytes(&mut self) -> Vec<u8> {
        self.commit();
        self.doc.save()
    }

    /// Brings back what the document `backup` (a backup's plaintext) has and this one lacks: a type
    /// or event deleted here comes back (a type with the events deleted along with it), one gone for
    /// good is added again as the backup has it. What both have stays as it is here, changed since
    /// or not. All of it as new changes, saved, which sync like any edit. Refused, and nothing
    /// changed, when the result would not read.
    pub fn bring_back(&mut self, backup: &[u8]) -> Result<BroughtBack, StoreError> {
        let mut from = load_backup(backup)?;
        let from_times = EditTimes::of(&mut from);
        let then = Latest::new(&from_times, (self.clock)());
        self.commit();
        let before = self.doc.get_heads();
        let brought = self
            .bring_back_from(&from, then)
            .and_then(|brought| self.check_whole().map(|()| brought));
        match brought {
            Ok(brought) => {
                self.save_if_changed()?;
                Ok(brought)
            }
            Err(error) => {
                self.doc = self.document_at(&before)?;
                self.check_whole()?;
                Err(error)
            }
        }
    }

    /// Writes what [`Store::bring_back`] brings back, without checking or saving.
    fn bring_back_from(
        &mut self,
        from: &AutoCommit,
        then: Latest<'_>,
    ) -> Result<BroughtBack, StoreError> {
        let mut brought = BroughtBack::default();
        if let Some(their_types) = map_at(from, &ROOT, TYPES)? {
            let types = self.map_at_root(TYPES)?;
            for key in live_keys(from, &their_types)? {
                match self.doc.get(&types, key.as_str())? {
                    Some((Value::Object(_), kind)) => {
                        if self.doc.get(&kind, DELETED_AT)?.is_some()
                            && let Ok(id) = TypeId::parse(&key)
                        {
                            brought.events += self.undelete_type(id)?;
                            brought.types += 1;
                        }
                    }
                    Some(_) => {}
                    None => {
                        copy_entry(from, then, &their_types, &key, &mut self.doc, &types)?;
                        brought.types += 1;
                    }
                }
            }
        }
        if let Some(their_events) = events_map(from)? {
            let events = self.map_at_root(EVENTS)?;
            for key in live_keys(from, &their_events)? {
                match self.doc.get(&events, key.as_str())? {
                    Some((Value::Object(_), event)) => {
                        if self.doc.get(&event, DELETED_AT)?.is_some() {
                            self.doc.delete(&event, DELETED_AT)?;
                            brought.events += 1;
                        }
                    }
                    Some(_) => {}
                    None => {
                        copy_entry(from, then, &their_events, &key, &mut self.doc, &events)?;
                        brought.events += 1;
                    }
                }
            }
        }
        self.commit();
        Ok(brought)
    }

    /// Whether the calendar holds nothing anyone made: no events, deleted ones included, and no
    /// type but the untouched first one. Only then can it start from a backup.
    pub fn is_empty(&self) -> Result<bool, StoreError> {
        if let Some(events) = events_map(&self.doc)?
            && self.doc.length(&events) > 0
        {
            return Ok(false);
        }
        let Some(types) = self.types_map()? else {
            return Ok(true);
        };
        Ok(match self.doc.length(&types) {
            0 => true,
            1 => self.untouched_first_type(&self.list_types()?)?.is_some(),
            _ => false,
        })
    }

    /// Takes the document `backup` (a backup's plaintext) as this one, then indexes and saves it:
    /// the way back after losing every device. Refused unless [`Store::is_empty`], so nothing made
    /// here is lost, and refused, nothing changed, when the backup would not read.
    pub fn start_from(&mut self, backup: &[u8]) -> Result<(), StoreError> {
        if !self.is_empty()? {
            return Err(StoreError::NotEmpty);
        }
        let mut doc = load_backup(backup)?;
        let times = EditTimes::of(&mut doc);
        let previous_doc = mem::replace(&mut self.doc, doc);
        let previous_times = mem::replace(&mut self.times, times);
        let previous_index = mem::take(&mut self.index);
        if let Err(error) = self.check_whole() {
            self.doc = previous_doc;
            self.times = previous_times;
            self.index = previous_index;
            return Err(error);
        }
        let now = (self.clock)();
        self.purge_deleted(now)?;
        self.purge_deleted_types(now)?;
        self.save()
    }
}

/// How many types and events the document `backup` (a backup's plaintext) holds.
pub fn summarize_backup(backup: &[u8]) -> Result<BackupSummary, StoreError> {
    let doc = load_backup(backup)?;
    let count = |key: &'static str| -> Result<u32, StoreError> {
        Ok(match map_at(&doc, &ROOT, key)? {
            Some(map) => u32::try_from(live_keys(&doc, &map)?.len()).unwrap_or(u32::MAX),
            None => 0,
        })
    };
    Ok(BackupSummary {
        types: count(TYPES)?,
        events: count(EVENTS)?,
    })
}

/// The document a backup's plaintext holds, once it passed the checks sync runs on a peer's data:
/// anyone holding the calendar's public backup key can make a backup file.
fn load_backup(bytes: &[u8]) -> Result<AutoCommit, StoreError> {
    let refused = |reason: String| StoreError::UnreadableBackup { reason };
    if u64::try_from(bytes.len()).map_or(true, |len| len > MAX_INFLATED) {
        return Err(refused("it is larger than any calendar".to_owned()));
    }
    let mut budget = MAX_INFLATED;
    check_chunks(bytes, &mut budget).map_err(|error| refused(error.to_string()))?;
    AutoCommit::load(bytes).map_err(|error| refused(error.to_string()))
}

/// The keys of `map`'s entries that are maps not deleted: the types or events a document shows.
fn live_keys(doc: &AutoCommit, map: &ObjId) -> Result<Vec<String>, StoreError> {
    let mut keys = Vec::new();
    for item in doc.map_range(map, ..) {
        if matches!(item.value, ValueRef::Object(_)) && doc.get(item.id(), DELETED_AT)?.is_none() {
            keys.push(item.key.into_owned());
        }
    }
    Ok(keys)
}

#[cfg(test)]
mod tests;
