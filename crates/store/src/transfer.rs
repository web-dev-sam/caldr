//! Calendars read from `.ics` files brought into the document, and types written out as `.ics` text.
//!
//! An imported event keeps the `UID` it came with under `ics_uid`, so importing the same file again
//! finds it and changes only what differs instead of adding it twice. Events made in caldr export as
//! `<id>@caldr` and are found again by that id.

use std::collections::{HashMap, HashSet};

use automerge::transaction::Transactable;
use automerge::{ObjType, ReadDoc, ValueRef};
use autosurgeon::reconcile_prop;
use caldr_core::{
    Event, EventChange, EventId, OccurrenceKey, Override, Place, TimeZoneName, Type, TypeId,
    TypeName, Zones, edit_series, settle_series,
};
use caldr_ics::{
    CalendarImport, ExportEvent, ImportedEvent, ParseError, Problem, ReportLine, ZipError,
    caldr_event_id, import_calendar, parse_bytes, read_zip,
};
use jiff::Timestamp;
use uuid::Uuid;

use crate::events::{
    EVENTS, TYPE_ID, events_map, map_at, read_event, read_string, write_new_event, write_override,
};
use crate::latest::Latest;
use crate::{NAME, Store, StoreError};

/// The `UID` an event was imported under.
pub(crate) const ICS_UID: &str = "ics_uid";
/// What the file said of the event when it was last imported (see [`fingerprint`]).
const ICS_SEEN: &str = "ics_seen";

/// The type of a calendar with no name of its own (the caller names it after its file when it can).
const UNNAMED: &str = "Imported calendar";

/// What importing one calendar did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportSummary {
    /// The type its events went into: one named like the calendar, made for it when there was none.
    pub kind: Type,
    pub added: u32,
    /// Events already in caldr whose fields differed from the file's.
    pub updated: u32,
    pub unchanged: u32,
    /// What was not kept as written: the calendar's own report, then what the document refused.
    pub report: Vec<ReportLine>,
}

/// One type as an `.ics` calendar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeExport {
    pub name: TypeName,
    pub text: String,
}

/// What one calendar file holds, read for [`Store::import`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarFile {
    /// Each named after its `X-WR-CALNAME`, or its file when it has none.
    pub calendars: Vec<CalendarImport>,
    /// Calendars in a zip that could not be read, by file name, with why; the others are read.
    pub unreadable: Vec<UnreadableCalendar>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadableCalendar {
    pub name: String,
    pub reason: String,
}

/// Why a file holds no calendar caldr can read.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FileError {
    #[error("it is not a calendar file")]
    NotACalendar,
    /// What is wrong with it, as a phrase (`line 3: …`, `the zip archive holds no .ics files`).
    #[error("{0}")]
    Unreadable(String),
}

/// Reads `bytes` as a zip of `.ics` files (Google's export) or one `.ics` file, whatever its name
/// says: a file picked on Android may have none. Times without a zone of their own are read in the
/// calendar's zone, else in `home`. `file_name` names a calendar that has no name of its own.
pub fn read_calendar_file(
    bytes: &[u8],
    file_name: Option<&str>,
    home: &TimeZoneName,
    zones: &(impl Zones + ?Sized),
) -> Result<CalendarFile, FileError> {
    let mut file = CalendarFile {
        calendars: Vec::new(),
        unreadable: Vec::new(),
    };
    if bytes.starts_with(b"PK\x03\x04") {
        let members = read_zip(bytes).map_err(|error| match error {
            ZipError::NoCalendars => FileError::NotACalendar,
            other => FileError::Unreadable(other.to_string()),
        })?;
        for member in members {
            match member.calendar {
                Ok(calendar) => file
                    .calendars
                    .push(named(import_calendar(&calendar, home, zones), &member.name)),
                Err(error) => file.unreadable.push(UnreadableCalendar {
                    name: stem(&member.name),
                    reason: error.to_string(),
                }),
            }
        }
        // Nothing in the zip could be read: the file is refused with the first reason.
        if file.calendars.is_empty()
            && let Some(first) = file.unreadable.first()
        {
            return Err(FileError::Unreadable(format!(
                "{} (in {})",
                first.reason, first.name
            )));
        }
    } else {
        let calendar = parse_bytes(bytes).map_err(|error| match error {
            ParseError::NotUtf8 { line: 1 }
            | ParseError::Malformed {
                problem: Problem::Empty | Problem::NotACalendar,
                ..
            } => FileError::NotACalendar,
            other => FileError::Unreadable(other.to_string()),
        })?;
        file.calendars.push(named(
            import_calendar(&calendar, home, zones),
            file_name.unwrap_or_default(),
        ));
    }
    Ok(file)
}

