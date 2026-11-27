//! A read [`Calendar`] to caldr's events: what the store imports, keyed by `UID`, with a report of
//! everything not kept as written.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use caldr_core::{
    ByWeekday, Days, End, Freq, MAX_DAYS, Minutes, NewEvent, OccurrenceKey, Override, Place,
    Reminder, ReminderSetting, Repeat, Rule, TimeZoneName, Title, TypeId, Weekday, When, Zones,
    settle_series,
};
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Span, SpanFieldwise, Timestamp};

use crate::caldr::{
    AFTER_COMPLETED, CYCLE, REMINDER, REMINDER_DEFAULT, REMINDER_NONE, SERIES, UTC, is_occurrence,
    key_of, on_date, parse_pattern, when_at,
};
use crate::value::{format_date, format_date_time, format_utc};
use crate::{
    Calendar, End as IcsEnd, Event as IcsEvent, Freq as IcsFreq, RRule, Related, RuleEnd, Skipped,
    Status, TimeValue, Trigger, Until,
};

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

/// A part of a cycle caldr exported, read from its `X-CALDR-*` properties.
#[derive(Clone)]
struct CycleTag {
    base: String,
    position: u32,
    pattern: Vec<bool>,
}

struct Built {
    event: ImportedEvent,
    cycle: Option<CycleTag>,
}

/// A series read, before its changed occurrences are attached.
struct Master {
    event: ImportedEvent,
    who: Who,
    /// Extra dates (`RDATE`) by start, with their changes.
    extras: BTreeMap<OccurrenceKey, Override>,
    cycle: Option<CycleTag>,
    trigger: Option<Trigger>,
}

/// Where an event starts, its zone settled.
enum Start {
    AllDay(Date),
    Timed(DateTime, TimeZoneName),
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

    fn skipped(&mut self, who: &Who, skipped: &Skipped) {
        self.push(ReportLine {
            uid: who.uid.clone(),
            summary: who.summary.clone(),
            line: Some(skipped.line),
            what: skipped.property.clone(),
            why: format!("not imported: {}", skipped.reason),
        });
    }

    /// The event's `UID`, or one made from its title and start, so a re-import makes the same.
    fn uid(&mut self, event: &IcsEvent) -> String {
        if let Some(uid) = event
            .uid
            .as_deref()
            .map(str::trim)
            .filter(|uid| !uid.is_empty())
        {
            return uid.to_owned();
        }
        let mut hash = Fnv1a::default();
        hash.add(event.summary.as_deref().unwrap_or_default());
        for value in [&event.start, &event.recurrence_id].into_iter().flatten() {
            hash.add(&value_text(value));
        }
        let uid = format!("{:016x}@caldr-import", hash.0);
        let who = Who {
            uid: None,
            summary: event.summary.clone(),
        };
        self.note(
            &who,
            "UID",
            "it has none; one was made from its title and start, so importing the file again finds it",
        );
        uid
    }

    fn group(&mut self, uid: &str, group: &Group<'_>, built: &mut Vec<Built>) {
        if let Some(master) = group.master
            && master.status == Some(Status::Cancelled)
        {
            self.note(
                &Who::of(master, uid),
                "STATUS",
                "the event is cancelled; neither it nor its changed occurrences were imported",
            );
            return;
        }
        match group.master.and_then(|master| self.master(uid, master)) {
            Some(master) => self.attach(master, &group.changes, built),
            None => {
                for change in &group.changes {
                    self.orphan(uid, change, built);
                }
            }
        }
    }

