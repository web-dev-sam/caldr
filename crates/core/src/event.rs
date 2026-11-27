//! An event: what it is called, which type it belongs to, and when it happens. Times are civil time plus
//! a zone name; turning them into instants needs the zone database, which the caller passes in as
//! [`Zones`].

use std::collections::BTreeMap;

use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span, Timestamp};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::TypeId;
use crate::place::{LatLon, Place};
use crate::reminder::{ReminderError, ReminderSetting, ReminderSettingInput};
use crate::repeat::{End, OccurrenceKey, Repeat, RepeatError};
use crate::series::{Override, check_series};

/// Identity of an event on every device; minted once by whoever creates it.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(transparent)]
pub struct EventId(Uuid);

impl EventId {
    #[must_use]
    pub fn new(uuid: Uuid) -> Self {
        Self(uuid)
    }

    pub fn parse(text: &str) -> Result<Self, uuid::Error> {
        Uuid::parse_str(text).map(Self)
    }
}

impl std::fmt::Display for EventId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.hyphenated().fmt(formatter)
    }
}

/// Why an event's fields were refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EventError {
    #[error("an event needs a title")]
    EmptyTitle,
    #[error("an event belongs to a type")]
    NoType,
    #[error("an event title has at most {max} characters")]
    TitleTooLong { max: u32 },
    #[error("an event lasts at least a minute")]
    NoDuration,
    #[error("an all-day event lasts at least one day")]
    NoDays,
    #[error("an event lasts at most {days} days")]
    TooLong { days: u32 },
    #[error("the time zone {zone:?} is not known on this device")]
    UnknownZone { zone: String },
    #[error("that date is outside the calendar")]
    OutOfRange,
    #[error("a date reads YYYY-MM-DD")]
    BadDate,
    #[error("a time reads HH:MM on the 24-hour clock")]
    BadTime,
    #[error("{reason}")]
    InvalidRepeat { reason: RepeatError },
    #[error("{reason}")]
    InvalidReminder { reason: ReminderError },
    #[error("that occurrence is not part of the series")]
    NoSuchOccurrence,
    #[error("only a completable event can be checked off")]
    NotCompletable,
    #[error(
        "a change to the repeat, its end or whether it can be checked off applies to this and \
         following, or to all"
    )]
    RepeatForOne,
    #[error("moving the whole series to another day needs new repeat days")]
    MoveNeedsNewDays,
}

/// An event's title: trimmed, not empty, at most [`Title::MAX_CHARS`] characters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(transparent)]
pub struct Title(String);

impl Title {
    pub const MAX_CHARS: u32 = 200;

