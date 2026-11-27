//! What a repeat check refuses and accepts, and the wire form of the values.

use super::*;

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
