//! Delivers reminders; core says what fires, when and under which id. The desktop shows each one from a
//! timer while caldr runs (in the tray when the window is closed); Android hands the next week to the
//! system as exact alarms, which fire with caldr closed. Both recompute when the document changes:
//! [`crate::Shared::change`] wakes them.

#[cfg(any(test, target_os = "android"))]
mod alarms;
#[cfg(target_os = "android")]
mod android;
#[cfg(desktop)]
mod desktop;

use caldr_core::{DueReminder, ReminderOccurrence};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use tauri::AppHandle;

use crate::Shared;
use crate::commands::on_worker;
use crate::error::AppError;
use crate::settings::DeviceState;

#[cfg(target_os = "android")]
pub(crate) use android::plugin;

/// How far ahead reminders are computed: the desktop's timer looks no further, Android schedules no
/// further (the next start or change extends it).
const LOOKAHEAD: SignedDuration = SignedDuration::from_hours(7 * 24);

/// Recomputes at least this often even when nothing changed: the window rolls on and the home zone can
/// change under an all-day event.
const RECHECK: SignedDuration = SignedDuration::from_hours(1);

/// Starts delivering reminders: an initial pass now, then one after every change.
pub(crate) fn start(app: &AppHandle, shared: Shared, device: DeviceState) {
    #[cfg(desktop)]
    tauri::async_runtime::spawn(desktop::run(app.clone(), shared, device));
    #[cfg(target_os = "android")]
    {
        // Android keeps no state of its own: the plugin's store says what is scheduled.
        drop(device);
        tauri::async_runtime::spawn(android::run(app.clone(), shared));
    }
    #[cfg(not(any(desktop, target_os = "android")))]
    drop((app, shared, device));
}

/// The occurrences whose reminders fire in `[from, until)`, read from the document.
fn occurrences(
    shared: &Shared,
    from: Timestamp,
    until: Timestamp,
    home: &TimeZone,
    now: Timestamp,
) -> Result<Vec<ReminderOccurrence>, AppError> {
    Ok(shared.lock().reminder_occurrences(from, until, home, now)?)
}

/// A notification's text under the event's title: when it starts on the home clock, relative to the
/// day it is read on (`read_at`), and where. `10:00 · Dentist street 1`, `Tomorrow 10:00`,
/// `Mon 30 Nov 10:00`; an all-day event names only its day.
fn body(reminder: &DueReminder, read_at: Timestamp, home: &TimeZone) -> String {
    let today = read_at.to_zoned(home.clone()).date();
    let start = reminder.start.to_zoned(home.clone());
    let day = if start.date() == today {
        None
    } else if today.tomorrow().ok() == Some(start.date()) {
        Some("Tomorrow".to_owned())
    } else {
        Some(start.strftime("%a %-d %b").to_string())
    };
    let mut text = match (reminder.all_day, day) {
        (true, None) => "Today".to_owned(),
        (true, Some(day)) => day,
        (false, None) => start.strftime("%H:%M").to_string(),
        (false, Some(day)) => format!("{day} {}", start.strftime("%H:%M")),
    };
    if let Some(place) = &reminder.location {
        text.push_str(" · ");
        text.push_str(&place.label);
    }
    text
}

/// Asks for permission to show notifications if nobody has decided yet (Android 13 and later; the UI
/// calls this the first time a reminder is set) and answers whether caldr may show them. The desktop
/// needs no permission.
#[tauri::command]
#[specta::specta]
pub(crate) async fn ensure_notification_permission(app: AppHandle) -> Result<bool, AppError> {
    on_worker(move || Ok(permission(&app))).await
}

#[cfg(desktop)]
fn permission(_: &AppHandle) -> bool {
    true
}

#[cfg(mobile)]
fn permission(app: &AppHandle) -> bool {
    use tauri::plugin::PermissionState;
    use tauri_plugin_notification::NotificationExt;

    let notification = app.notification();
    let state = match notification.permission_state() {
        Ok(PermissionState::Prompt | PermissionState::PromptWithRationale) => {
            notification.request_permission()
        }
        decided => decided,
    };
    match state {
        Ok(state) => state == PermissionState::Granted,
        Err(error) => {
            eprintln!("caldr reminders: couldn't ask to show notifications: {error}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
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
}
