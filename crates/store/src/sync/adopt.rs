//! Adopting another device's document when pairing: this device's types and events are copied into
//! it, each under its id, so nothing it holds is lost and the two documents never have to merge.

use std::collections::HashMap;

use automerge::transaction::Transactable;
use automerge::{AutoCommit, ObjId, ObjType, ReadDoc, ScalarValue, Value, ValueRef};

use super::{root_map, shared_id};
use crate::events::{
    COMPLETED, DELETED_AT, EVENTS, OVERRIDE, TYPE_ID, build_index, events_map, read_event,
    read_string,
};
use crate::latest::{EditTimes, Latest};
use crate::transfer::ICS_UID;
use crate::{COLOR, DEFAULT_REMINDER, NAME, Store, StoreError, TYPES};

impl Store {
    /// Takes `adopted`, another device's document, as this device's own, with this device's types
    /// and events copied into it, then indexes and saves it.
    ///
    /// - A type it has by id stays as it has it. A type the same in all but id (name without
    ///   regard to case, colour, default reminder) is that type, and the events in it move along;
    ///   a type that differs in anything is kept beside it, so no event changes colour or reminder.
    ///   This device's untouched first type (in a document with no events) is left out, as import
    ///   takes it over: an empty device joins with the shown calendar's types alone.
    /// - An event it has by id, or imported from the same `UID`, is that event: the check-offs and
    ///   changed occurrences only this device has are added to it, each being a key of its own.
    /// - Fields this build does not know are copied too.
    ///
    /// When both already are one document (a device paired again), they merge instead. Refused,
    /// and nothing changed, when `adopted` was not readied by [`Store::prepare_to_share`], or when
    /// the result would not read (a type or a shown event this build cannot read).
    pub fn adopt(&mut self, mut adopted: AutoCommit) -> Result<(), StoreError> {
        let their_types = root_map(&adopted, TYPES)?.ok_or(StoreError::NotShared { key: TYPES })?;
        let their_events = events_map(&adopted)?.ok_or(StoreError::NotShared { key: EVENTS })?;
        self.commit();
        let next = if shared_id(&self.doc)? == shared_id(&adopted)? {
            let mut merged = self.doc.fork();
            merged.merge(&mut adopted)?;
            merged
        } else {
            let spare = self.untouched_first_type(&self.list_types()?)?;
            let spare = spare.map(|kind| kind.id.to_string());
            let mine = self.latest();
            // The other device's edit times too: alike types and imported `UID`s are matched by
            // what its fields show.
            let their_times = EditTimes::of(&mut adopted);
            let theirs = Latest::new(&their_times, (self.clock)());
            let renamed = copy_types(
                &self.doc,
                mine,
                &mut adopted,
                theirs,
                &their_types,
                spare.as_deref(),
            )?;
            copy_events(
                &self.doc,
                mine,
                &mut adopted,
                theirs,
                &their_events,
                &renamed,
            )?;
            adopted
        };
        let previous = std::mem::replace(&mut self.doc, next);
        // The copies, dated now, before the adopted document's edit times are read.
        self.commit();
        let previous_times = std::mem::replace(&mut self.times, EditTimes::of(&mut self.doc));
        let previous_index = std::mem::take(&mut self.index);
        if let Err(error) = self.check_whole() {
            self.doc = previous;
            self.times = previous_times;
            self.index = previous_index;
            return Err(error);
        }
        self.save()
    }

    /// Indexes the whole document, then checks its types list and every event a week could show
    /// reads.
    pub(crate) fn check_whole(&mut self) -> Result<(), StoreError> {
        self.index = build_index(&self.doc, self.latest(), self.zones.as_ref())?;
        self.list_types()?;
        if let Some(events) = events_map(&self.doc)? {
            for id in self.index.keys() {
                read_event(&self.doc, self.latest(), &events, *id)?;
            }
        }
        Ok(())
    }
}

/// What makes two types the same type: name (without regard to case), colour, default reminder.
#[derive(PartialEq, Eq, Hash)]
struct Likeness {
    name: String,
    color: Option<String>,
    reminder: Option<String>,
}

/// A deleted type is like no other: events adopted from a type alike must not land in it.
fn likeness(
    doc: &AutoCommit,
    latest: Latest<'_>,
    kind: &ObjId,
) -> Result<Option<Likeness>, StoreError> {
    let Some(name) = read_string(doc, latest, kind, NAME)? else {
        return Ok(None);
    };
    if doc.get(kind, DELETED_AT)?.is_some() {
        return Ok(None);
    }
    let reminder = match latest.get(doc, kind, DEFAULT_REMINDER)? {
        // A cleared default reminder is null.
        Some((Value::Scalar(value), _)) if !matches!(*value, ScalarValue::Null) => {
            Some(value.to_string())
        }
        _ => None,
    };
    Ok(Some(Likeness {
        name: name.to_lowercase(),
        color: read_string(doc, latest, kind, COLOR)?,
        reminder,
    }))
}