/// `import` named after the file `file_name` when it has no name of its own.
fn named(mut import: CalendarImport, file_name: &str) -> CalendarImport {
    if import.name.is_none() {
        import.name = Some(stem(file_name)).filter(|stem| !stem.trim().is_empty());
    }
    import
}

/// A file's name without its folders and its extension: `you@gmail.com` for
/// `export/you@gmail.com.ics`.
fn stem(file_name: &str) -> String {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    base.rsplit_once('.')
        .map_or(base, |(stem, _)| stem)
        .to_owned()
}

/// What became of one imported event.
enum Upsert {
    Added,
    Updated,
    Unchanged,
    /// Found, but deleted in caldr: it stays deleted.
    Deleted,
    /// Found, but this build cannot read the stored event: it is left as it is.
    Unreadable,
    /// Found, but the change was refused (a sentence why); the event is left as it is.
    Refused(String),
}

impl Store {
    /// Imports each calendar into the type named like it (compared without regard to case); when
    /// none is, into the type most of its events already imported are in (a renamed type), else a
    /// new one in the colour fewest types use. Each event is matched by its `UID` to the event it
    /// was imported as before, or, for caldr's own export, to the event it was exported from. A
    /// match the file has not changed since it was last imported is left alone, caldr's edits
    /// included; otherwise only the fields that differ are written, its type and the overrides the
    /// file does not mention left as they are. An event deleted in caldr stays deleted, unless its
    /// whole type was: then the calendar comes in afresh. A `UID` met in an earlier calendar of the
    /// same import is imported there only. Into a fresh install, the
    /// first calendar needing a new type takes over the untouched first type instead, renamed after
    /// it. Saves at the end when the document differs from the file, also after an earlier save
    /// failed.
    pub fn import(
        &mut self,
        calendars: Vec<CalendarImport>,
    ) -> Result<Vec<ImportSummary>, StoreError> {
        let mut types = self.list_types()?;
        let mut spare = self.untouched_first_type(&types)?;
        let gone = self.deleted_type_keys()?;
        let mut known = self.imported_uids(&gone)?;
        let mut imported_in: HashMap<String, TypeName> = HashMap::new();
        let mut summaries = Vec::with_capacity(calendars.len());
        for calendar in calendars {
            let name = type_name(calendar.name.as_deref());
            let found = types
                .iter()
                .find(|kind| kind.name.as_str().to_lowercase() == name.as_str().to_lowercase())
                .cloned();
            let kind = match found {
                Some(kind) => kind,
                None => {
                    if let Some(kind) = self.usual_type(&calendar, &known, &types)? {
                        kind
                    } else if let Some(first) = spare.take() {
                        let renamed = self.rename_unsaved(first, name)?;
                        types = vec![renamed.clone()];
                        renamed
                    } else {
                        let added = self.insert_type(name)?;
                        types.push(added.clone());
                        added
                    }
                }
            };
            if spare.as_ref().is_some_and(|first| first.id == kind.id) {
                spare = None;
            }
            let mut summary = ImportSummary {
                kind,
                added: 0,
                updated: 0,
                unchanged: 0,
                report: calendar.report,
            };
            for event in &calendar.events {
                let note = if let Some(first) = imported_in.get(&event.uid) {
                    format!("it is also in {}; imported there only", first.as_str())
                } else {
                    imported_in.insert(event.uid.clone(), summary.kind.name.clone());
                    match self.upsert(event, summary.kind.id, &mut known, &gone)? {
                        Upsert::Added => {
                            summary.added = summary.added.saturating_add(1);
                            continue;
                        }
                        Upsert::Updated => {
                            summary.updated = summary.updated.saturating_add(1);
                            continue;
                        }
                        Upsert::Unchanged => {
                            summary.unchanged = summary.unchanged.saturating_add(1);
                            continue;
                        }
                        Upsert::Deleted => "it was deleted in caldr, so it stays deleted".to_owned(),
                        Upsert::Unreadable => "the event it matches in caldr cannot be read by this version, so it was left as it is".to_owned(),
                        Upsert::Refused(reason) => {
                            format!("it could not be updated ({reason}), so it was left as it is")
                        }
                    }
                };
                summary.report.push(ReportLine {
                    uid: Some(event.uid.clone()),
                    summary: Some(event.title.as_str().to_owned()),
                    line: None,
                    what: "the event".to_owned(),
                    why: note,
                });
            }
            summaries.push(summary);
        }
        self.save_if_changed()?;
        Ok(summaries)
    }