    pub fn parse(text: &str) -> Result<Self, EventError> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(EventError::EmptyTitle);
        }
        if trimmed.chars().count() > Self::MAX_CHARS as usize {
            return Err(EventError::TitleTooLong {
                max: Self::MAX_CHARS,
            });
        }
        Ok(Self(trimmed.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The longest an event may last, timed or all-day: a year, so every end stays a valid date.
pub const MAX_DAYS: u32 = 366;

/// How long a timed event lasts: at least a minute, at most [`MAX_DAYS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, specta::Type)]
#[serde(transparent)]
pub struct Minutes(u32);

impl Minutes {
    pub const MAX: u32 = MAX_DAYS * 24 * 60;

    pub fn new(minutes: u32) -> Result<Self, EventError> {
        match minutes {
            0 => Err(EventError::NoDuration),
            minutes if minutes > Self::MAX => Err(EventError::TooLong { days: MAX_DAYS }),
            _ => Ok(Self(minutes)),
        }
    }

    #[must_use]
    pub fn get(self) -> u32 {
        self.0
    }
}

/// How many days an all-day event covers: at least one, at most [`MAX_DAYS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, specta::Type)]
#[serde(transparent)]
pub struct Days(u32);

impl Days {
    pub fn new(days: u32) -> Result<Self, EventError> {
        match days {
            0 => Err(EventError::NoDays),
            days if days > MAX_DAYS => Err(EventError::TooLong { days: MAX_DAYS }),
            _ => Ok(Self(days)),
        }
    }

    #[must_use]
    pub fn get(self) -> u32 {
        self.0
    }
}

/// An IANA time-zone name such as `Europe/Amsterdam`. Whether this device knows it is a question for
/// [`Zones`]; an event keeps its zone name even where the zone is unknown.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, specta::Type)]
#[serde(transparent)]
pub struct TimeZoneName(String);

impl TimeZoneName {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The time-zone database, passed in: caldr-core reads none itself.
pub trait Zones {
    fn get(&self, name: &TimeZoneName) -> Option<TimeZone>;
}

/// When an event happens. A timed event keeps the wall-clock time it was set at in its own zone, so a
/// daylight-saving change or a trip does not move it; an all-day event is a span of dates in no zone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum When {
    Timed {
        start: DateTime,
        zone: TimeZoneName,
        duration: Minutes,
    },
    AllDay {
        start: Date,
        days: Days,
    },
}

/// Where a `When` lies on the time line, resolved with the zone database of the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    /// From `start` up to, not including, `end`.
    Timed { start: Timestamp, end: Timestamp },
    /// From `first` up to, not including, `end`: dates in whichever zone the calendar is shown in.
    AllDay { first: Date, end: Date },
}

impl When {
    /// Resolves the wall-clock start in the event's zone. A start that falls in a daylight-saving gap
    /// (02:30 on the spring-forward night) moves forward by the gap, to 03:30; a start that happens twice
    /// (02:30 on the fall-back night) is the first of the two. This is RFC 5545's rule, so an imported
    /// calendar lands where its source put it. A zone this device does not know is read as UTC rather
    /// than hiding the event. `None` only for a time outside jiff's range.
    #[must_use]
    pub fn timing(&self, zones: &(impl Zones + ?Sized)) -> Option<Timing> {
        match self {
            Self::Timed {
                start,
                zone,
                duration,
            } => {
                let zone = zones.get(zone).unwrap_or(TimeZone::UTC);
                let start = zone.to_ambiguous_timestamp(*start).compatible().ok()?;
                let end = start
                    .checked_add(SignedDuration::from_mins(i64::from(duration.get())))
                    .ok()?;
                Some(Timing::Timed { start, end })
            }
            Self::AllDay { start, days } => Some(Timing::AllDay {
                first: *start,
                end: add_days(*start, days.get())?,
            }),
        }
    }
}

pub(crate) fn add_days(date: Date, days: u32) -> Option<Date> {
    let span = Span::new().try_days(i64::from(days)).ok()?;
    date.checked_add(span).ok()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: EventId,
    pub type_id: TypeId,
    pub title: Title,
    /// The first occurrence; the others follow from `repeat`.
    pub when: When,
    pub repeat: Repeat,
    pub end: End,
    /// Its occurrences can be checked off. A repeat after completion is always completable.
    pub completable: bool,
    pub location: Option<Place>,
    pub description: String,
    /// Its own reminder, or its type's default.
    pub reminder: ReminderSetting,
    /// Single occurrences changed, moved or skipped, by original start. Their effect reaches the
    /// frontend through each [`crate::Occurrence`], so they are not sent.
    #[serde(skip)]
    pub overrides: BTreeMap<OccurrenceKey, Override>,
    /// When each checked-off occurrence was checked off, by original start; not sent, as above.
    #[serde(skip)]
    pub completions: BTreeMap<OccurrenceKey, Timestamp>,
    /// Set when the event was deleted; a deleted event is kept so the delete can be undone and merges
    /// with an edit made meanwhile on another device.
    pub deleted_at: Option<Timestamp>,
}

/// `When` as the frontend sends it: the date and time as typed, before its rules are checked.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WhenInput {
    Timed {
        /// `YYYY-MM-DD`.
        date: String,
        /// `HH:MM` or `H:MM` on the 24-hour clock.
        time: String,
        zone: String,
        duration: u32,
    },
    AllDay {
        /// `YYYY-MM-DD`.
        date: String,
        days: u32,
    },
}

