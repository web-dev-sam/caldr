use std::collections::BTreeMap;

use jiff::civil::date;

use super::*;

/// Zones from POSIX rules, so the tests read no zone database. Amsterdam: CET, CEST from the last
/// Sunday of March 02:00 to the last Sunday of October 03:00.
pub(crate) struct TestZones(BTreeMap<&'static str, TimeZone>);

impl TestZones {
    pub(crate) fn new() -> Self {
        Self(BTreeMap::from([
            (
                "Europe/Amsterdam",
                TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap(),
            ),
            (
                "America/New_York",
                TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap(),
            ),
            ("UTC", TimeZone::UTC),
        ]))
    }

    pub(crate) fn zone(&self, name: &str) -> TimeZone {
        self.0[name].clone()
    }
}

impl Zones for TestZones {
    fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
        self.0.get(name.as_str()).cloned()
    }
}

fn timed(start: DateTime, zone: &str, duration: u32) -> WhenInput {
    WhenInput::Timed {
        date: start.date().to_string(),
        time: start.strftime("%H:%M").to_string(),
        zone: zone.to_owned(),
        duration,
    }
}

#[test]
fn a_typed_date_and_time_are_read_on_the_24_hour_clock() {
    let zones = TestZones::new();
    let typed = |date: &str, time: &str| {
        WhenInput::Timed {
            date: date.to_owned(),
            time: time.to_owned(),
            zone: "UTC".to_owned(),
            duration: 20,
        }
        .check(&zones)
    };
    let start = |when: When| match when {
        When::Timed { start, .. } => Some(start),
        When::AllDay { .. } => None,
    };
    assert_eq!(
        typed("2026-11-26", "9:05").map(start),
        Ok(Some(date(2026, 11, 26).at(9, 5, 0, 0)))
    );
    assert_eq!(
        typed(" 2026-11-26 ", "23:59").map(start),
        Ok(Some(date(2026, 11, 26).at(23, 59, 0, 0)))
    );
    for time in ["", "24:00", "9", "9:5", "12:60", "9:05 PM", "09:05:00"] {
        assert_eq!(
            typed("2026-11-26", time),
            Err(EventError::BadTime),
            "{time:?}"
        );
    }
    for day in ["", "2026-02-30", "26-11-2026", "2026-11-26T09:00"] {
        assert_eq!(typed(day, "09:00"), Err(EventError::BadDate), "{day:?}");
    }
}

#[test]
fn a_title_is_stored_trimmed_and_must_say_something() {
    assert_eq!(Title::parse("  Dentist ").unwrap().as_str(), "Dentist");
    assert_eq!(Title::parse(" \n"), Err(EventError::EmptyTitle));
    let at_limit = "é".repeat(200);
    assert!(Title::parse(&at_limit).is_ok());
    assert_eq!(
        Title::parse(&format!("{at_limit}é")),
        Err(EventError::TitleTooLong { max: 200 })
    );
}

#[test]
fn an_event_lasts_at_least_a_minute_or_a_day_and_at_most_a_year() {
    assert_eq!(Minutes::new(0), Err(EventError::NoDuration));
    assert_eq!(Minutes::new(1).unwrap().get(), 1);
    assert!(Minutes::new(366 * 24 * 60).is_ok());
    assert_eq!(
        Minutes::new(366 * 24 * 60 + 1),
        Err(EventError::TooLong { days: 366 })
    );
    assert_eq!(Days::new(0), Err(EventError::NoDays));
    assert!(Days::new(366).is_ok());
    assert_eq!(Days::new(367), Err(EventError::TooLong { days: 366 }));
}

#[test]
fn a_zone_this_device_does_not_know_is_refused() {
    let zones = TestZones::new();
    assert_eq!(
        timed(date(2026, 11, 26).at(9, 0, 0, 0), "Mars/Olympus", 20).check(&zones),
        Err(EventError::UnknownZone {
            zone: "Mars/Olympus".to_owned()
        })
    );
}

fn input(when: WhenInput) -> EventInput {
    EventInput {
        type_id: Some(TypeId::new(Uuid::from_u128(1))),
        title: "Dentist".to_owned(),
        when,
        repeat: None,
        end: None,
        completable: None,
        location: String::new(),
        location_lat_lon: None,
        description: String::new(),
        reminder: None,
    }
}

