//! Calendars read from `.ics` files brought into the document, and types written out as `.ics` text.
//!
//! An imported event keeps the `UID` it came with under `ics_uid`, so importing the same file again
//! finds it and changes only what differs instead of adding it twice. Events made in caldr export as
//! `<id>@caldr` and are found again by that id.

use std::collections::HashMap;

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
use crate::{NAME, Store, StoreError};

/// The `UID` an event was imported under.
const ICS_UID: &str = "ics_uid";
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
    /// file does not mention left as they are. An event deleted in caldr stays deleted; a `UID` met
    /// in an earlier calendar of the same import is imported there only. Into a fresh install, the
    /// first calendar needing a new type takes over the untouched first type instead, renamed after
    /// it. Saves at the end when the document differs from the file, also after an earlier save
    /// failed.
    pub fn import(
        &mut self,
        calendars: Vec<CalendarImport>,
    ) -> Result<Vec<ImportSummary>, StoreError> {
        let mut types = self.list_types()?;
        let mut spare = self.untouched_first_type(&types)?;
        let mut known = self.imported_uids()?;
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
                    match self.upsert(event, summary.kind.id, &mut known)? {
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
        let mut counts: HashMap<TypeId, usize> = HashMap::new();
        for imported in &calendar.events {
            let Some(id) = known.get(&imported.uid) else {
                continue;
            };
            let Some(map) = map_at(&self.doc, &events, &id.to_string())? else {
                continue;
            };
            if let Some(type_id) =
                read_string(&self.doc, &map, TYPE_ID)?.and_then(|text| TypeId::parse(&text).ok())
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
            for item in self.doc.map_range(&events, ..) {
                let ValueRef::Object(ObjType::Map) = item.value else {
                    continue;
                };
                let Ok(id) = EventId::parse(&item.key) else {
                    continue;
                };
                // An event this build cannot read does not show in the calendar either.
                let Ok(event) = read_event(&self.doc, &events, id) else {
                    continue;
                };
                if event.deleted_at.is_some() || type_id.is_some_and(|only| event.type_id != only) {
                    continue;
                }
                let uid = read_string(&self.doc, &item.id(), ICS_UID)?;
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

    /// Every imported event by its `UID`, deleted ones too; reads only each event's `ics_uid`.
    fn imported_uids(&self) -> Result<HashMap<String, EventId>, StoreError> {
        let Some(events) = events_map(&self.doc)? else {
            return Ok(HashMap::new());
        };
        let mut uids = HashMap::new();
        for item in self.doc.map_range(&events, ..) {
            let ValueRef::Object(ObjType::Map) = item.value else {
                continue;
            };
            let Ok(id) = EventId::parse(&item.key) else {
                continue;
            };
            if let Some(uid) = read_string(&self.doc, &item.id(), ICS_UID)? {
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
    ) -> Result<Upsert, StoreError> {
        let events = self.map_at_root(EVENTS)?;
        let seen = fingerprint(imported);
        let found = match known.get(&imported.uid) {
            Some(id) => Some(*id),
            None => match caldr_event_id(&imported.uid) {
                Some(id) if map_at(&self.doc, &events, &id.to_string())?.is_some() => Some(id),
                _ => None,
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
        let event = match read_event(&self.doc, &events, id) {
            Ok(event) => event,
            Err(StoreError::InvalidEvent { .. }) => return Ok(Upsert::Unreadable),
            Err(error) => return Err(error),
        };
        if event.deleted_at.is_some() {
            return Ok(Upsert::Deleted);
        }
        let map =
            map_at(&self.doc, &events, &id.to_string())?.ok_or(StoreError::NoSuchEvent { id })?;
        if read_string(&self.doc, &map, ICS_SEEN)?.as_deref() == Some(seen.as_str()) {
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
        let moved = read_event(&self.doc, &events, id)?;
        let overrides = changed_overrides(&moved, imported);
        for (key, changed) in &overrides {
            write_override(&mut self.doc, &map, *key, changed)?;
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
mod tests {
    use caldr_core::{
        DayRange, EventInput, EventPatch, GridView, Repeat, Rule, TimeZoneName, WhenInput, Zones,
    };
    use caldr_ics::{import_calendar, parse};
    use jiff::civil::{Weekday, date};
    use jiff::tz::TimeZone;

    use super::*;
    use crate::tests::{TestZones, open};

    const PERSONAL: &str = include_str!("../../ics/tests/data/you@gmail.com.ics");
    const KIDS: &str =
        include_str!("../../ics/tests/data/c_8f3a0e1b2c@group.calendar.google.com.ics");
    const HOME: &str = "Europe/Amsterdam";

    fn home() -> TimeZone {
        TestZones.get(&TimeZoneName::new(HOME)).unwrap()
    }

    fn read(text: &str) -> CalendarImport {
        import_calendar(&parse(text).unwrap(), &TimeZoneName::new(HOME), &TestZones)
    }

    fn google() -> Vec<CalendarImport> {
        vec![read(PERSONAL), read(KIDS)]
    }

    fn counts(summaries: &[ImportSummary]) -> Vec<(&str, u32, u32, u32)> {
        summaries
            .iter()
            .map(|s| (s.kind.name.as_str(), s.added, s.updated, s.unchanged))
            .collect()
    }

    fn week_of(day: jiff::civil::Date) -> DayRange {
        GridView::Week.range(day, Weekday::Monday)
    }

    fn titles(store: &Store, range: DayRange) -> Vec<String> {
        let mut titles: Vec<_> = store
            .occurrences(range, &home(), Timestamp::UNIX_EPOCH)
            .unwrap()
            .into_iter()
            .map(|occurrence| occurrence.title.as_str().to_owned())
            .collect();
        titles.sort();
        titles
    }

    #[test]
    fn importing_the_same_export_twice_adds_and_changes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut store = open(&path);
        let calendars = google();
        let sizes: Vec<u32> = calendars
            .iter()
            .map(|c| u32::try_from(c.events.len()).unwrap())
            .collect();
        let first = store.import(calendars).unwrap();
        assert_eq!(
            counts(&first),
            [("Personal", sizes[0], 0, 0), ("Kids", sizes[1], 0, 0)]
        );
        let week = ["Swimming", "Swimming", "Yoga", "Yoga"];
        assert_eq!(titles(&store, week_of(date(2026, 1, 5))), week);

        let mut reopened = open(&path);
        let bytes = std::fs::read(&path).unwrap();
        let again = reopened.import(google()).unwrap();
        assert_eq!(
            counts(&again),
            [("Personal", 0, 0, sizes[0]), ("Kids", 0, 0, sizes[1])]
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes, "nothing to save");
        let types: Vec<_> = reopened
            .list_types()
            .unwrap()
            .into_iter()
            .map(|kind| kind.name.as_str().to_owned())
            .collect();
        assert_eq!(types, ["Kids", "Personal"]);
        assert_eq!(titles(&reopened, week_of(date(2026, 1, 5))), week);
    }

    #[test]
    fn a_changed_file_updates_the_events_in_place() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        store.import(vec![read(PERSONAL)]).unwrap();
        let before = store.imported_uids().unwrap();
        let changed = PERSONAL.replace("SUMMARY:Trip to the coast", "SUMMARY:Trip to the sea");
        let summary = store.import(vec![read(&changed)]).unwrap();
        assert_eq!(summary[0].updated, 1);
        assert_eq!(summary[0].added, 0);
        assert_eq!(store.imported_uids().unwrap(), before, "same events");
        assert!(titles(&store, week_of(date(2026, 7, 20))).contains(&"Trip to the sea".to_owned()));
    }

    #[test]
    fn a_fresh_install_lends_its_untouched_first_type_to_the_first_calendar() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        let first = store.add_first_type().unwrap().unwrap();
        let summaries = store.import(vec![read(KIDS), read(KIDS)]).unwrap();
        assert_eq!(summaries[0].kind.id, first.id);
        assert_eq!(summaries[0].kind.name.as_str(), "Kids");
        assert_eq!(store.list_types().unwrap(), [summaries[0].kind.clone()]);

        let folder = tempfile::tempdir().unwrap();
        let mut touched = open(folder.path().join("caldr.automerge"));
        let first = touched.add_first_type().unwrap().unwrap();
        touched
            .update_type(
                first.id,
                crate::TypeChange {
                    name: None,
                    color: Some(caldr_core::Color::Teal),
                    default_reminder: None,
                },
            )
            .unwrap();
        let summaries = touched.import(vec![read(KIDS)]).unwrap();
        assert_ne!(summaries[0].kind.id, first.id);
        assert_eq!(touched.list_types().unwrap().len(), 2);
    }

    #[test]
    fn a_calendar_goes_into_the_type_of_its_name() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        let personal = store
            .add_type(TypeName::parse("personal").unwrap())
            .unwrap();
        let mut nameless = read(KIDS);
        nameless.name = None;
        let mut long = read(KIDS);
        long.name = Some("x".repeat(100));
        long.events.clear();
        let summaries = store.import(vec![read(PERSONAL), nameless, long]).unwrap();
        assert_eq!(summaries[0].kind, personal);
        assert_eq!(summaries[1].kind.name.as_str(), UNNAMED);
        assert_ne!(summaries[1].kind.color, personal.color);
        assert_eq!(summaries[2].kind.name.as_str(), "x".repeat(80));
        assert_eq!(store.list_types().unwrap().len(), 3);
    }

    #[test]
    fn an_event_deleted_in_caldr_stays_deleted() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        store.import(vec![read(PERSONAL)]).unwrap();
        let dentist = store.imported_uids().unwrap()["9p0dentist000000000000000@google.com"];
        store.delete_event(dentist, Timestamp::UNIX_EPOCH).unwrap();
        let summary = store.import(vec![read(PERSONAL)]).unwrap();
        assert_eq!(summary[0].added, 0);
        let line = summary[0].report.last().unwrap();
        assert!(line.summary.as_deref().unwrap().starts_with("Zahnärztin"));
        assert_eq!(line.why, "it was deleted in caldr, so it stays deleted");
        assert_eq!(
            titles(&store, week_of(date(2026, 11, 26))),
            Vec::<String>::new()
        );
    }

    #[test]
    fn caldrs_own_export_imports_back_onto_the_same_events() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let when = WhenInput::Timed {
            date: "2026-11-26".to_owned(),
            time: "09:00".to_owned(),
            zone: HOME.to_owned(),
            duration: 30,
        };
        let new = |title: &str, repeat: Option<Repeat>| {
            EventInput {
                type_id: Some(work.id),
                title: title.to_owned(),
                when: when.clone(),
                repeat,
                end: None,
                completable: None,
                location: "Office".to_owned(),
                location_lat_lon: None,
                description: "Bring notes".to_owned(),
                reminder: None,
            }
            .check(&TestZones)
            .unwrap()
        };
        let standup = store
            .add_event(new(
                "Standup",
                Some(Repeat::Rule(Rule::every(caldr_core::Freq::Week, 1))),
            ))
            .unwrap();
        store.add_event(new("Review", None)).unwrap();
        // Imported events export under their own UID and come back onto themselves too.
        store.import(vec![read(KIDS)]).unwrap();

        let exported = store
            .export(None, &TimeZoneName::new(HOME), Timestamp::UNIX_EPOCH)
            .unwrap();
        let names: Vec<_> = exported.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Kids", "Work"]);
        let calendars: Vec<_> = exported.iter().map(|e| read(&e.text)).collect();
        let kids_events = u32::try_from(read(KIDS).events.len()).unwrap();
        let again = store.import(calendars.clone()).unwrap();
        assert_eq!(
            counts(&again),
            [("Kids", 0, 0, kids_events), ("Work", 0, 0, 2)]
        );

        // The file has not changed since: caldr's own edit survives importing it again.
        let renamed = EventPatch {
            title: Some("Daily standup".to_owned()),
            ..EventPatch::default()
        }
        .check(&TestZones)
        .unwrap();
        store.update_event(standup.id, renamed).unwrap();
        let kept = store.import(calendars).unwrap();
        assert_eq!(counts(&kept)[1], ("Work", 0, 0, 2));
        assert_eq!(
            titles(&store, week_of(date(2026, 11, 26))),
            ["Daily standup", "Review", "Swimming", "Swimming"]
        );

        let only_work = store
            .export(
                Some(work.id),
                &TimeZoneName::new(HOME),
                Timestamp::UNIX_EPOCH,
            )
            .unwrap();
        assert_eq!(only_work.len(), 1);
        assert!(
            only_work[0]
                .text
                .contains(&caldr_ics::caldr_uid(standup.id))
        );
    }

    #[test]
    fn a_file_is_read_by_what_it_holds_and_named_after_itself_when_nameless() {
        let home = TimeZoneName::new(HOME);
        let nameless = PERSONAL.replace("X-WR-CALNAME:Personal\n", "");
        assert!(nameless.len() < PERSONAL.len(), "the name was taken out");
        let file = read_calendar_file(
            nameless.as_bytes(),
            Some("/tmp/Family.ics"),
            &home,
            &TestZones,
        )
        .unwrap();
        assert_eq!(file.calendars[0].name.as_deref(), Some("Family"));
        let unnamed = read_calendar_file(nameless.as_bytes(), None, &home, &TestZones).unwrap();
        assert_eq!(unnamed.calendars[0].name, None);

        for not_a_calendar in [&b""[..], b"hello", b"\xff\xfe\x00", b"PK\x03\x04truncated"] {
            let read = read_calendar_file(not_a_calendar, Some("x.ics"), &home, &TestZones);
            assert!(
                matches!(
                    read,
                    Err(FileError::NotACalendar | FileError::Unreadable(_))
                ),
                "{not_a_calendar:?}"
            );
        }
        assert_eq!(
            read_calendar_file(b"hello", None, &home, &TestZones),
            Err(FileError::NotACalendar)
        );
        assert_eq!(stem("export/you@gmail.com.ics"), "you@gmail.com");
    }

    #[test]
    fn a_series_moved_in_the_file_takes_its_check_offs_along() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
        let standup = store
            .add_event(
                EventInput {
                    type_id: Some(work.id),
                    title: "Standup".to_owned(),
                    when: WhenInput::Timed {
                        date: "2026-11-26".to_owned(),
                        time: "09:00".to_owned(),
                        zone: HOME.to_owned(),
                        duration: 30,
                    },
                    repeat: Some(Repeat::Rule(Rule::every(caldr_core::Freq::Week, 1))),
                    end: None,
                    completable: Some(true),
                    location: String::new(),
                    location_lat_lon: None,
                    description: String::new(),
                    reminder: None,
                }
                .check(&TestZones)
                .unwrap(),
            )
            .unwrap();
        let second = OccurrenceKey::new(date(2026, 12, 3).at(9, 0, 0, 0));
        store
            .complete_occurrence(standup.id, second, Timestamp::UNIX_EPOCH, &home())
            .unwrap();
        let exported = store
            .export(
                Some(work.id),
                &TimeZoneName::new(HOME),
                Timestamp::UNIX_EPOCH,
            )
            .unwrap();
        let moved = exported[0].text.replace(":20261126T09", ":20261126T10");
        assert_ne!(moved, exported[0].text, "the start moved");
        let summary = store.import(vec![read(&moved)]).unwrap();
        assert_eq!(counts(&summary), [("Work", 0, 1, 0)]);
        let week = store
            .occurrences(week_of(date(2026, 12, 3)), &home(), Timestamp::UNIX_EPOCH)
            .unwrap();
        assert_eq!(week.len(), 1);
        assert_eq!(week[0].start, date(2026, 12, 3).at(10, 0, 0, 0));
        assert!(week[0].completed, "the check-off moved with its occurrence");
    }

    #[test]
    fn a_uid_in_two_calendars_of_one_import_goes_into_the_first() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        let mut copy = read(PERSONAL);
        copy.name = Some("Shared".to_owned());
        let events = copy.events.len();
        let summaries = store.import(vec![read(PERSONAL), copy]).unwrap();
        assert_eq!(summaries[1].added + summaries[1].unchanged, 0);
        let notes: Vec<_> = summaries[1]
            .report
            .iter()
            .filter(|line| line.why == "it is also in Personal; imported there only")
            .collect();
        assert_eq!(notes.len(), events);
        assert_eq!(notes[0].what, "the event");
    }

    #[test]
    fn a_renamed_type_keeps_receiving_its_calendar() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = open(folder.path().join("caldr.automerge"));
        let first = store.import(vec![read(PERSONAL)]).unwrap();
        let me = store
            .update_type(
                first[0].kind.id,
                crate::TypeChange {
                    name: Some(TypeName::parse("Me").unwrap()),
                    ..crate::TypeChange::default()
                },
            )
            .unwrap();
        let again = store.import(vec![read(PERSONAL)]).unwrap();
        assert_eq!(again[0].kind, me);
        assert_eq!(store.list_types().unwrap(), [me]);
    }

    #[test]
    fn an_import_whose_save_failed_is_saved_by_the_next() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("later").join("caldr.automerge");
        let mut store = open(&path);
        assert!(matches!(
            store.import(vec![read(PERSONAL)]),
            Err(StoreError::Write { .. })
        ));
        std::fs::create_dir(folder.path().join("later")).unwrap();
        let again = store.import(vec![read(PERSONAL)]).unwrap();
        assert_eq!(again[0].added, 0, "already in the document");
        let reopened = open(&path);
        assert_eq!(reopened.list_types().unwrap().len(), 1);
        assert_eq!(
            titles(&reopened, week_of(date(2026, 7, 20))),
            ["Trip to the coast"]
        );
    }
}