impl WhenInput {
    pub fn check(self, zones: &(impl Zones + ?Sized)) -> Result<When, EventError> {
        let when = match self {
            Self::Timed {
                date,
                time,
                zone,
                duration,
            } => {
                let start = parse_date(&date)?.to_datetime(parse_time(&time)?);
                let zone = TimeZoneName::new(zone);
                if zones.get(&zone).is_none() {
                    return Err(EventError::UnknownZone {
                        zone: zone.as_str().to_owned(),
                    });
                }
                When::Timed {
                    start,
                    zone,
                    duration: Minutes::new(duration)?,
                }
            }
            Self::AllDay { date, days } => When::AllDay {
                start: parse_date(&date)?,
                days: Days::new(days)?,
            },
        };
        when.timing(zones).ok_or(EventError::OutOfRange)?;
        Ok(when)
    }
}

/// A civil date as `YYYY-MM-DD`; a day the month does not have is refused, not rolled over.
fn parse_date(text: &str) -> Result<Date, EventError> {
    let text = text.trim();
    let shaped = text.len() == 10
        && text.bytes().enumerate().all(|(index, byte)| match index {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    if !shaped {
        return Err(EventError::BadDate);
    }
    text.parse().map_err(|_| EventError::BadDate)
}

/// When a series stops, as the frontend sends it: the last date as typed, read by
/// [`EndInput::check`] like the start's.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EndInput {
    Never,
    Until { date: String },
    Count { count: u32 },
}

impl EndInput {
    pub fn check(self) -> Result<End, EventError> {
        Ok(match self {
            Self::Never => End::Never,
            Self::Until { date } => End::Until {
                date: parse_date(&date)?,
            },
            Self::Count { count } => End::Count { count },
        })
    }
}

impl From<End> for EndInput {
    fn from(end: End) -> Self {
        match end {
            End::Never => Self::Never,
            End::Until { date } => Self::Until {
                date: date.to_string(),
            },
            End::Count { count } => Self::Count { count },
        }
    }
}

/// A start as typed, `YYYY-MM-DD` and `HH:MM`, read as a time-zone-less date-time; for the repeat
/// preview, which refuses what saving would.
pub fn parse_start(date: &str, time: &str) -> Result<DateTime, EventError> {
    Ok(parse_date(date)?.to_datetime(parse_time(time)?))
}

/// A time of day as `HH:MM` or `H:MM`, 00:00 to 23:59: the 24-hour clock whatever the locale.
fn parse_time(text: &str) -> Result<jiff::civil::Time, EventError> {
    let (hour, minute) = text.trim().split_once(':').ok_or(EventError::BadTime)?;
    let digits = |part: &str, widths: &[usize]| {
        if widths.contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit()) {
            part.parse::<i8>().ok()
        } else {
            None
        }
    };
    let (Some(hour), Some(minute)) = (digits(hour, &[1, 2]), digits(minute, &[2])) else {
        return Err(EventError::BadTime);
    };
    jiff::civil::Time::new(hour, minute, 0, 0).map_err(|_| EventError::BadTime)
}

/// A new event's fields as the frontend sends them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EventInput {
    /// `None` when there is no type to choose yet.
    pub type_id: Option<TypeId>,
    pub title: String,
    pub when: WhenInput,
    /// Left out for an event that happens once.
    #[serde(default)]
    pub repeat: Option<Repeat>,
    /// Left out for a series that never ends.
    #[serde(default)]
    pub end: Option<EndInput>,
    /// Left out for an event that is not checked off; a repeat after completion is completable anyway.
    #[serde(default)]
    pub completable: Option<bool>,
    /// Plain text; blank for no place.
    pub location: String,
    /// Where `location` is, when it was picked from location search; left out for a typed place.
    #[serde(default)]
    pub location_lat_lon: Option<LatLon>,
    pub description: String,
    /// Left out to follow the type's default.
    #[serde(default)]
    pub reminder: Option<ReminderSettingInput>,
}

/// A new event's fields, checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewEvent {
    pub type_id: TypeId,
    pub title: Title,
    pub when: When,
    pub repeat: Repeat,
    pub end: End,
    pub completable: bool,
    pub location: Option<Place>,
    pub description: String,
    pub reminder: ReminderSetting,
    /// Carried over when "this and following" splits a series; empty for an event made new.
    pub overrides: BTreeMap<OccurrenceKey, Override>,
    pub completions: BTreeMap<OccurrenceKey, Timestamp>,
}

