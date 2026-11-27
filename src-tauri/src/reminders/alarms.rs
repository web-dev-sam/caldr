//! What Android's alarms are made of: the notifications caldr hands to the plugin's Kotlin `batch`
//! command, and which pending ones to cancel. Pure, so it is tested on the desktop too.

use std::collections::BTreeSet;

use caldr_core::DueReminder;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, Unit};
use serde::{Deserialize, Serialize};

/// The status bar icon, `res/drawable/ic_notification.xml`.
const ICON: &str = "ic_notification";

/// A stored alarm this far past its time never fired (the phone was off, or caldr force-stopped).
const OVERDUE: SignedDuration = SignedDuration::from_mins(1);

/// One scheduled notification as the Kotlin `Notification` reads it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Scheduled {
    id: i32,
    title: String,
    body: String,
    schedule: ScheduleAt,
    icon: &'static str,
    auto_cancel: bool,
    /// This notification as JSON, without this field. `batch` stores exactly this text, and
    /// `getPending` and the boot receiver read the store back: without it the plugin stores "null",
    /// which `getPending` cannot read and the boot receiver skips.
    #[serde(skip_serializing_if = "Option::is_none")]
    source_json: Option<String>,
}

#[derive(Debug, Serialize)]
struct ScheduleAt {
    at: At,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct At {
    /// UTC with whole seconds and the milliseconds written out: Kotlin parses
    /// `yyyy-MM-dd'T'HH:mm:ss.SSS'Z'`, so an offset fails and nanoseconds would shift the time.
    date: String,
    repeating: bool,
    allow_while_idle: bool,
}

/// What `getPending` answers per notification; only an `at` schedule has a fire time caldr reads.
#[derive(Debug, Deserialize)]
pub(super) struct Pending {
    id: i32,
    #[serde(default)]
    schedule: Option<PendingSchedule>,
}

#[derive(Debug, Deserialize)]
struct PendingSchedule {
    #[serde(default)]
    at: Option<PendingAt>,
}

#[derive(Debug, Deserialize)]
struct PendingAt {
    date: String,
}

/// `reminder` as an exact alarm: whole seconds, allowed to wake the phone from idle, its icon set
/// here. The body is read when it fires, so it is relative to the day it fires on.
pub(super) fn scheduled(reminder: &DueReminder, home: &TimeZone) -> Option<Scheduled> {
    let fire_at = reminder.fire_at.round(Unit::Second).ok()?;
    let mut scheduled = Scheduled {
        id: reminder.id.get(),
        title: reminder.title.as_str().to_owned(),
        body: super::body(reminder, fire_at, home),
        schedule: ScheduleAt {
            at: At {
                date: fire_at.strftime("%Y-%m-%dT%H:%M:%S.000Z").to_string(),
                repeating: false,
                allow_while_idle: true,
            },
        },
        icon: ICON,
        auto_cancel: true,
        source_json: None,
    };
    scheduled.source_json = Some(serde_json::to_string(&scheduled).ok()?);
    Some(scheduled)
}

/// The stored alarms to cancel: those still ahead that are no longer wanted, and those more than
/// [`OVERDUE`] past, which never fired and would otherwise fire late after the next reboot.
/// Cancelling also dismisses a shown notification under that id, so one that just fired, or whose
/// time is unknown, is left alone.
pub(super) fn stale(pending: &[Pending], wanted: &BTreeSet<i32>, now: Timestamp) -> Vec<i32> {
    let overdue = now.checked_sub(OVERDUE).unwrap_or(Timestamp::MIN);
    pending
        .iter()
        .filter(|pending| {
            let fires = pending
                .schedule
                .as_ref()
                .and_then(|schedule| schedule.at.as_ref())
                .and_then(|at| at.date.parse::<Timestamp>().ok());
            fires.is_some_and(|fires| {
                (fires > now && !wanted.contains(&pending.id)) || fires < overdue
            })
        })
        .map(|pending| pending.id)
        .collect()
}

#[cfg(test)]
mod tests {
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
}
