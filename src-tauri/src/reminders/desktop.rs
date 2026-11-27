//! The desktop's reminder timer: a task that sleeps until the next reminder, shows it, and remembers in
//! `device.json` the instant reminders were shown up to, so a restart neither repeats one nor drops one
//! whose event has not started yet. It sleeps in slices of at most a minute against the wall clock: a
//! monotonic sleep stops while the computer is suspended.

use std::sync::Arc;
use std::time::Duration;

use caldr_core::{DueReminder, Reminder, next_reminders};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;
use tokio::sync::Notify;

use super::{LOOKAHEAD, RECHECK};
use crate::Shared;
use crate::settings::DeviceState;
use crate::zones;

/// The longest single sleep: how late a reminder can be after the computer wakes from suspend.
const SLICE: Duration = Duration::from_secs(60);

/// A timed reminder still shows this long after its event started: a slice for a timer woken up late
/// after a suspend, and a margin over it for the pass itself. One missed while caldr was not running
/// whose event started earlier is skipped.
const LATE: SignedDuration = SignedDuration::from_mins(2);

/// After a failed read of the document, the next try.
const RETRY: SignedDuration = SignedDuration::from_mins(1);

/// What one pass of the timer does at `now`.
#[derive(Debug, PartialEq, Eq)]
struct Step {
    /// Due now, earliest first.
    show: Vec<DueReminder>,
    /// The new "shown up to": every reminder firing before it was shown or skipped.
    shown_up_to: Timestamp,
    /// When to look again, unless the document changes first.
    wake_at: Timestamp,
}

/// The window to ask core about at `now`: from where reminders were shown up to, or `now` on the first
/// run or after the clock was set back, never further back than a reminder can lead its event; to
/// [`LOOKAHEAD`] on.
fn window(now: Timestamp, shown_up_to: Option<Timestamp>) -> (Timestamp, Timestamp) {
    let lead = SignedDuration::from_mins(i64::from(Reminder::MAX_MINUTES_BEFORE));
    let earliest = now.checked_sub(lead).unwrap_or(Timestamp::MIN);
    // `shown_up_to` is just past the `now` it was set at, so the cap is too.
    let past_now = now
        .checked_add(SignedDuration::from_nanos(1))
        .unwrap_or(now);
    let from = shown_up_to.map_or(now, |shown| shown.min(past_now).max(earliest));
    (from, now.checked_add(LOOKAHEAD).unwrap_or(Timestamp::MAX))
}

/// The pure part of a pass: given `now`, where reminders were shown up to, and core's reminders for
/// [`window`], which to show, where "shown up to" moves, and when to wake next.
///
/// "Shown up to" moves to `now` on every pass, so a change that puts a reminder in the past (a new
/// event, a type's new default) shows nothing at once, and never moves back when the clock does.
fn step(
    now: Timestamp,
    shown_up_to: Option<Timestamp>,
    due: Vec<DueReminder>,
    home: &TimeZone,
) -> Step {
    let (past, ahead): (Vec<_>, Vec<_>) = due.into_iter().partition(|due| due.fire_at <= now);
    let today = now.to_zoned(home.clone()).date();
    let show = past
        .into_iter()
        .filter(|due| {
            let started_long_ago = due.start.checked_add(LATE).is_ok_and(|late| now >= late);
            // An all-day event "starts" at midnight: its reminder at the start is good all day.
            let its_day = due.all_day && due.start.to_zoned(home.clone()).date() == today;
            !started_long_ago || its_day
        })
        .collect();
    // Everything firing at or before `now` is dealt with; the window's start is inclusive.
    let past_now = now
        .checked_add(SignedDuration::from_nanos(1))
        .unwrap_or(now);
    let recheck = now.checked_add(RECHECK).unwrap_or(Timestamp::MAX);
    Step {
        show,
        shown_up_to: shown_up_to.map_or(past_now, |shown| shown.max(past_now)),
        wake_at: ahead
            .first()
            .map_or(recheck, |next| next.fire_at.min(recheck)),
    }
}