    /// `kind` renamed to `name`, without saving.
    fn rename_unsaved(&mut self, mut kind: Type, name: TypeName) -> Result<Type, StoreError> {
        let key = kind.id.to_string();
        let (_, map) = self.type_map(kind.id, &key)?;
        reconcile_prop(&mut self.doc, &map, NAME, name.as_str())?;
        kind.name = name;
        Ok(kind)
    }

    /// The existing type most of `calendar`'s events already imported are in: the calendar's type
    /// after a rename in caldr.
    fn usual_type(
        &self,
        calendar: &CalendarImport,
        known: &HashMap<String, EventId>,
        types: &[Type],
    ) -> Result<Option<Type>, StoreError> {
        let Some(events) = events_map(&self.doc)? else {
            return Ok(None);
        };
        let latest = self.latest();
        let mut counts: HashMap<TypeId, usize> = HashMap::new();
        for imported in &calendar.events {
            let Some(id) = known.get(&imported.uid) else {
                continue;
            };
            let Some(map) = map_at(&self.doc, &events, &id.to_string())? else {
                continue;
            };
            if let Some(type_id) = read_string(&self.doc, latest, &map, TYPE_ID)?
                .and_then(|text| TypeId::parse(&text).ok())
            {
                *counts.entry(type_id).or_default() += 1;
            }
        }
        Ok(types
            .iter()
            .filter_map(|kind| counts.get(&kind.id).map(|count| (*count, kind)))
            .max_by_key(|(count, _)| *count)
            .map(|(_, kind)| kind.clone()))
    }

    /// Each type (or only `type_id`), in display order, as an `.ics` calendar named after it with
    /// times written in `home` where they have no zone, stamped `now`. Deleted events are left out.
    pub fn export(
        &self,
        type_id: Option<TypeId>,
        home: &TimeZoneName,
        now: Timestamp,
    ) -> Result<Vec<TypeExport>, StoreError> {
        let types: Vec<Type> = self
            .list_types()?
            .into_iter()
            .filter(|kind| type_id.is_none_or(|id| kind.id == id))
            .collect();
        if let Some(id) = type_id
            && types.is_empty()
        {
            return Err(StoreError::NoSuchType { id });
        }
        let mut by_type: HashMap<TypeId, Vec<(Event, Option<String>)>> = HashMap::new();
        if let Some(events) = events_map(&self.doc)? {
            let latest = self.latest();
            for item in self.doc.map_range(&events, ..) {
                let ValueRef::Object(ObjType::Map) = item.value else {
                    continue;
                };
                let Ok(id) = EventId::parse(&item.key) else {
                    continue;
                };
                // An event this build cannot read does not show in the calendar either.
                let Ok(event) = read_event(&self.doc, latest, &events, id) else {
                    continue;
                };
                if event.deleted_at.is_some() || type_id.is_some_and(|only| event.type_id != only) {
                    continue;
                }
                let uid = read_string(&self.doc, latest, &item.id(), ICS_UID)?;
                by_type.entry(event.type_id).or_default().push((event, uid));
            }
        }
        Ok(types
            .into_iter()
            .map(|kind| {
                let mut events = by_type.remove(&kind.id).unwrap_or_default();
                // Stable files: the same document exports the same text.
                events.sort_by_key(|(event, _)| event.id.to_string());
                let exported: Vec<ExportEvent<'_>> = events
                    .iter()
                    .map(|(event, uid)| ExportEvent {
                        event,
                        ics_uid: uid.as_deref(),
                        type_default: kind.default_reminder,
                    })
                    .collect();
                let calendar = caldr_ics::export_events(
                    &exported,
                    kind.name.as_str(),
                    home,
                    now,
                    self.zones.as_ref(),
                );
                TypeExport {
                    text: caldr_ics::write(&calendar),
                    name: kind.name,
                }
            })
            .collect())
    }

