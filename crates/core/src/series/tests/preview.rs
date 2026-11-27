//! The repeat editor's preview of the next starts.

use super::*;

#[test]
fn the_preview_shows_the_first_five_starts_or_the_refusal() {
    let first = date(2026, 11, 26).at(18, 30, 0, 0);
    assert_eq!(
        preview_starts(&every(Freq::Day, 5), End::Never, first, first, None),
        Ok((0..5)
            .map(|n| first.checked_add(Span::new().days(5 * n)).unwrap())
            .collect())
    );
    assert_eq!(
        preview_starts(
            &every(Freq::Day, 1),
            End::Count { count: 2 },
            first,
            first,
            None
        )
        .map(|found| found.len()),
        Ok(2)
    );
    assert_eq!(
        preview_starts(
            &Repeat::AfterCompleted { days: 3 },
            End::Never,
            first,
            first,
            Some(date(2026, 12, 1))
        ),
        Ok(vec![date(2026, 12, 4).at(18, 30, 0, 0)])
    );
    assert_eq!(
        preview_starts(
            &Repeat::Cycle {
                pattern: vec![false]
            },
            End::Never,
            first,
            first,
            None
        ),
        Err(EventError::InvalidRepeat {
            reason: crate::RepeatError::CycleLength { min: 2, max: 60 }
        })
    );
}

#[test]
fn the_preview_from_a_later_occurrence_keeps_the_series_count_and_cycle() {
    let first = date(2026, 11, 26).at(18, 30, 0, 0);
    let third = date(2026, 11, 28).at(18, 30, 0, 0);
    assert_eq!(
        preview_starts(
            &every(Freq::Day, 1),
            End::Count { count: 4 },
            first,
            third,
            None
        ),
        Ok(vec![third, date(2026, 11, 29).at(18, 30, 0, 0)])
    );
    assert_eq!(
        preview_starts(
            &Repeat::Cycle {
                pattern: vec![true, true, false]
            },
            End::Count { count: 4 },
            first,
            date(2026, 11, 27).at(18, 30, 0, 0),
            None
        ),
        Ok(vec![
            date(2026, 11, 27).at(18, 30, 0, 0),
            date(2026, 11, 29).at(18, 30, 0, 0),
            date(2026, 11, 30).at(18, 30, 0, 0),
        ])
    );
}
