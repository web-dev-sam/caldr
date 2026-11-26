//! The calendar document on disk. One Automerge file holds every calendar, so a future sync can merge
//! two devices' files without a server.
//!
//! Two rules keep it fast and safe as it grows:
//! - An operation reads and writes only the part of the document it is about (`hydrate_prop`,
//!   `reconcile_prop` on its own key), never the whole document: the cost of listing calendars must not
//!   grow with what calendars hold, and adding one must not re-read every other.
//! - A file that does not load whole is refused and left as it is. Loading "what still loads" and saving
//!   would overwrite the rest for good.
#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use automerge::transaction::Transactable;
use automerge::{AutoCommit, AutomergeError, ObjId, ObjType, ROOT, ReadDoc, Value};
use autosurgeon::{
    Hydrate, HydrateError, MaybeMissing, Reconcile, ReconcileError, hydrate_prop, reconcile_prop,
};
use caldr_core::{Calendar, CalendarId, CalendarName, sort_for_display};
use uuid::Uuid;

/// The root key holding every calendar, keyed by id.
const CALENDARS: &str = "calendars";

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
    #[error("the document's calendars do not have the expected shape: {0}")]
    Shape(#[from] HydrateError),
    #[error("cannot record the change in the document: {0}")]
    Change(#[from] ReconcileError),
    #[error("the document refused the change: {0}")]
    Document(Box<AutomergeError>),
    #[error("the document's {key:?} is not a map")]
    NotAMap { key: &'static str },
    #[error("stored calendar {key:?} is invalid: {reason}")]
    InvalidCalendar { key: String, reason: String },
}

impl From<AutomergeError> for StoreError {
    fn from(error: AutomergeError) -> Self {
        Self::Document(Box::new(error))
    }
}

/// One calendar's own fields as stored. Hydrating it reads only these keys, so whatever a calendar
/// holds later is not read to list calendars.
#[derive(Hydrate, Reconcile)]
struct StoredCalendar {
    name: String,
}

pub struct Store {
    path: PathBuf,
    doc: AutoCommit,
}

impl Store {
    /// Opens the document at `path`; a missing file is an empty document, written on the first change.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let path = path.into();
        let doc = match fs::read(&path) {
            Ok(bytes) => AutoCommit::load(&bytes).map_err(|source| StoreError::NotADocument {
                path: path.clone(),
                source: Box::new(source),
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => AutoCommit::new(),
            Err(source) => return Err(StoreError::Read { path, source }),
        };
        Ok(Self { path, doc })
    }

    pub fn calendars(&self) -> Result<Vec<Calendar>, StoreError> {
        let stored: MaybeMissing<HashMap<String, StoredCalendar>> =
            hydrate_prop(&self.doc, ROOT, CALENDARS)?;
        let stored = match stored {
            MaybeMissing::Present(stored) => stored,
            MaybeMissing::Missing => HashMap::new(),
        };
        let mut calendars = stored
            .iter()
            .map(|(key, stored)| calendar_from(key, stored))
            .collect::<Result<Vec<_>, _>>()?;
        sort_for_display(&mut calendars);
        Ok(calendars)
    }

    /// Adds a calendar under a fresh id and saves the document.
    pub fn add_calendar(&mut self, name: CalendarName) -> Result<Calendar, StoreError> {
        let id = CalendarId::new(Uuid::new_v4());
        let calendars = self.map_at_root(CALENDARS)?;
        reconcile_prop(
            &mut self.doc,
            &calendars,
            id.to_string().as_str(),
            StoredCalendar {
                name: name.as_str().to_owned(),
            },
        )?;
        self.save()?;
        Ok(Calendar { id, name })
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

fn calendar_from(key: &str, stored: &StoredCalendar) -> Result<Calendar, StoreError> {
    let invalid = |reason: String| StoreError::InvalidCalendar {
        key: key.to_owned(),
        reason,
    };
    let id = CalendarId::parse(key).map_err(|error| invalid(error.to_string()))?;
    let name = CalendarName::parse(&stored.name).map_err(|error| invalid(error.to_string()))?;
    Ok(Calendar { id, name })
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> CalendarName {
        CalendarName::parse(text).unwrap()
    }

    #[test]
    fn a_missing_file_opens_as_no_calendars() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(folder.path().join("caldr.automerge")).unwrap();
        assert_eq!(store.calendars().unwrap(), []);
    }

    #[test]
    fn added_calendars_are_listed_after_reopening() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = Store::open(&path).unwrap();
        let work = store.add_calendar(name("Work")).unwrap();
        let home = store.add_calendar(name("Home")).unwrap();

        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.calendars().unwrap(), [home, work]);
    }

    #[test]
    fn a_file_that_is_not_automerge_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        fs::write(&path, b"not automerge").unwrap();
        assert!(matches!(
            Store::open(&path),
            Err(StoreError::NotADocument { .. })
        ));
    }

    #[test]
    fn a_damaged_document_is_refused_and_left_as_it_was() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = Store::open(&path).unwrap();
        store.add_calendar(name("Work")).unwrap();
        store.add_calendar(name("Home")).unwrap();
        let saved = fs::read(&path).unwrap();

        let mut flipped = saved.clone();
        flipped[saved.len() / 2] ^= 0xFF;
        let torn = saved[..saved.len() - 8].to_vec();
        for damaged in [flipped, torn] {
            fs::write(&path, &damaged).unwrap();
            assert!(matches!(
                Store::open(&path),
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
        let calendars = newer.put_object(ROOT, CALENDARS, ObjType::Map).unwrap();
        let calendar = newer.put_object(&calendars, key, ObjType::Map).unwrap();
        newer.put(&calendar, "name", "Work").unwrap();
        newer.put(&calendar, "color", "magenta").unwrap();
        fs::write(&path, newer.save()).unwrap();

        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.calendars().unwrap()[0].name, name("Work"));
        store.add_calendar(name("Home")).unwrap();

        let reopened = Store::open(&path).unwrap();
        let color: Option<String> = autosurgeon::hydrate_path(
            &reopened.doc,
            &ROOT,
            [CALENDARS.into(), key.into(), "color".into()],
        )
        .unwrap();
        assert_eq!(color.as_deref(), Some("magenta"));
        assert_eq!(reopened.calendars().unwrap().len(), 2);
    }
}
