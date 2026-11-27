use jiff::civil::date;
use uuid::Uuid;

use super::*;

fn event(n: u128) -> EventId {
    EventId::new(Uuid::from_u128(n))
}

fn at(hour: i8, minute: i8) -> Timestamp {
    date(2026, 11, 27)
        .at(hour, minute, 0, 0)
        .to_zoned(jiff::tz::TimeZone::UTC)
        .unwrap()
        .timestamp()
}

fn minutes(n: u32) -> Reminder {
    Reminder::new(n).unwrap()
}

/// An occurrence of event `n` at `hour:00` UTC on 2026-11-27, with a 10-minute type default.
fn occurrence(n: u128, hour: i8) -> ReminderOccurrence {
    ReminderOccurrence {
        event_id: event(n),
        key: OccurrenceKey::new(date(2026, 11, 27).at(hour, 0, 0, 0)),
        start: at(hour, 0),
        all_day: false,
        title: Title::parse(&format!("Event {n}")).unwrap(),
        location: None,
        setting: ReminderSetting::TypeDefault,
        type_default: Some(minutes(10)),
        completed: false,
    }
}

fn fire_times(due: &[DueReminder]) -> Vec<Timestamp> {
    due.iter().map(|reminder| reminder.fire_at).collect()
}

#[test]
fn a_reminder_is_at_most_four_weeks_ahead() {
    assert_eq!(minutes(0).minutes_before(), 0);
    assert!(Reminder::new(Reminder::MAX_MINUTES_BEFORE).is_ok());
    assert_eq!(
        Reminder::new(Reminder::MAX_MINUTES_BEFORE + 1),
        Err(ReminderError::TooEarly { days: 28 })
    );
}