    fn master(&mut self, uid: &str, ev: &IcsEvent) -> Option<Master> {
        let who = Who::of(ev, uid);
        let Some(start) = &ev.start else {
            self.note(
                &who,
                "DTSTART",
                "it has no start, so it has no place in the calendar; not imported",
            );
            return None;
        };
        if ev.status == Some(Status::Tentative) {
            self.note(&who, "STATUS", TENTATIVE);
        }
        // A series written in UTC repeats at the same UTC time (RFC 5545), so it stays in UTC; a
        // single event moves to the calendar's zone at the same instant.
        let mut when = self.when(&who, start, ev.end.as_ref(), &TimeZoneName::new(UTC));
        let (repeat, end) = self.repeat(&who, ev, &when);
        if repeat == Repeat::None && matches!(start, TimeValue::Utc(_)) {
            let zone = self.zone.clone();
            when = self.when(&who, start, ev.end.as_ref(), &zone);
        }
        let title = self.title(&who, ev.summary.as_deref());
        let own = ev.caldr.iter().find(|p| p.name == REMINDER);
        let reminder = match own.map(|p| p.value.as_str()) {
            // caldr's own export: the VALARM is the type's default, or there is none.
            Some(REMINDER_DEFAULT) => ReminderSetting::TypeDefault,
            Some(REMINDER_NONE) => ReminderSetting::None,
            setting => {
                if setting.is_some() {
                    self.note(
                        &who,
                        REMINDER,
                        "it is not a reminder setting caldr wrote; its VALARM was read instead",
                    );
                }
                ev.reminder
                    .and_then(|trigger| self.reminder(&who, trigger, &when))
                    .map_or(ReminderSetting::TypeDefault, ReminderSetting::At)
            }
        };
        let mut event = ImportedEvent {
            uid: uid.to_owned(),
            title,
            when,
            repeat,
            end,
            location: place(ev.location.as_deref()),
            description: ev.description.clone().unwrap_or_default(),
            overrides: BTreeMap::new(),
            reminder,
        };
        let mut extras = BTreeMap::new();
        for value in &ev.rdates {
            let key = self.key(value, &event.when);
            if !is_occurrence(&event.repeat, event.end, &event.when, key) {
                extras.insert(key, Override::default());
            }
        }
        for value in &ev.exdates {
            let key = self.key(value, &event.when);
            if extras.remove(&key).is_some() {
                continue;
            }
            if is_occurrence(&event.repeat, event.end, &event.when, key) {
                event.overrides.entry(key).or_default().cancelled = true;
            } else {
                let what = format!("EXDATE {}", show(key, &event.when));
                self.note(&who, what, "it is not one of the event's dates; ignored");
            }
        }
        let cycle = self.cycle_tag(&who, ev);
        Some(Master {
            event,
            who,
            extras,
            cycle,
            trigger: ev.reminder,
        })
    }

    /// Attaches the changed occurrences of a series; extra dates become events of their own.
    fn attach(&mut self, master: Master, instances: &[&IcsEvent], built: &mut Vec<Built>) {
        let Master {
            mut event,
            who,
            mut extras,
            cycle,
            trigger,
        } = master;
        let mut seen = HashSet::new();
        for instance in instances {
            let Some(id) = &instance.recurrence_id else {
                continue;
            };
            let key = self.key(id, &event.when);
            let author = Who::of(instance, &event.uid);
            let what = format!("RECURRENCE-ID {}", show(key, &event.when));
            if !seen.insert(key) {
                self.note(
                    &author,
                    what,
                    "the same date is changed twice; the first change was imported",
                );
                continue;
            }
            if instance.rrule.is_some() {
                self.note(
                    &author,
                    "RRULE",
                    "a changed occurrence does not repeat; its repeat was left out",
                );
            }
            let edit = self.change(&author, instance, &event, key, trigger);
            if is_occurrence(&event.repeat, event.end, &event.when, key) {
                let entry = event.overrides.entry(key).or_default();
                if !entry.cancelled {
                    *entry = edit;
                }
            } else if let Some(extra) = extras.get_mut(&key) {
                *extra = edit;
            } else {
                self.note(
                    &author,
                    what,
                    "it changes a date the event does not have; not imported",
                );
            }
        }
        event.overrides.retain(|_, changed| !changed.is_empty());
        let mut lone = Vec::new();
        for (key, changed) in extras {
            let what = format!("RDATE {}", show(key, &event.when));
            if changed.cancelled {
                self.note(
                    &who,
                    what,
                    "an extra date that is cancelled; nothing to import",
                );
                continue;
            }
            self.note(
                &who,
                what,
                "caldr has no extra dates in a series; this one was imported as an event of its own",
            );
            lone.push(Built {
                event: one_off(&event, key, changed),
                cycle: None,
            });
        }
        built.push(Built { event, cycle });
        built.extend(lone);
    }

