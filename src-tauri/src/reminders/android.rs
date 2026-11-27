//! Android: the next week of reminders, at most [`MAX_SCHEDULED`], scheduled as exact alarms that fire
//! with caldr closed and the screen off. They go through the notification plugin's Kotlin `batch`
//! command, the one that also stores them, so the plugin's boot receiver restores them after a reboot
//! and `getPending` lists them. `batch` has no Rust API, so caldr registers the same Kotlin class a
//! second time under its own plugin and calls it directly.
//!
//! That second instance reads its config from caldr's plugin key, while the boot receiver uses the
//! notification plugin's: each notification therefore names its icon itself, so both paths look alike.

use std::collections::BTreeSet;
use std::time::Duration;

use caldr_core::next_reminders;
use jiff::{SignedDuration, Timestamp};
use tauri::plugin::{PluginHandle, TauriPlugin};
use tauri::{AppHandle, Manager, Wry};

use super::alarms::{self, Pending, Scheduled};
use super::{LOOKAHEAD, RECHECK};
use crate::Shared;
use crate::zones;

/// The earliest reminders scheduled at once: well under Android's ~500 alarms per app, about nine a
/// day; the next pass extends the window.
const MAX_SCHEDULED: usize = 64;

/// After a failed pass, the next try.
const RETRY: Duration = Duration::from_secs(60);

/// caldr's handle on the notification plugin's Kotlin class.
struct Alarms(PluginHandle<Wry>);

/// The second handle on the notification plugin's Kotlin class; registered after the notification
/// plugin.
pub(crate) fn plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::new("caldr-reminders")
        .setup(|app, api| {
            let handle =
                api.register_android_plugin("app.tauri.notification", "NotificationPlugin")?;
            app.manage(Alarms(handle));
            Ok(())
        })
        .build()
}

/// Reschedules now, after every change, and at least every [`RECHECK`] while caldr runs; a failed pass
/// is tried again after [`RETRY`]. Each pass runs on a blocking worker: the plugin's calls block until
/// Kotlin answers.
pub(super) async fn run(app: AppHandle, shared: Shared) {
    let changed = shared.changed();
    let recheck = Duration::try_from(RECHECK).unwrap_or(Duration::from_secs(3600));
    loop {
        let (app, shared) = (app.clone(), shared.clone());
        let passed = tauri::async_runtime::spawn_blocking(move || reschedule(&app, &shared)).await;
        let next = match passed {
            Ok(Ok(())) => recheck,
            Ok(Err(error)) => {
                eprintln!("caldr reminders: couldn't schedule reminders: {error}");
                RETRY
            }
            Err(error) => {
                eprintln!("caldr reminders: scheduling stopped: {error}");
                RETRY
            }
        };
        // Either the document changed or the time is up: both mean schedule again.
        let _ = tokio::time::timeout(next, changed.notified()).await;
    }
}

fn reschedule(app: &AppHandle, shared: &Shared) -> Result<(), String> {
    let Some(alarms) = app.try_state::<Alarms>() else {
        return Err("the second handle on the notification plugin did not load".to_owned());
    };
    let alarms = &alarms.0;
    let now = Timestamp::now();
    // Kotlin refuses a time already past; a second's margin covers the call itself.
    let from = now
        .checked_add(SignedDuration::from_secs(1))
        .map_err(|error| error.to_string())?;
    let until = now.checked_add(LOOKAHEAD).unwrap_or(Timestamp::MAX);
    let (_, home) = zones::home();
    let occurrences = super::occurrences(shared, from, until, &home, now)
        .map_err(|error| format!("{error:?}"))?;
    let mut due = next_reminders(occurrences, from, until);
    due.truncate(MAX_SCHEDULED);
    let wanted: BTreeSet<i32> = due.iter().map(|reminder| reminder.id.get()).collect();

    let pending: Vec<Pending> = alarms
        .run_mobile_plugin("getPending", ())
        .map_err(|error| format!("getPending: {error}"))?;
    let stale = alarms::stale(&pending, &wanted, now);
    if !stale.is_empty() {
        alarms
            .run_mobile_plugin::<()>("cancel", serde_json::json!({ "notifications": stale }))
            .map_err(|error| format!("cancel: {error}"))?;
    }
    let notifications: Vec<Scheduled> = due
        .iter()
        .filter_map(|reminder| alarms::scheduled(reminder, &home))
        .collect();
    if !notifications.is_empty() {
        alarms
            .run_mobile_plugin::<serde_json::Value>(
                "batch",
                serde_json::json!({ "notifications": notifications }),
            )
            .map_err(|error| format!("batch: {error}"))?;
    }
    Ok(())
}
