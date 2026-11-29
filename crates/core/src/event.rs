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
pub(crate) fn parse_time(text: &str) -> Result<jiff::civil::Time, EventError> {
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
pub(crate) mod tests;