#[test]
fn a_new_event_without_a_type_is_refused() {
    let input = EventInput {
        type_id: None,
        ..input(timed(date(2026, 11, 26).at(9, 0, 0, 0), "UTC", 20))
    };
    assert_eq!(input.check(&TestZones::new()), Err(EventError::NoType));
}

#[test]
fn a_new_event_follows_its_types_reminder_unless_it_sets_one() {
    let zones = TestZones::new();
    let when = || timed(date(2026, 11, 26).at(9, 0, 0, 0), "UTC", 20);
    assert_eq!(
        input(when()).check(&zones).unwrap().reminder,
        ReminderSetting::TypeDefault
    );
    let own = EventInput {
        reminder: Some(ReminderSettingInput::At { minutes_before: 30 }),
        ..input(when())
    };
    assert_eq!(
        own.check(&zones).unwrap().reminder,
        ReminderSetting::At(crate::Reminder::new(30).unwrap())
    );
    let too_early = EventInput {
        reminder: Some(ReminderSettingInput::At {
            minutes_before: u32::MAX,
        }),
        ..input(when())
    };
    assert_eq!(
        too_early.check(&zones),
        Err(EventError::InvalidReminder {
            reason: ReminderError::TooEarly { days: 28 }
        })
    );
    let patch = EventPatch {
        reminder: Some(ReminderSettingInput::None),
        ..EventPatch::default()
    };
    assert_eq!(
        patch.check(&zones).unwrap().reminder,
        Some(ReminderSetting::None)
    );
}

#[test]
fn a_new_event_left_without_series_fields_happens_once() {
    let sent = serde_json::json!({
        "typeId": "00000000-0000-4000-8000-000000000001",
        "title": "Dentist",
        "when": { "kind": "allDay", "date": "2026-11-26", "days": 1 },
        "location": "",
        "description": "",
    });
    let new = serde_json::from_value::<EventInput>(sent)
        .unwrap()
        .check(&TestZones::new())
        .unwrap();
    assert_eq!(
        (new.repeat, new.end, new.completable),
        (Repeat::None, End::Never, false)
    );
}

#[test]
fn a_repeat_is_checked_with_its_end_and_settles_what_follows_from_it() {
    let zones = TestZones::new();
    let when = || WhenInput::AllDay {
        date: "2026-11-26".to_owned(),
        days: 1,
    };
    let with = |repeat: Repeat, end: End| {
        EventInput {
            repeat: Some(repeat),
            end: Some(end.into()),
            ..input(when())
        }
        .check(&zones)
    };
    assert_eq!(
        with(
            Repeat::Rule(crate::Rule::every(crate::Freq::Day, 0)),
            End::Never
        ),
        Err(EventError::InvalidRepeat {
            reason: RepeatError::NoInterval
        })
    );
    let merged = with(Repeat::AfterCompleted { days: 3 }, End::Count { count: 2 }).unwrap();
    assert_eq!(
        merged.end,
        End::Never,
        "a repeat after completion has no end"
    );
    let watering = with(Repeat::AfterCompleted { days: 3 }, End::Never).unwrap();
    assert!(
        watering.completable,
        "a repeat after completion is completable"
    );
    let once = with(Repeat::None, End::Count { count: 4 }).unwrap();
    assert_eq!(
        once.end,
        End::Never,
        "an event that happens once has no end"
    );
}

#[test]
fn a_patch_checks_only_the_fields_it_carries() {
    let zones = TestZones::new();
    let change = EventPatch {
        title: Some(" Lunch ".to_owned()),
        location: Some(String::new()),
        ..EventPatch::default()
    }
    .check(&zones)
    .unwrap();
    assert_eq!(change.title.unwrap().as_str(), "Lunch");
    assert_eq!(change.location, Some(None));
    assert_eq!(change.when, None);
    assert_eq!(
        EventPatch {
            title: Some(String::new()),
            ..EventPatch::default()
        }
        .check(&zones),
        Err(EventError::EmptyTitle)
    );
}

fn instant(zones: &TestZones, zone: &str, at: DateTime) -> Timestamp {
    zones.zone(zone).to_zoned(at).unwrap().timestamp()
}

