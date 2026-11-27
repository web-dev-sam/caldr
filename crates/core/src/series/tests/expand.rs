//! Where a series' occurrences show: in place, moved, skipped, checked off or missed, across DST.

use super::*;

#[test]
fn a_series_shows_the_occurrences_in_the_window_named_by_their_start() {
    let run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Day, 5),
        End::Never,
    );
    let found = expanded(&run, &week_of(date(2026, 11, 16)), LONG_AGO);
    assert_eq!(
        starts_of(&found),
        [
            date(2026, 11, 17).at(9, 0, 0, 0),
            date(2026, 11, 22).at(9, 0, 0, 0)
        ]
    );
    assert_eq!(found[0].key, key(date(2026, 11, 17).at(9, 0, 0, 0)));
    assert_eq!(found[0].when, timed(date(2026, 11, 17).at(9, 0, 0, 0), 20));
    assert!(found[0].series);
    assert_eq!(found[0].repeat, every(Freq::Day, 5));
    let once = event(
        timed(date(2026, 11, 17).at(9, 0, 0, 0), 20),
        Repeat::None,
        End::Never,
    );
    let found = expanded(&once, &week_of(date(2026, 11, 16)), LONG_AGO);
    assert_eq!(found.len(), 1);
    assert!(!found[0].series);
    assert_eq!(found[0].key, key(date(2026, 11, 17).at(9, 0, 0, 0)));
}

#[test]
fn a_counted_series_stops_after_its_count_however_far_the_window_is() {
    let three = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Day, 1),
        End::Count { count: 3 },
    );
    let found = expanded(&three, &week_of(date(2026, 11, 2)), LONG_AGO);
    assert_eq!(found.len(), 3);
    assert_eq!(
        starts_of(&expanded(&three, &week_of(date(2027, 3, 1)), LONG_AGO)),
        []
    );
}

#[test]
fn an_occurrence_starting_before_the_window_shows_where_it_lasts_into_it() {
    // Saturday to Monday, every week: the one from Saturday 21 November covers Monday 23.
    let weekend = event(
        all_day(date(2026, 11, 14), 3),
        every(Freq::Week, 1),
        End::Never,
    );
    let found = expanded(&weekend, &days(date(2026, 11, 23), 1), LONG_AGO);
    assert_eq!(starts_of(&found), [date(2026, 11, 21).at(0, 0, 0, 0)]);
}

#[test]
fn overrides_skip_move_and_change_single_occurrences() {
    let mut run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Week, 1),
        End::Never,
    );
    run.overrides.insert(
        key(date(2026, 11, 16).at(9, 0, 0, 0)),
        Override {
            cancelled: true,
            ..Override::default()
        },
    );
    run.overrides.insert(
        key(date(2026, 11, 23).at(9, 0, 0, 0)),
        Override {
            when: Some(timed(date(2026, 11, 24).at(10, 0, 0, 0), 45)),
            ..Override::default()
        },
    );
    run.overrides.insert(
        key(date(2026, 11, 30).at(9, 0, 0, 0)),
        Override {
            title: Some(Title::parse("Long run").unwrap()),
            location: Some(Place::parse("Park", None)),
            ..Override::default()
        },
    );
    assert_eq!(
        starts_of(&expanded(&run, &week_of(date(2026, 11, 16)), LONG_AGO)),
        []
    );

    let moved = expanded(&run, &week_of(date(2026, 11, 23)), LONG_AGO);
    assert_eq!(starts_of(&moved), [date(2026, 11, 24).at(10, 0, 0, 0)]);
    assert_eq!(moved[0].key, key(date(2026, 11, 23).at(9, 0, 0, 0)));
    assert_eq!(moved[0].end, date(2026, 11, 24).at(10, 45, 0, 0));

    let changed = expanded(&run, &week_of(date(2026, 11, 30)), LONG_AGO);
    assert_eq!(starts_of(&changed), [date(2026, 11, 30).at(9, 0, 0, 0)]);
    assert_eq!(changed[0].title.as_str(), "Long run");
    assert_eq!(changed[0].location, Place::parse("Park", None));
    assert_eq!(
        expanded(&run, &week_of(date(2026, 12, 7)), LONG_AGO)[0]
            .title
            .as_str(),
        "Run"
    );
}

