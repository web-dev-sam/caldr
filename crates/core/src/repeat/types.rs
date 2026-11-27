//! The repeat values: how an event repeats, when its series ends, how an occurrence is named, and the
//! checks that refuse a repeat no one means.

use jiff::civil::{Date, DateTime};
use serde::{Deserialize, Serialize};

#[cfg(doc)]
use super::next_after_completed;

/// How an event repeats.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Repeat {
    /// Happens once.
    #[default]
    None,
    /// The RFC 5545 subset Google writes or keeps.
    Rule(Rule),
    /// Day `k` after the first date is on when `pattern[k % pattern.len()]`: `[true, true, false]` is
    /// two days on, one off.
    Cycle { pattern: Vec<bool> },
    /// One pending occurrence, `days` after the last completion: see [`next_after_completed`]. Has no
    /// end.
    AfterCompleted { days: u32 },
}

/// The unit a [`Rule`] repeats in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum Freq {
    Day,
    Week,
    Month,
    Year,
}

/// A day of the week.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    /// Monday is 0.
    pub(super) fn index(self) -> i64 {
        i64::from(jiff::civil::Weekday::from(self).to_monday_zero_offset())
    }
}

impl From<jiff::civil::Weekday> for Weekday {
    fn from(weekday: jiff::civil::Weekday) -> Self {
        match weekday {
            jiff::civil::Weekday::Monday => Self::Monday,
            jiff::civil::Weekday::Tuesday => Self::Tuesday,
            jiff::civil::Weekday::Wednesday => Self::Wednesday,
            jiff::civil::Weekday::Thursday => Self::Thursday,
            jiff::civil::Weekday::Friday => Self::Friday,
            jiff::civil::Weekday::Saturday => Self::Saturday,
            jiff::civil::Weekday::Sunday => Self::Sunday,
        }
    }
}

impl From<Weekday> for jiff::civil::Weekday {
    fn from(weekday: Weekday) -> Self {
        match weekday {
            Weekday::Monday => Self::Monday,
            Weekday::Tuesday => Self::Tuesday,
            Weekday::Wednesday => Self::Wednesday,
            Weekday::Thursday => Self::Thursday,
            Weekday::Friday => Self::Friday,
            Weekday::Saturday => Self::Saturday,
            Weekday::Sunday => Self::Sunday,
        }
    }
}

/// A weekday a rule picks (RFC 5545 `BYDAY`), optionally the nth one: `2` is the second, `-1` the
/// last, counted in the month for monthly rules and for yearly rules with months, else in the year.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ByWeekday {
    pub ordinal: Option<i8>,
    pub weekday: Weekday,
}

/// An RFC 5545 recurrence rule without its end, limited to the parts Google writes or keeps. Parts
/// left empty are taken from the first occurrence, as RFC 5545 says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub freq: Freq,
    /// Every `interval` days, weeks, months or years.
    pub interval: u32,
    pub by_weekday: Vec<ByWeekday>,
    /// Days of the month; negative counts from the end (`-1` is the last day).
    pub by_month_day: Vec<i8>,
    /// Months, 1 to 12.
    pub by_month: Vec<u8>,
    /// Which of each period's dates are kept: `1` the first, `-1` the last.
    pub by_set_pos: Vec<i16>,
    /// Where a week starts: decides which weeks a weekly rule with an interval above 1 lands in, and
    /// which week a weekly `by_set_pos` counts in.
    pub week_start: Weekday,
}

impl Rule {
    /// Every `interval` units, with nothing picked and weeks starting on Monday.
    #[must_use]
    pub fn every(freq: Freq, interval: u32) -> Self {
        Self {
            freq,
            interval,
            by_weekday: Vec::new(),
            by_month_day: Vec::new(),
            by_month: Vec::new(),
            by_set_pos: Vec::new(),
            week_start: Weekday::Monday,
        }
    }

