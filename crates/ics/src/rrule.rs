//! `RRULE` text (RFC 5545 §3.3.10) to [`RRule`] and back.

use std::fmt;

use jiff::civil::Weekday;

use crate::value::{
    format_date, format_date_time, format_utc, parse_date, parse_date_time, utc_timestamp,
};
use crate::{Freq, RRule, RuleEnd, RulePart, Until, WeekdayNum};

const WEEKDAYS: [(&str, Weekday); 7] = [
    ("MO", Weekday::Monday),
    ("TU", Weekday::Tuesday),
    ("WE", Weekday::Wednesday),
    ("TH", Weekday::Thursday),
    ("FR", Weekday::Friday),
    ("SA", Weekday::Saturday),
    ("SU", Weekday::Sunday),
];

const FREQS: [(&str, Freq); 7] = [
    ("SECONDLY", Freq::Secondly),
    ("MINUTELY", Freq::Minutely),
    ("HOURLY", Freq::Hourly),
    ("DAILY", Freq::Daily),
    ("WEEKLY", Freq::Weekly),
    ("MONTHLY", Freq::Monthly),
    ("YEARLY", Freq::Yearly),
];

fn weekday(s: &str) -> Option<Weekday> {
    WEEKDAYS
        .iter()
        .find(|(code, _)| code.eq_ignore_ascii_case(s))
        .map(|&(_, day)| day)
}

fn weekday_code(day: Weekday) -> &'static str {
    WEEKDAYS
        .iter()
        .find(|&&(_, d)| d == day)
        .map_or("MO", |&(code, _)| code)
}

/// A signed whole number in `1..=max` or `-max..=-1`.
fn signed<T: TryFrom<i32>>(s: &str, max: i32) -> Option<T> {
    let unsigned = s.strip_prefix(['+', '-']).unwrap_or(s);
    if unsigned.is_empty() || !unsigned.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: i32 = s.strip_prefix('+').unwrap_or(s).parse().ok()?;
    if n == 0 || n.abs() > max {
        return None;
    }
    T::try_from(n).ok()
}

fn positive(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|&n| n > 0)
}

fn list<T>(name: &str, value: &str, item: impl Fn(&str) -> Option<T>) -> Result<Vec<T>, String> {
    value
        .split(',')
        .map(|s| item(s).ok_or_else(|| format!("{name} has \"{s}\"")))
        .collect()
}

fn weekday_num(s: &str) -> Option<WeekdayNum> {
    let split = s.len().checked_sub(2)?;
    let day = weekday(s.get(split..)?)?;
    let ordinal = match s.get(..split)? {
        "" => None,
        number => Some(signed(number, 53)?),
    };
    Some(WeekdayNum {
        ordinal,
        weekday: day,
    })
}

fn until(s: &str) -> Option<Until> {
    if let Some(date) = parse_date(s) {
        return Some(Until::Date(date));
    }
    let parsed = parse_date_time(s)?;
    if parsed.utc {
        utc_timestamp(parsed.time).map(Until::Utc)
    } else {
        Some(Until::Floating(parsed.time))
    }
}

/// The parts [`parse_rrule`] interprets; each may appear once.
const KNOWN: [&str; 9] = [
    "FREQ",
    "INTERVAL",
    "COUNT",
    "UNTIL",
    "BYDAY",
    "BYMONTHDAY",
    "BYSETPOS",
    "BYMONTH",
    "WKST",
];

/// RFC 5545 defines 14 parts; a rule with many more is not a calendar's.
const MAX_PARTS: usize = 32;

