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

mod device;
mod events;
mod transfer;
pub use device::{Device, DeviceError, DeviceSettings};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
pub use transfer::{
    CalendarFile, FileError, ImportSummary, TypeExport, UnreadableCalendar, read_calendar_file,
};

use automerge::transaction::Transactable;
use automerge::{
    AutoCommit, AutomergeError, ChangeHash, ObjId, ObjType, ROOT, ReadDoc, ScalarValue, Value,
};
use autosurgeon::{
    Hydrate, HydrateError, MaybeMissing, Reconcile, ReconcileError, hydrate_prop, reconcile_prop,
};
use caldr_core::{
    Color, EventError, EventId, Reminder, Type, TypeId, TypeName, Zones, sort_for_display,
};
use jiff::Timestamp;
use uuid::Uuid;

/// The root key holding every type, keyed by id.
const TYPES: &str = "types";
const NAME: &str = "name";
const COLOR: &str = "color";
/// Minutes before, as a number; absent for a type whose events have no reminder by default.
const DEFAULT_REMINDER: &str = "default_reminder";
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
    #[error("the document's types do not have the expected shape: {0}")]
    Shape(#[from] HydrateError),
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
    #[error("stored event {key:?} is invalid: {reason}")]
    InvalidEvent { key: String, reason: String },
    #[error("there is no event {id}")]
    NoSuchEvent { id: EventId },
    /// A rule the change breaks, found once the stored event is known.
    #[error("{0}")]
    Refused(#[from] EventError),
    #[error("cannot encode a repeat: {0}")]
    Encode(#[from] serde_json::Error),
}

impl From<AutomergeError> for StoreError {
    fn from(error: AutomergeError) -> Self {
        Self::Document(Box::new(error))
    }
}

/// One type's own fields as stored. Hydrating it reads only these keys, so whatever a type holds later
/// is not read to list types.
#[derive(Hydrate)]
struct StoredType {
    name: String,
    color: String,
    #[autosurgeon(hydrate = "hydrate_minutes")]
    default_reminder: Option<u32>,
}

/// A new type's fields as first written: it has no default reminder yet.
#[derive(Reconcile)]
struct NewType {
    name: String,
    color: String,
}

/// A whole number of minutes, or `None` for no value or one this build cannot read (a shape a newer
/// build wrote), which stays as it is in the document.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the signature autosurgeon's `hydrate` attribute calls"
)]
fn hydrate_minutes<D: autosurgeon::ReadDoc>(
    doc: &D,
    obj: &ObjId,
    prop: autosurgeon::Prop<'_>,
) -> Result<Option<u32>, HydrateError> {
    Ok(match doc.get(obj, &prop)? {
        Some((Value::Scalar(scalar), _)) => match *scalar.as_ref() {
            ScalarValue::Uint(minutes) => u32::try_from(minutes).ok(),
            ScalarValue::Int(minutes) => u32::try_from(minutes).ok(),
            _ => None,
        },
        _ => None,
    })
}

