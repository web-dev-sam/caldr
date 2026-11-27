//! Which starts a series has in a window: counts, ends, the first occurrence and wall-clock time.

use super::*;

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