/// Reads a rule; any part that cannot be read refuses the whole rule, with a plain reason.
pub(crate) fn parse_rrule(text: &str) -> Result<RRule, String> {
    let mut freq = None;
    let mut rule = RRule {
        freq: Freq::Daily,
        interval: 1,
        by_day: Vec::new(),
        by_month_day: Vec::new(),
        by_month: Vec::new(),
        by_set_pos: Vec::new(),
        week_start: None,
        end: None,
        unsupported: Vec::new(),
    };
    let mut seen = [false; KNOWN.len()];
    for (index, part) in text.split(';').filter(|p| !p.is_empty()).enumerate() {
        if index == MAX_PARTS {
            return Err(format!("the rule has more than {MAX_PARTS} parts"));
        }
        let (name, value) = part
            .split_once('=')
            .ok_or_else(|| format!("\"{part}\" is not NAME=value"))?;
        let name = name.to_ascii_uppercase();
        if let Some(known) = KNOWN.iter().position(|&k| k == name) {
            if seen[known] {
                return Err(format!("{name} appears twice"));
            }
            seen[known] = true;
        }
        let bad = || format!("{name} has \"{value}\"");
        match name.as_str() {
            "FREQ" => {
                freq = FREQS
                    .iter()
                    .find(|(code, _)| code.eq_ignore_ascii_case(value))
                    .map(|&(_, f)| f);
                if freq.is_none() {
                    return Err(bad());
                }
            }
            "INTERVAL" => rule.interval = positive(value).ok_or_else(bad)?,
            "COUNT" | "UNTIL" if rule.end.is_some() => {
                return Err("a rule has either UNTIL or COUNT, not both".to_owned());
            }
            "COUNT" => rule.end = Some(RuleEnd::Count(positive(value).ok_or_else(bad)?)),
            "UNTIL" => rule.end = Some(RuleEnd::Until(until(value).ok_or_else(bad)?)),
            "BYDAY" => rule.by_day = list(&name, value, weekday_num)?,
            "BYMONTHDAY" => rule.by_month_day = list(&name, value, |s| signed(s, 31))?,
            "BYSETPOS" => rule.by_set_pos = list(&name, value, |s| signed(s, 366))?,
            "BYMONTH" => {
                rule.by_month = list(&name, value, |s| {
                    positive(s)
                        .filter(|&n| n <= 12)
                        .and_then(|n| u8::try_from(n).ok())
                })?;
            }
            "WKST" => rule.week_start = Some(weekday(value).ok_or_else(bad)?),
            // BYSECOND, BYMINUTE, BYHOUR, BYYEARDAY, BYWEEKNO and unknown parts.
            _ => rule.unsupported.push(RulePart {
                name,
                value: value.to_owned(),
            }),
        }
    }
    rule.freq = freq.ok_or("FREQ is missing")?;
    Ok(rule)
}

fn join<T>(
    f: &mut fmt::Formatter<'_>,
    name: &str,
    items: &[T],
    show: impl Fn(&T) -> String,
) -> fmt::Result {
    if items.is_empty() {
        return Ok(());
    }
    let items: Vec<String> = items.iter().map(show).collect();
    write!(f, ";{name}={}", items.join(","))
}