#[test]
fn an_occurrence_moved_in_from_another_week_shows_where_it_moved_to() {
    let mut run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Week, 1),
        End::Until {
            date: date(2026, 11, 16),
        },
    );
    // Past the series' end, too: a moved occurrence still belongs to it.
    run.overrides.insert(
        key(date(2026, 11, 9).at(9, 0, 0, 0)),
        Override {
            when: Some(timed(date(2026, 11, 27).at(18, 0, 0, 0), 20)),
            ..Override::default()
        },
    );
    assert_eq!(
        starts_of(&expanded(&run, &week_of(date(2026, 11, 9)), LONG_AGO)),
        Vec::<DateTime>::new()
    );
    let found = expanded(&run, &week_of(date(2026, 11, 23)), LONG_AGO);
    assert_eq!(starts_of(&found), [date(2026, 11, 27).at(18, 0, 0, 0)]);
    assert_eq!(found[0].key, key(date(2026, 11, 9).at(9, 0, 0, 0)));

    // An override whose key is no occurrence (left over from an earlier repeat) shows nothing.
    run.overrides.insert(
        key(date(2026, 11, 10).at(9, 0, 0, 0)),
        Override {
            when: Some(timed(date(2026, 11, 26).at(18, 0, 0, 0), 20)),
            ..Override::default()
        },
    );
    assert_eq!(
        expanded(&run, &week_of(date(2026, 11, 23)), LONG_AGO).len(),
        1
    );
}

#[test]
fn a_completable_occurrence_is_missed_once_it_ended_unchecked() {
    let mut stretch = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Day, 1),
        End::Never,
    );
    stretch.completable = true;
    stretch.completions.insert(
        key(date(2026, 11, 3).at(9, 0, 0, 0)),
        instant(date(2026, 11, 3).at(9, 30, 0, 0)),
    );
    let now = date(2026, 11, 4).at(9, 20, 0, 0);
    let found = expanded(&stretch, &days(date(2026, 11, 2), 4), now);
    let flags: Vec<_> = found
        .iter()
        .map(|occurrence| (occurrence.completed, occurrence.missed))
        .collect();
    assert_eq!(
        flags,
        [(false, true), (true, false), (false, true), (false, false)]
    );
    stretch.completable = false;
    assert!(
        expanded(&stretch, &days(date(2026, 11, 2), 4), now)
            .iter()
            .all(|occurrence| !occurrence.missed)
    );
}

#[test]
fn an_all_day_occurrence_is_missed_after_its_last_day_on_the_home_clock() {
    let mut chore = event(all_day(date(2026, 11, 2), 1), Repeat::None, End::Never);
    chore.completable = true;
    let window = week_of(date(2026, 11, 2));
    assert!(!expanded(&chore, &window, date(2026, 11, 2).at(23, 59, 0, 0))[0].missed);
    assert!(expanded(&chore, &window, date(2026, 11, 3).at(0, 0, 0, 0))[0].missed);
}

