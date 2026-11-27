//! caldr's events to a [`Calendar`]: one type, with the zone its times without a `TZID` would be
//! read in.

use caldr_core::{
    End, Event, EventId, Freq, OccurrenceKey, Override, Reminder, ReminderSetting, Repeat, Rule,
    TimeZoneName, Weekday, When, Zones, last_start, starts,
};
use jiff::civil::DateTime;
use jiff::tz::{Offset, TimeZone};
use jiff::{SignedDuration, Span, Timestamp};

use crate::caldr::{
    AFTER_COMPLETED, CYCLE, REMINDER, REMINDER_DEFAULT, REMINDER_NONE, SERIES, UTC, is_occurrence,
    key_of, on_date, pattern_text, when_at,
};
use crate::{
    Calendar, End as IcsEnd, Event as IcsEvent, Freq as IcsFreq, RRule, Related, RuleEnd,
    TimeValue, Trigger, Until, WeekdayNum, XProperty,
};

/// One event to export.
#[derive(Clone, Copy, Debug)]
pub struct ExportEvent<'a> {
    /// With its overrides, completions and reminder setting.
    pub event: &'a Event,
    /// The `UID` it was imported under; `None` for an event made in caldr, which is written as
    /// [`caldr_uid`].
    pub ics_uid: Option<&'a str>,
    /// Its type's default reminder.
    pub type_default: Option<Reminder>,
}

/// The `UID` of an event made in caldr: its id at `caldr`.
#[must_use]
pub fn caldr_uid(id: EventId) -> String {
    format!("{id}@caldr")
}

/// The event a [`caldr_uid`] names, so a re-import of caldr's own export finds it.
#[must_use]
pub fn caldr_event_id(uid: &str) -> Option<EventId> {
    EventId::parse(uid.strip_suffix("@caldr")?).ok()
}

/// The events of one type as a calendar named `name` in the zone `home`. Deleted events are left
/// out; every event is stamped `dtstamp`. Times refer to their IANA zone by name (`TZID`), with
/// no `VTIMEZONE` blocks; times in `UTC` are written in UTC.
pub fn export_events(
    events: &[ExportEvent<'_>],
    name: &str,
    home: &TimeZoneName,
    dtstamp: Timestamp,
    zones: &(impl Zones + ?Sized),
) -> Calendar {
    let mut out = Exporter {
        zones,
        home: zones.get(home).unwrap_or(TimeZone::UTC),
        dtstamp,
        events: Vec::new(),
    };
    for event in events.iter().filter(|e| e.event.deleted_at.is_none()) {
        out.event(event);
    }
    Calendar {
        prod_id: None,
        name: Some(name.to_owned()),
        time_zone: Some(home.as_str().to_owned()),
        time_zones: Vec::new(),
        events: out.events,
        skipped: Vec::new(),
    }
}

/// What every `VEVENT` of one event shares.
struct Base<'e> {
    uid: String,
    event: &'e Event,
    /// The reminder that applies.
    trigger: Option<Trigger>,
}

struct Exporter<'z, Z: Zones + ?Sized> {
    zones: &'z Z,
    home: TimeZone,
    dtstamp: Timestamp,
    events: Vec<IcsEvent>,
}

