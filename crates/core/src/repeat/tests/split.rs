//! Splitting a series for "this and following", and rekeying its entries.

use super::*;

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