/// Only a type's colour, for picking the next type's colour without reading names.
#[derive(Hydrate)]
struct StoredColor {
    color: MaybeMissing<String>,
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
        let index = events::build_index(&doc, &zones)?;
        let saved_heads = doc.get_heads();
        let mut store = Self {
            path,
            doc,
            zones: Box::new(zones),
            index,
            saved_heads,
        };
        store.purge_deleted(now)?;
        Ok(store)
    }

    pub fn list_types(&self) -> Result<Vec<Type>, StoreError> {
        let stored: MaybeMissing<HashMap<String, StoredType>> =
            hydrate_prop(&self.doc, ROOT, TYPES)?;
        let stored = match stored {
            MaybeMissing::Present(stored) => stored,
            MaybeMissing::Missing => HashMap::new(),
        };
        let mut types = stored
            .iter()
            .map(|(key, stored)| type_from(key, stored))
            .collect::<Result<Vec<_>, _>>()?;
        sort_for_display(&mut types);
        Ok(types)
    }

    /// Adds a type under a fresh id, in the palette colour fewest types use, and saves the document.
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
        let stored: MaybeMissing<HashMap<String, StoredColor>> =
            hydrate_prop(&self.doc, ROOT, TYPES)?;
        let in_use = match stored {
            MaybeMissing::Present(stored) => stored
                .into_values()
                .filter_map(|stored| match stored.color {
                    MaybeMissing::Present(color) => Color::from_name(&color),
                    MaybeMissing::Missing => None,
                })
                .collect(),
            MaybeMissing::Missing => Vec::new(),
        };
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
        let (types, kind) = self.type_map(id, &key)?;
        if let Some(name) = change.name {
            reconcile_prop(&mut self.doc, &kind, NAME, name.as_str())?;
        }
        if let Some(color) = change.color {
            reconcile_prop(&mut self.doc, &kind, COLOR, color.name())?;
        }
        match change.default_reminder {
            Some(Some(reminder)) => {
                let minutes = u64::from(reminder.minutes_before());
                let current = self.doc.get(&kind, DEFAULT_REMINDER)?;
                let same = matches!(
                    &current,
                    Some((Value::Scalar(scalar), _)) if **scalar == ScalarValue::Uint(minutes)
                );
                if !same {
                    self.doc.put(&kind, DEFAULT_REMINDER, minutes)?;
                }
            }
            Some(None) if self.doc.get(&kind, DEFAULT_REMINDER)?.is_some() => {
                self.doc.delete(&kind, DEFAULT_REMINDER)?;
            }
            Some(None) | None => {}
        }
        let stored: StoredType = hydrate_prop(&self.doc, &types, key.as_str())?;
        let updated = type_from(&key, &stored)?;
        self.save()?;
        Ok(updated)
    }

    /// The `types` map and, inside it, the map holding type `id`'s fields.
    fn type_map(&self, id: TypeId, key: &str) -> Result<(ObjId, ObjId), StoreError> {
        let types = match self.doc.get(ROOT, TYPES)? {
            Some((Value::Object(ObjType::Map), types)) => types,
            Some(_) => return Err(StoreError::NotAMap { key: TYPES }),
            None => return Err(StoreError::NoSuchType { id }),
        };
        match self.doc.get(&types, key)? {
            Some((Value::Object(ObjType::Map), kind)) => Ok((types, kind)),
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

    /// Writes the whole document beside the file, then renames it over: a crash never leaves half a file.
    fn save(&mut self) -> Result<(), StoreError> {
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
    let name = TypeName::parse(&stored.name).map_err(|error| invalid(error.to_string()))?;
    // A colour a newer build added reads as slate here, and is left as it is in the document.
    let color = Color::from_name(&stored.color).unwrap_or(Color::Slate);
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
mod tests {
    use std::sync::LazyLock;

    use automerge::ActorId;
    use caldr_core::TimeZoneName;
    use jiff::tz::TimeZone;

    use super::*;

    /// Amsterdam's rules as a POSIX string, so the tests read no zone database; parsed once, as the
    /// device's database caches its zones.
    static AMSTERDAM: LazyLock<TimeZone> =
        LazyLock::new(|| TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap());

    pub(crate) struct TestZones;

    impl Zones for TestZones {
        fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
            match name.as_str() {
                "Europe/Amsterdam" | "Europe/Berlin" => Some(AMSTERDAM.clone()),
                "UTC" => Some(TimeZone::UTC),
                _ => None,
            }
        }
    }

    pub(crate) fn open(path: impl Into<PathBuf>) -> Store {
        Store::open(path, TestZones, Timestamp::UNIX_EPOCH).unwrap()
    }

    fn name(text: &str) -> TypeName {
        TypeName::parse(text).unwrap()
    }

    fn stored_field(store: &Store, id: TypeId, field: &str) -> Option<String> {
        autosurgeon::hydrate_path(
            &store.doc,
            &ROOT,
            [TYPES.into(), id.to_string().as_str().into(), field.into()],
        )
        .unwrap()
    }

    #[test]
    fn a_missing_file_opens_as_no_types() {
        let folder = tempfile::tempdir().unwrap();
        let store = open(folder.path().join("caldr.automerge"));
        assert_eq!(store.list_types().unwrap(), []);
    }

    #[test]
    fn added_types_are_listed_after_reopening() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(name("Work")).unwrap();
        let home = store.add_type(name("Home")).unwrap();

        let reopened = open(&path);
        assert_eq!(reopened.list_types().unwrap(), [home, work]);
    }

    #[test]
    fn a_document_without_types_gets_one_and_only_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let first = store.add_first_type().unwrap().unwrap();
        assert_eq!(
            (first.name.as_str(), first.color),
            (FIRST_TYPE, Color::Slate)
        );
        assert_eq!(store.add_first_type().unwrap(), None);

        let mut reopened = open(&path);
        assert_eq!(reopened.add_first_type().unwrap(), None);
        assert_eq!(reopened.list_types().unwrap(), [first]);
    }

    #[test]
    fn each_new_type_gets_the_least_used_colour() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        let work = store.add_type(name("Work")).unwrap();
        let home = store.add_type(name("Home")).unwrap();
        assert_eq!((work.color, home.color), (Color::Slate, Color::Red));
    }

    #[test]
    fn an_updated_type_is_listed_after_reopening() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(name("Work")).unwrap();
        let home = store.add_type(name("Home")).unwrap();

        let renamed = store
            .update_type(
                work.id,
                TypeChange {
                    name: Some(name("Job")),
                    color: None,
                    default_reminder: None,
                },
            )
            .unwrap();
        let recoloured = store
            .update_type(
                home.id,
                TypeChange {
                    name: None,
                    color: Some(Color::Teal),
                    default_reminder: None,
                },
            )
            .unwrap();
        assert_eq!((renamed.name.as_str(), renamed.color), ("Job", work.color));
        assert_eq!(
            (recoloured.name.as_str(), recoloured.color),
            ("Home", Color::Teal)
        );

        let reopened = open(&path);
        assert_eq!(reopened.list_types().unwrap(), [recoloured, renamed]);
    }

    #[test]
    fn updating_a_type_that_does_not_exist_is_refused_and_writes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let missing = TypeId::new(Uuid::from_u128(7));
        let change = TypeChange {
            name: Some(name("Work")),
            color: None,
            default_reminder: None,
        };
        assert!(matches!(
            store.update_type(missing, change.clone()),
            Err(StoreError::NoSuchType { id }) if id == missing
        ));
        store.add_type(name("Home")).unwrap();
        assert!(matches!(
            store.update_type(missing, change),
            Err(StoreError::NoSuchType { .. })
        ));
        assert_eq!(open(&path).list_types().unwrap().len(), 1);
    }

    /// A rename on one device and a recolour of the same type on another both survive the merge. Were
    /// `update_type` to rewrite the unchanged name too, the recolouring side (given the higher actor id)
    /// would win the name and the rename would be lost.
    #[test]
    fn an_update_writes_only_the_fields_it_changes() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(name("Work")).unwrap();
        let other = store.add_type(name("Home")).unwrap();
        store.doc.set_actor(ActorId::from([0xFF; 16]));
        let mut elsewhere = store.doc.fork().with_actor(ActorId::from([0x00; 16]));
        let (_, elsewhere_types) = elsewhere.get(ROOT, TYPES).unwrap().unwrap();
        let (_, elsewhere_work) = elsewhere
            .get(&elsewhere_types, work.id.to_string())
            .unwrap()
            .unwrap();
        elsewhere.put(&elsewhere_work, NAME, "Job").unwrap();

        store
            .update_type(
                work.id,
                TypeChange {
                    name: None,
                    color: Some(Color::Purple),
                    default_reminder: None,
                },
            )
            .unwrap();
        store.doc.merge(&mut elsewhere).unwrap();

        assert_eq!(stored_field(&store, work.id, NAME).as_deref(), Some("Job"));
        assert_eq!(
            stored_field(&store, work.id, COLOR).as_deref(),
            Some("purple")
        );
        assert_eq!(
            stored_field(&store, other.id, COLOR).as_deref(),
            Some(other.color.name())
        );
    }

    #[test]
    fn a_file_that_is_not_automerge_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        fs::write(&path, b"not automerge").unwrap();
        assert!(matches!(
            Store::open(&path, TestZones, Timestamp::UNIX_EPOCH),
            Err(StoreError::NotADocument { .. })
        ));
    }

    #[test]
    fn a_damaged_document_is_refused_and_left_as_it_was() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        store.add_type(name("Work")).unwrap();
        store.add_type(name("Home")).unwrap();
        let saved = fs::read(&path).unwrap();

        let mut flipped = saved.clone();
        flipped[saved.len() / 2] ^= 0xFF;
        let torn = saved[..saved.len() - 8].to_vec();
        for damaged in [flipped, torn] {
            fs::write(&path, &damaged).unwrap();
            assert!(matches!(
                Store::open(&path, TestZones, Timestamp::UNIX_EPOCH),
                Err(StoreError::NotADocument { .. })
            ));
            assert_eq!(fs::read(&path).unwrap(), damaged);
        }
    }

    #[test]
    fn fields_this_build_does_not_know_survive_its_changes() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let key = "00000000-0000-4000-8000-000000000001";
        let mut newer = AutoCommit::new();
        let types = newer.put_object(ROOT, TYPES, ObjType::Map).unwrap();
        let kind = newer.put_object(&types, key, ObjType::Map).unwrap();
        newer.put(&kind, NAME, "Work").unwrap();
        newer.put(&kind, COLOR, "magenta").unwrap();
        newer.put(&kind, "default_reminder", "PT10M").unwrap();
        fs::write(&path, newer.save()).unwrap();

        let mut store = open(&path);
        let work = store.list_types().unwrap()[0].clone();
        assert_eq!((work.name, work.color), (name("Work"), Color::Slate));
        store.add_type(name("Home")).unwrap();
        store
            .update_type(
                work.id,
                TypeChange {
                    name: Some(name("Job")),
                    color: None,
                    default_reminder: None,
                },
            )
            .unwrap();

        let reopened = open(&path);
        assert_eq!(
            stored_field(&reopened, work.id, "default_reminder").as_deref(),
            Some("PT10M")
        );
        assert_eq!(
            stored_field(&reopened, work.id, COLOR).as_deref(),
            Some("magenta")
        );
        assert_eq!(reopened.list_types().unwrap().len(), 2);
    }

    #[test]
    fn a_default_reminder_is_set_kept_and_cleared() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let work = store.add_type(name("Work")).unwrap();
        assert_eq!(work.default_reminder, None);
        let has_key = |store: &Store| {
            let (_, kind) = store.type_map(work.id, &work.id.to_string()).unwrap();
            store.doc.get(&kind, DEFAULT_REMINDER).unwrap().is_some()
        };
        assert!(!has_key(&store), "a new type writes no default reminder");
        let fifteen = Reminder::new(15).unwrap();
        let set = store
            .update_type(
                work.id,
                TypeChange {
                    default_reminder: Some(Some(fifteen)),
                    ..TypeChange::default()
                },
            )
            .unwrap();
        assert_eq!(set.default_reminder, Some(fifteen));
        let mut reopened = open(&path);
        assert_eq!(
            reopened.list_types().unwrap()[0].default_reminder,
            Some(fifteen)
        );
        let renamed = reopened
            .update_type(
                work.id,
                TypeChange {
                    name: Some(name("Job")),
                    ..TypeChange::default()
                },
            )
            .unwrap();
        assert_eq!(renamed.default_reminder, Some(fifteen), "a rename keeps it");
        let cleared = reopened
            .update_type(
                work.id,
                TypeChange {
                    default_reminder: Some(None),
                    ..TypeChange::default()
                },
            )
            .unwrap();
        assert_eq!(cleared.default_reminder, None);
        assert!(!has_key(&open(&path)), "clearing removes the key");
    }
}
