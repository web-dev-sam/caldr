//! An event's one reminder and which reminders are due in a window of time. Delivery (alarms on Android,
//! a timer on desktop) lives in the shell; this module only says what fires, when, and under which id.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::num::IntErrorKind;

use jiff::civil::Time;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{EventId, OccurrenceKey, Place, Timing, Title};

/// A reminder a fixed number of minutes before an occurrence starts: `0` is at the start, at most
/// [`Reminder::MAX_DAYS_BEFORE`] days before. The panel offers minutes, hours and days; they are all
/// minutes here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    minutes_before: u32,
}

/// Why a reminder was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ReminderError {
    #[error("a reminder comes at most {days} days before the event")]
    TooEarly { days: u32 },
    /// How long before was typed as something other than a whole number.
    #[error("how long before a reminder comes is a whole number")]
    NotWhole,
}

impl Reminder {
    /// Four weeks: further ahead than that, a reminder is a different kind of event.
    pub const MAX_DAYS_BEFORE: u32 = 28;
    pub const MAX_MINUTES_BEFORE: u32 = Self::MAX_DAYS_BEFORE * 24 * 60;

    pub fn new(minutes_before: u32) -> Result<Self, ReminderError> {
        if minutes_before > Self::MAX_MINUTES_BEFORE {
            return Err(ReminderError::TooEarly {
                days: Self::MAX_DAYS_BEFORE,
            });
        }
        Ok(Self { minutes_before })
    }

    #[must_use]
    pub fn minutes_before(self) -> u32 {
        self.minutes_before
    }
}

/// An event's reminder: its type's default unless the event says otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ReminderSetting {
    /// Follows the type's default, including later changes to it.
    #[default]
    TypeDefault,
    /// No reminder, whatever the type's default.
    None,
    /// This reminder, whatever the type's default.
    At(Reminder),
}

impl ReminderSetting {
    /// The reminder that applies, given the type's default.
    #[must_use]
    pub fn resolve(self, type_default: Option<Reminder>) -> Option<Reminder> {
        match self {
            Self::TypeDefault => type_default,
            Self::None => None,
            Self::At(reminder) => Some(reminder),
        }
    }
}

/// [`ReminderSetting`] as the frontend sends it, before its rules are checked. Same wire shape, plus
/// `before`: how long before as typed in the panel, read here.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ReminderSettingInput {
    TypeDefault,
    None,
    At {
        minutes_before: u32,
    },
    /// `amount` of `unit`s before the start, `amount` as typed.
    Before {
        amount: String,
        unit: LeadUnit,
    },
}

/// The unit the panel's "how long before" is typed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum LeadUnit {
    Minutes,
    Hours,
    Days,
}

impl LeadUnit {
    const fn minutes(self) -> u32 {
        match self {
            Self::Minutes => 1,
            Self::Hours => 60,
            Self::Days => 24 * 60,
        }
    }
}

impl ReminderSettingInput {
    pub fn check(self) -> Result<ReminderSetting, ReminderError> {
        Ok(match self {
            Self::TypeDefault => ReminderSetting::TypeDefault,
            Self::None => ReminderSetting::None,
            Self::At { minutes_before } => ReminderSetting::At(Reminder::new(minutes_before)?),
            Self::Before { amount, unit } => {
                ReminderSetting::At(Reminder::new(lead_minutes(&amount, unit)?)?)
            }
        })
    }
}

/// Minutes in `amount` (a whole number, as typed) of `unit`. One too large to count is too early.
fn lead_minutes(amount: &str, unit: LeadUnit) -> Result<u32, ReminderError> {
    let too_early = ReminderError::TooEarly {
        days: Reminder::MAX_DAYS_BEFORE,
    };
    let count = amount.trim().parse::<u32>().map_err(|error| {
        if *error.kind() == IntErrorKind::PosOverflow {
            too_early
        } else {
            ReminderError::NotWhole
        }
    })?;
    count.checked_mul(unit.minutes()).ok_or(too_early)
}

/// The id a reminder's notification is scheduled and cancelled under: an `i32` because Android's are,
/// never negative. See [`NotificationId::for_occurrence`] and [`next_reminders`].
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(transparent)]
pub struct NotificationId(i32);

impl NotificationId {
    /// The id an occurrence asks for: a hash of the event id and the occurrence key (FNV-1a over the
    /// hyphenated event id and the key's civil fields), so it is the same on every run, device and
    /// version without storing anything. Two occurrences can ask for the same id; [`next_reminders`]
    /// settles that.
    #[must_use]
    pub fn for_occurrence(event_id: EventId, key: OccurrenceKey) -> Self {
        let mut hash = Fnv1a::new();
        // Writing into the hasher cannot fail.
        let _ = write!(hash, "{event_id}");
        let start = key.start();
        for field in [
            i64::from(start.year()),
            i64::from(start.month()),
            i64::from(start.day()),
            i64::from(start.hour()),
            i64::from(start.minute()),
            i64::from(start.second()),
            i64::from(start.subsec_nanosecond()),
        ] {
            hash.bytes(&field.to_le_bytes());
        }
        let folded = hash.0 ^ (hash.0 >> 32);
        Self(i32::try_from(folded & 0x7FFF_FFFF).unwrap_or(0))
    }

