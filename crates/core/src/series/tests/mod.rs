use std::collections::BTreeMap;

use jiff::civil::{DateTime, date};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use uuid::Uuid;

use super::*;
use crate::event::tests::TestZones;
use crate::{
    ByWeekday, DayRange, Days, Event, EventId, Freq, GridView, Minutes, NewEvent, Occurrence, Rule,
    TimeZoneName, Window,
};

mod expand;
mod preview;
mod scope;
mod whole_series;

const HOME: &str = "Europe/Amsterdam";

fn home() -> TimeZone {
    TestZones::new().zone(HOME)
}

fn timed_in(zone: &str, start: DateTime, minutes: u32) -> When {
    When::Timed {
        start,
        zone: TimeZoneName::new(zone),
        duration: Minutes::new(minutes).unwrap(),
    }
}

fn timed(start: DateTime, minutes: u32) -> When {
    timed_in(HOME, start, minutes)
}

fn all_day(start: Date, days: u32) -> When {
    When::AllDay {
        start,
        days: Days::new(days).unwrap(),
    }
}

fn event(when: When, repeat: Repeat, end: End) -> Event {
    NewEvent {
        type_id: TypeId::new(Uuid::from_u128(1)),
        title: Title::parse("Run").unwrap(),
        when,
        repeat,
        end,
        completable: false,
        location: None,
        description: String::new(),
        reminder: crate::ReminderSetting::TypeDefault,
        overrides: BTreeMap::new(),
        completions: BTreeMap::new(),
    }
    .into_event(EventId::new(Uuid::from_u128(1)))
}

fn every(freq: Freq, interval: u32) -> Repeat {
    Repeat::Rule(Rule::every(freq, interval))
}

fn week_of(day: Date) -> Window {
    GridView::Week
        .range(day, jiff::civil::Weekday::Monday)
        .window(&home())
}

fn days(first: Date, days: u32) -> Window {
    DayRange { first, days }.window(&home())
}

fn instant(at: DateTime) -> Timestamp {
    home().to_zoned(at).unwrap().timestamp()
}

fn expanded(event: &Event, window: &Window, now: DateTime) -> Vec<Occurrence> {
    let mut found = expand(event, window, instant(now), &TestZones::new(), &home());
    found.sort_by_key(|occurrence| occurrence.start);
    found
}

/// Each occurrence's start on the home clock.
fn starts_of(found: &[Occurrence]) -> Vec<DateTime> {
    found.iter().map(|occurrence| occurrence.start).collect()
}

fn key(at: DateTime) -> OccurrenceKey {
    OccurrenceKey::new(at)
}

const LONG_AGO: DateTime = date(2000, 1, 1).at(0, 0, 0, 0);

fn edit(event: &Event, at: DateTime, scope: Scope, change: EventChange) -> SeriesEdit {
    edit_scope(
        event,
        key(at),
        scope,
        change,
        EventId::new(Uuid::from_u128(2)),
        &TestZones::new(),
        &home(),
    )
    .unwrap()
}

fn titled(title: &str) -> EventChange {
    EventChange {
        title: Some(Title::parse(title).unwrap()),
        ..EventChange::default()
    }
}
