//! An event's one reminder and which reminders are due in a window of time. Delivery (alarms on Android,
//! a timer on desktop) lives in the shell; this module only says what fires, when, and under which id.

use std::collections::BTreeSet;
use std::fmt::Write as _;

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

/// [`ReminderSetting`] as the frontend sends it, before its rules are checked. Same wire shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ReminderSettingInput {
    TypeDefault,
    None,
    At { minutes_before: u32 },
}

impl ReminderSettingInput {
    pub fn check(self) -> Result<ReminderSetting, ReminderError> {
        Ok(match self {
            Self::TypeDefault => ReminderSetting::TypeDefault,
            Self::None => ReminderSetting::None,
            Self::At { minutes_before } => ReminderSetting::At(Reminder::new(minutes_before)?),
        })
    }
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
mod tests {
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
        let default: ReminderSettingInput =
            serde_json::from_str(r#"{"kind":"typeDefault"}"#).unwrap();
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
}
