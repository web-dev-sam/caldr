//! Reminder occurrences: the event's own setting or its type's default.

use super::*;

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one document, read back through each part"
)]
fn reminders_come_from_the_events_own_setting_or_its_types_default() {
    use caldr_core::{ReminderSettingInput, next_reminders};

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    store
        .update_type(
            work.id,
            crate::TypeChange {
                default_reminder: Some(Some(Reminder::new(10).unwrap())),
                ..crate::TypeChange::default()
            },
        )
        .unwrap();
    let follows = store
        .add_event(input(
            work.id,
            "Standup",
            at(date(2026, 11, 26).at(9, 0, 0, 0), 15),
        ))
        .unwrap();
    let mut own = input(
        work.id,
        "Dentist",
        at(date(2026, 11, 26).at(14, 0, 0, 0), 30),
    );
    own.reminder = ReminderSetting::At(Reminder::new(60).unwrap());
    own.location = Place::parse("Main street 1", None);
    let own = store.add_event(own).unwrap();
    let mut silent = input(
        work.id,
        "Holiday",
        WhenInput::AllDay {
            date: "2026-11-27".to_owned(),
            days: 1,
        },
    );
    silent.reminder = ReminderSetting::None;
    let silent = store.add_event(silent).unwrap();
    store
        .add_event(input(
            work.id,
            "Later",
            at(date(2026, 12, 30).at(9, 0, 0, 0), 15),
        ))
        .unwrap();
    assert_eq!(stored(&store, follows.id, &[REMINDER]), None);
    assert_eq!(
        stored(&store, own.id, &[REMINDER]).as_deref(),
        Some(r#""{"kind":"at","minutesBefore":60}""#)
    );

    let mut store = open(&path);
    let utc = |day: i8, hour: i8, minute: i8| {
        date(2026, 11, day)
            .at(hour, minute, 0, 0)
            .to_zoned(TimeZone::UTC)
            .unwrap()
            .timestamp()
    };
    let (from, until) = (utc(26, 0, 0), utc(28, 0, 0));
    let mut found = store
        .reminder_occurrences(from, until, &home(), NOW)
        .unwrap();
    found.sort_by_key(|occurrence| occurrence.start);
    let summary: Vec<_> = found
        .iter()
        .map(|occurrence| (occurrence.event_id, occurrence.start, occurrence.all_day))
        .collect();
    assert_eq!(
        summary,
        [
            (follows.id, utc(26, 8, 0), false),
            (own.id, utc(26, 13, 0), false),
            // Midnight on Amsterdam's clock.
            (silent.id, utc(26, 23, 0), true),
        ],
        "the event a month on is outside the range"
    );
    let due = next_reminders(found, from, until);
    let fired: Vec<_> = due
        .iter()
        .map(|reminder| {
            (
                reminder.title.as_str().to_owned(),
                reminder.fire_at,
                reminder.location.as_ref().map(|place| place.label.clone()),
            )
        })
        .collect();
    assert_eq!(
        fired,
        [
            ("Standup".to_owned(), utc(26, 7, 50), None),
            (
                "Dentist".to_owned(),
                utc(26, 12, 0),
                Some("Main street 1".to_owned())
            ),
        ]
    );

    store
        .update_event(
            follows.id,
            patch(EventPatch {
                reminder: Some(ReminderSettingInput::None),
                ..EventPatch::default()
            }),
        )
        .unwrap();
    let after = open(&path)
        .reminder_occurrences(from, until, &home(), NOW)
        .unwrap();
    let standup = after
        .iter()
        .find(|occurrence| occurrence.event_id == follows.id)
        .unwrap();
    assert_eq!(standup.setting, ReminderSetting::None);
}
