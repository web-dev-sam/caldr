//! An event's series (or single event) and its changed occurrences, built per `UID`.

use std::collections::{BTreeMap, HashSet};

use caldr_core::{
    End, OccurrenceKey, Override, ReminderSetting, Repeat, TimeZoneName, When, Zones,
};

use super::cycle::CycleTag;
use super::fields::place;
use super::uid::value_text;
use super::{Built, Group, ImportedEvent, Importer, Who};
use crate::caldr::{REMINDER, REMINDER_DEFAULT, REMINDER_NONE, UTC, is_occurrence, when_at};
use crate::value::format_date_time;
use crate::{Event as IcsEvent, Status, TimeValue, Trigger};

/// A series read, before its changed occurrences are attached.
struct Master {
    event: ImportedEvent,
    who: Who,
    /// Extra dates (`RDATE`) by start, with their changes.
    extras: BTreeMap<OccurrenceKey, Override>,
    cycle: Option<CycleTag>,
    trigger: Option<Trigger>,
}

impl<Z: Zones + ?Sized> Importer<'_, Z> {
    pub(super) fn group(&mut self, uid: &str, group: &Group<'_>, built: &mut Vec<Built>) {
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

const TENTATIVE: &str = "caldr has no tentative events; it was imported as confirmed";

/// A date or time as the report shows it.
fn show(key: OccurrenceKey, when: &When) -> String {
    match when {
        When::AllDay { .. } => key.date().to_string(),
        When::Timed { .. } => key.start().strftime("%Y-%m-%d %H:%M").to_string(),
    }
}