    /// Every imported event by its `UID`, deleted ones too, except those of a deleted type (`gone`,
    /// type keys): a calendar whose type was deleted comes in afresh. Reads only each event's
    /// `ics_uid` and type.
    fn imported_uids(
        &self,
        gone: &HashSet<String>,
    ) -> Result<HashMap<String, EventId>, StoreError> {
        let Some(events) = events_map(&self.doc)? else {
            return Ok(HashMap::new());
        };
        let latest = self.latest();
        let mut uids = HashMap::new();
        for item in self.doc.map_range(&events, ..) {
            let ValueRef::Object(ObjType::Map) = item.value else {
                continue;
            };
            let Ok(id) = EventId::parse(&item.key) else {
                continue;
            };
            if read_string(&self.doc, latest, &item.id(), TYPE_ID)?
                .is_some_and(|kind| gone.contains(&kind))
            {
                continue;
            }
            if let Some(uid) = read_string(&self.doc, latest, &item.id(), ICS_UID)? {
                uids.insert(uid, id);
            }
        }
        Ok(uids)
    }

    /// Adds `imported` as an event of `type_id`, or writes what differs into the event it matches;
    /// the caller saves.
    fn upsert(
        &mut self,
        imported: &ImportedEvent,
        type_id: TypeId,
        known: &mut HashMap<String, EventId>,
        gone: &HashSet<String>,
    ) -> Result<Upsert, StoreError> {
        let events = self.map_at_root(EVENTS)?;
        let seen = fingerprint(imported);
        let found = match known.get(&imported.uid) {
            Some(id) => Some(*id),
            None => match caldr_event_id(&imported.uid) {
                Some(id) => map_at(&self.doc, &events, &id.to_string())?
                    .map(|event| read_string(&self.doc, self.latest(), &event, TYPE_ID))
                    .transpose()?
                    .filter(|kind| !kind.as_ref().is_some_and(|kind| gone.contains(kind)))
                    .map(|_| id),
                None => None,
            },
        };
        let Some(id) = found else {
            let id = EventId::new(Uuid::new_v4());
            write_new_event(&mut self.doc, &events, id, &imported.new_event(type_id))?;
            let event = map_at(&self.doc, &events, &id.to_string())?
                .ok_or(StoreError::NoSuchEvent { id })?;
            self.doc.put(&event, ICS_UID, imported.uid.as_str())?;
            self.doc.put(&event, ICS_SEEN, seen)?;
            self.reindex(&events, id)?;
            known.insert(imported.uid.clone(), id);
            return Ok(Upsert::Added);
        };
        let event = match read_event(&self.doc, self.latest(), &events, id) {
            Ok(event) => event,
            Err(StoreError::InvalidEvent { .. }) => return Ok(Upsert::Unreadable),
            Err(error) => return Err(error),
        };
        if event.deleted_at.is_some() {
            return Ok(Upsert::Deleted);
        }
        let map =
            map_at(&self.doc, &events, &id.to_string())?.ok_or(StoreError::NoSuchEvent { id })?;
        if read_string(&self.doc, self.latest(), &map, ICS_SEEN)?.as_deref() == Some(seen.as_str())
        {
            return Ok(Upsert::Unchanged);
        }
        let change = differences(&event, imported);
        let changed = change != EventChange::default();
        if changed {
            // As an edit of the whole series: a new start moves its overrides and check-offs along.
            match edit_series(&event, change) {
                Ok(edit) => self.apply(id, edit)?,
                Err(reason) => return Ok(Upsert::Refused(reason.to_string())),
            }
        }
        let moved = read_event(&self.doc, self.latest(), &events, id)?;
        let overrides = changed_overrides(&moved, imported);
        let latest = Latest::new(&self.times, (self.clock)());
        for (key, changed) in &overrides {
            write_override(&mut self.doc, latest, &map, *key, changed)?;
        }
        self.doc.put(&map, ICS_SEEN, seen)?;
        self.reindex(&events, id)?;
        Ok(if changed || !overrides.is_empty() {
            Upsert::Updated
        } else {
            Upsert::Unchanged
        })
    }
}