impl NewEvent {
    /// The event these fields make under `id`.
    #[must_use]
    pub fn into_event(self, id: EventId) -> Event {
        Event {
            id,
            type_id: self.type_id,
            title: self.title,
            when: self.when,
            repeat: self.repeat,
            end: self.end,
            completable: self.completable,
            location: self.location,
            description: self.description,
            reminder: self.reminder,
            overrides: self.overrides,
            completions: self.completions,
            deleted_at: None,
        }
    }
}

impl EventInput {
    pub fn check(self, zones: &(impl Zones + ?Sized)) -> Result<NewEvent, EventError> {
        let (repeat, end, completable) = check_series(
            self.repeat.unwrap_or_default(),
            self.end
                .map(EndInput::check)
                .transpose()?
                .unwrap_or_default(),
            self.completable.unwrap_or(false),
        )?;
        Ok(NewEvent {
            type_id: self.type_id.ok_or(EventError::NoType)?,
            title: Title::parse(&self.title)?,
            when: self.when.check(zones)?,
            repeat,
            end,
            completable,
            location: Place::parse(&self.location, self.location_lat_lon),
            description: self.description,
            reminder: self
                .reminder
                .unwrap_or(ReminderSettingInput::TypeDefault)
                .check()
                .map_err(|reason| EventError::InvalidReminder { reason })?,
            overrides: BTreeMap::new(),
            completions: BTreeMap::new(),
        })
    }
}

/// The fields of an edit; one sent as `null` or left out stays as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EventPatch {
    pub type_id: Option<TypeId>,
    pub title: Option<String>,
    pub when: Option<WhenInput>,
    #[serde(default)]
    pub repeat: Option<Repeat>,
    #[serde(default)]
    pub end: Option<EndInput>,
    #[serde(default)]
    pub completable: Option<bool>,
    /// Blank removes the place.
    pub location: Option<String>,
    /// Where `location` is, when it was picked from location search; left out for a typed place, and
    /// ignored without `location`.
    #[serde(default)]
    pub location_lat_lon: Option<LatLon>,
    pub description: Option<String>,
    #[serde(default)]
    pub reminder: Option<ReminderSettingInput>,
}

/// An edit, checked field by field; a field left `None` is not written. Whether the repeat and its
/// end go together is checked against the event they change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EventChange {
    pub type_id: Option<TypeId>,
    pub title: Option<Title>,
    pub when: Option<When>,
    pub repeat: Option<Repeat>,
    pub end: Option<End>,
    pub completable: Option<bool>,
    /// `Some(None)` removes the place.
    pub location: Option<Option<Place>>,
    pub description: Option<String>,
    /// The event's own reminder setting: a whole series' even when one occurrence is edited.
    pub reminder: Option<ReminderSetting>,
}

