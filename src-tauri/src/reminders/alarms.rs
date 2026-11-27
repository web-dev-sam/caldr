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
mod tests;