/// What the file said of an event, as a 64-bit FNV-1a hash of its imported fields (not its `UID`):
/// the same means the file has not changed it since it was last imported.
fn fingerprint(imported: &ImportedEvent) -> String {
    let ImportedEvent {
        uid: _,
        title,
        when,
        repeat,
        end,
        location,
        description,
        overrides,
        reminder,
    } = imported;
    let fields = format!(
        "{title:?}{when:?}{repeat:?}{end:?}{location:?}{description:?}{overrides:?}{reminder:?}"
    );
    let hash = fields
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

/// The type name for a calendar called `name`: shortened to what a type name may hold.
fn type_name(name: Option<&str>) -> TypeName {
    let name: String = name
        .unwrap_or_default()
        .trim()
        .chars()
        .take(TypeName::MAX_CHARS as usize)
        .collect();
    TypeName::parse(&name)
        .or_else(|_| TypeName::parse(UNNAMED))
        .unwrap_or_else(|_| unreachable!("{UNNAMED:?} is a valid type name"))
}

/// The fields of `event` that differ from `imported`. A place with the same label is the same place,
/// so coordinates found in caldr are kept; the type and whether occurrences can be checked off stay
/// caldr's (unless the repeat decides it).
fn differences(event: &Event, imported: &ImportedEvent) -> EventChange {
    let (end, completable) = settle_series(&imported.repeat, imported.end, event.completable);
    let label = |place: &Option<Place>| place.as_ref().map(|place| place.label.clone());
    EventChange {
        type_id: None,
        title: (event.title != imported.title).then(|| imported.title.clone()),
        when: (event.when != imported.when).then(|| imported.when.clone()),
        repeat: (event.repeat != imported.repeat).then(|| imported.repeat.clone()),
        end: (event.end != end).then_some(end),
        completable: (event.completable != completable).then_some(completable),
        location: (label(&event.location) != label(&imported.location))
            .then(|| imported.location.clone()),
        description: (event.description != imported.description)
            .then(|| imported.description.clone()),
        reminder: (event.reminder != imported.reminder).then_some(imported.reminder),
    }
}

/// The file's overrides that would change `event`'s.
fn changed_overrides(event: &Event, imported: &ImportedEvent) -> Vec<(OccurrenceKey, Override)> {
    imported
        .overrides
        .iter()
        .filter(|(key, changed)| {
            let current = event.overrides.get(key).cloned().unwrap_or_default();
            merged(&current, changed) != current
        })
        .map(|(key, changed)| (*key, changed.clone()))
        .collect()
}

/// `current` with the fields `changed` sets written over it, as the store writes an override.
fn merged(current: &Override, changed: &Override) -> Override {
    Override {
        cancelled: current.cancelled || changed.cancelled,
        title: changed.title.clone().or_else(|| current.title.clone()),
        type_id: changed.type_id.or(current.type_id),
        when: changed.when.clone().or_else(|| current.when.clone()),
        location: changed
            .location
            .clone()
            .or_else(|| current.location.clone()),
        description: changed
            .description
            .clone()
            .or_else(|| current.description.clone()),
    }
}

#[cfg(test)]
mod tests;
