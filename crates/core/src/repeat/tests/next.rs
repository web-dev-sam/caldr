//! A series' last start, its next starts for a preview, the pending one, and missed occurrences.

use super::*;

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
fn an_occurrence_is_missed_once_it_ended_uncompleted() {
    let end: Timestamp = "2026-03-29T08:00:00Z".parse().unwrap();
    let before: Timestamp = "2026-03-29T07:59:00Z".parse().unwrap();
    assert!(!is_missed(end, before, false));
    assert!(is_missed(end, end, false));
    assert!(!is_missed(end, end, true));
}