    fn check(&self) -> Result<(), RepeatError> {
        if self.interval == 0 {
            return Err(RepeatError::NoInterval);
        }
        for picked in &self.by_weekday {
            let Some(ordinal) = picked.ordinal else {
                continue;
            };
            let max = match self.freq {
                Freq::Day | Freq::Week => return Err(RepeatError::OrdinalNotAllowed),
                Freq::Year if self.by_month.is_empty() => 53,
                Freq::Month | Freq::Year => 5,
            };
            if ordinal == 0 || u32::from(ordinal.unsigned_abs()) > max {
                return Err(RepeatError::OrdinalOutOfRange { max });
            }
        }
        if !self.by_month_day.is_empty() && self.freq == Freq::Week {
            return Err(RepeatError::MonthDayWithWeekly);
        }
        if self
            .by_month_day
            .iter()
            .any(|&day| day == 0 || day.unsigned_abs() > 31)
        {
            return Err(RepeatError::MonthDayOutOfRange);
        }
        if self.by_month.iter().any(|month| !(1..=12).contains(month)) {
            return Err(RepeatError::MonthOutOfRange);
        }
        if self
            .by_set_pos
            .iter()
            .any(|&position| position == 0 || position.unsigned_abs() > 366)
        {
            return Err(RepeatError::SetPosOutOfRange);
        }
        Ok(())
    }
}

/// When a [`Repeat::Rule`] or [`Repeat::Cycle`] series stops. Never set for the other kinds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum End {
    #[default]
    Never,
    /// The last date an occurrence may start on, inclusive.
    Until { date: Date },
    /// How many occurrences the series has, counted from its first.
    Count { count: u32 },
}

/// Names one occurrence of a series by its original start, before any move: the same thing
/// `RECURRENCE-ID` names. All-day occurrences start at midnight.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(transparent)]
pub struct OccurrenceKey(pub(super) DateTime);

impl OccurrenceKey {
    #[must_use]
    pub fn new(start: DateTime) -> Self {
        Self(start)
    }

    #[must_use]
    pub fn all_day(date: Date) -> Self {
        Self(date.to_datetime(jiff::civil::Time::midnight()))
    }

    #[must_use]
    pub fn start(self) -> DateTime {
        self.0
    }

    #[must_use]
    pub fn date(self) -> Date {
        self.0.date()
    }
}

/// Why a repeat was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RepeatError {
    #[error("a repeat happens every 1 or more days, weeks, months or years")]
    NoInterval,
    #[error("a repeat that ends after a number of times happens at least once")]
    NoCount,
    #[error("a pattern is {min} to {max} days long")]
    CycleLength { min: u32, max: u32 },
    #[error("a pattern needs at least one day on")]
    CycleAllOff,
    #[error("a repeat after completing waits at least one day")]
    NoDays,
    #[error("a repeat after completing has no end")]
    EndAfterCompleted,
    #[error("only a monthly or yearly repeat can pick the first, second or last weekday")]
    OrdinalNotAllowed,
    #[error("a weekday counts from 1 to {max}, or back from the end")]
    OrdinalOutOfRange { max: u32 },
    #[error("a weekly repeat cannot pick days of the month")]
    MonthDayWithWeekly,
    #[error("a day of the month is 1 to 31, or counts back from the end")]
    MonthDayOutOfRange,
    #[error("a month is 1 to 12")]
    MonthOutOfRange,
    #[error("a position is 1 to 366, or counts back from the end")]
    SetPosOutOfRange,
}

impl Repeat {
    /// The shortest cycle pattern, in days.
    pub const MIN_CYCLE: u32 = 2;
    /// The longest cycle pattern, in days.
    pub const MAX_CYCLE: u32 = 60;

    /// Refuses a repeat, or an end, that is not a series a person could mean.
    pub fn check(&self, end: End) -> Result<(), RepeatError> {
        match self {
            Self::None => Ok(()),
            Self::Rule(rule) => {
                rule.check()?;
                check_end(end)
            }
            Self::Cycle { pattern } => {
                let fits = u32::try_from(pattern.len())
                    .is_ok_and(|len| (Self::MIN_CYCLE..=Self::MAX_CYCLE).contains(&len));
                if !fits {
                    return Err(RepeatError::CycleLength {
                        min: Self::MIN_CYCLE,
                        max: Self::MAX_CYCLE,
                    });
                }
                if !pattern.contains(&true) {
                    return Err(RepeatError::CycleAllOff);
                }
                check_end(end)
            }
            Self::AfterCompleted { days } => {
                if *days == 0 {
                    return Err(RepeatError::NoDays);
                }
                if end != End::Never {
                    return Err(RepeatError::EndAfterCompleted);
                }
                Ok(())
            }
        }
    }
}

fn check_end(end: End) -> Result<(), RepeatError> {
    match end {
        End::Count { count: 0 } => Err(RepeatError::NoCount),
        _ => Ok(()),
    }
}