impl<Z: Zones + ?Sized> Exporter<'_, Z> {
    fn event(&mut self, export: &ExportEvent<'_>) {
        let ev = export.event;
        let base = Base {
            uid: export
                .ics_uid
                .map_or_else(|| caldr_uid(ev.id), str::to_owned),
            event: ev,
            trigger: ev.reminder.resolve(export.type_default).map(trigger_of),
        };
        match &ev.repeat {
            Repeat::None => {
                let changed = ev.overrides.get(&key_of(&ev.when));
                if changed.is_some_and(|changed| changed.cancelled) {
                    return;
                }
                let single = self.occurrence(&base, &base.uid, &ev.when, changed);
                self.events.push(single);
            }
            Repeat::Rule(rule) => {
                let mut master = self.occurrence(&base, &base.uid, &ev.when, None);
                master.rrule = Some(self.rrule(rule, ev.end, &ev.when));
                let first = key_of(&ev.when).start();
                if !rule_picks(rule, first) {
                    // caldr counts the start as the first occurrence (RFC 5545 too), but other
                    // apps skip a start the rule does not pick unless it is also an RDATE.
                    master
                        .rdates
                        .push(time_value(&ev.when, OccurrenceKey::new(first)));
                }
                let changes = self.changes(&base, &base.uid, &mut master, |_| true);
                self.events.push(master);
                self.events.extend(changes);
            }
            Repeat::Cycle { pattern } => self.cycle(&base, pattern),
            Repeat::AfterCompleted { days } => {
                let pending = ev
                    .schedule(self.zones)
                    .and_then(|schedule| schedule.pending_occurrence(self.zones, &self.home));
                let Some(pending) = pending else {
                    return;
                };
                let changed = ev.overrides.get(&pending).filter(|c| !c.cancelled);
                let when = when_at(&ev.when, pending);
                let mut single = self.occurrence(&base, &base.uid, &when, changed);
                single.caldr.push(XProperty {
                    name: AFTER_COMPLETED.to_owned(),
                    value: days.to_string(),
                });
                self.events.push(single);
            }
        }
    }

    /// One `VEVENT` per day of the pattern that is on, each every pattern-length days, tagged so
    /// caldr can put them back together. A count becomes the date of the last occurrence.
    fn cycle(&mut self, base: &Base<'_>, pattern: &[bool]) {
        let ev = base.event;
        let first = key_of(&ev.when);
        let last = match ev.end {
            End::Never => None,
            End::Until { date } => Some(date),
            End::Count { .. } => match last_start(&ev.repeat, ev.end, first.start()) {
                Some(last) => Some(last.date()),
                None => return,
            },
        };
        let Ok(len) = u32::try_from(pattern.len()) else {
            return;
        };
        let rule = Rule::every(Freq::Day, len);
        let end = last.map_or(End::Never, |date| End::Until { date });
        let tag = pattern_text(pattern);
        for (position, &on) in (0..len).zip(pattern) {
            let Ok(date) = first.date().checked_add(Span::new().days(position)) else {
                continue;
            };
            if !on || last.is_some_and(|last| date > last) {
                continue;
            }
            let when = on_date(&ev.when, date);
            let part_uid = format!("{}/cycle-{position}", base.uid);
            let mut part = self.occurrence(base, &part_uid, &when, None);
            part.rrule = Some(self.rrule(&rule, end, &when));
            part.caldr.extend([
                XProperty {
                    name: SERIES.to_owned(),
                    value: base.uid.clone(),
                },
                XProperty {
                    name: CYCLE.to_owned(),
                    value: format!("{position}/{tag}"),
                },
            ]);
            let mine = |key: OccurrenceKey| {
                i64::from((key.date() - first.date()).get_days()).rem_euclid(i64::from(len))
                    == i64::from(position)
            };
            let changes = self.changes(base, &part_uid, &mut part, mine);
            self.events.push(part);
            self.events.extend(changes);
        }
    }

    /// The overrides whose key `mine` takes: cancelled ones as `EXDATE` on `master`, the others
    /// as `RECURRENCE-ID` events. Overrides of dates the series no longer has are left out.
    fn changes(
        &self,
        base: &Base<'_>,
        uid: &str,
        master: &mut IcsEvent,
        mine: impl Fn(OccurrenceKey) -> bool,
    ) -> Vec<IcsEvent> {
        let ev = base.event;
        let mut changes = Vec::new();
        for (&key, changed) in &ev.overrides {
            if !mine(key) || changed.is_empty() || !is_occurrence(&ev.repeat, ev.end, &ev.when, key)
            {
                continue;
            }
            let id = time_value(&ev.when, key);
            if changed.cancelled {
                master.exdates.push(id);
            } else {
                let when = when_at(&ev.when, key);
                let mut change = self.occurrence(base, uid, &when, Some(changed));
                change.recurrence_id = Some(id);
                changes.push(change);
            }
        }
        changes
    }

    /// The occurrence at `when`, with `changed` applied.
    fn occurrence(
        &self,
        base: &Base<'_>,
        uid: &str,
        when: &When,
        changed: Option<&Override>,
    ) -> IcsEvent {
        let ev = base.event;
        let when = changed.and_then(|c| c.when.as_ref()).unwrap_or(when);
        let (start, end) = self.times(when);
        let title = changed.and_then(|c| c.title.as_ref()).unwrap_or(&ev.title);
        let description = changed
            .and_then(|c| c.description.clone())
            .unwrap_or_else(|| ev.description.clone());
        let location = changed
            .and_then(|c| c.location.clone())
            .unwrap_or_else(|| ev.location.clone());
        // The `VALARM` says when a reminder fires; this says whether it follows the type.
        let setting = match ev.reminder {
            ReminderSetting::TypeDefault => Some(REMINDER_DEFAULT),
            ReminderSetting::None => Some(REMINDER_NONE),
            ReminderSetting::At(_) => None,
        };
        IcsEvent {
            uid: Some(uid.to_owned()),
            summary: Some(title.as_str().to_owned()),
            description: Some(description).filter(|text| !text.is_empty()),
            location: location.map(|place| place.label),
            start: Some(start),
            end: Some(end),
            reminder: base.trigger,
            dtstamp: Some(self.dtstamp),
            caldr: setting
                .map(|value| XProperty {
                    name: REMINDER.to_owned(),
                    value: value.to_owned(),
                })
                .into_iter()
                .collect(),
            ..IcsEvent::default()
        }
    }

    fn tz(&self, zone: &TimeZoneName) -> TimeZone {
        self.zones.get(zone).unwrap_or(TimeZone::UTC)
    }

    /// `DTSTART` and `DTEND`: a timed event ends in its own zone, as many minutes on as it lasts.
    fn times(&self, when: &When) -> (TimeValue, IcsEnd) {
        match when {
            When::Timed {
                start,
                zone,
                duration,
            } => {
                let tz = self.tz(zone);
                let minutes = i64::from(duration.get());
                let end = tz
                    .to_ambiguous_timestamp(*start)
                    .compatible()
                    .ok()
                    .and_then(|from| from.checked_add(SignedDuration::from_mins(minutes)).ok())
                    .map(|to| zoned(zone, tz.to_datetime(to)));
                let end = match end {
                    Some(end) => IcsEnd::At(end),
                    None => IcsEnd::Duration(Span::new().minutes(minutes).fieldwise()),
                };
                (zoned(zone, *start), end)
            }
            When::AllDay { start, days } => {
                let days = i64::from(days.get());
                let end = match start.checked_add(Span::new().days(days)) {
                    Ok(end) => IcsEnd::At(TimeValue::Date(end)),
                    Err(_) => IcsEnd::Duration(Span::new().days(days).fieldwise()),
                };
                (TimeValue::Date(*start), end)
            }
        }
    }

    fn rrule(&self, rule: &Rule, end: End, when: &When) -> RRule {
        RRule {
            freq: match rule.freq {
                Freq::Day => IcsFreq::Daily,
                Freq::Week => IcsFreq::Weekly,
                Freq::Month => IcsFreq::Monthly,
                Freq::Year => IcsFreq::Yearly,
            },
            interval: rule.interval,
            by_day: rule
                .by_weekday
                .iter()
                .map(|day| WeekdayNum {
                    ordinal: day.ordinal,
                    weekday: day.weekday.into(),
                })
                .collect(),
            by_month_day: rule.by_month_day.clone(),
            by_month: rule.by_month.clone(),
            by_set_pos: rule.by_set_pos.clone(),
            week_start: (rule.week_start != Weekday::Monday).then(|| rule.week_start.into()),
            end: match end {
                End::Never => None,
                End::Count { count } => Some(RuleEnd::Count(count)),
                End::Until { date } => Some(RuleEnd::Until(match when {
                    When::AllDay { .. } => Until::Date(date),
                    // The last second of the day on the event's clock, as Google writes it.
                    When::Timed { zone, .. } => {
                        let wall = date.at(23, 59, 59, 0);
                        self.tz(zone)
                            .to_ambiguous_timestamp(wall)
                            .compatible()
                            .map_or(Until::Floating(wall), Until::Utc)
                    }
                })),
            },
            unsupported: Vec::new(),
        }
    }
}

