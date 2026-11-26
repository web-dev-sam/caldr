use jiff::civil::{Time, date};
use jiff::tz::TimeZone;

use super::*;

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

// The naive reference: look at every day from the first on its own, with no jumps and no period
// arithmetic shared with the engine.

fn week_start_of(day: Date, week_start: Weekday) -> Date {
    let mut day = day;
    while Weekday::from(day.weekday()) != week_start {
        day = day.yesterday().unwrap();
    }
    day
}

fn days_between(from: Date, to: Date) -> i64 {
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

fn reference(repeat: &Repeat, end: End, first: DateTime, window: &Range<Date>) -> Vec<DateTime> {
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

struct Case {
    name: &'static str,
    repeat: Repeat,
    end: End,
    first: DateTime,
}

fn case(name: &'static str, repeat: Repeat, end: End, first: DateTime) -> Case {
    Case {
        name,
        repeat,
        end,
        first,
    }
}

fn rule(rule: Rule) -> Repeat {
    Repeat::Rule(rule)
}

#[expect(clippy::too_many_lines, reason = "one table row per repeat kind")]
fn cases() -> Vec<Case> {
    vec![
        case(
            "every day at 02:30, through both DST changes",
            rule(every(Freq::Day, 1)),
            End::Never,
            at(2025, 6, 1, 2, 30),
        ),
        case(
            "every 3 days",
            rule(every(Freq::Day, 3)),
            End::Never,
            at(2026, 1, 5, 9, 0),
        ),
        case(
            "every 5 days, started years ago",
            rule(every(Freq::Day, 5)),
            End::Never,
            at(2019, 7, 3, 7, 15),
        ),
        case(
            "every week",
            rule(every(Freq::Week, 1)),
            End::Never,
            at(2026, 1, 5, 9, 0),
        ),
        case(
            "every 2 weeks, started years ago",
            rule(every(Freq::Week, 2)),
            End::Never,
            at(2020, 2, 4, 18, 30),
        ),
        case(
            "every 2 weeks on Tue and Thu, weeks from Sunday",
            rule(Rule {
                by_weekday: days(&[TU, TH]),
                week_start: SU,
                ..every(Freq::Week, 2)
            }),
            End::Never,
            at(2026, 1, 6, 16, 0),
        ),
        case(
            "every 2 weeks on Sun and Mon, weeks from Monday",
            rule(Rule {
                by_weekday: days(&[SU, MO]),
                ..every(Freq::Week, 2)
            }),
            End::Never,
            at(2026, 1, 4, 10, 0),
        ),
        case(
            "every weekday",
            rule(Rule {
                by_weekday: days(&[MO, TU, WE, TH, FR]),
                ..every(Freq::Week, 1)
            }),
            End::Never,
            at(2026, 1, 1, 8, 0),
        ),
        case(
            "Mon and Thu until 19 March",
            rule(Rule {
                by_weekday: days(&[MO, TH]),
                ..every(Freq::Week, 1)
            }),
            until(2026, 3, 19),
            at(2026, 1, 5, 19, 0),
        ),
        case(
            "every 3 months",
            rule(every(Freq::Month, 3)),
            End::Never,
            at(2025, 11, 15, 12, 0),
        ),
        case(
            "monthly on the 31st",
            rule(every(Freq::Month, 1)),
            End::Never,
            at(2026, 1, 31, 9, 0),
        ),
        case(
            "monthly on the 2nd Tuesday",
            rule(Rule {
                by_weekday: vec![nth(2, TU)],
                ..every(Freq::Month, 1)
            }),
            until(2026, 12, 31),
            at(2026, 1, 13, 19, 30),
        ),
        case(
            "monthly on the last Friday, 6 times",
            rule(Rule {
                by_weekday: vec![nth(-1, FR)],
                ..every(Freq::Month, 1)
            }),
            count(6),
            at(2026, 1, 30, 17, 0),
        ),
        case(
            "monthly on the 1st, 3rd and 5th Saturday",
            rule(Rule {
                by_weekday: vec![nth(1, SA), nth(3, SA), nth(5, SA)],
                ..every(Freq::Month, 1)
            }),
            End::Never,
            at(2026, 1, 3, 10, 0),
        ),
        case(
            "last weekday of the month",
            rule(Rule {
                by_weekday: days(&[MO, TU, WE, TH, FR]),
                by_set_pos: vec![-1],
                ..every(Freq::Month, 1)
            }),
            End::Never,
            at(2026, 1, 30, 16, 0),
        ),
        case(
            "last day of the month",
            rule(Rule {
                by_month_day: vec![-1],
                ..every(Freq::Month, 1)
            }),
            End::Never,
            at(2026, 1, 31, 9, 0),
        ),
        case(
            "every 2 months on the second to last day",
            rule(Rule {
                by_month_day: vec![-2],
                ..every(Freq::Month, 2)
            }),
            End::Never,
            at(2026, 1, 30, 9, 0),
        ),
        case(
            "Friday the 13th",
            rule(Rule {
                by_weekday: days(&[FR]),
                by_month_day: vec![13],
                ..every(Freq::Month, 1)
            }),
            End::Never,
            at(2026, 2, 13, 21, 0),
        ),
        case(
            "yearly",
            rule(every(Freq::Year, 1)),
            End::Never,
            at(2026, 3, 14, 0, 0),
        ),
        case(
            "every 2 years, started years ago",
            rule(every(Freq::Year, 2)),
            End::Never,
            at(2015, 3, 28, 9, 0),
        ),
        case(
            "yearly on Feb 29",
            rule(every(Freq::Year, 1)),
            End::Never,
            at(2024, 2, 29, 0, 0),
        ),
        case(
            "yearly on the last Friday",
            rule(Rule {
                by_weekday: vec![nth(-1, FR)],
                ..every(Freq::Year, 1)
            }),
            End::Never,
            at(2025, 12, 26, 18, 0),
        ),
        case(
            "the DST change days at 02:30",
            rule(Rule {
                by_month: vec![3, 10],
                by_weekday: vec![nth(-1, SU)],
                ..every(Freq::Year, 1)
            }),
            End::Never,
            at(2025, 3, 30, 2, 30),
        ),
        case(
            "the last day of February",
            rule(Rule {
                by_month: vec![2],
                by_month_day: vec![28, 29],
                by_set_pos: vec![-1],
                ..every(Freq::Year, 1)
            }),
            End::Never,
            at(2025, 2, 28, 12, 0),
        ),
        case(
            "weekdays in summer only",
            rule(Rule {
                by_month: vec![6, 7, 8],
                by_weekday: days(&[MO, WE, FR]),
                ..every(Freq::Day, 1)
            }),
            End::Never,
            at(2026, 1, 2, 6, 30),
        ),
        case(
            "a start the rule does not match",
            rule(Rule {
                by_weekday: vec![nth(2, TU)],
                ..every(Freq::Month, 1)
            }),
            End::Never,
            at(2026, 1, 1, 19, 30),
        ),
        case(
            "every 2 days, 10 times across the March DST change",
            rule(every(Freq::Day, 2)),
            count(10),
            at(2026, 3, 21, 2, 30),
        ),
        case(
            "weekly, 40 times from the year before",
            rule(every(Freq::Week, 1)),
            count(40),
            at(2025, 9, 1, 9, 0),
        ),
        case(
            "daily, until a date before it starts",
            rule(every(Freq::Day, 1)),
            until(2025, 12, 31),
            at(2026, 1, 1, 9, 0),
        ),
        case(
            "a cycle YYN",
            Repeat::Cycle {
                pattern: vec![true, true, false],
            },
            End::Never,
            at(2026, 1, 1, 6, 0),
        ),
        case(
            "a cycle YNNYNNN started years ago, until autumn",
            Repeat::Cycle {
                pattern: vec![true, false, false, true, false, false, false],
            },
            until(2027, 10, 31),
            at(2021, 5, 17, 7, 0),
        ),
        case(
            "a cycle NY, 25 times",
            Repeat::Cycle {
                pattern: vec![false, true],
            },
            count(25),
            at(2025, 12, 20, 20, 0),
        ),
        case("once", Repeat::None, End::Never, at(2026, 5, 4, 12, 0)),
        case(
            "after completed has no fixed starts",
            Repeat::AfterCompleted { days: 3 },
            End::Never,
            at(2026, 5, 4, 12, 0),
        ),
    ]
}

/// Monday-to-Monday weeks over the two years, starting the Monday before.
fn weeks() -> Vec<Range<Date>> {
    let mut start = date(2025, 12, 29);
    let mut weeks = Vec::new();
    while start < span().end {
        let end = start.checked_add(jiff::Span::new().days(7)).unwrap();
        weeks.push(start..end);
        start = end;
    }
    weeks
}

#[test]
fn every_kind_matches_the_day_by_day_reference_over_two_years() {
    for case in cases() {
        assert!(case.repeat.check(case.end).is_ok(), "{}", case.name);
        let expected = reference(&case.repeat, case.end, case.first, &span());
        let found = starts(&case.repeat, case.end, case.first, span());
        assert_eq!(found, expected, "{}", case.name);
        assert!(
            found.iter().all(|start| start.time() == case.first.time()),
            "{}: every start keeps the wall-clock time",
            case.name
        );
    }
}

#[test]
fn every_kind_matches_the_reference_week_by_week() {
    let weeks = weeks();
    let covered = weeks[0].start..weeks[weeks.len() - 1].end;
    for case in cases() {
        let reference = reference(&case.repeat, case.end, case.first, &covered);
        let mut stitched = Vec::new();
        for week in &weeks {
            let expected: Vec<DateTime> = reference
                .iter()
                .filter(|start| week.contains(&start.date()))
                .copied()
                .collect();
            let found = starts(&case.repeat, case.end, case.first, week.clone());
            assert_eq!(found, expected, "{} in {week:?}", case.name);
            stitched.extend(found);
        }
        let whole = starts(&case.repeat, case.end, case.first, covered.clone());
        assert_eq!(stitched, whole, "{}: weeks add up to the whole", case.name);
    }
}

#[test]
fn the_tables_are_not_vacuous() {
    let counts: Vec<(&str, usize)> = cases()
        .iter()
        .map(|case| {
            (
                case.name,
                starts(&case.repeat, case.end, case.first, span()).len(),
            )
        })
        .collect();
    let empty: Vec<&str> = counts
        .iter()
        .filter(|(_, found)| *found == 0)
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(
        empty,
        ["yearly on Feb 29", "after completed has no fixed starts"]
    );
}

#[test]
fn feb_29_happens_only_in_leap_years() {
    let found = starts(
        &rule(every(Freq::Year, 1)),
        End::Never,
        at(2024, 2, 29, 0, 0),
        date(2024, 1, 1)..date(2033, 1, 1),
    );
    assert_eq!(
        found,
        [
            at(2024, 2, 29, 0, 0),
            at(2028, 2, 29, 0, 0),
            at(2032, 2, 29, 0, 0)
        ]
    );
}

#[test]
fn the_31st_skips_short_months() {
    let found = starts(
        &rule(every(Freq::Month, 1)),
        End::Never,
        at(2026, 1, 31, 9, 0),
        date(2026, 1, 1)..date(2026, 9, 1),
    );
    let months: Vec<i8> = found.iter().map(|start| start.month()).collect();
    assert_eq!(months, [1, 3, 5, 7, 8]);
}

#[test]
fn a_count_is_counted_from_the_first_occurrence_not_the_window() {
    let repeat = rule(every(Freq::Week, 1));
    let first = at(2026, 1, 5, 9, 0);
    // Five Mondays: 5, 12, 19, 26 January and 2 February.
    let window = date(2026, 1, 26)..date(2026, 3, 1);
    assert_eq!(
        starts(&repeat, count(5), first, window),
        [at(2026, 1, 26, 9, 0), at(2026, 2, 2, 9, 0)]
    );
}

#[test]
fn until_includes_its_date() {
    let repeat = rule(Rule {
        by_weekday: days(&[MO, TH]),
        ..every(Freq::Week, 1)
    });
    let found = starts(
        &repeat,
        until(2026, 3, 19),
        at(2026, 3, 9, 19, 0),
        date(2026, 1, 1)..date(2027, 1, 1),
    );
    assert_eq!(
        found,
        [
            at(2026, 3, 9, 19, 0),
            at(2026, 3, 12, 19, 0),
            at(2026, 3, 16, 19, 0),
            at(2026, 3, 19, 19, 0)
        ]
    );
}

#[test]
fn a_weekly_start_keeps_its_wall_clock_time_across_dst_in_amsterdam() {
    let amsterdam = TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
    let found = starts(
        &rule(every(Freq::Week, 1)),
        End::Never,
        at(2026, 3, 16, 9, 0),
        date(2026, 3, 16)..date(2026, 4, 6),
    );
    let zoned: Vec<_> = found
        .iter()
        .map(|start| start.to_zoned(amsterdam.clone()).unwrap())
        .collect();
    assert!(zoned.iter().all(|start| start.hour() == 9));
    let offsets: Vec<i32> = zoned
        .iter()
        .map(|start| start.offset().seconds() / 3600)
        .collect();
    assert_eq!(offsets, [1, 1, 2]);
}

#[test]
fn a_years_old_daily_series_answers_a_week_directly() {
    let found = starts(
        &rule(every(Freq::Day, 1)),
        End::Never,
        at(1900, 1, 1, 7, 0),
        date(2027, 3, 22)..date(2027, 3, 29),
    );
    assert_eq!(found.len(), 7);
    assert_eq!(found[0], at(2027, 3, 22, 7, 0));
}

#[test]
fn the_ends_of_the_calendar_stop_a_series() {
    let found = starts(
        &rule(every(Freq::Year, 3)),
        End::Never,
        at(9990, 1, 1, 0, 0),
        date(9990, 1, 1)..Date::MAX,
    );
    assert_eq!(found.len(), 4);
    let huge = starts(
        &rule(every(Freq::Month, u32::MAX)),
        End::Never,
        at(2026, 1, 1, 0, 0),
        date(2026, 1, 1)..Date::MAX,
    );
    assert_eq!(huge, [at(2026, 1, 1, 0, 0)]);
}

#[test]
fn after_completed_is_pending_from_the_last_completion() {
    let first = at(2026, 3, 20, 8, 0);
    assert_eq!(next_after_completed(first, 3, None), Some(first));
    assert_eq!(
        next_after_completed(first, 3, Some(date(2026, 3, 27))),
        Some(at(2026, 3, 30, 8, 0))
    );
    assert_eq!(
        next_after_completed(first, 1, Some(date(2026, 2, 28))),
        Some(at(2026, 3, 1, 8, 0))
    );
    assert_eq!(
        next_after_completed(first, u32::MAX, Some(date(2026, 1, 1))),
        None
    );
}

#[test]
fn a_split_ends_the_old_series_the_day_before() {
    let repeat = rule(Rule {
        by_weekday: days(&[MO, TH]),
        ..every(Freq::Week, 1)
    });
    let first = at(2026, 1, 5, 19, 0);
    let at_key = OccurrenceKey::new(at(2026, 1, 15, 19, 0));
    let split = |end: End, at_key: OccurrenceKey| {
        let split = split_until(&repeat, end, first, at_key);
        assert_eq!(split.repeat, repeat);
        (split.old, split.new)
    };
    assert_eq!(
        split(End::Never, at_key),
        (Some(until(2026, 1, 14)), End::Never)
    );
    assert_eq!(
        split(until(2026, 6, 1), at_key),
        (Some(until(2026, 1, 14)), until(2026, 6, 1))
    );
    assert_eq!(split(count(10), at_key), (Some(count(3)), count(7)));
    assert_eq!(
        split(count(10), OccurrenceKey::new(first)),
        (None, count(10))
    );
}

#[test]
fn a_split_cycle_keeps_its_phase() {
    let yyn = Repeat::Cycle {
        pattern: vec![true, true, false],
    };
    // 1 Jan is day 0 (on); 5 Jan is day 4, the second on-day of its round.
    let split = split_until(
        &yyn,
        End::Never,
        at(2026, 1, 1, 6, 0),
        OccurrenceKey::new(at(2026, 1, 5, 6, 0)),
    );
    assert_eq!(
        split,
        SeriesSplit {
            old: Some(until(2026, 1, 4)),
            new: End::Never,
            repeat: Repeat::Cycle {
                pattern: vec![true, false, true]
            },
        }
    );
}

#[test]
fn the_start_counts_even_where_the_rule_does_not_pick_it() {
    let mon_thu = rule(Rule {
        by_weekday: days(&[MO, TH]),
        ..every(Freq::Week, 1)
    });
    // Made on a Wednesday.
    assert_eq!(
        starts(&mon_thu, count(3), at(2026, 1, 7, 9, 0), span()),
        [
            at(2026, 1, 7, 9, 0),
            at(2026, 1, 8, 9, 0),
            at(2026, 1, 12, 9, 0)
        ]
    );
    assert_eq!(
        starts(&mon_thu, until(2026, 1, 1), at(2026, 1, 7, 9, 0), span()),
        [at(2026, 1, 7, 9, 0)]
    );
}

fn nine(year: i16, month: i8, day: i8) -> DateTime {
    at(year, month, day, 9, 0)
}

/// The examples of RFC 5545 §3.3.10 and §3.8.5.3, plus a few checked by hand, written out in full.
#[test]
#[expect(clippy::too_many_lines, reason = "one row per worked example")]
fn the_rfc_5545_examples() {
    type Example = (&'static str, Repeat, End, DateTime, Date, Vec<DateTime>);
    let weekdays = days(&[MO, TU, WE, TH, FR]);
    let wkst = |week_start| {
        rule(Rule {
            by_weekday: days(&[TU, SU]),
            week_start,
            ..every(Freq::Week, 2)
        })
    };
    let table: Vec<Example> = vec![
        (
            "MONTHLY;BYDAY=-1FR;COUNT=6",
            rule(Rule {
                by_weekday: vec![nth(-1, FR)],
                ..every(Freq::Month, 1)
            }),
            count(6),
            nine(2026, 1, 30),
            date(2027, 1, 1),
            vec![
                nine(2026, 1, 30),
                nine(2026, 2, 27),
                nine(2026, 3, 27),
                nine(2026, 4, 24),
                nine(2026, 5, 29),
                nine(2026, 6, 26),
            ],
        ),
        (
            "YEARLY;BYDAY=20MO",
            rule(Rule {
                by_weekday: vec![nth(20, MO)],
                ..every(Freq::Year, 1)
            }),
            End::Never,
            nine(1997, 5, 19),
            date(2000, 1, 1),
            vec![nine(1997, 5, 19), nine(1998, 5, 18), nine(1999, 5, 17)],
        ),
        (
            "WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=MO",
            wkst(MO),
            count(4),
            nine(1997, 8, 5),
            date(1998, 1, 1),
            vec![
                nine(1997, 8, 5),
                nine(1997, 8, 10),
                nine(1997, 8, 19),
                nine(1997, 8, 24),
            ],
        ),
        (
            "WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=SU",
            wkst(SU),
            count(4),
            nine(1997, 8, 5),
            date(1998, 1, 1),
            vec![
                nine(1997, 8, 5),
                nine(1997, 8, 17),
                nine(1997, 8, 19),
                nine(1997, 8, 31),
            ],
        ),
        (
            "MONTHLY;BYMONTHDAY=-1;COUNT=4 across a leap February",
            rule(Rule {
                by_month_day: vec![-1],
                ..every(Freq::Month, 1)
            }),
            count(4),
            nine(2024, 1, 31),
            date(2025, 1, 1),
            vec![
                nine(2024, 1, 31),
                nine(2024, 2, 29),
                nine(2024, 3, 31),
                nine(2024, 4, 30),
            ],
        ),
        (
            "MONTHLY;BYMONTHDAY=-3",
            rule(Rule {
                by_month_day: vec![-3],
                ..every(Freq::Month, 1)
            }),
            End::Never,
            nine(1997, 9, 28),
            date(1998, 3, 1),
            vec![
                nine(1997, 9, 28),
                nine(1997, 10, 29),
                nine(1997, 11, 28),
                nine(1997, 12, 29),
                nine(1998, 1, 29),
                nine(1998, 2, 26),
            ],
        ),
        (
            "MONTHLY;COUNT=10;BYMONTHDAY=1,-1",
            rule(Rule {
                by_month_day: vec![1, -1],
                ..every(Freq::Month, 1)
            }),
            count(10),
            nine(1997, 9, 30),
            date(1999, 1, 1),
            vec![
                nine(1997, 9, 30),
                nine(1997, 10, 1),
                nine(1997, 10, 31),
                nine(1997, 11, 1),
                nine(1997, 11, 30),
                nine(1997, 12, 1),
                nine(1997, 12, 31),
                nine(1998, 1, 1),
                nine(1998, 1, 31),
                nine(1998, 2, 1),
            ],
        ),
        (
            "MONTHLY;BYMONTHDAY=15,30;COUNT=5 skips Feb 30",
            rule(Rule {
                by_month_day: vec![15, 30],
                ..every(Freq::Month, 1)
            }),
            count(5),
            nine(2007, 1, 15),
            date(2008, 1, 1),
            vec![
                nine(2007, 1, 15),
                nine(2007, 1, 30),
                nine(2007, 2, 15),
                nine(2007, 3, 15),
                nine(2007, 3, 30),
            ],
        ),
        (
            "MONTHLY;INTERVAL=2;COUNT=10;BYDAY=1SU,-1SU",
            rule(Rule {
                by_weekday: vec![nth(1, SU), nth(-1, SU)],
                ..every(Freq::Month, 2)
            }),
            count(10),
            nine(1997, 9, 7),
            date(1999, 1, 1),
            vec![
                nine(1997, 9, 7),
                nine(1997, 9, 28),
                nine(1997, 11, 2),
                nine(1997, 11, 30),
                nine(1998, 1, 4),
                nine(1998, 1, 25),
                nine(1998, 3, 1),
                nine(1998, 3, 29),
                nine(1998, 5, 3),
                nine(1998, 5, 31),
            ],
        ),
        (
            "MONTHLY;COUNT=6;BYDAY=-2MO",
            rule(Rule {
                by_weekday: vec![nth(-2, MO)],
                ..every(Freq::Month, 1)
            }),
            count(6),
            nine(1997, 9, 22),
            date(1999, 1, 1),
            vec![
                nine(1997, 9, 22),
                nine(1997, 10, 20),
                nine(1997, 11, 17),
                nine(1997, 12, 22),
                nine(1998, 1, 19),
                nine(1998, 2, 16),
            ],
        ),
        (
            "MONTHLY;COUNT=3;BYDAY=TU,WE,TH;BYSETPOS=3",
            rule(Rule {
                by_weekday: days(&[TU, WE, TH]),
                by_set_pos: vec![3],
                ..every(Freq::Month, 1)
            }),
            count(3),
            nine(1997, 9, 4),
            date(1999, 1, 1),
            vec![nine(1997, 9, 4), nine(1997, 10, 7), nine(1997, 11, 6)],
        ),
        (
            "MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-2",
            rule(Rule {
                by_weekday: weekdays,
                by_set_pos: vec![-2],
                ..every(Freq::Month, 1)
            }),
            End::Never,
            nine(1997, 9, 29),
            date(1998, 4, 1),
            vec![
                nine(1997, 9, 29),
                nine(1997, 10, 30),
                nine(1997, 11, 27),
                nine(1997, 12, 30),
                nine(1998, 1, 29),
                nine(1998, 2, 26),
                nine(1998, 3, 30),
            ],
        ),
        (
            "YEARLY;BYMONTH=3;BYDAY=TH",
            rule(Rule {
                by_month: vec![3],
                by_weekday: days(&[TH]),
                ..every(Freq::Year, 1)
            }),
            End::Never,
            nine(1997, 3, 13),
            date(2000, 1, 1),
            vec![
                nine(1997, 3, 13),
                nine(1997, 3, 20),
                nine(1997, 3, 27),
                nine(1998, 3, 5),
                nine(1998, 3, 12),
                nine(1998, 3, 19),
                nine(1998, 3, 26),
                nine(1999, 3, 4),
                nine(1999, 3, 11),
                nine(1999, 3, 18),
                nine(1999, 3, 25),
            ],
        ),
        (
            "YEARLY;INTERVAL=4;BYMONTH=11;BYDAY=TU;BYMONTHDAY=2..8 (US election day)",
            rule(Rule {
                by_month: vec![11],
                by_weekday: days(&[TU]),
                by_month_day: vec![2, 3, 4, 5, 6, 7, 8],
                ..every(Freq::Year, 4)
            }),
            End::Never,
            nine(1996, 11, 5),
            date(2005, 1, 1),
            vec![nine(1996, 11, 5), nine(2000, 11, 7), nine(2004, 11, 2)],
        ),
        (
            // RFC 5545 drops the start here with an EXDATE; without one it counts.
            "MONTHLY;BYDAY=FR;BYMONTHDAY=13 (Friday the 13th)",
            rule(Rule {
                by_weekday: days(&[FR]),
                by_month_day: vec![13],
                ..every(Freq::Month, 1)
            }),
            End::Never,
            nine(1997, 9, 2),
            date(2001, 1, 1),
            vec![
                nine(1997, 9, 2),
                nine(1998, 2, 13),
                nine(1998, 3, 13),
                nine(1998, 11, 13),
                nine(1999, 8, 13),
                nine(2000, 10, 13),
            ],
        ),
        (
            "MONTHLY;BYDAY=2TU;COUNT=3 from a Thursday",
            rule(Rule {
                by_weekday: vec![nth(2, TU)],
                ..every(Freq::Month, 1)
            }),
            count(3),
            nine(2026, 1, 1),
            date(2027, 1, 1),
            vec![nine(2026, 1, 1), nine(2026, 1, 13), nine(2026, 2, 10)],
        ),
        (
            "YEARLY;INTERVAL=3 from Feb 29",
            rule(every(Freq::Year, 3)),
            End::Never,
            nine(2024, 2, 29),
            date(2050, 1, 1),
            vec![nine(2024, 2, 29), nine(2036, 2, 29), nine(2048, 2, 29)],
        ),
    ];
    assert_eq!(table.len(), 17);
    for (name, repeat, end, first, window_end, expected) in table {
        assert_eq!(repeat.check(end), Ok(()), "{name}");
        assert_eq!(
            starts(&repeat, end, first, first.date()..window_end),
            expected,
            "{name}"
        );
        let reference = reference(&repeat, end, first, &(first.date()..window_end));
        assert_eq!(reference, expected, "{name}: the reference agrees");
    }
}

#[test]
fn a_finite_series_has_a_last_start_that_can_replace_its_count() {
    let first = at(2026, 1, 30, 17, 0);
    let last_friday = rule(Rule {
        by_weekday: vec![nth(-1, FR)],
        ..every(Freq::Month, 1)
    });
    assert_eq!(
        last_start(&last_friday, count(6), first),
        Some(at(2026, 6, 26, 17, 0))
    );
    assert_eq!(last_start(&last_friday, End::Never, first), None);
    assert_eq!(last_start(&Repeat::None, End::Never, first), Some(first));
    assert_eq!(
        last_start(&Repeat::AfterCompleted { days: 2 }, End::Never, first),
        None
    );
    for case in cases() {
        let Some(last) = last_start(&case.repeat, case.end, case.first) else {
            continue;
        };
        let all = starts(
            &case.repeat,
            case.end,
            case.first,
            case.first.date()..date(2100, 1, 1),
        );
        assert_eq!(all.last(), Some(&last), "{}", case.name);
        if let End::Count { .. } = case.end {
            let as_until = End::Until { date: last.date() };
            for window in weeks() {
                assert_eq!(
                    starts(&case.repeat, as_until, case.first, window.clone()),
                    starts(&case.repeat, case.end, case.first, window.clone()),
                    "{} in {window:?}",
                    case.name
                );
            }
        }
    }
}

#[test]
fn a_preview_lists_the_next_starts_and_gives_up_on_impossible_dates() {
    let weekly = rule(every(Freq::Week, 1));
    let first = at(2026, 1, 5, 9, 0);
    assert_eq!(
        next_starts(&weekly, End::Never, first, at(2026, 1, 12, 10, 0), 2, None),
        [at(2026, 1, 19, 9, 0), at(2026, 1, 26, 9, 0)]
    );
    assert_eq!(
        next_starts(&weekly, End::Never, first, at(2026, 1, 12, 9, 0), 1, None),
        [at(2026, 1, 12, 9, 0)]
    );
    assert_eq!(
        next_starts(&weekly, count(3), first, at(2027, 1, 1, 0, 0), 5, None),
        []
    );
    assert_eq!(next_starts(&weekly, End::Never, first, first, 0, None), []);
    let feb_30 = rule(Rule {
        by_month: vec![2],
        by_month_day: vec![30],
        ..every(Freq::Day, 1)
    });
    assert_eq!(feb_30.check(End::Never), Ok(()));
    assert_eq!(
        next_starts(&feb_30, End::Never, first, at(2026, 1, 6, 0, 0), 3, None),
        []
    );
    let watering = Repeat::AfterCompleted { days: 3 };
    assert_eq!(
        next_starts(
            &watering,
            End::Never,
            first,
            at(2026, 6, 1, 0, 0),
            5,
            Some(date(2026, 3, 27))
        ),
        [at(2026, 3, 30, 9, 0)]
    );
    assert_eq!(
        next_starts(&watering, End::Never, first, first, 5, None),
        [first]
    );
}

#[test]
fn weeks_crossing_the_ends_of_the_calendar_are_cut_not_dropped() {
    // -9999-01-01 is a Monday and 9999-12-31 a Friday: weeks from Tuesday cross the first date, and
    // weeks from Monday the last.
    let every_day = |week_start| {
        rule(Rule {
            by_weekday: days(&[MO, TU, WE, TH, FR, SA, SU]),
            week_start,
            ..every(Freq::Week, 1)
        })
    };
    let first = Date::MIN.to_datetime(Time::midnight());
    let found = starts(
        &every_day(TU),
        End::Never,
        first,
        Date::MIN..date(-9999, 1, 11),
    );
    assert_eq!(found.len(), 10);
    assert_eq!(found[1], date(-9999, 1, 2).to_datetime(Time::midnight()));
    let found = starts(
        &every_day(MO),
        End::Never,
        at(9999, 12, 25, 8, 0),
        date(9999, 12, 25)..Date::MAX,
    );
    assert_eq!(found.len(), 6);
    assert_eq!(found[5], at(9999, 12, 30, 8, 0));
}

#[test]
fn a_split_series_has_the_same_starts_as_the_whole() {
    for case in cases() {
        let (Repeat::Rule(_) | Repeat::Cycle { .. }) = case.repeat else {
            continue;
        };
        let whole = starts(&case.repeat, case.end, case.first, span());
        let Some(&middle) = whole.get(whole.len() / 2) else {
            continue;
        };
        let split = split_until(
            &case.repeat,
            case.end,
            case.first,
            OccurrenceKey::new(middle),
        );
        let mut joined = split.old.map_or_else(Vec::new, |old| {
            starts(&case.repeat, old, case.first, span())
        });
        joined.extend(starts(&split.repeat, split.new, middle, span()));
        assert_eq!(joined, whole, "{}", case.name);
    }
}

#[test]
fn moving_a_series_moves_its_keys_and_drops_the_strays() {
    let repeat = rule(Rule {
        by_weekday: days(&[MO, TH]),
        ..every(Freq::Week, 1)
    });
    let keys = vec![
        (OccurrenceKey::new(at(2026, 1, 5, 9, 0)), "monday"),
        (OccurrenceKey::new(at(2026, 1, 7, 9, 0)), "a wednesday"),
        (OccurrenceKey::new(at(2026, 1, 8, 9, 0)), "thursday"),
        (OccurrenceKey::new(at(2026, 3, 30, 9, 0)), "after the end"),
    ];
    let moved = rekey(keys, &repeat, until(2026, 3, 1), at(2026, 1, 5, 18, 30));
    assert_eq!(
        moved,
        [
            (OccurrenceKey::new(at(2026, 1, 5, 18, 30)), "monday"),
            (OccurrenceKey::new(at(2026, 1, 8, 18, 30)), "thursday"),
        ]
    );
    let done = vec![(OccurrenceKey::new(at(2026, 1, 9, 9, 0)), ())];
    assert_eq!(
        rekey(
            done,
            &Repeat::AfterCompleted { days: 2 },
            End::Never,
            at(2026, 1, 5, 7, 0)
        ),
        [(OccurrenceKey::new(at(2026, 1, 9, 7, 0)), ())]
    );
    let all_day = vec![(OccurrenceKey::all_day(date(2026, 1, 12)), 1)];
    assert_eq!(
        rekey(
            all_day,
            &repeat,
            End::Never,
            date(2026, 1, 5).at(0, 0, 0, 0)
        ),
        [(OccurrenceKey::all_day(date(2026, 1, 12)), 1)]
    );
}

#[test]
fn an_occurrence_is_missed_once_it_ended_uncompleted() {
    let end: Timestamp = "2026-03-29T08:00:00Z".parse().unwrap();
    let before: Timestamp = "2026-03-29T07:59:00Z".parse().unwrap();
    assert!(!is_missed(end, before, false));
    assert!(is_missed(end, end, false));
    assert!(!is_missed(end, end, true));
}

#[test]
#[expect(clippy::too_many_lines, reason = "one assertion per refusal")]
fn validation_refuses_what_no_one_means() {
    let refused = |repeat: Repeat, end: End| repeat.check(end).unwrap_err();
    assert_eq!(
        refused(rule(every(Freq::Day, 0)), End::Never),
        RepeatError::NoInterval
    );
    assert_eq!(
        refused(rule(every(Freq::Day, 1)), count(0)),
        RepeatError::NoCount
    );
    let cycle_length = RepeatError::CycleLength { min: 2, max: 60 };
    assert_eq!(
        refused(
            Repeat::Cycle {
                pattern: vec![true]
            },
            End::Never
        ),
        cycle_length
    );
    assert_eq!(
        refused(
            Repeat::Cycle {
                pattern: vec![true; 61]
            },
            End::Never
        ),
        cycle_length
    );
    assert_eq!(
        refused(
            Repeat::Cycle {
                pattern: vec![false; 3]
            },
            End::Never
        ),
        RepeatError::CycleAllOff
    );
    assert_eq!(
        refused(
            Repeat::Cycle {
                pattern: vec![true, false]
            },
            count(0)
        ),
        RepeatError::NoCount
    );
    assert_eq!(
        refused(Repeat::AfterCompleted { days: 0 }, End::Never),
        RepeatError::NoDays
    );
    assert_eq!(
        refused(Repeat::AfterCompleted { days: 3 }, count(4)),
        RepeatError::EndAfterCompleted
    );
    assert_eq!(
        refused(
            rule(Rule {
                by_weekday: vec![nth(1, MO)],
                ..every(Freq::Week, 1)
            }),
            End::Never
        ),
        RepeatError::OrdinalNotAllowed
    );
    for (freq, by_month, ordinal, max) in [
        (Freq::Month, vec![], 6, 5),
        (Freq::Month, vec![], 0, 5),
        (Freq::Year, vec![3], -6, 5),
        (Freq::Year, vec![], 54, 53),
    ] {
        assert_eq!(
            refused(
                rule(Rule {
                    by_weekday: vec![nth(ordinal, MO)],
                    by_month,
                    ..every(freq, 1)
                }),
                End::Never
            ),
            RepeatError::OrdinalOutOfRange { max }
        );
    }
    assert_eq!(
        refused(
            rule(Rule {
                by_month_day: vec![1],
                ..every(Freq::Week, 1)
            }),
            End::Never
        ),
        RepeatError::MonthDayWithWeekly
    );
    for day in [0, 32, -32] {
        assert_eq!(
            refused(
                rule(Rule {
                    by_month_day: vec![day],
                    ..every(Freq::Month, 1)
                }),
                End::Never
            ),
            RepeatError::MonthDayOutOfRange
        );
    }
    for month in [0, 13] {
        assert_eq!(
            refused(
                rule(Rule {
                    by_month: vec![month],
                    ..every(Freq::Year, 1)
                }),
                End::Never
            ),
            RepeatError::MonthOutOfRange
        );
    }
    for position in [0, 367, -367] {
        assert_eq!(
            refused(
                rule(Rule {
                    by_weekday: days(&[MO]),
                    by_set_pos: vec![position],
                    ..every(Freq::Month, 1)
                }),
                End::Never
            ),
            RepeatError::SetPosOutOfRange
        );
    }
}

#[test]
fn validation_accepts_the_edges() {
    let accepted = [
        (
            Repeat::Cycle {
                pattern: vec![false, true],
            },
            count(1),
        ),
        (
            Repeat::Cycle {
                pattern: vec![true; 60],
            },
            End::Never,
        ),
        (Repeat::AfterCompleted { days: 1 }, End::Never),
        (
            rule(Rule {
                by_weekday: vec![nth(-53, SU), nth(53, MO)],
                by_month_day: vec![-31, 31],
                by_set_pos: vec![-366, 366],
                ..every(Freq::Year, 1)
            }),
            until(2026, 1, 1),
        ),
        (
            rule(Rule {
                by_weekday: vec![nth(-5, FR), nth(5, MO)],
                by_month: vec![1, 12],
                ..every(Freq::Year, 1)
            }),
            End::Never,
        ),
        (Repeat::None, End::Never),
    ];
    for (repeat, end) in accepted {
        assert_eq!(repeat.check(end), Ok(()), "{repeat:?} {end:?}");
    }
}

#[test]
fn the_wire_form_is_tagged_camel_case() {
    let repeat = rule(Rule {
        by_weekday: vec![nth(-1, FR)],
        ..every(Freq::Month, 1)
    });
    let json = serde_json::to_value(&repeat).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "kind": "rule",
            "freq": "month",
            "interval": 1,
            "byWeekday": [{ "ordinal": -1, "weekday": "friday" }],
            "byMonthDay": [],
            "byMonth": [],
            "bySetPos": [],
            "weekStart": "monday",
        })
    );
    assert_eq!(serde_json::from_value::<Repeat>(json).unwrap(), repeat);
    let cycle = Repeat::Cycle {
        pattern: vec![true, true, false],
    };
    assert_eq!(
        serde_json::to_value(&cycle).unwrap(),
        serde_json::json!({ "kind": "cycle", "pattern": [true, true, false] })
    );
    assert_eq!(
        serde_json::to_value(Repeat::AfterCompleted { days: 3 }).unwrap(),
        serde_json::json!({ "kind": "afterCompleted", "days": 3 })
    );
    assert_eq!(
        serde_json::to_value(until(2026, 3, 19)).unwrap(),
        serde_json::json!({ "kind": "until", "date": "2026-03-19" })
    );
    assert_eq!(
        serde_json::to_value(OccurrenceKey::all_day(date(2026, 3, 19))).unwrap(),
        serde_json::json!("2026-03-19T00:00:00")
    );
    assert_eq!(
        OccurrenceKey::all_day(date(2026, 3, 19)).start().time(),
        Time::midnight()
    );
}

#[test]
fn day_numbers_agree_with_jiff() {
    let epoch = date(1970, 1, 1);
    for day in [
        Date::MIN,
        date(-1, 12, 31),
        date(0, 2, 29),
        date(1600, 3, 1),
        date(1900, 2, 28),
        date(1970, 1, 1),
        date(2000, 2, 29),
        date(2026, 11, 26),
        Date::MAX,
    ] {
        let number = day_number(day);
        assert_eq!(number, days_between(epoch, day), "{day}");
        assert_eq!(date_of(number), Some(day));
        assert_eq!(
            weekday_of(number),
            i64::from(day.weekday().to_monday_zero_offset())
        );
    }
    assert_eq!(date_of(day_number(Date::MAX) + 1), None);
}
