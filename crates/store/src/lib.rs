//! The calendar document on disk. One Automerge file holds every type and event, so a future sync can
//! merge two devices' files without a server.
//!
//! Two rules keep it fast and safe as it grows:
//! - An operation reads and writes only the part of the document it is about (its own key), never the
//!   whole document: the cost of listing types must not grow with what else the document holds, and
//!   changing one must not re-read or rewrite every other.
//! - A file that does not load whole is refused and left as it is. Loading "what still loads" and saving
//!   would overwrite the rest for good.
//!
//! Opening also builds an index of every event's timing, so a week's events are found without reading
//! the others.
#![forbid(unsafe_code)]

mod active_hours;
mod backup;
mod chunks;
mod delete_type;
mod device;
mod events;
mod latest;
mod sync;
mod transfer;
mod type_order;
pub use backup::{BackupSummary, BroughtBack, summarize_backup};
pub use chunks::{ChunkError, MAX_INFLATED, check_chunks, leb128};
pub use device::{Device, DeviceError, DeviceKeys, DeviceSettings, KEY_LEN, PairedDevice};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
pub use transfer::{
    CalendarFile, FileError, ImportSummary, TypeExport, UnreadableCalendar, read_calendar_file,
};

use automerge::transaction::{CommitOptions, Transactable};
use automerge::{
    AutoCommit, AutomergeError, ChangeHash, ObjId, ObjType, ROOT, ReadDoc, ScalarValue,
    ScalarValueRef, Value, ValueRef,
};
use autosurgeon::{Reconcile, ReconcileError, reconcile_prop};
use caldr_core::{
    Color, EventError, EventId, ListPlace, Reminder, Type, TypeId, TypeName, Zones,
    sort_for_display,
};
use jiff::Timestamp;
use latest::{EditTimes, Latest};
use uuid::Uuid;

