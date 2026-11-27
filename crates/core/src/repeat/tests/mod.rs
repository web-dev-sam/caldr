use jiff::civil::{Time, date};
use jiff::tz::TimeZone;

use super::civil::weekday_of;
use super::*;

mod calendar;
mod next;
mod reference;
mod rfc;
mod split;
mod starts;
mod table;
mod values;

use reference::{days_between, reference};
use table::{cases, weeks};

const MO: Weekday = Weekday::Monday;
const TU: Weekday = Weekday::Tuesday;
const WE: Weekday = Weekday::Wednesday;
const TH: Weekday = Weekday::Thursday;
const FR: Weekday = Weekday::Friday;
const SA: Weekday = Weekday::Saturday;
const SU: Weekday = Weekday::Sunday;

/// The two years every table is compared over.
fn span() -> Range<Date> {
    date(2026, 1, 1)..date(2028, 1, 1)
}

fn at(year: i16, month: i8, day: i8, hour: i8, minute: i8) -> DateTime {
    date(year, month, day).at(hour, minute, 0, 0)
}

fn every(freq: Freq, interval: u32) -> Rule {
    Rule::every(freq, interval)
}

fn days(picked: &[Weekday]) -> Vec<ByWeekday> {
    picked
        .iter()
        .map(|&weekday| ByWeekday {
            ordinal: None,
            weekday,
        })
        .collect()
}

fn nth(ordinal: i8, weekday: Weekday) -> ByWeekday {
    ByWeekday {
        ordinal: Some(ordinal),
        weekday,
    }
}

fn until(year: i16, month: i8, day: i8) -> End {
    End::Until {
        date: date(year, month, day),
    }
}

fn count(count: u32) -> End {
    End::Count { count }
}

fn rule(rule: Rule) -> Repeat {
    Repeat::Rule(rule)
}