#[test]
fn a_repeat_after_completion_waits_until_the_pending_one_is_checked() {
    let zones = TestZones::new();
    let mut plants = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        Repeat::AfterCompleted { days: 3 },
        End::Never,
    );
    plants.completable = true;
    let now = date(2026, 11, 10).at(8, 0, 0, 0);
    let first_week = expanded(&plants, &week_of(date(2026, 11, 2)), now);
    assert_eq!(starts_of(&first_week), [date(2026, 11, 2).at(9, 0, 0, 0)]);
    assert!(
        first_week[0].missed,
        "overdue, it stays on its day, flagged"
    );
    assert_eq!(
        starts_of(&expanded(&plants, &week_of(date(2026, 11, 9)), now)),
        []
    );

    // Checked off a week late: the next one is three days after that.
    plants.completions.insert(
        key(date(2026, 11, 2).at(9, 0, 0, 0)),
        instant(date(2026, 11, 10).at(8, 0, 0, 0)),
    );
    let first_week = expanded(&plants, &week_of(date(2026, 11, 2)), now);
    assert_eq!(
        first_week
            .iter()
            .map(|occurrence| (occurrence.start, occurrence.completed, occurrence.missed))
            .collect::<Vec<_>>(),
        [(date(2026, 11, 2).at(9, 0, 0, 0), true, false)]
    );
    let next_week = expanded(&plants, &week_of(date(2026, 11, 9)), now);
    assert_eq!(starts_of(&next_week), [date(2026, 11, 13).at(9, 0, 0, 0)]);
    assert!(!next_week[0].completed && !next_week[0].missed);
    assert_eq!(
        starts_of(&expanded(&plants, &week_of(date(2026, 11, 16)), now)),
        []
    );

    // Skipping the pending one counts as done on its day.
    let pending = key(date(2026, 11, 13).at(9, 0, 0, 0));
    let skip = delete_scope(
        &plants,
        pending,
        Scope::This,
        Timestamp::UNIX_EPOCH,
        &zones,
        &home(),
    )
    .unwrap();
    for (key, changed) in skip.overrides {
        plants.overrides.insert(key, changed);
    }
    assert_eq!(
        starts_of(&expanded(&plants, &week_of(date(2026, 11, 16)), now)),
        [date(2026, 11, 16).at(9, 0, 0, 0)]
    );
    let schedule = plants.schedule(&zones).unwrap();
    assert!(schedule.has_occurrence(key(date(2026, 11, 16).at(9, 0, 0, 0)), &zones, &home()));
    assert!(!schedule.has_occurrence(pending, &zones, &home()));
}

#[test]
fn a_series_keeps_its_wall_clock_time_across_daylight_saving_changes() {
    // Sundays at 09:00 in Amsterdam, across the night summer time ends (25 October).
    let run = event(
        timed(date(2026, 10, 18).at(9, 0, 0, 0), 60),
        every(Freq::Week, 1),
        End::Never,
    );
    let window = days(date(2026, 10, 18), 8);
    let found = expanded(&run, &window, LONG_AGO);
    assert_eq!(
        starts_of(&found),
        [
            date(2026, 10, 18).at(9, 0, 0, 0),
            date(2026, 10, 25).at(9, 0, 0, 0)
        ]
    );
    // A series in New York shown in Amsterdam: the week the two zones' summer times differ, it
    // shows an hour earlier on the home clock.
    let call = event(
        timed_in("America/New_York", date(2026, 10, 19).at(9, 0, 0, 0), 30),
        every(Freq::Week, 1),
        End::Never,
    );
    let found = expanded(&call, &days(date(2026, 10, 19), 15), LONG_AGO);
    assert_eq!(
        starts_of(&found),
        [
            date(2026, 10, 19).at(15, 0, 0, 0),
            date(2026, 10, 26).at(14, 0, 0, 0),
            date(2026, 11, 2).at(15, 0, 0, 0),
        ]
    );
}

#[test]
fn checking_off_needs_a_completable_event_and_one_of_its_occurrences() {
    let zones = TestZones::new();
    let mut run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Week, 1),
        End::Never,
    );
    let monday = key(date(2026, 11, 9).at(9, 0, 0, 0));
    let check = |run: &Event, key| {
        run.schedule(&zones)
            .unwrap()
            .check_completion(key, &zones, &home())
    };
    assert_eq!(check(&run, monday), Err(EventError::NotCompletable));
    run.completable = true;
    assert_eq!(check(&run, monday), Ok(()));
    assert_eq!(
        check(&run, key(date(2026, 11, 10).at(9, 0, 0, 0))),
        Err(EventError::NoSuchOccurrence)
    );
    assert_eq!(
        check(&run, key(date(2026, 11, 9).at(10, 0, 0, 0))),
        Err(EventError::NoSuchOccurrence)
    );
}