/// The root key holding every type, keyed by id.
const TYPES: &str = "types";
const NAME: &str = "name";
const COLOR: &str = "color";
/// Minutes before, as a number; absent or null for a type whose events have no reminder by default.
const DEFAULT_REMINDER: &str = "default_reminder";
/// Where the type sits in the list, a float (see [`ListPlace`]); absent in types written before the
/// list had an order, which list first by name.
const PLACE: &str = "place";
/// The type a fresh document starts with (see [`Store::add_first_type`]).
pub const FIRST_TYPE: &str = "Personal";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("cannot read {}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot write {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error("{} is not a caldr document: {source}", path.display())]
    NotADocument {
        path: PathBuf,
        source: Box<AutomergeError>,
    },
    #[error("cannot record the change in the document: {0}")]
    Change(#[from] ReconcileError),
    #[error("the document refused the change: {0}")]
    Document(Box<AutomergeError>),
    #[error("the document's {key:?} is not a map")]
    NotAMap { key: &'static str },
    #[error("stored type {key:?} is invalid: {reason}")]
    InvalidType { key: String, reason: String },
    #[error("there is no type {id}")]
    NoSuchType { id: TypeId },
    /// Every event needs a type, so the last one is not deleted.
    #[error("the last type cannot be deleted")]
    LastType,
    #[error("stored event {key:?} is invalid: {reason}")]
    InvalidEvent { key: String, reason: String },
    #[error("there is no event {id}")]
    NoSuchEvent { id: EventId },
    /// A rule the change breaks, found once the stored event is known.
    #[error("{0}")]
    Refused(#[from] EventError),
    #[error("cannot encode a repeat: {0}")]
    Encode(#[from] serde_json::Error),
    /// A document offered for adoption must hold the `types` and `events` maps it is shared under.
    #[error("the other device's calendar is incomplete: it has no {key:?}")]
    NotShared { key: &'static str },
    /// A peer's changes that would leave the calendar unreadable; they are undone.
    #[error("the other device's changes would damage the calendar: {reason}")]
    BadMerge { reason: String },
    /// A backup's plaintext that fails the chunk checks or that Automerge does not load.
    #[error("the backup holds no readable calendar: {reason}")]
    UnreadableBackup { reason: String },
    /// Starting from a backup would lose what the calendar holds.
    #[error("the calendar is not empty: only an empty one starts from a backup")]
    NotEmpty,
}

impl From<AutomergeError> for StoreError {
    fn from(error: AutomergeError) -> Self {
        Self::Document(Box::new(error))
    }
}

/// One type's own fields as they show. Reading it reads only its own map, so whatever a type holds
/// later is not read to list types.
struct StoredType {
    name: Option<String>,
    color: Option<String>,
    /// Minutes, or `None` for none or a value this build cannot read (a shape a newer build wrote),
    /// which stays as it is in the document.
    default_reminder: Option<u32>,
    /// `None` for none or one this build cannot read.
    place: Option<ListPlace>,
    /// Whether the type is deleted (see [`Store::delete_type`]): it is not listed.
    deleted: bool,
}

/// A new type's fields as first written: it has no default reminder yet, and sits last.
#[derive(Reconcile)]
struct NewType {
    name: String,
    color: String,
    place: f64,
}

/// Type `kind`'s fields in one pass, each its latest edit.
fn read_type(doc: &AutoCommit, latest: Latest<'_>, kind: &ObjId) -> StoredType {
    let mut stored = StoredType {
        name: None,
        color: None,
        default_reminder: None,
        place: None,
        deleted: false,
    };
    for field in latest.fields(doc, kind) {
        match (field.key(), field.value()) {
            (NAME, ValueRef::Scalar(ScalarValueRef::Str(name))) => {
                stored.name = Some(name.to_string());
            }
            (COLOR, ValueRef::Scalar(ScalarValueRef::Str(color))) => {
                stored.color = Some(color.to_string());
            }
            (DEFAULT_REMINDER, ValueRef::Scalar(minutes)) => {
                stored.default_reminder = events::whole_number(minutes);
            }
            (PLACE, ValueRef::Scalar(ScalarValueRef::F64(place))) => {
                stored.place = ListPlace::new(*place);
            }
            (events::DELETED_AT, _) => stored.deleted = true,
            _ => {}
        }
    }
    stored
}

/// What [`Store::update_type`] changes; a field left `None` is not written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypeChange {
    pub name: Option<TypeName>,
    pub color: Option<Color>,
    /// `Some(None)` clears the default reminder.
    pub default_reminder: Option<Option<Reminder>>,
}

pub struct Store {
    path: PathBuf,
    doc: AutoCommit,
    /// When each change was made, for the latest edit to win a conflict.
    times: EditTimes,
    /// The clock changes are dated by and edit times are judged against; the system's own except
    /// in tests.
    clock: fn() -> Timestamp,
    /// Resolves event zones for the index.
    zones: Box<dyn Zones + Send>,
    index: HashMap<EventId, events::Indexed>,
    /// The document's heads as last read from or written to the file: a change since then is
    /// unsaved, also one whose save failed.
    saved_heads: Vec<ChangeHash>,
}

impl Store {
    /// Opens the document at `path`; a missing file is an empty document, written on the first change.
    /// `zones` resolves the zone names events are set in. Events deleted more than 30 days before
    /// `now` are purged for good in memory; the next change saves that too, so a file that cannot be
    /// written now does not keep caldr from opening.
    pub fn open(
        path: impl Into<PathBuf>,
        zones: impl Zones + Send + 'static,
        now: Timestamp,
    ) -> Result<Self, StoreError> {
        let path = path.into();
        let mut doc = match fs::read(&path) {
            Ok(bytes) => AutoCommit::load(&bytes).map_err(|source| StoreError::NotADocument {
                path: path.clone(),
                source: Box::new(source),
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => AutoCommit::new(),
            Err(source) => return Err(StoreError::Read { path, source }),
        };
        let clock: fn() -> Timestamp = Timestamp::now;
        let times = EditTimes::of(&mut doc);
        let index = events::build_index(&doc, Latest::new(&times, clock()), &zones)?;
        let saved_heads = doc.get_heads();
        let mut store = Self {
            path,
            doc,
            times,
            clock,
            zones: Box::new(zones),
            index,
            saved_heads,
        };
        store.purge_deleted(now)?;
        store.purge_deleted_types(now)?;
        Ok(store)
    }

    pub fn list_types(&self) -> Result<Vec<Type>, StoreError> {
        Ok(self
            .placed_types()?
            .into_iter()
            .map(|(_, kind)| kind)
            .collect())
    }

    /// The types as listed, each with its place.
    fn placed_types(&self) -> Result<Vec<(Option<ListPlace>, Type)>, StoreError> {
        let Some(types) = self.types_map()? else {
            return Ok(Vec::new());
        };
        let latest = self.latest();
        let mut listed = Vec::new();
        for item in self.doc.map_range(&types, ..) {
            let ValueRef::Object(ObjType::Map) = item.value else {
                return Err(StoreError::InvalidType {
                    key: item.key.into_owned(),
                    reason: "not a map".to_owned(),
                });
            };
            let stored = read_type(&self.doc, latest, &item.id());
            if !stored.deleted {
                listed.push((stored.place, type_from(&item.key, &stored)?));
            }
        }
        sort_for_display(&mut listed);
        Ok(listed)
    }

    /// Adds a type under a fresh id, last in the list, in the palette colour fewest types use, and
    /// saves the document.
    pub fn add_type(&mut self, name: TypeName) -> Result<Type, StoreError> {
        let added = self.insert_type(name)?;
        self.save()?;
        Ok(added)
    }

    /// Adds the first type ([`FIRST_TYPE`]) when the document has none, as [`Store::add_type`]
    /// does, so a fresh document's first event has a type to go in; `None` when it has types
    /// already. A failed save leaves the type in memory, saved with the next change.
    pub fn add_first_type(&mut self) -> Result<Option<Type>, StoreError> {
        let has_types = match self.doc.get(ROOT, TYPES)? {
            Some((Value::Object(ObjType::Map), types)) => self.doc.length(&types) > 0,
            Some(_) => return Err(StoreError::NotAMap { key: TYPES }),
            None => false,
        };
        if has_types {
            return Ok(None);
        }
        let name = TypeName::parse(FIRST_TYPE).map_err(|error| StoreError::InvalidType {
            key: FIRST_TYPE.to_owned(),
            reason: error.to_string(),
        })?;
        let added = self.insert_type(name)?;
        self.save()?;
        Ok(Some(added))
    }

    /// The first type when `types` is only it, as it was added (name, colour, no default
    /// reminder), and the document holds no events at all: an import takes it over rather than
    /// adding its calendar beside an empty "Personal".
    fn untouched_first_type(&self, types: &[Type]) -> Result<Option<Type>, StoreError> {
        let [only] = types else {
            return Ok(None);
        };
        let has_events = match events::events_map(&self.doc)? {
            Some(events) => self.doc.length(&events) > 0,
            None => false,
        };
        Ok((!has_events
            && only.name.as_str() == FIRST_TYPE
            && only.color == Color::least_used([])
            && only.default_reminder.is_none())
        .then(|| only.clone()))
    }

    /// Adds a type as [`Store::add_type`] does, without saving.
    fn insert_type(&mut self, name: TypeName) -> Result<Type, StoreError> {
        let (mut in_use, mut places) = (Vec::new(), Vec::new());
        if let Some(types) = self.types_map()? {
            let latest = self.latest();
            for item in self.doc.map_range(&types, ..) {
                if matches!(item.value, ValueRef::Object(ObjType::Map)) {
                    let stored = read_type(&self.doc, latest, &item.id());
                    in_use.extend(stored.color.as_deref().and_then(Color::from_name));
                    places.extend(stored.place);
                }
            }
        }
        let color = Color::least_used(in_use);
        let id = TypeId::new(Uuid::new_v4());
        let types = self.map_at_root(TYPES)?;
        reconcile_prop(
            &mut self.doc,
            &types,
            id.to_string().as_str(),
            NewType {
                name: name.as_str().to_owned(),
                color: color.name().to_owned(),
                place: ListPlace::after(places).get(),
            },
        )?;
        Ok(Type {
            id,
            name,
            color,
            default_reminder: None,
        })
    }

    /// Writes only the fields `change` names on type `id`, so a concurrent edit of another field (or of
    /// another type) on another device merges instead of being overwritten, then saves the document.
    pub fn update_type(&mut self, id: TypeId, change: TypeChange) -> Result<Type, StoreError> {
        let key = id.to_string();
        let (_, kind) = self.type_map(id, &key)?;
        let latest = Latest::new(&self.times, (self.clock)());
        let doc = &mut self.doc;
        if let Some(name) = change.name {
            events::put_changed(doc, latest, &kind, NAME, name.as_str())?;
        }
        if let Some(color) = change.color {
            events::put_changed(doc, latest, &kind, COLOR, color.name())?;
        }
        match change.default_reminder {
            Some(Some(reminder)) => {
                let minutes = reminder.minutes_before();
                events::put_number_changed(doc, latest, &kind, DEFAULT_REMINDER, minutes)?;
            }
            // Cleared to null rather than deleted: a delete would lose to a default set on another
            // device at any time, a value loses only to a later edit.
            Some(None) if events::read_number(doc, latest, &kind, DEFAULT_REMINDER)?.is_some() => {
                doc.put(&kind, DEFAULT_REMINDER, ScalarValue::Null)?;
            }
            Some(None) | None => {}
        }
        let updated = type_from(&key, &read_type(doc, latest, &kind))?;
        self.save()?;
        Ok(updated)
    }

    /// The `types` map and, inside it, the map holding type `id`'s fields. A deleted type is no
    /// type: it is not changed, nor are events added to it.
    fn type_map(&self, id: TypeId, key: &str) -> Result<(ObjId, ObjId), StoreError> {
        let types = self.types_map()?.ok_or(StoreError::NoSuchType { id })?;
        match self.doc.get(&types, key)? {
            Some((Value::Object(ObjType::Map), kind))
                if self.doc.get(&kind, events::DELETED_AT)?.is_none() =>
            {
                Ok((types, kind))
            }
            _ => Err(StoreError::NoSuchType { id }),
        }
    }

    fn require_type(&self, id: TypeId) -> Result<(), StoreError> {
        self.type_map(id, &id.to_string()).map(|_| ())
    }

    /// The map under `key` at the root, created when the document has none yet.
    fn map_at_root(&mut self, key: &'static str) -> Result<ObjId, StoreError> {
        match self.doc.get(ROOT, key)? {
            Some((Value::Object(ObjType::Map), map)) => Ok(map),
            Some(_) => Err(StoreError::NotAMap { key }),
            None => Ok(self.doc.put_object(ROOT, key, ObjType::Map)?),
        }
    }

    /// How every key reads now: its latest edit, judged by this device's clock.
    fn latest(&self) -> Latest<'_> {
        Latest::new(&self.times, (self.clock)())
    }

    /// Commits the changes made since the last commit as one Automerge change, dated by the clock.
    /// Every path that ends a change goes through here: Automerge left alone dates it 0, no time.
    /// With nothing to commit it does nothing: Automerge would open a transaction to drop it.
    fn commit(&mut self) {
        if self.doc.pending_ops() == 0 {
            return;
        }
        let at = (self.clock)().as_millisecond();
        if let Some(hash) = self.doc.commit_with(CommitOptions::default().with_time(at)) {
            self.times.insert(hash, at);
        }
    }

    /// Writes the whole document beside the file, then renames it over: a crash never leaves half a file.
    fn save(&mut self) -> Result<(), StoreError> {
        self.commit();
        let bytes = self.doc.save();
        let partial = self.path.with_extension("partial");
        write_synced(&partial, &bytes)
            .and_then(|()| fs::rename(&partial, &self.path))
            .map_err(|source| StoreError::Write {
                path: self.path.clone(),
                source,
            })?;
        self.saved_heads = self.doc.get_heads();
        Ok(())
    }

    /// Saves when the document changed since it was last read or written.
    fn save_if_changed(&mut self) -> Result<(), StoreError> {
        self.commit();
        if self.doc.get_heads() == self.saved_heads {
            return Ok(());
        }
        self.save()
    }
}

fn type_from(key: &str, stored: &StoredType) -> Result<Type, StoreError> {
    let invalid = |reason: String| StoreError::InvalidType {
        key: key.to_owned(),
        reason,
    };
    let id = TypeId::parse(key).map_err(|error| invalid(error.to_string()))?;
    let name = stored.name.as_deref().unwrap_or_default();
    let name = TypeName::parse(name).map_err(|error| invalid(error.to_string()))?;
    // A colour a newer build added reads as slate here, and is left as it is in the document.
    let color = stored
        .color
        .as_deref()
        .and_then(Color::from_name)
        .unwrap_or(Color::Slate);
    let default_reminder = stored
        .default_reminder
        .and_then(|minutes| Reminder::new(minutes).ok());
    Ok(Type {
        id,
        name,
        color,
        default_reminder,
    })
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests;
