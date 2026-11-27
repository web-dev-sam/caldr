use caldr_core::{EventId, NotificationId, OccurrenceKey, Place, Reminder, Title};
use jiff::civil::date;

use super::*;

fn home() -> TimeZone {
    TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap()
}

/// 2026-11-27 (a Friday) at `hour:minute` in Amsterdam.
fn at(day: i8, hour: i8, minute: i8) -> Timestamp {
    date(2026, 11, day)
        .at(hour, minute, 0, 0)
        .to_zoned(home())
        .unwrap()
        .timestamp()
}

fn due(start: Timestamp, all_day: bool, place: Option<&str>) -> DueReminder {
    DueReminder {
        id: NotificationId::for_occurrence(
            EventId::parse("00000000-0000-4000-8000-000000000001").unwrap(),
            OccurrenceKey::new(date(2026, 11, 27).at(10, 0, 0, 0)),
        ),
        event_id: EventId::parse("00000000-0000-4000-8000-000000000001").unwrap(),
        key: OccurrenceKey::new(date(2026, 11, 27).at(10, 0, 0, 0)),
        fire_at: start,
        start,
        all_day,
        title: Title::parse("Dentist").unwrap(),
        location: place.and_then(|label| Place::parse(label, None)),
        reminder: Reminder::new(0).unwrap(),
    }
}

#[test]
fn the_body_says_when_on_the_home_clock_and_where() {
    let read = at(27, 9, 50);
    let cases = [
        (
            due(at(27, 10, 0), false, Some("Dentist street 1")),
            "10:00 · Dentist street 1",
        ),
        (due(at(28, 10, 0), false, None), "Tomorrow 10:00"),
        (due(at(30, 8, 5), false, None), "Mon 30 Nov 08:05"),
        (due(at(27, 0, 0), true, None), "Today"),
        (due(at(28, 0, 0), true, Some("Home")), "Tomorrow · Home"),
        (due(at(30, 0, 0), true, None), "Mon 30 Nov"),
    ];
    for (reminder, expected) in cases {
        assert_eq!(body(&reminder, read, &home()), expected);
    }
}
