//! Changing the whole series: a move carries its overrides, check-offs and weekdays along.

use super::*;

#[test]
fn all_at_a_new_time_moves_the_series_and_rekeys_its_overrides_and_completions() {
    let mut run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Week, 1),
        End::Never,
    );
    let done = instant(date(2026, 11, 9).at(9, 30, 0, 0));
    run.completions
        .insert(key(date(2026, 11, 9).at(9, 0, 0, 0)), done);
    run.overrides.insert(
        key(date(2026, 11, 16).at(9, 0, 0, 0)),
        Override {
            cancelled: true,
            ..Override::default()
        },
    );
    let written = edit(
        &run,
        date(2026, 11, 23).at(9, 0, 0, 0),
        Scope::All,
        EventChange {
            when: Some(timed(date(2026, 11, 23).at(10, 30, 0, 0), 20)),
            ..EventChange::default()
        },
    );
    assert_eq!(
        written.change.when,
        Some(timed(date(2026, 11, 2).at(10, 30, 0, 0), 20))
    );
    assert_eq!(
        written.removed_completions,
        [key(date(2026, 11, 9).at(9, 0, 0, 0))]
    );
    assert_eq!(
        written.completions,
        [(key(date(2026, 11, 9).at(10, 30, 0, 0)), done)]
    );
    assert_eq!(
        written.removed_overrides,
        [key(date(2026, 11, 16).at(9, 0, 0, 0))]
    );
    assert_eq!(
        written.overrides,
        [(
            key(date(2026, 11, 16).at(10, 30, 0, 0)),
            Override {
                cancelled: true,
                ..Override::default()
            }
        )]
    );
}

#[test]
fn all_dragged_to_another_day_moves_the_series_as_far() {
    let run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Day, 5),
        End::Never,
    );
    let written = edit(
        &run,
        date(2026, 11, 22).at(9, 0, 0, 0),
        Scope::All,
        EventChange {
            when: Some(timed(date(2026, 11, 23).at(9, 0, 0, 0), 20)),
            ..EventChange::default()
        },
    );
    assert_eq!(
        written.change.when,
        Some(timed(date(2026, 11, 3).at(9, 0, 0, 0), 20))
    );
}

#[test]
fn all_on_a_moved_occurrence_shows_the_edit_where_it_was_made() {
    let mut run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Week, 1),
        End::Never,
    );
    let monday = date(2026, 11, 16).at(9, 0, 0, 0);
    run.overrides.insert(
        key(monday),
        Override {
            title: Some(Title::parse("Long run").unwrap()),
            ..Override::default()
        },
    );
    let written = edit(&run, monday, Scope::All, titled("Jog"));
    assert_eq!(written.change.title, Some(Title::parse("Jog").unwrap()));
    assert_eq!(
        written.overrides,
        [(
            key(monday),
            Override {
                title: Some(Title::parse("Jog").unwrap()),
                ..Override::default()
            }
        )]
    );
}

#[test]
fn a_changed_repeat_settles_its_end_and_refuses_only_real_rule_errors() {
    let run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Week, 1),
        End::Count { count: 4 },
    );
    let written = edit_series(
        &run,
        EventChange {
            repeat: Some(Repeat::AfterCompleted { days: 2 }),
            ..EventChange::default()
        },
    )
    .unwrap();
    assert_eq!(written.change.end, Some(End::Never));
    assert_eq!(
        written.change.completable,
        Some(true),
        "a repeat after completion makes the event completable"
    );
    assert_eq!(
        edit_series(
            &run,
            EventChange {
                repeat: Some(every(Freq::Day, 0)),
                ..EventChange::default()
            }
        ),
        Err(EventError::InvalidRepeat {
            reason: crate::RepeatError::NoInterval
        })
    );
}