    #[must_use]
    pub fn get(self) -> i32 {
        self.0
    }

    /// The next id up, wrapping from `i32::MAX` to `0`.
    fn next(self) -> Self {
        Self(if self.0 == i32::MAX { 0 } else { self.0 + 1 })
    }
}

/// 64-bit FNV-1a: tiny, and its output is fixed by its definition, unlike `std`'s hashers.
struct Fnv1a(u64);

impl Fnv1a {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

impl std::fmt::Write for Fnv1a {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        self.bytes(text.as_bytes());
        Ok(())
    }
}

/// One occurrence as [`next_reminders`] needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReminderOccurrence {
    pub event_id: EventId,
    pub key: OccurrenceKey,
    /// When the occurrence starts: [`reminder_start`].
    pub start: Timestamp,
    /// An all-day occurrence: its notification names the day rather than a time.
    pub all_day: bool,
    pub title: Title,
    /// Where it happens, shown in the notification.
    pub location: Option<Place>,
    /// The event's own setting.
    pub setting: ReminderSetting,
    /// The default of the event's type.
    pub type_default: Option<Reminder>,
    pub completed: bool,
}

/// A reminder to deliver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DueReminder {
    /// Unique within one [`next_reminders`] result.
    pub id: NotificationId,
    pub event_id: EventId,
    pub key: OccurrenceKey,
    pub fire_at: Timestamp,
    pub start: Timestamp,
    pub all_day: bool,
    pub title: Title,
    pub location: Option<Place>,
    pub reminder: Reminder,
}

/// The instant a reminder counts back from: a timed occurrence's start, or the start of an all-day
/// occurrence's first day in the home zone (a midnight the zone skips moves forward to the day's first
/// instant). `None` only outside jiff's range.
#[must_use]
pub fn reminder_start(timing: &Timing, home: &TimeZone) -> Option<Timestamp> {
    match *timing {
        Timing::Timed { start, .. } => Some(start),
        Timing::AllDay { first, .. } => home
            .to_ambiguous_timestamp(first.to_datetime(Time::midnight()))
            .compatible()
            .ok(),
    }
}

/// The starts, from inclusive to until exclusive, of every occurrence whose reminder can fire in
/// `[from, until)`: a reminder is never after its start and at most [`Reminder::MAX_MINUTES_BEFORE`]
/// before it. Ask the store for the occurrences in this range, then pass them to [`next_reminders`].
#[must_use]
pub fn occurrence_range(from: Timestamp, until: Timestamp) -> (Timestamp, Timestamp) {
    let lead = SignedDuration::from_mins(i64::from(Reminder::MAX_MINUTES_BEFORE));
    (from, until.checked_add(lead).unwrap_or(Timestamp::MAX))
}

/// The reminders that fire in `[from, until)`, earliest first: one per occurrence, at its start minus
/// the event's own reminder, or else its type's default. Completed occurrences have none. Pass every
/// occurrence starting in [`occurrence_range`]`(from, until)`; none outside it can fire in the window.
///
/// Ids are [`NotificationId::for_occurrence`], made unique within the result: walking the result in
/// order, a reminder whose id is taken takes the next free one up. Collisions are rare (a few dozen
/// ids in 2^31) and their cost is small but real: an id stays put only while no colliding occurrence
/// ahead of it enters or leaves the result, and an id is not unique against notifications already
/// shown, so a later reminder can take the id of one still on screen and replace or dismiss it.
#[must_use]
pub fn next_reminders(
    occurrences: impl IntoIterator<Item = ReminderOccurrence>,
    from: Timestamp,
    until: Timestamp,
) -> Vec<DueReminder> {
    let mut due: Vec<DueReminder> = occurrences
        .into_iter()
        .filter(|occurrence| !occurrence.completed)
        .filter_map(|occurrence| {
            let reminder = occurrence.setting.resolve(occurrence.type_default)?;
            let lead = SignedDuration::from_mins(i64::from(reminder.minutes_before()));
            let fire_at = occurrence.start.checked_sub(lead).ok()?;
            (from <= fire_at && fire_at < until).then(|| DueReminder {
                id: NotificationId::for_occurrence(occurrence.event_id, occurrence.key),
                event_id: occurrence.event_id,
                key: occurrence.key,
                fire_at,
                start: occurrence.start,
                all_day: occurrence.all_day,
                title: occurrence.title,
                location: occurrence.location,
                reminder,
            })
        })
        .collect();
    due.sort_unstable_by(|a, b| {
        (a.fire_at, a.start, a.event_id, a.key).cmp(&(b.fire_at, b.start, b.event_id, b.key))
    });
    let mut taken = BTreeSet::new();
    for reminder in &mut due {
        while !taken.insert(reminder.id) {
            reminder.id = reminder.id.next();
        }
    }
    due
}

#[cfg(test)]
mod tests;