    /// A changed occurrence whose series is not in the file: an event of its own.
    fn orphan(&mut self, uid: &str, change: &IcsEvent, built: &mut Vec<Built>) {
        let who = Who::of(change, uid);
        let Some(id) = &change.recurrence_id else {
            return;
        };
        if change.status == Some(Status::Cancelled) {
            self.note(
                &who,
                "RECURRENCE-ID",
                "it cancels one date of a series that is not in the file; nothing to import",
            );
            return;
        }
        self.note(&who, "RECURRENCE-ID", "it changes one date of a series that is not in the file; imported as an event of its own");
        let lone = IcsEvent {
            recurrence_id: None,
            rrule: None,
            rdates: Vec::new(),
            exdates: Vec::new(),
            caldr: Vec::new(),
            ..change.clone()
        };
        if let Some(master) = self.master(&format!("{uid}/{}", value_text(id)), &lone) {
            self.attach(master, &[], built);
        }
    }

    /// What a changed occurrence (`RECURRENCE-ID`) changes of the occurrence `key` of `master`.
    fn change(
        &mut self,
        who: &Who,
        change: &IcsEvent,
        master: &ImportedEvent,
        key: OccurrenceKey,
        trigger: Option<Trigger>,
    ) -> Override {
        if change.status == Some(Status::Cancelled) {
            return Override {
                cancelled: true,
                ..Override::default()
            };
        }
        if change.status == Some(Status::Tentative) {
            self.note(who, "STATUS", TENTATIVE);
        }
        let original = when_at(&master.when, key);
        let utc_zone = match &master.when {
            When::Timed { zone, .. } => zone.clone(),
            When::AllDay { .. } => self.zone.clone(),
        };
        let when = change
            .start
            .as_ref()
            .map(|start| self.when(who, start, change.end.as_ref(), &utc_zone))
            .filter(|when| *when != original);
        let title = change
            .summary
            .as_deref()
            .map(|summary| self.title(who, Some(summary)))
            .filter(|title| *title != master.title);
        let location = Some(place(change.location.as_deref())).filter(|at| *at != master.location);
        let description = Some(change.description.clone().unwrap_or_default())
            .filter(|description| *description != master.description);
        if change.reminder.is_some() && change.reminder != trigger {
            self.note(
                who,
                "VALARM",
                "caldr has one reminder per event; this occurrence's own reminder was left out",
            );
        }
        Override {
            cancelled: false,
            title,
            type_id: None,
            when,
            location,
            description,
        }
    }

    fn when(
        &mut self,
        who: &Who,
        start: &TimeValue,
        end: Option<&IcsEnd>,
        utc_zone: &TimeZoneName,
    ) -> When {
        match self.start(who, start, utc_zone) {
            Start::AllDay(date) => When::AllDay {
                start: date,
                days: self.days(who, date, end),
            },
            Start::Timed(time, zone) => When::Timed {
                start: time,
                zone,
                duration: self.minutes(who, start, end),
            },
        }
    }

    fn start(&mut self, who: &Who, value: &TimeValue, utc_zone: &TimeZoneName) -> Start {
        match value {
            TimeValue::Date(date) => Start::AllDay(*date),
            TimeValue::Floating(time) => Start::Timed(*time, self.zone.clone()),
            TimeValue::Utc(instant) => {
                Start::Timed(self.tz_of(utc_zone).to_datetime(*instant), utc_zone.clone())
            }
            TimeValue::Zoned { tzid, time } => {
                let name = TimeZoneName::new(tzid.as_str());
                if self.zones.get(&name).is_some() {
                    return Start::Timed(*time, name);
                }
                let why = format!(
                    "\"{tzid}\" is not a time zone this device knows; its times were read in {}",
                    self.zone.as_str()
                );
                self.note(who, "TZID", why);
                Start::Timed(*time, self.zone.clone())
            }
        }
    }

