//! What import and export share: caldr's own `X-CALDR-*` properties, and where a series'
//! occurrences fall.

use caldr_core::{End, OccurrenceKey, Repeat, When, starts};
use jiff::civil::Date;

/// On every part of an exported cycle: the uid of the event it came from.
pub(crate) const SERIES: &str = "X-CALDR-SERIES";
/// On every part of an exported cycle: `<position>/<pattern>`, the pattern as `Y` (on) and `N`
/// (off) per day, the position the day of the pattern this part repeats.
pub(crate) const CYCLE: &str = "X-CALDR-CYCLE";
/// On an exported series repeating after completion: the days it waits.
pub(crate) const AFTER_COMPLETED: &str = "X-CALDR-AFTER-COMPLETED";
/// Whether an event's reminder follows its type (`DEFAULT`) or is off (`NONE`); absent when the
/// event sets its own, which its `VALARM` carries.
pub(crate) const REMINDER: &str = "X-CALDR-REMINDER";
pub(crate) const REMINDER_DEFAULT: &str = "DEFAULT";
pub(crate) const REMINDER_NONE: &str = "NONE";

/// The zone a series written in UTC keeps, and whose times are written in UTC again.
pub(crate) const UTC: &str = "UTC";

/// The key of the occurrence `when` starts: its start, midnight for an all-day event.
pub(crate) fn key_of(when: &When) -> OccurrenceKey {
    match when {
        When::Timed { start, .. } => OccurrenceKey::new(*start),
        When::AllDay { start, .. } => OccurrenceKey::all_day(*start),
    }
}

/// `when`'s kind and length, at the occurrence `key`.
pub(crate) fn when_at(when: &When, key: OccurrenceKey) -> When {
    match when {
        When::Timed { zone, duration, .. } => When::Timed {
            start: key.start(),
            zone: zone.clone(),
            duration: *duration,
        },
        When::AllDay { days, .. } => When::AllDay {
            start: key.date(),
            days: *days,
        },
    }
}

/// `when` moved to `date`, at the same time of day.
pub(crate) fn on_date(when: &When, date: Date) -> When {
    match when {
        When::Timed { start, .. } => {
            when_at(when, OccurrenceKey::new(date.to_datetime(start.time())))
        }
        When::AllDay { .. } => when_at(when, OccurrenceKey::all_day(date)),
    }
}

/// Whether the series (`repeat`, `end`, first occurrence `when`) has an occurrence at `key`. A
/// series repeating after completion is asked about its first occurrence only.
pub(crate) fn is_occurrence(repeat: &Repeat, end: End, when: &When, key: OccurrenceKey) -> bool {
    match repeat {
        Repeat::Rule(_) | Repeat::Cycle { .. } => key.date().tomorrow().is_ok_and(|next| {
            starts(repeat, end, key_of(when).start(), key.date()..next).contains(&key.start())
        }),
        Repeat::None | Repeat::AfterCompleted { .. } => key == key_of(when),
    }
}

pub(crate) fn pattern_text(pattern: &[bool]) -> String {
    pattern
        .iter()
        .map(|&on| if on { 'Y' } else { 'N' })
        .collect()
}

pub(crate) fn parse_pattern(text: &str) -> Option<Vec<bool>> {
    text.chars()
        .map(|day| match day {
            'Y' => Some(true),
            'N' => Some(false),
            _ => None,
        })
        .collect()
}