#[test]
fn a_start_inside_the_spring_forward_gap_moves_forward_by_the_gap() {
    let zones = TestZones::new();
    // 2026-03-29 02:00 CET becomes 03:00 CEST in Amsterdam: 02:30 does not exist.
    let when = timed(date(2026, 3, 29).at(2, 30, 0, 0), "Europe/Amsterdam", 60)
        .check(&zones)
        .unwrap();
    let Some(Timing::Timed { start, end }) = when.timing(&zones) else {
        panic!("timed");
    };
    assert_eq!(start.to_string(), "2026-03-29T01:30:00Z");
    assert_eq!(
        start,
        instant(
            &zones,
            "Europe/Amsterdam",
            date(2026, 3, 29).at(3, 30, 0, 0)
        )
    );
    assert_eq!(end.to_string(), "2026-03-29T02:30:00Z");
}

#[test]
fn a_start_that_happens_twice_on_the_fall_back_night_is_the_first() {
    let zones = TestZones::new();
    // 2026-10-25 03:00 CEST becomes 02:00 CET in Amsterdam: 02:30 happens at +02:00, then at +01:00.
    let when = timed(date(2026, 10, 25).at(2, 30, 0, 0), "Europe/Amsterdam", 60)
        .check(&zones)
        .unwrap();
    let Some(Timing::Timed { start, end }) = when.timing(&zones) else {
        panic!("timed");
    };
    assert_eq!(start.to_string(), "2026-10-25T00:30:00Z");
    // An hour later on the clock on the wall is 02:30 again, at +01:00.
    assert_eq!(end.to_string(), "2026-10-25T01:30:00Z");
}

#[test]
fn a_duration_is_elapsed_time_across_a_daylight_saving_change() {
    let zones = TestZones::new();
    let when = timed(
        date(2026, 3, 28).at(22, 0, 0, 0),
        "Europe/Amsterdam",
        10 * 60,
    )
    .check(&zones)
    .unwrap();
    let Some(Timing::Timed { start, end }) = when.timing(&zones) else {
        panic!("timed");
    };
    assert_eq!(end.duration_since(start), SignedDuration::from_hours(10));
    // Ten hours after 22:00 CET is 09:00 CEST, not 08:00.
    assert_eq!(
        end,
        instant(&zones, "Europe/Amsterdam", date(2026, 3, 29).at(9, 0, 0, 0))
    );
}

#[test]
fn an_all_day_event_covers_its_dates_in_no_zone() {
    let zones = TestZones::new();
    let when = WhenInput::AllDay {
        date: "2026-12-31".to_owned(),
        days: 2,
    }
    .check(&zones)
    .unwrap();
    assert_eq!(
        when.timing(&zones),
        Some(Timing::AllDay {
            first: date(2026, 12, 31),
            end: date(2027, 1, 2)
        })
    );
}

#[test]
fn a_stored_zone_this_device_does_not_know_reads_as_utc() {
    let zones = TestZones::new();
    let when = When::Timed {
        start: date(2026, 11, 26).at(9, 0, 0, 0),
        zone: TimeZoneName::new("Mars/Olympus"),
        duration: Minutes::new(20).unwrap(),
    };
    let Some(Timing::Timed { start, .. }) = when.timing(&zones) else {
        panic!("timed");
    };
    assert_eq!(start.to_string(), "2026-11-26T09:00:00Z");
}

#[test]
fn when_is_sent_tagged_with_its_kind() {
    let when = When::Timed {
        start: date(2026, 11, 26).at(9, 0, 0, 0),
        zone: TimeZoneName::new("Europe/Amsterdam"),
        duration: Minutes::new(20).unwrap(),
    };
    assert_eq!(
        serde_json::to_value(&when).unwrap(),
        serde_json::json!({
            "kind": "timed",
            "start": "2026-11-26T09:00:00",
            "zone": "Europe/Amsterdam",
            "duration": 20
        })
    );
    let input: WhenInput = serde_json::from_value(serde_json::json!({
        "kind": "allDay", "date": "2026-11-26", "days": 1
    }))
    .unwrap();
    assert_eq!(
        input,
        WhenInput::AllDay {
            date: "2026-11-26".to_owned(),
            days: 1
        }
    );
}
