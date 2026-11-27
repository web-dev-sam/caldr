//! An event's repeat: its `RRULE`, or caldr's own repeat after completion.

use caldr_core::{ByWeekday, End, Freq, Repeat, Rule, Weekday, When, Zones};
use jiff::Span;
use jiff::civil::{Date, DateTime};

use super::{Importer, Who};
use crate::caldr::AFTER_COMPLETED;
use crate::{Event as IcsEvent, Freq as IcsFreq, RRule, RuleEnd, Until};

impl<Z: Zones + ?Sized> Importer<'_, Z> {
    pub(super) fn repeat(&mut self, who: &Who, ev: &IcsEvent, when: &When) -> (Repeat, End) {
        if let Some(rule) = &ev.rrule {
            let why = match self.rule(rule, when) {
                Ok((repeat, end)) => match repeat.check(end) {
                    Ok(()) => return (repeat, end),
                    Err(refused) => refused.to_string(),
                },
                Err(why) => why,
            };
            let why =
                format!("caldr can't repeat it this way ({why}); only its first date was imported");
            self.note(who, "RRULE", why);
            return (Repeat::None, End::Never);
        }
        if let Some(property) = ev.caldr.iter().find(|p| p.name == AFTER_COMPLETED) {
            let repeat = property
                .value
                .parse()
                .ok()
                .map(|days| Repeat::AfterCompleted { days })
                .filter(|repeat| repeat.check(End::Never).is_ok());
            match repeat {
                Some(repeat) => return (repeat, End::Never),
                None => self.note(
                    who,
                    AFTER_COMPLETED,
                    "it is not a number of days caldr wrote; the event happens once",
                ),
            }
        }
        (Repeat::None, End::Never)
    }

    fn rule(&self, rule: &RRule, when: &When) -> Result<(Repeat, End), String> {
        let freq = match rule.freq {
            IcsFreq::Daily => Freq::Day,
            IcsFreq::Weekly => Freq::Week,
            IcsFreq::Monthly => Freq::Month,
            IcsFreq::Yearly => Freq::Year,
            IcsFreq::Hourly => return Err("it repeats every hour".into()),
            IcsFreq::Minutely => return Err("it repeats every minute".into()),
            IcsFreq::Secondly => return Err("it repeats every second".into()),
        };
        for part in &rule.unsupported {
            // A time part naming the start's own hour, minute or second picks what DTSTART does.
            let own = match (when, part.name.as_str()) {
                (When::Timed { start, .. }, "BYHOUR") => Some(start.hour()),
                (When::Timed { start, .. }, "BYMINUTE") => Some(start.minute()),
                (When::Timed { start, .. }, "BYSECOND") => Some(start.second()),
                _ => None,
            };
            if own.is_none() || part.value.parse().ok() != own {
                return Err(format!("{}={} is not supported", part.name, part.value));
            }
        }
        let end = match rule.end {
            None => End::Never,
            Some(RuleEnd::Count(count)) => End::Count { count },
            Some(RuleEnd::Until(until)) => End::Until {
                date: self.until(until, when),
            },
        };
        let repeat = Repeat::Rule(Rule {
            freq,
            interval: rule.interval,
            by_weekday: rule
                .by_day
                .iter()
                .map(|day| ByWeekday {
                    ordinal: day.ordinal,
                    weekday: day.weekday.into(),
                })
                .collect(),
            by_month_day: rule.by_month_day.clone(),
            by_month: rule.by_month.clone(),
            by_set_pos: rule.by_set_pos.clone(),
            week_start: rule.week_start.map_or(Weekday::Monday, Into::into),
        });
        Ok((repeat, end))
    }

    /// The last date an occurrence may start on: `UNTIL` on the event's clock, a day earlier when
    /// it falls before the event's time of day.
    fn until(&self, until: Until, when: &When) -> Date {
        let last = |until: DateTime, start: DateTime| {
            if until.time() >= start.time() {
                until.date()
            } else {
                until.date().saturating_sub(Span::new().days(1))
            }
        };
        match (until, when) {
            (Until::Date(date), _) => date,
            (Until::Floating(time), When::AllDay { .. }) => time.date(),
            (Until::Utc(instant), When::AllDay { .. }) => self.tz.to_datetime(instant).date(),
            (Until::Floating(time), When::Timed { start, .. }) => last(time, *start),
            (Until::Utc(instant), When::Timed { start, zone, .. }) => {
                last(self.tz_of(zone).to_datetime(instant), *start)
            }
        }
    }
}