/// `event` with `edit` written on it, as the store would.
fn applied(mut event: Event, edit: SeriesEdit) -> Event {
    let change = edit.change;
    if let Some(when) = change.when {
        event.when = when;
    }
    if let Some(repeat) = change.repeat {
        event.repeat = repeat;
    }
    if let Some(end) = change.end {
        event.end = end;
    }
    if let Some(completable) = change.completable {
        event.completable = completable;
    }
    for key in edit.removed_overrides {
        event.overrides.remove(&key);
    }
    for (key, changed) in edit.overrides {
        event.overrides.entry(key).or_default().apply(changed);
    }
    for key in edit.removed_completions {
        event.completions.remove(&key);
    }
    event.completions.extend(edit.completions);
    event
}

fn mon_and_thu() -> Repeat {
    let pick = |weekday| ByWeekday {
        ordinal: None,
        weekday,
    };
    Repeat::Rule(Rule {
        by_weekday: vec![pick(crate::Weekday::Monday), pick(crate::Weekday::Thursday)],
        ..Rule::every(Freq::Week, 1)
    })
}

#[test]
fn moving_a_series_to_another_day_moves_its_weekdays_and_keeps_its_check_offs() {
    let mut run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        mon_and_thu(),
        End::Never,
    );
    run.completable = true;
    let done = instant(date(2026, 11, 9).at(9, 30, 0, 0));
    run.completions
        .insert(key(date(2026, 11, 9).at(9, 0, 0, 0)), done);
    run.completions
        .insert(key(date(2026, 11, 12).at(9, 0, 0, 0)), done);
    // Monday the 16th dragged to Tuesday, for all.
    let written = edit(
        &run,
        date(2026, 11, 16).at(9, 0, 0, 0),
        Scope::All,
        EventChange {
            when: Some(timed(date(2026, 11, 17).at(9, 0, 0, 0), 20)),
            ..EventChange::default()
        },
    );
    let moved = applied(run.clone(), written);
    let Repeat::Rule(rule) = &moved.repeat else {
        panic!("still a rule: {:?}", moved.repeat);
    };
    assert_eq!(
        rule.by_weekday
            .iter()
            .map(|picked| picked.weekday)
            .collect::<Vec<_>>(),
        [crate::Weekday::Tuesday, crate::Weekday::Friday]
    );
    let week = expanded(&moved, &week_of(date(2026, 11, 9)), LONG_AGO);
    assert_eq!(
        week.iter()
            .map(|occurrence| (occurrence.start, occurrence.completed))
            .collect::<Vec<_>>(),
        [
            (date(2026, 11, 10).at(9, 0, 0, 0), true),
            (date(2026, 11, 13).at(9, 0, 0, 0), true),
        ]
    );

    // This and following keeps the rhythm the same way.
    let written = edit(
        &run,
        date(2026, 11, 16).at(9, 0, 0, 0),
        Scope::Following,
        EventChange {
            when: Some(timed(date(2026, 11, 17).at(9, 0, 0, 0), 20)),
            ..EventChange::default()
        },
    );
    let (_, new) = written.split_off.unwrap();
    let rest = new.into_event(EventId::new(Uuid::from_u128(2)));
    assert_eq!(
        starts_of(&expanded(&rest, &week_of(date(2026, 11, 23)), LONG_AGO)),
        [
            date(2026, 11, 24).at(9, 0, 0, 0),
            date(2026, 11, 27).at(9, 0, 0, 0)
        ]
    );

    // Days of the month do not move with a day: the person picks new ones.
    let monthly = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        Repeat::Rule(Rule {
            by_month_day: vec![2, 16],
            ..Rule::every(Freq::Month, 1)
        }),
        End::Never,
    );
    assert_eq!(
        edit_scope(
            &monthly,
            key(date(2026, 11, 16).at(9, 0, 0, 0)),
            Scope::All,
            EventChange {
                when: Some(timed(date(2026, 11, 17).at(9, 0, 0, 0), 20)),
                ..EventChange::default()
            },
            EventId::new(Uuid::from_u128(2)),
            &TestZones::new(),
            &home(),
        ),
        Err(EventError::MoveNeedsNewDays)
    );
}

