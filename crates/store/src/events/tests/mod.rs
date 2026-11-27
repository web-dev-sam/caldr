use std::collections::HashMap;
use std::fs;
use std::time::{Duration, Instant};

use automerge::ActorId;
use caldr_core::{
    ByWeekday, DayRange, End, EventError, EventInput, EventPatch, Freq, GridView, LatLon, Override,
    PastPlace, Place, Reminder, ReminderSetting, Repeat, Rule, TimeZoneName, Title, TypeId,
    TypeName, Weekday as RuleWeekday, WhenInput, Zones,
};
use jiff::civil::{Date, DateTime, Weekday, date};

use super::*;
use crate::tests::{TestZones, open};

mod changes;
mod descriptions;
mod places;
mod reminders;
mod series;
mod speed;
mod types;

const HOME: &str = "Europe/Amsterdam";

/// Long before every event in these tests: nothing is missed.
const NOW: Timestamp = Timestamp::UNIX_EPOCH;

fn home() -> TimeZone {
    TestZones.get(&TimeZoneName::new(HOME)).unwrap()
}

fn input(type_id: TypeId, title: &str, when: WhenInput) -> NewEvent {
    EventInput {
        type_id: Some(type_id),
        title: title.to_owned(),
        when,
        repeat: None,
        end: None,
        completable: None,
        location: String::new(),
        location_lat_lon: None,
        description: String::new(),
        reminder: None,
    }
    .check(&TestZones)
    .unwrap()
}

fn at(start: DateTime, duration: u32) -> WhenInput {
    WhenInput::Timed {
        date: start.date().to_string(),
        time: start.strftime("%H:%M").to_string(),
        zone: HOME.to_owned(),
        duration,
    }
}

fn patch(patch: EventPatch) -> EventChange {
    patch.check(&TestZones).unwrap()
}

fn week_of(day: Date) -> DayRange {
    GridView::Week.range(day, Weekday::Monday)
}

fn titles(store: &Store, range: DayRange) -> Vec<String> {
    let mut titles: Vec<_> = store
        .occurrences(range, &home(), NOW)
        .unwrap()
        .into_iter()
        .map(|occurrence| occurrence.title.as_str().to_owned())
        .collect();
    titles.sort();
    titles
}

fn stored(store: &Store, id: EventId, path: &[&str]) -> Option<String> {
    let mut obj = map_at(
        &store.doc,
        &events_map(&store.doc).unwrap()?,
        &id.to_string(),
    )
    .unwrap()?;
    let (last, parents) = path.split_last()?;
    for key in parents {
        obj = map_at(&store.doc, &obj, key).unwrap()?;
    }
    match store.doc.get(&obj, *last).unwrap()? {
        (Value::Object(ObjType::Text), text) => Some(store.doc.text(&text).unwrap()),
        (Value::Scalar(scalar), _) => Some(scalar.to_string()),
        _ => None,
    }
}

fn series(type_id: TypeId, title: &str, start: DateTime, repeat: Repeat, end: End) -> NewEvent {
    NewEvent {
        repeat,
        end,
        ..input(type_id, title, at(start, 30))
    }
}

fn every(freq: Freq, interval: u32) -> Repeat {
    Repeat::Rule(Rule::every(freq, interval))
}

fn key(at: DateTime) -> OccurrenceKey {
    OccurrenceKey::new(at)
}
