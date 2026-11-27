//! The naive reference: every day from the first looked at on its own.

use super::*;

// The naive reference: look at every day from the first on its own, with no jumps and no period
// arithmetic shared with the engine.

fn week_start_of(day: Date, week_start: Weekday) -> Date {
    let mut day = day;
    while Weekday::from(day.weekday()) != week_start {
        day = day.yesterday().unwrap();
    }
    day
}

pub(super) fn days_between(from: Date, to: Date) -> i64 {
    to.since(from).unwrap().get_days().into()
}

fn in_period(rule: &Rule, first: Date, day: Date) -> bool {
    let interval = i64::from(rule.interval);
    let units = match rule.freq {
        Freq::Day => days_between(first, day),
        Freq::Week => {
            days_between(
                week_start_of(first, rule.week_start),
                week_start_of(day, rule.week_start),
            ) / 7
        }
        Freq::Month => {
            (i64::from(day.year()) - i64::from(first.year())) * 12 + i64::from(day.month())
                - i64::from(first.month())
        }
        Freq::Year => i64::from(day.year()) - i64::from(first.year()),
    };
    units % interval == 0
}

/// Every day of the period `day` lies in.
fn period_days(rule: &Rule, day: Date) -> Vec<Date> {
    let (start, end) = match rule.freq {
        Freq::Day => (day, day),
        Freq::Week => {
            let start = week_start_of(day, rule.week_start);
            (start, start.checked_add(jiff::Span::new().days(6)).unwrap())
        }
        Freq::Month => (day.first_of_month(), day.last_of_month()),
        Freq::Year => (day.first_of_year(), day.last_of_year()),
    };
    start
        .series(jiff::Span::new().days(1))
        .take_while(|d| *d <= end)
        .collect()
}

fn picks(rule: &Rule, first: Date, day: Date) -> bool {
    let none_picked = rule.by_weekday.is_empty() && rule.by_month_day.is_empty();
    let mut months = rule.by_month.clone();
    let mut month_days = rule.by_month_day.clone();
    let mut weekdays = rule.by_weekday.clone();
    if none_picked {
        match rule.freq {
            Freq::Day => {}
            Freq::Week => weekdays.push(ByWeekday {
                ordinal: None,
                weekday: first.weekday().into(),
            }),
            Freq::Month => month_days.push(first.day()),
            Freq::Year => {
                if months.is_empty() {
                    months.push(first.month().unsigned_abs());
                }
                month_days.push(first.day());
            }
        }
    }
    if !months.is_empty() && !months.contains(&day.month().unsigned_abs()) {
        return false;
    }
    if !month_days.is_empty()
        && !month_days.iter().any(|&picked| {
            if picked > 0 {
                day.day() == picked
            } else {
                day.days_in_month() + picked + 1 == day.day()
            }
        })
    {
        return false;
    }
    if weekdays.is_empty() {
        return true;
    }
    let in_year = rule.freq == Freq::Year && rule.by_month.is_empty();
    let scope: Vec<Date> = if in_year {
        period_days(&every(Freq::Year, 1), day)
    } else {
        period_days(&every(Freq::Month, 1), day)
    };
    let same: Vec<&Date> = scope
        .iter()
        .filter(|d| d.weekday() == day.weekday())
        .collect();
    let position = same.iter().position(|d| **d == day).unwrap();
    let from_start = i8::try_from(position + 1).unwrap();
    let from_end = -i8::try_from(same.len() - position).unwrap();
    weekdays.iter().any(|picked| {
        Weekday::from(day.weekday()) == picked.weekday
            && picked
                .ordinal
                .is_none_or(|ordinal| ordinal == from_start || ordinal == from_end)
    })
}

fn rule_has(rule: &Rule, first: Date, day: Date) -> bool {
    if !in_period(rule, first, day) || !picks(rule, first, day) {
        return false;
    }
    if rule.by_set_pos.is_empty() {
        return true;
    }
    let set: Vec<Date> = period_days(rule, day)
        .into_iter()
        .filter(|d| picks(rule, first, *d))
        .collect();
    let index = i16::try_from(set.iter().position(|d| *d == day).unwrap()).unwrap();
    let len = i16::try_from(set.len()).unwrap();
    rule.by_set_pos
        .iter()
        .any(|&position| position == index + 1 || position == index - len)
}

pub(super) fn reference(
    repeat: &Repeat,
    end: End,
    first: DateTime,
    window: &Range<Date>,
) -> Vec<DateTime> {
    let mut found = Vec::new();
    let mut seen = 0;
    let mut day = first.date();
    while day < window.end {
        let on = match repeat {
            Repeat::None => day == first.date(),
            // RFC 5545: the start always counts, picked by the rule or not.
            Repeat::Rule(rule) => day == first.date() || rule_has(rule, first.date(), day),
            Repeat::Cycle { pattern } => {
                let k = usize::try_from(days_between(first.date(), day)).unwrap();
                pattern[k % pattern.len()]
            }
            Repeat::AfterCompleted { .. } => false,
        };
        let ended = match (repeat, end) {
            (Repeat::None, _) | (_, End::Never) => false,
            (_, End::Until { date }) => day > date && day > first.date(),
            (_, End::Count { count }) => on && seen >= count,
        };
        if ended {
            break;
        }
        if on {
            seen += 1;
            if day >= window.start {
                found.push(day.to_datetime(first.time()));
            }
        }
        day = day.tomorrow().unwrap();
    }
    found
}
