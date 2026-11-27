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
pub use device::{Device, DeviceError, DeviceSettings};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use automerge::transaction::Transactable;
use automerge::{AutoCommit, AutomergeError, ObjId, ObjType, ROOT, ReadDoc, Value};
use autosurgeon::{
    Hydrate, HydrateError, MaybeMissing, Reconcile, ReconcileError, hydrate_prop, reconcile_prop,
};
use caldr_core::{Color, EventError, EventId, Type, TypeId, TypeName, Zones, sort_for_display};
use uuid::Uuid;

/// The root key holding every type, keyed by id.
const TYPES: &str = "types";
const NAME: &str = "name";
const COLOR: &str = "color";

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
#[derive(Hydrate, Reconcile)]
struct StoredType {
    name: String,
    color: String,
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
}

pub struct Store {
    path: PathBuf,
    doc: AutoCommit,
    /// Resolves event zones for the index.
    zones: Box<dyn Zones + Send>,
    index: HashMap<EventId, events::Indexed>,
}

impl Store {
    /// Opens the document at `path`; a missing file is an empty document, written on the first change.
    /// `zones` resolves the zone names events are set in.
    pub fn open(
        path: impl Into<PathBuf>,
        zones: impl Zones + Send + 'static,
    ) -> Result<Self, StoreError> {
        let path = path.into();
        let doc = match fs::read(&path) {
            Ok(bytes) => AutoCommit::load(&bytes).map_err(|source| StoreError::NotADocument {
                path: path.clone(),
                source: Box::new(source),
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => AutoCommit::new(),
            Err(source) => return Err(StoreError::Read { path, source }),
        };
        let index = events::build_index(&doc, &zones)?;
        Ok(Self {
            path,
            doc,
            zones: Box::new(zones),
            index,
        })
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
            StoredType {
                name: name.as_str().to_owned(),
                color: color.name().to_owned(),
            },
        )?;
        self.save()?;
        Ok(Type { id, name, color })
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
            })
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
    Ok(Type { id, name, color })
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
                "Europe/Amsterdam" => Some(AMSTERDAM.clone()),
                "UTC" => Some(TimeZone::UTC),
                _ => None,
            }
        }
    }

    pub(crate) fn open(path: impl Into<PathBuf>) -> Store {
        Store::open(path, TestZones).unwrap()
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
                },
            )
            .unwrap();
        let recoloured = store
            .update_type(
                home.id,
                TypeChange {
                    name: None,
                    color: Some(Color::Teal),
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
            Store::open(&path, TestZones),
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
                Store::open(&path, TestZones),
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
}