#[test]
fn changing_an_occurrence_already_moved_moves_the_series_as_far_as_it_moves() {
    let mut run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Week, 1),
        End::Never,
    );
    let monday = date(2026, 11, 16).at(9, 0, 0, 0);
    run.overrides.insert(
        key(monday),
        Override {
            when: Some(timed(date(2026, 11, 16).at(10, 0, 0, 0), 20)),
            ..Override::default()
        },
    );
    let later = EventChange {
        when: Some(timed(date(2026, 11, 16).at(11, 0, 0, 0), 20)),
        ..EventChange::default()
    };
    // An hour later: the series too, and this occurrence where it was dropped.
    let moved = applied(run.clone(), edit(&run, monday, Scope::All, later.clone()));
    assert_eq!(moved.when, timed(date(2026, 11, 2).at(10, 0, 0, 0), 20));
    assert_eq!(
        starts_of(&expanded(&moved, &week_of(date(2026, 11, 16)), LONG_AGO)),
        [date(2026, 11, 16).at(11, 0, 0, 0)]
    );
    assert_eq!(
        starts_of(&expanded(&moved, &week_of(date(2026, 11, 23)), LONG_AGO)),
        [date(2026, 11, 23).at(10, 0, 0, 0)]
    );

    let (_, new) = edit(&run, monday, Scope::Following, later)
        .split_off
        .unwrap();
    let rest = new.into_event(EventId::new(Uuid::from_u128(2)));
    assert_eq!(rest.when, timed(date(2026, 11, 16).at(10, 0, 0, 0), 20));
    assert_eq!(
        starts_of(&expanded(&rest, &week_of(date(2026, 11, 16)), LONG_AGO)),
        [date(2026, 11, 16).at(11, 0, 0, 0)]
    );
    assert_eq!(
        starts_of(&expanded(&rest, &week_of(date(2026, 11, 23)), LONG_AGO)),
        [date(2026, 11, 23).at(10, 0, 0, 0)]
    );
}

#[test]
fn all_on_a_repeat_after_completion_keeps_check_off_dates_and_moves_the_pending_one_alone() {
    let mut plants = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        Repeat::AfterCompleted { days: 3 },
        End::Never,
    );
    plants.completable = true;
    plants.completions.insert(
        key(date(2026, 11, 2).at(9, 0, 0, 0)),
        instant(date(2026, 11, 2).at(9, 30, 0, 0)),
    );
    // The pending one, Thursday the 5th, dragged to Friday evening, for all.
    let written = edit(
        &plants,
        date(2026, 11, 5).at(9, 0, 0, 0),
        Scope::All,
        EventChange {
            when: Some(timed(date(2026, 11, 6).at(18, 0, 0, 0), 20)),
            ..EventChange::default()
        },
    );
    let moved = applied(plants, written);
    assert_eq!(moved.when, timed(date(2026, 11, 2).at(18, 0, 0, 0), 20));
    let week = expanded(&moved, &week_of(date(2026, 11, 2)), LONG_AGO);
    assert_eq!(
        week.iter()
            .map(|occurrence| (occurrence.start, occurrence.completed))
            .collect::<Vec<_>>(),
        [
            (date(2026, 11, 2).at(18, 0, 0, 0), true),
            (date(2026, 11, 6).at(18, 0, 0, 0), false),
        ]
    );
}

#[test]
fn a_new_repeat_drops_the_check_offs_of_occurrences_it_no_longer_has() {
    let mut stretch = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Day, 1),
        End::Never,
    );
    let done = instant(date(2026, 11, 4).at(9, 30, 0, 0));
    stretch
        .completions
        .insert(key(date(2026, 11, 3).at(9, 0, 0, 0)), done);
    stretch
        .completions
        .insert(key(date(2026, 11, 4).at(9, 0, 0, 0)), done);
    let written = edit_series(
        &stretch,
        EventChange {
            repeat: Some(every(Freq::Day, 2)),
            ..EventChange::default()
        },
    )
    .unwrap();
    assert_eq!(
        written.removed_completions,
        [key(date(2026, 11, 3).at(9, 0, 0, 0))]
    );
}