/// Why a pass runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wake {
    /// The start, or the time the timer slept until: everything since the last pass is caught up.
    Timer,
    /// The document changed before the timer's time: a reminder it put in the past was never due
    /// while the timer slept, so it is not shown now.
    Change,
}

impl Wake {
    /// Where the window starts for this pass.
    fn since(self, now: Timestamp, shown_up_to: Option<Timestamp>) -> Option<Timestamp> {
        match self {
            Self::Timer => shown_up_to,
            Self::Change => Some(now),
        }
    }
}

/// Runs for as long as caldr does.
pub(super) async fn run(app: AppHandle, shared: Shared, device: DeviceState) {
    let changed = shared.changed();
    let mut shown_up_to = {
        let device = device.clone();
        tauri::async_runtime::spawn_blocking(move || device.lock().reminders_shown_up_to())
            .await
            .ok()
            .flatten()
    };
    let mut wake = Wake::Timer;
    loop {
        let (app, shared, device) = (app.clone(), shared.clone(), device.clone());
        let passed = tauri::async_runtime::spawn_blocking(move || {
            pass(&app, &shared, &device, wake, shown_up_to)
        })
        .await;
        let wake_at = match passed {
            Ok((shown, wake_at)) => {
                shown_up_to = shown;
                wake_at
            }
            Err(error) => {
                eprintln!("caldr reminders: the timer's pass stopped: {error}");
                Timestamp::now()
                    .checked_add(RETRY)
                    .unwrap_or(Timestamp::MAX)
            }
        };
        wake = sleep_until(&changed, wake_at).await;
    }
}

/// One pass: shows what is due and keeps where reminders were shown up to. Answers the new "shown up
/// to" (kept in memory even when `device.json` cannot be written, so nothing repeats) and when to wake.
fn pass(
    app: &AppHandle,
    shared: &Shared,
    device: &DeviceState,
    wake: Wake,
    shown_up_to: Option<Timestamp>,
) -> (Option<Timestamp>, Timestamp) {
    let now = Timestamp::now();
    let (_, home) = zones::home();
    let (from, until) = window(now, wake.since(now, shown_up_to));
    let due = match super::occurrences(shared, from, until, &home, now) {
        Ok(occurrences) => next_reminders(occurrences, from, until),
        Err(error) => {
            eprintln!("caldr reminders: couldn't read the calendar: {error:?}");
            return (
                shown_up_to,
                now.checked_add(RETRY).unwrap_or(Timestamp::MAX),
            );
        }
    };
    let step = step(now, shown_up_to, due, &home);
    for reminder in &step.show {
        show(app, reminder, now, &home);
    }
    if let Err(error) = device.lock().set_reminders_shown_up_to(step.shown_up_to) {
        eprintln!("caldr reminders: couldn't keep which reminders were shown: {error}");
    }
    (Some(step.shown_up_to), step.wake_at)
}

/// Shows one reminder now. Linux without a notification server shows nothing and reports no error.
fn show(app: &AppHandle, reminder: &DueReminder, now: Timestamp, home: &TimeZone) {
    let shown = app
        .notification()
        .builder()
        .title(reminder.title.as_str())
        .body(super::body(reminder, now, home))
        .show();
    if let Err(error) = shown {
        eprintln!("caldr reminders: couldn't show a reminder: {error}");
    }
}

/// Sleeps until `wake_at` on the wall clock, or until the document changes; answers which came first.
async fn sleep_until(changed: &Arc<Notify>, wake_at: Timestamp) -> Wake {
    loop {
        let left = Timestamp::now().duration_until(wake_at);
        let Ok(left) = Duration::try_from(left) else {
            return Wake::Timer;
        };
        if left.is_zero() {
            return Wake::Timer;
        }
        if tokio::time::timeout(left.min(SLICE), changed.notified())
            .await
            .is_ok()
        {
            // Back from a suspend past the timer's time, the change came second.
            return if Timestamp::now() >= wake_at {
                Wake::Timer
            } else {
                Wake::Change
            };
        }
    }
}

#[cfg(test)]
mod tests;
