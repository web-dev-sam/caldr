//! The worked examples of RFC 5545, written out in full.

use super::*;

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
