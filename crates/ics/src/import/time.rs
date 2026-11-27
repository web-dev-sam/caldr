//! Starts, lengths and occurrence keys, read on the right clock.

use caldr_core::{Days, MAX_DAYS, Minutes, OccurrenceKey, TimeZoneName, When, Zones};
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{SpanFieldwise, Timestamp};

use super::{Importer, Who};
use crate::{End as IcsEnd, TimeValue};

/// Where an event starts, its zone settled.
enum Start {
    AllDay(Date),
    Timed(DateTime, TimeZoneName),
}

impl<Z: Zones + ?Sized> Importer<'_, Z> {
    pub(super) fn when(
        &mut self,
        who: &Who,
        start: &TimeValue,
        end: Option<&IcsEnd>,
        utc_zone: &TimeZoneName,
    ) -> When {
        match self.start(who, start, utc_zone) {
            Start::AllDay(date) => When::AllDay {
                start: date,
                days: self.days(who, date, end),
            },
            Start::Timed(time, zone) => When::Timed {
                start: time,
                zone,
                duration: self.minutes(who, start, end),
            },
        }
    }

    fn start(&mut self, who: &Who, value: &TimeValue, utc_zone: &TimeZoneName) -> Start {
        match value {
            TimeValue::Date(date) => Start::AllDay(*date),
            TimeValue::Floating(time) => Start::Timed(*time, self.zone.clone()),
            TimeValue::Utc(instant) => {
                Start::Timed(self.tz_of(utc_zone).to_datetime(*instant), utc_zone.clone())
            }
            TimeValue::Zoned { tzid, time } => {
                let name = TimeZoneName::new(tzid.as_str());
                if self.zones.get(&name).is_some() {
                    return Start::Timed(*time, name);
                }
                let why = format!(
                    "\"{tzid}\" is not a time zone this device knows; its times were read in {}",
                    self.zone.as_str()
                );
                self.note(who, "TZID", why);
                Start::Timed(*time, self.zone.clone())
            }
        }
    }

    #[expect(
        clippy::expect_used,
        reason = "the count is kept within 1..=MAX_DAYS just above"
    )]
    fn days(&mut self, who: &Who, start: Date, end: Option<&IcsEnd>) -> Days {
        let days = match end {
            None => 1,
            Some(IcsEnd::At(TimeValue::Date(last))) => i64::from((*last - start).get_days()),
            Some(IcsEnd::At(_)) => {
                self.note(
                    who,
                    "DTEND",
                    "an all-day event ends on a date, not at a time; it was given one day",
                );
                1
            }
            Some(IcsEnd::Duration(span)) => (seconds(*span) + 86_399).div_euclid(86_400),
        };
        let days = if days < 1 {
            let why = if days == 0 {
                "it ends when it starts; it was given one day"
            } else {
                "it ends before it starts; it was given one day"
            };
            self.note(who, "DTEND", why);
            1
        } else if days > i64::from(MAX_DAYS) {
            self.note(
                who,
                "DTEND",
                format!("it lasts more than {MAX_DAYS} days; it was shortened to {MAX_DAYS}"),
            );
            MAX_DAYS
        } else {
            u32::try_from(days).unwrap_or(MAX_DAYS)
        };
        Days::new(days).expect("a count of days within 1..=MAX_DAYS")
    }

    #[expect(
        clippy::expect_used,
        reason = "the count is kept within 1..=Minutes::MAX just above"
    )]
    fn minutes(&mut self, who: &Who, start: &TimeValue, end: Option<&IcsEnd>) -> Minutes {
        let seconds = match end {
            None => 0,
            Some(IcsEnd::At(value)) => {
                if let (Some(from), Some(to)) = (self.instant(start), self.instant(value)) {
                    to.duration_since(from).as_secs()
                } else {
                    self.note(who, "DTEND", "a timed event ends at a time, not on a date");
                    0
                }
            }
            Some(IcsEnd::Duration(span)) => seconds(*span),
        };
        let minutes = (seconds + 59).div_euclid(60);
        let minutes = if minutes < 1 {
            self.note(who, "DTEND", "it lasts no time; it was given one minute");
            1
        } else if minutes > i64::from(Minutes::MAX) {
            self.note(
                who,
                "DTEND",
                format!("it lasts more than {MAX_DAYS} days; it was shortened to {MAX_DAYS}"),
            );
            Minutes::MAX
        } else {
            u32::try_from(minutes).unwrap_or(Minutes::MAX)
        };
        Minutes::new(minutes).expect("a count of minutes within 1..=Minutes::MAX")
    }

    pub(super) fn tz_of(&self, zone: &TimeZoneName) -> TimeZone {
        self.zones.get(zone).unwrap_or(TimeZone::UTC)
    }

    /// The zone a `TZID` names; the calendar's when this device does not know it.
    fn tzid(&self, tzid: &str) -> TimeZone {
        self.zones
            .get(&TimeZoneName::new(tzid))
            .unwrap_or_else(|| self.tz.clone())
    }

    fn instant(&self, value: &TimeValue) -> Option<Timestamp> {
        match value {
            TimeValue::Date(_) => None,
            TimeValue::Floating(time) => self.tz.to_ambiguous_timestamp(*time).compatible().ok(),
            TimeValue::Utc(instant) => Some(*instant),
            TimeValue::Zoned { tzid, time } => self
                .tzid(tzid)
                .to_ambiguous_timestamp(*time)
                .compatible()
                .ok(),
        }
    }

    /// The occurrence of a series starting at `when` that `value` (`EXDATE`, `RDATE`,
    /// `RECURRENCE-ID`) names, on the series' own clock.
    pub(super) fn key(&self, value: &TimeValue, when: &When) -> OccurrenceKey {
        match when {
            When::AllDay { .. } => OccurrenceKey::all_day(match value {
                TimeValue::Date(date) => *date,
                TimeValue::Floating(time) | TimeValue::Zoned { time, .. } => time.date(),
                TimeValue::Utc(instant) => self.tz.to_datetime(*instant).date(),
            }),
            When::Timed { start, zone, .. } => {
                let own = self.tz_of(zone);
                OccurrenceKey::new(match value {
                    TimeValue::Date(date) => date.to_datetime(start.time()),
                    TimeValue::Floating(time) => *time,
                    TimeValue::Zoned { tzid, time } if tzid == zone.as_str() => *time,
                    TimeValue::Zoned { tzid, time } => {
                        match self.zones.get(&TimeZoneName::new(tzid.as_str())) {
                            Some(theirs) => theirs
                                .to_ambiguous_timestamp(*time)
                                .compatible()
                                .map_or(*time, |instant| own.to_datetime(instant)),
                            // Read in the calendar's zone, as the series' own start was.
                            None => *time,
                        }
                    }
                    TimeValue::Utc(instant) => own.to_datetime(*instant),
                })
            }
        }
    }
}

/// A duration in seconds, a day counted as 24 hours.
pub(super) fn seconds(span: SpanFieldwise) -> i64 {
    let span = span.0;
    i64::from(span.get_weeks()) * 604_800
        + i64::from(span.get_days()) * 86_400
        + i64::from(span.get_hours()) * 3_600
        + span.get_minutes() * 60
        + span.get_seconds()
}
