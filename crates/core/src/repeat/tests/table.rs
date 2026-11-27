//! The case table, one row per repeat kind, checked against the reference.

use super::*;

pub(super) struct Case {
    pub(super) name: &'static str,
    pub(super) repeat: Repeat,
    pub(super) end: End,
    pub(super) first: DateTime,
}

fn case(name: &'static str, repeat: Repeat, end: End, first: DateTime) -> Case {
    Case {
        name,
        repeat,
        end,
        first,
    }
}

#[expect(clippy::too_many_lines, reason = "one table row per repeat kind")]
pub(super) fn cases() -> Vec<Case> {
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
pub(super) fn weeks() -> Vec<Range<Date>> {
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