/// A wall-clock time in `zone`: in UTC (`Z`) for the zone `UTC`, else with its `TZID`.
fn zoned(zone: &TimeZoneName, time: DateTime) -> TimeValue {
    if zone.as_str() == UTC
        && let Ok(instant) = Offset::UTC.to_timestamp(time)
    {
        return TimeValue::Utc(instant);
    }
    TimeValue::Zoned {
        tzid: zone.as_str().to_owned(),
        time,
    }
}

/// The occurrence `key` of a series starting at `when`, as `EXDATE`, `RDATE` or `RECURRENCE-ID`.
fn time_value(when: &When, key: OccurrenceKey) -> TimeValue {
    match when {
        When::Timed { zone, .. } => zoned(zone, key.start()),
        When::AllDay { .. } => TimeValue::Date(key.date()),
    }
}

/// Whether `rule` picks `first` by itself, without counting it as the first occurrence: asked of
/// the same rule started one interval earlier, which keeps its alignment and its defaults.
fn rule_picks(rule: &Rule, first: DateTime) -> bool {
    let interval = i64::from(rule.interval);
    let back = match rule.freq {
        Freq::Day => Span::new().try_days(interval),
        Freq::Week => Span::new().try_weeks(interval),
        Freq::Month => Span::new().try_months(interval),
        Freq::Year => Span::new().try_years(interval),
    };
    let (Ok(earlier), Ok(next)) = (
        back.and_then(|back| first.date().checked_sub(back)),
        first.date().tomorrow(),
    ) else {
        return true;
    };
    // A day of the month that the earlier month lacks: the rule's day is taken from the start
    // unless it names weekdays or month days, and then it picks the start.
    if earlier.day() != first.day() && rule.by_weekday.is_empty() && rule.by_month_day.is_empty() {
        return true;
    }
    let repeat = Repeat::Rule(rule.clone());
    starts(
        &repeat,
        End::Never,
        earlier.to_datetime(first.time()),
        first.date()..next,
    )
    .contains(&first)
}

fn trigger_of(reminder: Reminder) -> Trigger {
    Trigger {
        offset: Span::new()
            .minutes(-i64::from(reminder.minutes_before()))
            .fieldwise(),
        related: Related::Start,
    }
}