    #[expect(
        clippy::expect_used,
        reason = "the count is kept within 1..=MAX_DAYS just above"
    )]
    fn days(&mut self, who: &Who, start: Date, end: Option<&IcsEnd>) -> Days {
        let days = match end {
            None => 1,
            Some(IcsEnd::At(TimeValue::Date(last))) => i64::from((*last - start).get_days()),
            Some(IcsEnd::At(_)) => {
                self.note(
                    who,
                    "DTEND",
                    "an all-day event ends on a date, not at a time; it was given one day",
                );
                1
            }
            Some(IcsEnd::Duration(span)) => (seconds(*span) + 86_399).div_euclid(86_400),
        };
        let days = if days < 1 {
            let why = if days == 0 {
                "it ends when it starts; it was given one day"
            } else {
                "it ends before it starts; it was given one day"
            };
            self.note(who, "DTEND", why);
            1
        } else if days > i64::from(MAX_DAYS) {
            self.note(
                who,
                "DTEND",
                format!("it lasts more than {MAX_DAYS} days; it was shortened to {MAX_DAYS}"),
            );
            MAX_DAYS
        } else {
            u32::try_from(days).unwrap_or(MAX_DAYS)
        };
        Days::new(days).expect("a count of days within 1..=MAX_DAYS")
    }

    #[expect(
        clippy::expect_used,
        reason = "the count is kept within 1..=Minutes::MAX just above"
    )]
    fn minutes(&mut self, who: &Who, start: &TimeValue, end: Option<&IcsEnd>) -> Minutes {
        let seconds = match end {
            None => 0,
            Some(IcsEnd::At(value)) => {
                if let (Some(from), Some(to)) = (self.instant(start), self.instant(value)) {
                    to.duration_since(from).as_secs()
                } else {
                    self.note(who, "DTEND", "a timed event ends at a time, not on a date");
                    0
                }
            }
            Some(IcsEnd::Duration(span)) => seconds(*span),
        };
        let minutes = (seconds + 59).div_euclid(60);
        let minutes = if minutes < 1 {
            self.note(who, "DTEND", "it lasts no time; it was given one minute");
            1
        } else if minutes > i64::from(Minutes::MAX) {
            self.note(
                who,
                "DTEND",
                format!("it lasts more than {MAX_DAYS} days; it was shortened to {MAX_DAYS}"),
            );
            Minutes::MAX
        } else {
            u32::try_from(minutes).unwrap_or(Minutes::MAX)
        };
        Minutes::new(minutes).expect("a count of minutes within 1..=Minutes::MAX")
    }

    fn tz_of(&self, zone: &TimeZoneName) -> TimeZone {
        self.zones.get(zone).unwrap_or(TimeZone::UTC)
    }

    /// The zone a `TZID` names; the calendar's when this device does not know it.
    fn tzid(&self, tzid: &str) -> TimeZone {
        self.zones
            .get(&TimeZoneName::new(tzid))
            .unwrap_or_else(|| self.tz.clone())
    }

    fn instant(&self, value: &TimeValue) -> Option<Timestamp> {
        match value {
            TimeValue::Date(_) => None,
            TimeValue::Floating(time) => self.tz.to_ambiguous_timestamp(*time).compatible().ok(),
            TimeValue::Utc(instant) => Some(*instant),
            TimeValue::Zoned { tzid, time } => self
                .tzid(tzid)
                .to_ambiguous_timestamp(*time)
                .compatible()
                .ok(),
        }
    }

    /// The occurrence of a series starting at `when` that `value` (`EXDATE`, `RDATE`,
    /// `RECURRENCE-ID`) names, on the series' own clock.
    fn key(&self, value: &TimeValue, when: &When) -> OccurrenceKey {
        match when {
            When::AllDay { .. } => OccurrenceKey::all_day(match value {
                TimeValue::Date(date) => *date,
                TimeValue::Floating(time) | TimeValue::Zoned { time, .. } => time.date(),
                TimeValue::Utc(instant) => self.tz.to_datetime(*instant).date(),
            }),
            When::Timed { start, zone, .. } => {
                let own = self.tz_of(zone);
                OccurrenceKey::new(match value {
                    TimeValue::Date(date) => date.to_datetime(start.time()),
                    TimeValue::Floating(time) => *time,
                    TimeValue::Zoned { tzid, time } if tzid == zone.as_str() => *time,
                    TimeValue::Zoned { tzid, time } => {
                        match self.zones.get(&TimeZoneName::new(tzid.as_str())) {
                            Some(theirs) => theirs
                                .to_ambiguous_timestamp(*time)
                                .compatible()
                                .map_or(*time, |instant| own.to_datetime(instant)),
                            // Read in the calendar's zone, as the series' own start was.
                            None => *time,
                        }
                    }
                    TimeValue::Utc(instant) => own.to_datetime(*instant),
                })
            }
        }
    }

    fn repeat(&mut self, who: &Who, ev: &IcsEvent, when: &When) -> (Repeat, End) {
        if let Some(rule) = &ev.rrule {
            let why = match self.rule(rule, when) {
                Ok((repeat, end)) => match repeat.check(end) {
                    Ok(()) => return (repeat, end),
                    Err(refused) => refused.to_string(),
                },
                Err(why) => why,
            };
            let why =
                format!("caldr can't repeat it this way ({why}); only its first date was imported");
            self.note(who, "RRULE", why);
            return (Repeat::None, End::Never);
        }
        if let Some(property) = ev.caldr.iter().find(|p| p.name == AFTER_COMPLETED) {
            let repeat = property
                .value
                .parse()
                .ok()
                .map(|days| Repeat::AfterCompleted { days })
                .filter(|repeat| repeat.check(End::Never).is_ok());
            match repeat {
                Some(repeat) => return (repeat, End::Never),
                None => self.note(
                    who,
                    AFTER_COMPLETED,
                    "it is not a number of days caldr wrote; the event happens once",
                ),
            }
        }
        (Repeat::None, End::Never)
    }

    fn rule(&self, rule: &RRule, when: &When) -> Result<(Repeat, End), String> {
        let freq = match rule.freq {
            IcsFreq::Daily => Freq::Day,
            IcsFreq::Weekly => Freq::Week,
            IcsFreq::Monthly => Freq::Month,
            IcsFreq::Yearly => Freq::Year,
            IcsFreq::Hourly => return Err("it repeats every hour".into()),
            IcsFreq::Minutely => return Err("it repeats every minute".into()),
            IcsFreq::Secondly => return Err("it repeats every second".into()),
        };
        for part in &rule.unsupported {
            // A time part naming the start's own hour, minute or second picks what DTSTART does.
            let own = match (when, part.name.as_str()) {
                (When::Timed { start, .. }, "BYHOUR") => Some(start.hour()),
                (When::Timed { start, .. }, "BYMINUTE") => Some(start.minute()),
                (When::Timed { start, .. }, "BYSECOND") => Some(start.second()),
                _ => None,
            };
            if own.is_none() || part.value.parse().ok() != own {
                return Err(format!("{}={} is not supported", part.name, part.value));
            }
        }
        let end = match rule.end {
            None => End::Never,
            Some(RuleEnd::Count(count)) => End::Count { count },
            Some(RuleEnd::Until(until)) => End::Until {
                date: self.until(until, when),
            },
        };
        let repeat = Repeat::Rule(Rule {
            freq,
            interval: rule.interval,
            by_weekday: rule
                .by_day
                .iter()
                .map(|day| ByWeekday {
                    ordinal: day.ordinal,
                    weekday: day.weekday.into(),
                })
                .collect(),
            by_month_day: rule.by_month_day.clone(),
            by_month: rule.by_month.clone(),
            by_set_pos: rule.by_set_pos.clone(),
            week_start: rule.week_start.map_or(Weekday::Monday, Into::into),
        });
        Ok((repeat, end))
    }

    /// The last date an occurrence may start on: `UNTIL` on the event's clock, a day earlier when
    /// it falls before the event's time of day.
    fn until(&self, until: Until, when: &When) -> Date {
        let last = |until: DateTime, start: DateTime| {
            if until.time() >= start.time() {
                until.date()
            } else {
                until.date().saturating_sub(Span::new().days(1))
            }
        };
        match (until, when) {
            (Until::Date(date), _) => date,
            (Until::Floating(time), When::AllDay { .. }) => time.date(),
            (Until::Utc(instant), When::AllDay { .. }) => self.tz.to_datetime(instant).date(),
            (Until::Floating(time), When::Timed { start, .. }) => last(time, *start),
            (Until::Utc(instant), When::Timed { start, zone, .. }) => {
                last(self.tz_of(zone).to_datetime(instant), *start)
            }
        }
    }

    fn reminder(&mut self, who: &Who, trigger: Trigger, when: &When) -> Option<Reminder> {
        let offset = seconds(trigger.offset);
        let length = match when {
            When::Timed { duration, .. } => i64::from(duration.get()) * 60,
            When::AllDay { days, .. } => i64::from(days.get()) * 86_400,
        };
        let before = match trigger.related {
            Related::Start => -offset,
            Related::End => -(length + offset),
        };
        if before < 0 {
            self.note(who, "VALARM", "it reminds after the event starts; caldr reminds only before, so the type's default applies");
            return None;
        }
        let minutes = u32::try_from((before + 59) / 60).unwrap_or(u32::MAX);
        match Reminder::new(minutes) {
            Ok(reminder) => Some(reminder),
            Err(refused) => {
                self.note(
                    who,
                    "VALARM",
                    format!("{refused}; the type's default applies"),
                );
                None
            }
        }
    }

    fn title(&mut self, who: &Who, summary: Option<&str>) -> Title {
        let text = summary.map_or("", str::trim);
        if text.is_empty() {
            self.note(who, "SUMMARY", "it has no title; it was named \"Untitled\"");
            return untitled();
        }
        let max = Title::MAX_CHARS as usize;
        if text.chars().count() > max {
            self.note(
                who,
                "SUMMARY",
                format!("its title is longer than {max} characters; it was shortened"),
            );
            let short: String = text.chars().take(max).collect();
            return Title::parse(&short).unwrap_or_else(|_| untitled());
        }
        Title::parse(text).unwrap_or_else(|_| untitled())
    }

    fn cycle_tag(&mut self, who: &Who, ev: &IcsEvent) -> Option<CycleTag> {
        let property = |name| ev.caldr.iter().find(|p| p.name == name);
        let (series, cycle) = (property(SERIES)?, property(CYCLE)?);
        let tag = cycle.value.split_once('/').and_then(|(position, pattern)| {
            let position: u32 = position.parse().ok()?;
            let pattern = parse_pattern(pattern)?;
            pattern
                .get(usize::try_from(position).ok()?)
                .copied()?
                .then(|| CycleTag {
                    base: series.value.clone(),
                    position,
                    pattern,
                })
        });
        if tag.is_none() {
            self.note(
                who,
                CYCLE,
                "it is not a pattern caldr wrote; the event was imported as it repeats",
            );
        }
        tag
    }

    /// Puts the parts of each cycle caldr exported back together as one event under the uid they
    /// came from; parts changed elsewhere stay separate series.
    fn regroup_cycles(&mut self, built: Vec<Built>) -> Vec<ImportedEvent> {
        let mut bases: Vec<(String, Vec<usize>)> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        for (at, part) in built.iter().enumerate() {
            if let Some(tag) = &part.cycle {
                let slot = *index.entry(tag.base.clone()).or_insert_with(|| {
                    bases.push((tag.base.clone(), Vec::new()));
                    bases.len() - 1
                });
                bases[slot].1.push(at);
            }
        }
        let (events, tags): (Vec<_>, Vec<_>) = built
            .into_iter()
            .map(|part| (Some(part.event), part.cycle))
            .unzip();
        let mut events: Vec<Option<ImportedEvent>> = events;
        for (base, parts) in bases {
            let members: Vec<(&CycleTag, &ImportedEvent)> = parts
                .iter()
                .filter_map(|&at| Some((tags[at].as_ref()?, events[at].as_ref()?)))
                .collect();
            if let Some(merged) = merge_cycle(&base, &members) {
                for &at in &parts {
                    events[at] = None;
                }
                events[parts[0]] = Some(merged);
            } else {
                let who = Who {
                    uid: Some(base),
                    summary: members.first().map(|(_, ev)| ev.title.as_str().to_owned()),
                };
                self.note(&who, CYCLE, "its parts were changed outside caldr; each part was imported as a series of its own");
            }
        }
        events.into_iter().flatten().collect()
    }
}

