//! A read [`Calendar`] to caldr's events: what the store imports, keyed by `UID`, with a report of
//! everything not kept as written.

mod cycle;
mod fields;
mod repeat;
mod series;
mod time;
mod uid;

use std::collections::{BTreeMap, HashMap, HashSet};

use caldr_core::{
    End, NewEvent, OccurrenceKey, Override, Place, ReminderSetting, Repeat, TimeZoneName, Title,
    TypeId, When, Zones, settle_series,
};
use jiff::tz::TimeZone;

use self::cycle::CycleTag;
use crate::{Calendar, Event as IcsEvent, Skipped};

/// One calendar read for caldr.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarImport {
    /// `X-WR-CALNAME`, trimmed; `None` when absent or blank (the caller falls back to the file
    /// name).
    pub name: Option<String>,
    /// In file order; each `uid` once.
    pub events: Vec<ImportedEvent>,
    /// Everything not kept as written, in the order it was met.
    pub report: Vec<ReportLine>,
}

/// One event as the store upserts it: matched to an existing event by `uid`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedEvent {
    /// The `UID`, unique within the import. An extra date (`RDATE`) and a changed occurrence whose
    /// series is missing get `<UID>/<original start>`, so a re-import finds them again.
    pub uid: String,
    pub title: Title,
    pub when: When,
    pub repeat: Repeat,
    pub end: End,
    pub location: Option<Place>,
    pub description: String,
    /// Moved, changed and cancelled occurrences, by original start.
    pub overrides: BTreeMap<OccurrenceKey, Override>,
    /// The event's `VALARM` as its own reminder. caldr's own export says when the reminder
    /// follows the type or is off; otherwise no `VALARM` (Google writes none for events following
    /// the calendar's default), or one that cannot be kept, follows the type.
    pub reminder: ReminderSetting,
}

impl ImportedEvent {
    /// The event's fields for a new event of type `type_id`; nothing is checked off.
    #[must_use]
    pub fn new_event(&self, type_id: TypeId) -> NewEvent {
        let (end, completable) = settle_series(&self.repeat, self.end, false);
        NewEvent {
            type_id,
            title: self.title.clone(),
            when: self.when.clone(),
            repeat: self.repeat.clone(),
            end,
            completable,
            location: self.location.clone(),
            description: self.description.clone(),
            reminder: self.reminder,
            overrides: self.overrides.clone(),
            completions: BTreeMap::new(),
        }
    }
}

/// Something not kept as written, in plain words for the import report.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReportLine {
    /// The event's `UID`; `None` for the calendar itself.
    pub uid: Option<String>,
    /// The event's `SUMMARY`, to name it in the report.
    pub summary: Option<String>,
    /// Line in the file, when the note is about one line.
    pub line: Option<usize>,
    /// The property, component or occurrence concerned (`RRULE`, `VTODO`, `RDATE 2026-03-02`).
    pub what: String,
    /// What happened to it, and why.
    pub why: String,
}

/// Maps a read calendar to caldr's events. Times in UTC or with no zone are read in the
/// calendar's `X-WR-TIMEZONE` when this device knows it, else in `home`.
pub fn import_calendar(
    calendar: &Calendar,
    home: &TimeZoneName,
    zones: &(impl Zones + ?Sized),
) -> CalendarImport {
    let mut import = Importer::new(calendar, home, zones);
    for skipped in &calendar.skipped {
        import.skipped(&Who::default(), skipped);
    }
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Group<'_>> = HashMap::new();
    for event in &calendar.events {
        let uid = import.uid(event);
        let who = Who::of(event, &uid);
        for skipped in &event.skipped {
            import.skipped(&who, skipped);
        }
        let group = groups.entry(uid.clone()).or_insert_with(|| {
            order.push(uid);
            Group::default()
        });
        if event.recurrence_id.is_some() {
            group.changes.push(event);
        } else if group.master.is_none() {
            group.master = Some(event);
        } else {
            import.note(
                &who,
                "UID",
                "another event in the file has the same UID; only the first was imported",
            );
        }
    }
    let mut built = Vec::new();
    for uid in &order {
        if let Some(group) = groups.remove(uid) {
            import.group(uid, &group, &mut built);
        }
    }
    let events = import.regroup_cycles(built);
    CalendarImport {
        name: calendar
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned),
        events,
        report: import.report,
    }
}

/// The events of one `UID`: the series (or single event) and its changed occurrences.
#[derive(Default)]
struct Group<'a> {
    master: Option<&'a IcsEvent>,
    changes: Vec<&'a IcsEvent>,
}

/// Names an event in the report.
#[derive(Clone, Default)]
struct Who {
    uid: Option<String>,
    summary: Option<String>,
}

impl Who {
    fn of(event: &IcsEvent, uid: &str) -> Self {
        Self {
            uid: Some(uid.to_owned()),
            summary: event.summary.clone(),
        }
    }
}

struct Built {
    event: ImportedEvent,
    cycle: Option<CycleTag>,
}

struct Importer<'z, Z: Zones + ?Sized> {
    zones: &'z Z,
    /// The calendar's zone: for times in UTC or with no zone.
    zone: TimeZoneName,
    tz: TimeZone,
    report: Vec<ReportLine>,
    reported: HashSet<ReportLine>,
}

impl<'z, Z: Zones + ?Sized> Importer<'z, Z> {
    fn new(calendar: &Calendar, home: &TimeZoneName, zones: &'z Z) -> Self {
        let named = calendar.time_zone.as_deref().map(TimeZoneName::new);
        let (zone, unknown) = match named {
            Some(name) if zones.get(&name).is_some() => (name, None),
            Some(name) => (home.clone(), Some(name)),
            None => (home.clone(), None),
        };
        let mut import = Self {
            zones,
            tz: zones.get(&zone).unwrap_or(TimeZone::UTC),
            zone,
            report: Vec::new(),
            reported: HashSet::new(),
        };
        if let Some(name) = unknown {
            let why = format!(
                "\"{}\" is not a time zone this device knows; times without a zone were read in {}",
                name.as_str(),
                home.as_str()
            );
            import.note(&Who::default(), "X-WR-TIMEZONE", &why);
        }
        import
    }

    fn push(&mut self, line: ReportLine) {
        if self.reported.insert(line.clone()) {
            self.report.push(line);
        }
    }

    fn note(&mut self, who: &Who, what: impl Into<String>, why: impl Into<String>) {
        self.push(ReportLine {
            uid: who.uid.clone(),
            summary: who.summary.clone(),
            line: None,
            what: what.into(),
            why: why.into(),
        });
    }

    /// A note from the syntax layer. Properties the import never keeps, even when valid, are left
    /// out: a broken one loses nothing, and a feed writing every `DTSTAMP` without its `Z` would
    /// otherwise fill the report with a line per event.
    fn skipped(&mut self, who: &Who, skipped: &Skipped) {
        if NEVER_KEPT.contains(&skipped.property.as_str()) {
            return;
        }
        self.push(ReportLine {
            uid: who.uid.clone(),
            summary: who.summary.clone(),
            line: Some(skipped.line),
            what: skipped.property.clone(),
            why: format!("not imported: {}", skipped.reason),
        });
    }
}

/// When a file or an event was written and how often it changed: the store keeps none of them.
const NEVER_KEPT: [&str; 3] = ["DTSTAMP", "LAST-MODIFIED", "SEQUENCE"];