/// The rule as `RRULE` value text, `FREQ` first.
impl fmt::Display for RRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let freq = FREQS
            .iter()
            .find(|&&(_, freq)| freq == self.freq)
            .map_or("DAILY", |&(code, _)| code);
        write!(f, "FREQ={freq}")?;
        match self.end {
            Some(RuleEnd::Until(Until::Date(date))) => write!(f, ";UNTIL={}", format_date(date))?,
            Some(RuleEnd::Until(Until::Floating(time))) => {
                write!(f, ";UNTIL={}", format_date_time(time))?;
            }
            Some(RuleEnd::Until(Until::Utc(timestamp))) => {
                write!(f, ";UNTIL={}", format_utc(timestamp))?;
            }
            Some(RuleEnd::Count(count)) => write!(f, ";COUNT={count}")?,
            None => {}
        }
        if self.interval != 1 {
            write!(f, ";INTERVAL={}", self.interval)?;
        }
        join(f, "BYDAY", &self.by_day, |d| match d.ordinal {
            Some(n) => format!("{n}{}", weekday_code(d.weekday)),
            None => weekday_code(d.weekday).to_owned(),
        })?;
        join(f, "BYMONTHDAY", &self.by_month_day, ToString::to_string)?;
        join(f, "BYMONTH", &self.by_month, ToString::to_string)?;
        join(f, "BYSETPOS", &self.by_set_pos, ToString::to_string)?;
        if let Some(day) = self.week_start {
            write!(f, ";WKST={}", weekday_code(day))?;
        }
        for part in &self.unsupported {
            write!(f, ";{}={}", part.name, part.value)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use jiff::tz::Offset;

    use super::*;

    fn day(ordinal: Option<i8>, weekday: Weekday) -> WeekdayNum {
        WeekdayNum { ordinal, weekday }
    }

    #[test]
    fn reads_googles_weekly_rule() {
        let rule = parse_rrule("FREQ=WEEKLY;WKST=SU;UNTIL=20260630T215959Z;BYDAY=MO,WE").unwrap();
        assert_eq!(rule.freq, Freq::Weekly);
        assert_eq!(rule.week_start, Some(Weekday::Sunday));
        let until = Offset::UTC
            .to_timestamp(date(2026, 6, 30).at(21, 59, 59, 0))
            .unwrap();
        assert_eq!(rule.end, Some(RuleEnd::Until(Until::Utc(until))));
        assert_eq!(
            rule.by_day,
            [day(None, Weekday::Monday), day(None, Weekday::Wednesday)]
        );
        assert_eq!(
            rule.to_string(),
            "FREQ=WEEKLY;UNTIL=20260630T215959Z;BYDAY=MO,WE;WKST=SU"
        );
    }

    #[test]
    fn reads_ordinals_negative_month_days_and_set_positions() {
        let rule =
            parse_rrule("FREQ=YEARLY;INTERVAL=2;BYMONTH=2;BYMONTHDAY=28,29,-1;BYSETPOS=-2;BYDAY=2TU,-1FR,+3SA;COUNT=4")
                .unwrap();
        assert_eq!(rule.interval, 2);
        assert_eq!(rule.by_month, [2]);
        assert_eq!(rule.by_month_day, [28, 29, -1]);
        assert_eq!(rule.by_set_pos, [-2]);
        assert_eq!(
            rule.by_day,
            [
                day(Some(2), Weekday::Tuesday),
                day(Some(-1), Weekday::Friday),
                day(Some(3), Weekday::Saturday)
            ]
        );
        assert_eq!(rule.end, Some(RuleEnd::Count(4)));
        assert_eq!(parse_rrule(&rule.to_string()), Ok(rule));
    }

    #[test]
    fn reads_every_frequency_and_both_until_forms() {
        for (code, freq) in FREQS {
            assert_eq!(parse_rrule(&format!("freq={code}")).unwrap().freq, freq);
        }
        let rule = parse_rrule("FREQ=DAILY;UNTIL=20261231").unwrap();
        assert_eq!(
            rule.end,
            Some(RuleEnd::Until(Until::Date(date(2026, 12, 31))))
        );
        let rule = parse_rrule("FREQ=DAILY;UNTIL=20261231T120000").unwrap();
        assert_eq!(
            rule.end,
            Some(RuleEnd::Until(Until::Floating(
                date(2026, 12, 31).at(12, 0, 0, 0)
            )))
        );
    }

    #[test]
    fn keeps_parts_it_does_not_interpret() {
        let rule = parse_rrule("FREQ=YEARLY;BYWEEKNO=20;BYHOUR=9,17;X-NAME=1").unwrap();
        let names: Vec<_> = rule.unsupported.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["BYWEEKNO", "BYHOUR", "X-NAME"]);
        assert_eq!(
            rule.to_string(),
            "FREQ=YEARLY;BYWEEKNO=20;BYHOUR=9,17;X-NAME=1"
        );
    }

    #[test]
    fn unknown_parts_may_repeat_but_the_number_of_parts_is_capped() {
        let rule = parse_rrule("FREQ=DAILY;X-A=1;X-A=2").unwrap();
        assert_eq!(rule.unsupported.len(), 2);
        let at_cap = format!("FREQ=DAILY{}", ";X-A=1".repeat(MAX_PARTS - 1));
        assert!(parse_rrule(&at_cap).is_ok());
        let past_cap = format!("FREQ=DAILY{}", ";X-A=1".repeat(MAX_PARTS));
        assert_eq!(
            parse_rrule(&past_cap),
            Err(format!("the rule has more than {MAX_PARTS} parts"))
        );
        // Long rules stay linear: refused at the cap, not compared pairwise.
        assert!(parse_rrule(&format!("FREQ=DAILY{}", ";X-A=1".repeat(200_000))).is_err());
    }

    #[test]
    fn refuses_rules_it_cannot_read() {
        for bad in [
            "BYDAY=MO",
            "FREQ=FORTNIGHTLY",
            "FREQ=DAILY;INTERVAL=0",
            "FREQ=DAILY;COUNT=2;UNTIL=20260101",
            "FREQ=DAILY;FREQ=WEEKLY",
            "FREQ=MONTHLY;BYMONTHDAY=0",
            "FREQ=MONTHLY;BYMONTHDAY=32",
            "FREQ=YEARLY;BYMONTH=13",
            "FREQ=YEARLY;BYMONTH=-1",
            "FREQ=MONTHLY;BYDAY=0MO",
            "FREQ=MONTHLY;BYDAY=2XX",
            "FREQ=MONTHLY;BYDAY=",
            "FREQ=DAILY;UNTIL=tomorrow",
            "FREQ=DAILY;WKST=XX",
            "FREQ",
        ] {
            assert!(parse_rrule(bad).is_err(), "{bad}");
        }
    }
}
