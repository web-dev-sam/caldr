use caldr_core::{EventId, NotificationId, OccurrenceKey, Place, Reminder, Title};
use jiff::civil::date;

use super::*;

#[test]
fn an_alarm_goes_out_in_utc_with_whole_seconds_and_its_own_icon() {
    let home = TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
    let start = date(2026, 11, 27)
        .at(10, 0, 0, 0)
        .to_zoned(home.clone())
        .unwrap()
        .timestamp();
    let event_id = EventId::parse("00000000-0000-4000-8000-000000000001").unwrap();
    let key = OccurrenceKey::new(date(2026, 11, 27).at(10, 0, 0, 0));
    let reminder = DueReminder {
        id: NotificationId::for_occurrence(event_id, key),
        event_id,
        key,
        fire_at: start
            .checked_sub(jiff::SignedDuration::from_millis(15 * 60_000 - 400))
            .unwrap(),
        start,
        all_day: false,
        title: Title::parse("Dentist").unwrap(),
        location: Place::parse("Dentist street 1", None),
        reminder: Reminder::new(15).unwrap(),
    };
    let mut sent = serde_json::to_value(scheduled(&reminder, &home).unwrap()).unwrap();
    let source = sent.as_object_mut().unwrap().remove("sourceJson").unwrap();
    let expected = serde_json::json!({
        "id": reminder.id.get(),
        "title": "Dentist",
        "body": "10:00 · Dentist street 1",
        "schedule": {
            "at": {
                "date": "2026-11-27T08:45:00.000Z",
                "repeating": false,
                "allowWhileIdle": true,
            }
        },
        "icon": "ic_notification",
        "autoCancel": true,
    });
    assert_eq!(sent, expected);
    // What `batch` stores and the plugin reads back: the same notification, without itself.
    let stored: serde_json::Value = serde_json::from_str(source.as_str().unwrap()).unwrap();
    assert_eq!(stored, expected);
}

#[test]
fn a_stored_alarm_reads_back_as_pending_with_its_id_and_time() {
    let event_id = EventId::parse("00000000-0000-4000-8000-000000000001").unwrap();
    let key = OccurrenceKey::new(date(2026, 11, 27).at(10, 0, 0, 0));
    let fire_at: Timestamp = "2026-11-27T08:45:00Z".parse().unwrap();
    let reminder = DueReminder {
        id: NotificationId::for_occurrence(event_id, key),
        event_id,
        key,
        fire_at,
        start: fire_at,
        all_day: false,
        title: Title::parse("Dentist").unwrap(),
        location: None,
        reminder: Reminder::new(0).unwrap(),
    };
    let source = scheduled(&reminder, &TimeZone::UTC)
        .unwrap()
        .source_json
        .unwrap();
    let pending: Pending = serde_json::from_str(&source).unwrap();
    assert_eq!(pending.id, reminder.id.get());
    let fires: Timestamp = pending.schedule.unwrap().at.unwrap().date.parse().unwrap();
    assert_eq!(fires, fire_at);
}

#[test]
fn alarms_no_longer_wanted_or_long_overdue_are_cancelled() {
    // As the plugin's `getPending` writes them.
    let pending: Vec<Pending> = serde_json::from_value(serde_json::json!([
        { "id": 1, "title": "Kept", "schedule": { "at": { "date": "2026-11-27T12:00:00.000Z", "repeating": false } } },
        { "id": 2, "title": "Gone", "schedule": { "at": { "date": "2026-11-27T12:00:00.000Z", "repeating": false } } },
        { "id": 3, "title": "Never fired", "schedule": { "at": { "date": "2026-11-27T09:00:00.000Z", "repeating": false } } },
        { "id": 4, "title": "Just fired", "schedule": { "at": { "date": "2026-11-27T09:59:30.000Z", "repeating": false } } },
        { "id": 5, "title": "Other", "schedule": { "every": { "interval": "day", "count": 1 } } },
        { "id": 6, "title": "None" },
    ]))
    .unwrap();
    let now: Timestamp = "2026-11-27T10:00:00Z".parse().unwrap();
    assert_eq!(stale(&pending, &BTreeSet::from([1]), now), [2, 3]);
}