/// The cycle the parts came from, when they are all there and unchanged.
fn merge_cycle(base: &str, members: &[(&CycleTag, &ImportedEvent)]) -> Option<ImportedEvent> {
    let (tag, first) = members.first()?;
    let pattern = &tag.pattern;
    let len = u32::try_from(pattern.len()).ok()?;
    let first_date = key_of(&first.when)
        .date()
        .checked_sub(Span::new().days(tag.position))
        .ok()?;
    let when = on_date(&first.when, first_date);
    let last = match first.end {
        End::Never => None,
        End::Until { date } => Some(date),
        End::Count { .. } => return None,
    };
    let mut overrides = BTreeMap::new();
    let mut positions = BTreeSet::new();
    for (tag, member) in members {
        let Repeat::Rule(rule) = &member.repeat else {
            return None;
        };
        let daily = Rule {
            week_start: rule.week_start,
            ..Rule::every(Freq::Day, len)
        };
        let date = first_date
            .checked_add(Span::new().days(tag.position))
            .ok()?;
        let same = *rule == daily
            && tag.pattern == *pattern
            && positions.insert(tag.position)
            && key_of(&member.when).date() == date
            && on_date(&member.when, first_date) == when
            && member.title == first.title
            && member.location == first.location
            && member.description == first.description
            && member.reminder == first.reminder
            && member.end == first.end;
        if !same {
            return None;
        }
        overrides.extend(member.overrides.clone());
    }
    let expected: BTreeSet<u32> = (0..len)
        .filter(|&position| {
            pattern.get(position as usize) == Some(&true)
                && first_date
                    .checked_add(Span::new().days(position))
                    .is_ok_and(|date| last.is_none_or(|last| date <= last))
        })
        .collect();
    if positions != expected {
        return None;
    }
    let repeat = Repeat::Cycle {
        pattern: pattern.clone(),
    };
    repeat.check(first.end).ok()?;
    Some(ImportedEvent {
        uid: base.to_owned(),
        title: first.title.clone(),
        when,
        repeat,
        end: first.end,
        location: first.location.clone(),
        description: first.description.clone(),
        overrides,
        reminder: first.reminder,
    })
}