impl EventPatch {
    pub fn check(self, zones: &(impl Zones + ?Sized)) -> Result<EventChange, EventError> {
        Ok(EventChange {
            type_id: self.type_id,
            title: self.title.as_deref().map(Title::parse).transpose()?,
            when: self.when.map(|when| when.check(zones)).transpose()?,
            repeat: self.repeat,
            end: self.end.map(EndInput::check).transpose()?,
            completable: self.completable,
            location: self
                .location
                .as_deref()
                .map(|text| Place::parse(text, self.location_lat_lon)),
            description: self.description,
            reminder: self
                .reminder
                .map(ReminderSettingInput::check)
                .transpose()
                .map_err(|reason| EventError::InvalidReminder { reason })?,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashMap;

    use jiff::civil::date;

    use super::*;

    /// Zones from POSIX rules, so the tests read no zone database. Amsterdam: CET, CEST from the last
    /// Sunday of March 02:00 to the last Sunday of October 03:00.
    pub(crate) struct TestZones(HashMap<&'static str, TimeZone>);

    impl TestZones {
        pub(crate) fn new() -> Self {
            Self(HashMap::from([
                (
                    "Europe/Amsterdam",
                    TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap(),
                ),
                (
                    "America/New_York",
                    TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap(),
                ),
                ("UTC", TimeZone::UTC),
            ]))
        }

        pub(crate) fn zone(&self, name: &str) -> TimeZone {
            self.0[name].clone()
        }
    }

    impl Zones for TestZones {
        fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
            self.0.get(name.as_str()).cloned()
        }
    }

    fn timed(start: DateTime, zone: &str, duration: u32) -> WhenInput {
        WhenInput::Timed {
            date: start.date().to_string(),
            time: start.strftime("%H:%M").to_string(),
            zone: zone.to_owned(),
            duration,
        }
    }

    #[test]
    fn a_typed_date_and_time_are_read_on_the_24_hour_clock() {
        let zones = TestZones::new();
        let typed = |date: &str, time: &str| {
            WhenInput::Timed {
                date: date.to_owned(),
                time: time.to_owned(),
                zone: "UTC".to_owned(),
                duration: 20,
            }
            .check(&zones)
        };
        let start = |when: When| match when {
            When::Timed { start, .. } => Some(start),
            When::AllDay { .. } => None,
        };
        assert_eq!(
            typed("2026-11-26", "9:05").map(start),
            Ok(Some(date(2026, 11, 26).at(9, 5, 0, 0)))
        );
        assert_eq!(
            typed(" 2026-11-26 ", "23:59").map(start),
            Ok(Some(date(2026, 11, 26).at(23, 59, 0, 0)))
        );
        for time in ["", "24:00", "9", "9:5", "12:60", "9:05 PM", "09:05:00"] {
            assert_eq!(
                typed("2026-11-26", time),
                Err(EventError::BadTime),
                "{time:?}"
            );
        }
        for day in ["", "2026-02-30", "26-11-2026", "2026-11-26T09:00"] {
            assert_eq!(typed(day, "09:00"), Err(EventError::BadDate), "{day:?}");
        }
    }

    #[test]
    fn a_title_is_stored_trimmed_and_must_say_something() {
        assert_eq!(Title::parse("  Dentist ").unwrap().as_str(), "Dentist");
        assert_eq!(Title::parse(" \n"), Err(EventError::EmptyTitle));
        let at_limit = "é".repeat(200);
        assert!(Title::parse(&at_limit).is_ok());
        assert_eq!(
            Title::parse(&format!("{at_limit}é")),
            Err(EventError::TitleTooLong { max: 200 })
        );
    }

    #[test]
    fn an_event_lasts_at_least_a_minute_or_a_day_and_at_most_a_year() {
        assert_eq!(Minutes::new(0), Err(EventError::NoDuration));
        assert_eq!(Minutes::new(1).unwrap().get(), 1);
        assert!(Minutes::new(366 * 24 * 60).is_ok());
        assert_eq!(
            Minutes::new(366 * 24 * 60 + 1),
            Err(EventError::TooLong { days: 366 })
        );
        assert_eq!(Days::new(0), Err(EventError::NoDays));
        assert!(Days::new(366).is_ok());
        assert_eq!(Days::new(367), Err(EventError::TooLong { days: 366 }));
    }

    #[test]
    fn a_zone_this_device_does_not_know_is_refused() {
        let zones = TestZones::new();
        assert_eq!(
            timed(date(2026, 11, 26).at(9, 0, 0, 0), "Mars/Olympus", 20).check(&zones),
            Err(EventError::UnknownZone {
                zone: "Mars/Olympus".to_owned()
            })
        );
    }

    fn input(when: WhenInput) -> EventInput {
        EventInput {
            type_id: Some(TypeId::new(Uuid::from_u128(1))),
            title: "Dentist".to_owned(),
            when,
            repeat: None,
            end: None,
            completable: None,
            location: String::new(),
            location_lat_lon: None,
            description: String::new(),
            reminder: None,
        }
    }

    #[test]
    fn a_new_event_without_a_type_is_refused() {
        let input = EventInput {
            type_id: None,
            ..input(timed(date(2026, 11, 26).at(9, 0, 0, 0), "UTC", 20))
        };
        assert_eq!(input.check(&TestZones::new()), Err(EventError::NoType));
    }

    #[test]
    fn a_new_event_follows_its_types_reminder_unless_it_sets_one() {
        let zones = TestZones::new();
        let when = || timed(date(2026, 11, 26).at(9, 0, 0, 0), "UTC", 20);
        assert_eq!(
            input(when()).check(&zones).unwrap().reminder,
            ReminderSetting::TypeDefault
        );
        let own = EventInput {
            reminder: Some(ReminderSettingInput::At { minutes_before: 30 }),
            ..input(when())
        };
        assert_eq!(
            own.check(&zones).unwrap().reminder,
            ReminderSetting::At(crate::Reminder::new(30).unwrap())
        );
        let too_early = EventInput {
            reminder: Some(ReminderSettingInput::At {
                minutes_before: u32::MAX,
            }),
            ..input(when())
        };
        assert_eq!(
            too_early.check(&zones),
            Err(EventError::InvalidReminder {
                reason: ReminderError::TooEarly { days: 28 }
            })
        );
        let patch = EventPatch {
            reminder: Some(ReminderSettingInput::None),
            ..EventPatch::default()
        };
        assert_eq!(
            patch.check(&zones).unwrap().reminder,
            Some(ReminderSetting::None)
        );
    }

    #[test]
    fn a_new_event_left_without_series_fields_happens_once() {
        let sent = serde_json::json!({
            "typeId": "00000000-0000-4000-8000-000000000001",
            "title": "Dentist",
            "when": { "kind": "allDay", "date": "2026-11-26", "days": 1 },
            "location": "",
            "description": "",
        });
        let new = serde_json::from_value::<EventInput>(sent)
            .unwrap()
            .check(&TestZones::new())
            .unwrap();
        assert_eq!(
            (new.repeat, new.end, new.completable),
            (Repeat::None, End::Never, false)
        );
    }

    #[test]
    fn a_repeat_is_checked_with_its_end_and_settles_what_follows_from_it() {
        let zones = TestZones::new();
        let when = || WhenInput::AllDay {
            date: "2026-11-26".to_owned(),
            days: 1,
        };
        let with = |repeat: Repeat, end: End| {
            EventInput {
                repeat: Some(repeat),
                end: Some(end.into()),
                ..input(when())
            }
            .check(&zones)
        };
        assert_eq!(
            with(
                Repeat::Rule(crate::Rule::every(crate::Freq::Day, 0)),
                End::Never
            ),
            Err(EventError::InvalidRepeat {
                reason: RepeatError::NoInterval
            })
        );
        let merged = with(Repeat::AfterCompleted { days: 3 }, End::Count { count: 2 }).unwrap();
        assert_eq!(
            merged.end,
            End::Never,
            "a repeat after completion has no end"
        );
        let watering = with(Repeat::AfterCompleted { days: 3 }, End::Never).unwrap();
        assert!(
            watering.completable,
            "a repeat after completion is completable"
        );
        let once = with(Repeat::None, End::Count { count: 4 }).unwrap();
        assert_eq!(
            once.end,
            End::Never,
            "an event that happens once has no end"
        );
    }

    #[test]
    fn a_patch_checks_only_the_fields_it_carries() {
        let zones = TestZones::new();
        let change = EventPatch {
            title: Some(" Lunch ".to_owned()),
            location: Some(String::new()),
            ..EventPatch::default()
        }
        .check(&zones)
        .unwrap();
        assert_eq!(change.title.unwrap().as_str(), "Lunch");
        assert_eq!(change.location, Some(None));
        assert_eq!(change.when, None);
        assert_eq!(
            EventPatch {
                title: Some(String::new()),
                ..EventPatch::default()
            }
            .check(&zones),
            Err(EventError::EmptyTitle)
        );
    }

    fn instant(zones: &TestZones, zone: &str, at: DateTime) -> Timestamp {
        zones.zone(zone).to_zoned(at).unwrap().timestamp()
    }

    #[test]
    fn a_start_inside_the_spring_forward_gap_moves_forward_by_the_gap() {
        let zones = TestZones::new();
        // 2026-03-29 02:00 CET becomes 03:00 CEST in Amsterdam: 02:30 does not exist.
        let when = timed(date(2026, 3, 29).at(2, 30, 0, 0), "Europe/Amsterdam", 60)
            .check(&zones)
            .unwrap();
        let Some(Timing::Timed { start, end }) = when.timing(&zones) else {
            panic!("timed");
        };
        assert_eq!(start.to_string(), "2026-03-29T01:30:00Z");
        assert_eq!(
            start,
            instant(
                &zones,
                "Europe/Amsterdam",
                date(2026, 3, 29).at(3, 30, 0, 0)
            )
        );
        assert_eq!(end.to_string(), "2026-03-29T02:30:00Z");
    }

    #[test]
    fn a_start_that_happens_twice_on_the_fall_back_night_is_the_first() {
        let zones = TestZones::new();
        // 2026-10-25 03:00 CEST becomes 02:00 CET in Amsterdam: 02:30 happens at +02:00, then at +01:00.
        let when = timed(date(2026, 10, 25).at(2, 30, 0, 0), "Europe/Amsterdam", 60)
            .check(&zones)
            .unwrap();
        let Some(Timing::Timed { start, end }) = when.timing(&zones) else {
            panic!("timed");
        };
        assert_eq!(start.to_string(), "2026-10-25T00:30:00Z");
        // An hour later on the clock on the wall is 02:30 again, at +01:00.
        assert_eq!(end.to_string(), "2026-10-25T01:30:00Z");
    }

    #[test]
    fn a_duration_is_elapsed_time_across_a_daylight_saving_change() {
        let zones = TestZones::new();
        let when = timed(
            date(2026, 3, 28).at(22, 0, 0, 0),
            "Europe/Amsterdam",
            10 * 60,
        )
        .check(&zones)
        .unwrap();
        let Some(Timing::Timed { start, end }) = when.timing(&zones) else {
            panic!("timed");
        };
        assert_eq!(end.duration_since(start), SignedDuration::from_hours(10));
        // Ten hours after 22:00 CET is 09:00 CEST, not 08:00.
        assert_eq!(
            end,
            instant(&zones, "Europe/Amsterdam", date(2026, 3, 29).at(9, 0, 0, 0))
        );
    }

    #[test]
    fn an_all_day_event_covers_its_dates_in_no_zone() {
        let zones = TestZones::new();
        let when = WhenInput::AllDay {
            date: "2026-12-31".to_owned(),
            days: 2,
        }
        .check(&zones)
        .unwrap();
        assert_eq!(
            when.timing(&zones),
            Some(Timing::AllDay {
                first: date(2026, 12, 31),
                end: date(2027, 1, 2)
            })
        );
    }

    #[test]
    fn a_stored_zone_this_device_does_not_know_reads_as_utc() {
        let zones = TestZones::new();
        let when = When::Timed {
            start: date(2026, 11, 26).at(9, 0, 0, 0),
            zone: TimeZoneName::new("Mars/Olympus"),
            duration: Minutes::new(20).unwrap(),
        };
        let Some(Timing::Timed { start, .. }) = when.timing(&zones) else {
            panic!("timed");
        };
        assert_eq!(start.to_string(), "2026-11-26T09:00:00Z");
    }

    #[test]
    fn when_is_sent_tagged_with_its_kind() {
        let when = When::Timed {
            start: date(2026, 11, 26).at(9, 0, 0, 0),
            zone: TimeZoneName::new("Europe/Amsterdam"),
            duration: Minutes::new(20).unwrap(),
        };
        assert_eq!(
            serde_json::to_value(&when).unwrap(),
            serde_json::json!({
                "kind": "timed",
                "start": "2026-11-26T09:00:00",
                "zone": "Europe/Amsterdam",
                "duration": 20
            })
        );
        let input: WhenInput = serde_json::from_value(serde_json::json!({
            "kind": "allDay", "date": "2026-11-26", "days": 1
        }))
        .unwrap();
        assert_eq!(
            input,
            WhenInput::AllDay {
                date: "2026-11-26".to_owned(),
                days: 1
            }
        );
    }
}