#[test]
fn the_input_is_checked_and_shares_the_wire_shape() {
    let input: ReminderSettingInput =
        serde_json::from_str(r#"{"kind":"at","minutesBefore":15}"#).unwrap();
    let setting = input.check().unwrap();
    assert_eq!(setting, ReminderSetting::At(minutes(15)));
    assert_eq!(
        serde_json::to_string(&setting).unwrap(),
        r#"{"kind":"at","minutesBefore":15}"#
    );
    let default: ReminderSettingInput = serde_json::from_str(r#"{"kind":"typeDefault"}"#).unwrap();
    assert_eq!(default.check(), Ok(ReminderSetting::TypeDefault));
    assert_eq!(
        ReminderSettingInput::At {
            minutes_before: u32::MAX
        }
        .check(),
        Err(ReminderError::TooEarly { days: 28 })
    );
}

#[test]
fn how_long_before_is_read_as_typed_in_its_unit() {
    let before = |amount: &str, unit: LeadUnit| {
        ReminderSettingInput::Before {
            amount: amount.to_owned(),
            unit,
        }
        .check()
    };
    let input: ReminderSettingInput =
        serde_json::from_str(r#"{"kind":"before","amount":" 2 ","unit":"hours"}"#).unwrap();
    assert_eq!(input.check(), Ok(ReminderSetting::At(minutes(120))));
    assert_eq!(
        before("0", LeadUnit::Minutes),
        Ok(ReminderSetting::At(minutes(0)))
    );
    assert_eq!(
        before("28", LeadUnit::Days),
        Ok(ReminderSetting::At(minutes(Reminder::MAX_MINUTES_BEFORE)))
    );
    for unreadable in ["", "abc", "-5", "1.5"] {
        assert_eq!(
            before(unreadable, LeadUnit::Hours),
            Err(ReminderError::NotWhole),
            "{unreadable:?}"
        );
    }
    let too_early = Err(ReminderError::TooEarly { days: 28 });
    assert_eq!(before("29", LeadUnit::Days), too_early);
    assert_eq!(before("4000000", LeadUnit::Days), too_early);
    assert_eq!(before("99999999999", LeadUnit::Minutes), too_early);
}

#[test]
fn the_events_own_setting_wins_over_the_types_default() {
    let follows = occurrence(1, 12);
    let own = ReminderOccurrence {
        setting: ReminderSetting::At(minutes(60)),
        ..occurrence(2, 12)
    };
    let none = ReminderOccurrence {
        setting: ReminderSetting::None,
        ..occurrence(3, 12)
    };
    let no_default = ReminderOccurrence {
        type_default: None,
        ..occurrence(4, 12)
    };
    let due = next_reminders([follows, own, none, no_default], at(0, 0), at(23, 0));
    let fired: Vec<_> = due
        .iter()
        .map(|reminder| (reminder.event_id, reminder.fire_at, reminder.reminder))
        .collect();
    assert_eq!(
        fired,
        [
            (event(2), at(11, 0), minutes(60)),
            (event(1), at(11, 50), minutes(10)),
        ]
    );
}

#[test]
fn a_completed_occurrence_has_no_reminder() {
    let done = ReminderOccurrence {
        completed: true,
        ..occurrence(1, 12)
    };
    assert_eq!(
        next_reminders([done], at(0, 0), at(23, 0)),
        Vec::<DueReminder>::new()
    );
}

#[test]
fn the_window_includes_its_start_and_excludes_its_end() {
    // Fire times 08:50, 09:50, 10:50.
    let all = || [occurrence(1, 9), occurrence(2, 10), occurrence(3, 11)];
    assert_eq!(
        fire_times(&next_reminders(all(), at(9, 50), at(10, 50))),
        [at(9, 50)]
    );
    assert_eq!(
        fire_times(&next_reminders(all(), at(8, 51), at(10, 51))),
        [at(9, 50), at(10, 50)]
    );
}

#[test]
fn a_reminder_already_past_is_not_due_even_before_the_start() {
    // Starts at 12:00, reminder at 11:50; it is now 11:55.
    assert_eq!(
        next_reminders([occurrence(1, 12)], at(11, 55), at(23, 0)),
        Vec::<DueReminder>::new()
    );
}

#[test]
fn reminders_come_earliest_first() {
    let early_start_long_lead = ReminderOccurrence {
        setting: ReminderSetting::At(minutes(120)),
        ..occurrence(1, 14)
    };
    let due = next_reminders(
        [occurrence(2, 15), early_start_long_lead, occurrence(3, 9)],
        at(0, 0),
        at(23, 0),
    );
    assert_eq!(fire_times(&due), [at(8, 50), at(12, 0), at(14, 50)]);
    let events: Vec<_> = due.iter().map(|reminder| reminder.event_id).collect();
    assert_eq!(events, [event(3), event(1), event(2)]);
}

#[test]
fn an_id_depends_only_on_the_event_and_the_occurrence() {
    let key = OccurrenceKey::new(date(2026, 11, 27).at(9, 0, 0, 0));
    let id = NotificationId::for_occurrence(event(7), key);
    assert_eq!(id, NotificationId::for_occurrence(event(7), key));
    assert!(id.get() >= 0);
    assert_ne!(id, NotificationId::for_occurrence(event(8), key));
    let next_day = OccurrenceKey::new(date(2026, 11, 28).at(9, 0, 0, 0));
    assert_ne!(id, NotificationId::for_occurrence(event(7), next_day));
    // Fixed by FNV-1a, not by this build: a changed value would orphan scheduled alarms.
    assert_eq!(id.get(), 1_491_334_882);
    let due = next_reminders([occurrence(7, 9)], at(0, 0), at(23, 0));
    assert_eq!(due[0].id, id);
    let with_others = next_reminders(
        [occurrence(5, 8), occurrence(7, 9), occurrence(6, 10)],
        at(0, 0),
        at(23, 0),
    );
    assert_eq!(with_others[1].id, id);
}

#[test]
fn a_colliding_id_takes_the_next_free_one() {
    // The same occurrence twice is the surest collision.
    let due = next_reminders([occurrence(1, 9), occurrence(1, 9)], at(0, 0), at(23, 0));
    let base = NotificationId::for_occurrence(event(1), due[0].key);
    assert_eq!(due[0].id, base);
    assert_eq!(due[1].id, base.next());
    assert_eq!(NotificationId(i32::MAX).next(), NotificationId(0));
}

#[test]
fn the_occurrence_range_reaches_the_longest_reminder_past_the_window() {
    let (first, last) = occurrence_range(at(9, 0), at(10, 0));
    assert_eq!(first, at(9, 0));
    assert_eq!(last, at(10, 0) + SignedDuration::from_hours(28 * 24));
    // An occurrence just inside the range fires inside the window, at the longest lead.
    let latest = ReminderOccurrence {
        start: last - SignedDuration::from_secs(1),
        setting: ReminderSetting::At(minutes(Reminder::MAX_MINUTES_BEFORE)),
        ..occurrence(1, 9)
    };
    assert_eq!(next_reminders([latest], first, at(10, 0)).len(), 1);
    assert_eq!(occurrence_range(at(9, 0), Timestamp::MAX).1, Timestamp::MAX);
}

#[test]
fn an_all_day_reminder_counts_back_from_midnight_at_home() {
    let amsterdam = TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
    let all_day = Timing::AllDay {
        first: date(2026, 11, 27),
        end: date(2026, 11, 28),
    };
    assert_eq!(
        reminder_start(&all_day, &amsterdam),
        Some(at(0, 0) - SignedDuration::from_hours(1))
    );
    let timed = Timing::Timed {
        start: at(9, 0),
        end: at(10, 0),
    };
    assert_eq!(reminder_start(&timed, &amsterdam), Some(at(9, 0)));
}

#[test]
fn a_skipped_midnight_starts_the_day_at_its_first_hour() {
    // Summer time begins at 00:00 on the third Sunday of October: 2026-10-18 starts at 01:00 (-02).
    let home = TimeZone::posix("BRT3BRST,M10.3.0/0,M2.3.0/0").unwrap();
    let all_day = Timing::AllDay {
        first: date(2026, 10, 18),
        end: date(2026, 10, 19),
    };
    let three_utc = date(2026, 10, 18)
        .at(3, 0, 0, 0)
        .to_zoned(TimeZone::UTC)
        .unwrap()
        .timestamp();
    assert_eq!(reminder_start(&all_day, &home), Some(three_utc));
}