/// An extra date of `master` as an event of its own.
fn one_off(master: &ImportedEvent, key: OccurrenceKey, changed: Override) -> ImportedEvent {
    ImportedEvent {
        uid: format!("{}/{}", master.uid, format_date_time(key.start())),
        title: changed.title.unwrap_or_else(|| master.title.clone()),
        when: changed.when.unwrap_or_else(|| when_at(&master.when, key)),
        repeat: Repeat::None,
        end: End::Never,
        location: changed.location.unwrap_or_else(|| master.location.clone()),
        description: changed
            .description
            .unwrap_or_else(|| master.description.clone()),
        overrides: BTreeMap::new(),
        reminder: master.reminder,
    }
}

fn place(text: Option<&str>) -> Option<Place> {
    text.and_then(|text| Place::parse(text, None))
}

const TENTATIVE: &str = "caldr has no tentative events; it was imported as confirmed";

#[expect(
    clippy::expect_used,
    reason = "a constant title, not empty and short enough"
)]
fn untitled() -> Title {
    Title::parse("Untitled").expect("a valid title")
}

/// A duration in seconds, a day counted as 24 hours.
fn seconds(span: SpanFieldwise) -> i64 {
    let span = span.0;
    i64::from(span.get_weeks()) * 604_800
        + i64::from(span.get_days()) * 86_400
        + i64::from(span.get_hours()) * 3_600
        + span.get_minutes() * 60
        + span.get_seconds()
}

/// A date or time as the report shows it.
fn show(key: OccurrenceKey, when: &When) -> String {
    match when {
        When::AllDay { .. } => key.date().to_string(),
        When::Timed { .. } => key.start().strftime("%Y-%m-%d %H:%M").to_string(),
    }
}

/// A value as written in the file, for a uid.
fn value_text(value: &TimeValue) -> String {
    match value {
        TimeValue::Date(date) => format_date(*date),
        TimeValue::Floating(time) => format_date_time(*time),
        TimeValue::Utc(instant) => format_utc(*instant),
        TimeValue::Zoned { tzid, time } => format!("{tzid}:{}", format_date_time(*time)),
    }
}

/// 64-bit FNV-1a: its output is fixed by its definition, so a made-up uid stays the same.
struct Fnv1a(u64);

impl Default for Fnv1a {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv1a {
    fn add(&mut self, text: &str) {
        for byte in text.bytes().chain([0xff]) {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
}