/// Copies `from`'s types into `types`, `to`'s map of them, except `left_out` and those `to` has by
/// id or alike. Returns the types matched as alike: own id → `to`'s id.
fn copy_types(
    from: &AutoCommit,
    latest: Latest<'_>,
    to: &mut AutoCommit,
    to_latest: Latest<'_>,
    types: &ObjId,
    left_out: Option<&str>,
) -> Result<HashMap<String, String>, StoreError> {
    let mut renamed = HashMap::new();
    let Some(mine) = root_map(from, TYPES)? else {
        return Ok(renamed);
    };
    let mut theirs = HashMap::new();
    for item in to.map_range(types, ..) {
        if matches!(item.value, ValueRef::Object(ObjType::Map))
            && let Some(like) = likeness(to, to_latest, &item.id())?
        {
            theirs.entry(like).or_insert_with(|| item.key.to_string());
        }
    }
    for item in from.map_range(&mine, ..) {
        let key = item.key.as_ref();
        if left_out == Some(key) || to.get(types, key)?.is_some() {
            continue;
        }
        if matches!(item.value, ValueRef::Object(ObjType::Map))
            && let Some(same) =
                likeness(from, latest, &item.id())?.and_then(|like| theirs.get(&like))
        {
            renamed.insert(key.to_owned(), same.clone());
            continue;
        }
        copy_entry(from, latest, &mine, key, to, types)?;
    }
    Ok(renamed)
}

/// Copies `from`'s events into `events`, `to`'s map of them. An event `to` has by id or imported
/// `UID` gets the check-offs and changed occurrences it lacks; any type id the copy names that
/// matched a type of `to` becomes that type's.
fn copy_events(
    from: &AutoCommit,
    latest: Latest<'_>,
    to: &mut AutoCommit,
    to_latest: Latest<'_>,
    events: &ObjId,
    renamed: &HashMap<String, String>,
) -> Result<(), StoreError> {
    let Some(mine) = events_map(from)? else {
        return Ok(());
    };
    let mut uids = HashMap::new();
    for item in to.map_range(events, ..) {
        if matches!(item.value, ValueRef::Object(ObjType::Map))
            && let Some(uid) = read_string(to, to_latest, &item.id(), ICS_UID)?
        {
            uids.insert(uid, item.id());
        }
    }
    for item in from.map_range(&mine, ..) {
        let key = item.key.as_ref();
        let is_map = matches!(item.value, ValueRef::Object(ObjType::Map));
        let same = match to.get(events, key)? {
            Some((Value::Object(ObjType::Map), same)) => Some(same),
            Some(_) => continue,
            None if is_map => match read_string(from, latest, &item.id(), ICS_UID)? {
                Some(uid) => uids.get(&uid).cloned(),
                None => None,
            },
            None => None,
        };
        let target = match same {
            Some(same) if is_map => {
                combine(from, latest, &item.id(), to, &same)?;
                same
            }
            Some(_) => continue,
            None => match copy_entry(from, latest, &mine, key, to, events)? {
                Some(copied) => copied,
                None => continue,
            },
        };
        rename_types(to, to_latest, &target, renamed)?;
    }
    Ok(())
}

/// Adds to `target` the check-offs and override fields of `source` it lacks.
fn combine(
    from: &AutoCommit,
    latest: Latest<'_>,
    source: &ObjId,
    to: &mut AutoCommit,
    target: &ObjId,
) -> Result<(), StoreError> {
    let keys: Vec<String> = from
        .keys(source)
        .filter(|key| key.starts_with(COMPLETED) || key.starts_with(OVERRIDE))
        .collect();
    for key in keys {
        if to.get(target, key.as_str())?.is_none() {
            copy_entry(from, latest, source, &key, to, target)?;
        }
    }
    Ok(())
}

/// Points the event's type, and each changed occurrence's type, at the type it matched.
fn rename_types(
    doc: &mut AutoCommit,
    latest: Latest<'_>,
    event: &ObjId,
    renamed: &HashMap<String, String>,
) -> Result<(), StoreError> {
    let type_keys: Vec<String> = doc
        .keys(event)
        .filter(|key| {
            key == TYPE_ID || (key.starts_with(OVERRIDE) && key.ends_with(&format!("/{TYPE_ID}")))
        })
        .collect();
    for key in type_keys {
        if let Some(theirs) =
            read_string(doc, latest, event, &key)?.and_then(|kind| renamed.get(&kind).cloned())
        {
            doc.put(event, key.as_str(), theirs)?;
        }
    }
    Ok(())
}

/// Copies the value under `key` in `from`'s map `parent` as it shows to the same key of `to`'s map
/// `into`, objects with all they hold; returns the copied object, if it was one.
pub(crate) fn copy_entry(
    from: &AutoCommit,
    latest: Latest<'_>,
    parent: &ObjId,
    key: &str,
    to: &mut AutoCommit,
    into: &ObjId,
) -> Result<Option<ObjId>, StoreError> {
    match latest.get(from, parent, key)? {
        Some((Value::Scalar(scalar), _)) => {
            to.put(into, key, scalar.into_owned())?;
            Ok(None)
        }
        Some((Value::Object(kind), source)) => {
            let target = to.put_object(into, key, kind)?;
            copy_contents(from, latest, &source, kind, to, &target)?;
            Ok(Some(target))
        }
        None => Ok(None),
    }
}

fn copy_contents(
    from: &AutoCommit,
    latest: Latest<'_>,
    source: &ObjId,
    kind: ObjType,
    to: &mut AutoCommit,
    target: &ObjId,
) -> Result<(), StoreError> {
    match kind {
        ObjType::Map | ObjType::Table => {
            for key in from.keys(source) {
                copy_entry(from, latest, source, &key, to, target)?;
            }
        }
        ObjType::List => {
            for index in 0..from.length(source) {
                match from.get(source, index)? {
                    Some((Value::Scalar(scalar), _)) => {
                        to.insert(target, index, scalar.into_owned())?;
                    }
                    Some((Value::Object(kind), child)) => {
                        let made = to.insert_object(target, index, kind)?;
                        copy_contents(from, latest, &child, kind, to, &made)?;
                    }
                    None => {}
                }
            }
        }
        ObjType::Text => to.splice_text(target, 0, 0, &from.text(source)?)?,
    }
    Ok(())
}
