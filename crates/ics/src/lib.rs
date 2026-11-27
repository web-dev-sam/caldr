//! iCalendar (RFC 5545) text and Google Calendar export zips, read into plain structures and
//! written back, and those structures mapped to caldr's events and back.
//!
//! The syntax layer ([`parse`], [`write`], [`read_zip`]) decides nothing about caldr. Reading never
//! drops anything silently: whatever is not kept is listed as [`Skipped`] next to where it was
//! found. The mapping ([`import_calendar`], [`export_events`]) turns those notes, and whatever
//! caldr cannot represent, into an import report.

mod archive;
mod caldr;
mod error;
mod export;
mod import;
mod lines;
mod parse;
mod rrule;
mod value;
mod write;

use jiff::civil::{Date, DateTime, Weekday};
use jiff::{SpanFieldwise, Timestamp};

pub use archive::{MemberError, ZipError, ZipMember, read_zip, write_zip};
pub use error::{ParseError, Problem};
pub use export::{ExportEvent, caldr_event_id, caldr_uid, export_events};
pub use import::{CalendarImport, ImportedEvent, ReportLine, import_calendar};
pub use parse::{parse, parse_bytes};
pub use write::write;

/// One `VCALENDAR`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Calendar {
    /// `PRODID`: the program that wrote the file. Writing always puts caldr's own.
    pub prod_id: Option<String>,
    /// `X-WR-CALNAME`: the calendar's name as the user sees it.
    pub name: Option<String>,
    /// `X-WR-TIMEZONE`: the calendar's default zone, for times written in UTC or floating.
    pub time_zone: Option<String>,
    /// `VTIMEZONE` blocks, in file order.
    pub time_zones: Vec<TimeZone>,
    /// `VEVENT` blocks, in file order: an override can come before the series it changes.
    pub events: Vec<Event>,
    /// Calendar-level properties and components that are not kept.
    pub skipped: Vec<Skipped>,
}

/// One `VTIMEZONE`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeZone {
    /// `TZID`, as events refer to it.
    pub tzid: String,
    /// Whether `tzid` names a zone in the IANA time-zone database, so its rules can be looked up
    /// by name. Not read when writing.
    pub iana: bool,
    /// The block's other content lines (offsets, observances), unfolded and untouched, so writing
    /// gives the same definition back.
    pub definition: Vec<String>,
}

/// One `VEVENT`: a single event, a series, or (with `recurrence_id`) a change to one instance.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Event {
    /// `UID`, shared by a series and its overrides.
    pub uid: Option<String>,
    /// `RECURRENCE-ID`: the original start of the instance this event replaces.
    pub recurrence_id: Option<TimeValue>,
    /// `SUMMARY`; empty text reads as `None`.
    pub summary: Option<String>,
    /// `DESCRIPTION`; empty text reads as `None`.
    pub description: Option<String>,
    /// `LOCATION`; empty text reads as `None`.
    pub location: Option<String>,
    /// `DTSTART`.
    pub start: Option<TimeValue>,
    /// `DTEND` or `DURATION`.
    pub end: Option<End>,
    /// `RRULE`.
    pub rrule: Option<RRule>,
    /// `EXDATE` values from every such line, in file order.
    pub exdates: Vec<TimeValue>,
    /// `RDATE` values from every such line, in file order.
    pub rdates: Vec<TimeValue>,
    /// `STATUS`.
    pub status: Option<Status>,
    /// `TRIGGER` of the first `VALARM`, whatever its `ACTION`: caldr reminds by notification, and
    /// notes any other action.
    pub reminder: Option<Trigger>,
    /// `SEQUENCE`.
    pub sequence: Option<u32>,
    /// `LAST-MODIFIED`.
    pub last_modified: Option<Timestamp>,
    /// `DTSTAMP`. RFC 5545 requires it in every event; an export should set it.
    pub dtstamp: Option<Timestamp>,
    /// caldr's own `X-CALDR-*` properties, in file order: how caldr-only repeats survive an export
    /// and a re-import. Every other `X-` property is skipped.
    pub caldr: Vec<XProperty>,
    /// Properties and components of this event that are not kept.
    pub skipped: Vec<Skipped>,
}

/// An `X-` property kept as TEXT.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XProperty {
    /// Upper case, `X-` included.
    pub name: String,
    pub value: String,
}

/// A `DATE` or `DATE-TIME` value, with the zone it is written in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimeValue {
    /// `VALUE=DATE`: a whole day.
    Date(Date),
    /// A time with no zone: the same wall-clock time wherever the reader is.
    Floating(DateTime),
    /// A time ending in `Z`.
    Utc(Timestamp),
    /// A wall-clock time in the zone named by `TZID`.
    Zoned { tzid: String, time: DateTime },
}

/// How an event's end is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// `DTEND`; exclusive, so an all-day event on one day ends the next day.
    At(TimeValue),
    /// `DURATION`, counted from the start.
    Duration(SpanFieldwise),
}

/// `STATUS` of an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Tentative,
    Confirmed,
    Cancelled,
}

/// A reminder relative to the event: `TRIGGER` with a duration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trigger {
    /// Negative before, positive after.
    pub offset: SpanFieldwise,
    /// `RELATED`: what `offset` counts from.
    pub related: Related,
}

/// What a [`Trigger`] counts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Related {
    Start,
    End,
}

/// A recurrence rule (`RRULE`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RRule {
    pub freq: Freq,
    /// `INTERVAL`, at least 1.
    pub interval: u32,
    /// `BYDAY`, each with an optional ordinal (`2TU`, `-1FR`).
    pub by_day: Vec<WeekdayNum>,
    /// `BYMONTHDAY`: 1..=31 or -31..=-1 (counted from the month's end).
    pub by_month_day: Vec<i8>,
    /// `BYMONTH`: 1..=12.
    pub by_month: Vec<u8>,
    /// `BYSETPOS`: 1..=366 or -366..=-1.
    pub by_set_pos: Vec<i16>,
    /// `WKST`.
    pub week_start: Option<Weekday>,
    /// `UNTIL` or `COUNT`.
    pub end: Option<RuleEnd>,
    /// Parts kept as written but not interpreted: `BYYEARDAY`, `BYWEEKNO`, `BYHOUR`, `BYMINUTE`,
    /// `BYSECOND`, and any other name.
    pub unsupported: Vec<RulePart>,
}

/// `FREQ` of an [`RRule`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freq {
    Secondly,
    Minutely,
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

/// One `BYDAY` entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeekdayNum {
    /// 1..=53 or -53..=-1: which such weekday in the month or year.
    pub ordinal: Option<i8>,
    pub weekday: Weekday,
}

/// How a series ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleEnd {
    /// `UNTIL`, inclusive.
    Until(Until),
    /// `COUNT`: the number of instances.
    Count(u32),
}

/// The value of `UNTIL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Until {
    Date(Date),
    Floating(DateTime),
    Utc(Timestamp),
}

/// An `RRULE` part kept without being understood.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulePart {
    /// Upper case.
    pub name: String,
    pub value: String,
}

/// Something read but not kept, for the import report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// Line in the file where it starts.
    pub line: usize,
    /// Property or component name, upper case (`DTSTAMP`, `VTODO`, `VALARM`).
    pub property: String,
    pub reason: SkipReason,
}

/// Why something was not kept.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SkipReason {
    #[error("caldr does not use it")]
    NotUsed,
    #[error("it appears more than once; only the first one is read")]
    Repeated,
    #[error("its value is not valid: {0}")]
    Invalid(String),
    #[error("{0} is not supported")]
    Unsupported(String),
}
