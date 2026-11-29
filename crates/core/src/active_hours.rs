//! The hours a person is awake, which the day and week grids show lighter and open at.

use std::fmt;

use serde::Serialize;

use crate::event::parse_time;

const MINUTES_PER_HOUR: u32 = 60;

/// Active hours start and end on a quarter hour: the grid's hour lines read them at a glance.
const STEP_MINUTES: u32 = 15;

/// From `start_minute` up to `end_minute`, minutes since midnight: `start_minute` before
/// `end_minute`, both on a quarter hour, `end_minute` at most 23:45. One setting for the person,
/// synced like any root key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ActiveHours {
    start_minute: u32,
    end_minute: u32,
}

/// Why a pair of times is refused as active hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ActiveHoursError {
    #[error("a time is HH:MM, 00:00 to 23:59")]
    BadTime,
    #[error("active hours start and end on a quarter hour")]
    OffQuarter,
    #[error("active hours end after they start")]
    EndNotAfterStart,
}

impl ActiveHours {
    /// Reads `start` and `end` as typed, `HH:MM` or `H:MM` on the 24-hour clock.
    pub fn parse(start: &str, end: &str) -> Result<Self, ActiveHoursError> {
        let start_minute = minute_of(start)?;
        let end_minute = minute_of(end)?;
        if end_minute <= start_minute {
            return Err(ActiveHoursError::EndNotAfterStart);
        }
        Ok(Self {
            start_minute,
            end_minute,
        })
    }

    #[must_use]
    pub fn start_minute(self) -> u32 {
        self.start_minute
    }

    #[must_use]
    pub fn end_minute(self) -> u32 {
        self.end_minute
    }
}

impl Default for ActiveHours {
    /// 08:00 to 21:00.
    fn default() -> Self {
        Self {
            start_minute: 8 * MINUTES_PER_HOUR,
            end_minute: 21 * MINUTES_PER_HOUR,
        }
    }
}

/// `HH:MM-HH:MM`, as stored; [`ActiveHours::from_str`] reads it back.
impl fmt::Display for ActiveHours {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let clock = |minute: u32| {
            format!(
                "{:02}:{:02}",
                minute / MINUTES_PER_HOUR,
                minute % MINUTES_PER_HOUR
            )
        };
        write!(
            formatter,
            "{}-{}",
            clock(self.start_minute),
            clock(self.end_minute)
        )
    }
}

impl std::str::FromStr for ActiveHours {
    type Err = ActiveHoursError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (start, end) = text.split_once('-').ok_or(ActiveHoursError::BadTime)?;
        Self::parse(start, end)
    }
}

fn minute_of(text: &str) -> Result<u32, ActiveHoursError> {
    let time = parse_time(text).map_err(|_| ActiveHoursError::BadTime)?;
    let minute = u32::from(time.hour().unsigned_abs()) * MINUTES_PER_HOUR
        + u32::from(time.minute().unsigned_abs());
    if minute.is_multiple_of(STEP_MINUTES) {
        Ok(minute)
    } else {
        Err(ActiveHoursError::OffQuarter)
    }
}

#[cfg(test)]
mod tests;
