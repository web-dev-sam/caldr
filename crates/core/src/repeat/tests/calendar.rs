//! The calendar's edges: leap days, short months, the first and last dates, and day numbers.

use super::*;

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
