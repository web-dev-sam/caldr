//! Changing or deleting one occurrence, or it and the ones after it.

use super::*;

#[test]
fn changing_this_one_writes_an_override_and_refuses_a_new_repeat() {
    let run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Week, 1),
        End::Never,
    );
    let monday = date(2026, 11, 16).at(9, 0, 0, 0);
    let written = edit(&run, monday, Scope::This, titled("Long run"));
    assert_eq!(
        written,
        SeriesEdit {
            overrides: vec![(
                key(monday),
                Override {
                    title: Some(Title::parse("Long run").unwrap()),
                    ..Override::default()
                }
            )],
            ..SeriesEdit::default()
        }
    );
    let refused = |change: EventChange, at: DateTime| {
        edit_scope(
            &run,
            key(at),
            Scope::This,
            change,
            EventId::new(Uuid::from_u128(2)),
            &TestZones::new(),
            &home(),
        )
    };
    assert_eq!(
        refused(
            EventChange {
                repeat: Some(every(Freq::Week, 2)),
                ..EventChange::default()
            },
            monday
        ),
        Err(EventError::RepeatForOne)
    );
    assert_eq!(
        refused(titled("Long run"), date(2026, 11, 17).at(9, 0, 0, 0)),
        Err(EventError::NoSuchOccurrence)
    );
}

#[test]
fn a_reminder_set_on_one_occurrence_is_the_whole_series_reminder() {
    let run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Week, 1),
        End::Never,
    );
    let monday = date(2026, 11, 16).at(9, 0, 0, 0);
    let none = crate::ReminderSetting::None;
    let written = edit(
        &run,
        monday,
        Scope::This,
        EventChange {
            reminder: Some(none),
            ..titled("Long run")
        },
    );
    assert_eq!(written.change.reminder, Some(none));
    assert_eq!(
        written.overrides,
        vec![(
            key(monday),
            Override {
                title: Some(Title::parse("Long run").unwrap()),
                ..Override::default()
            }
        )]
    );
    let split = edit(
        &run,
        monday,
        Scope::Following,
        EventChange {
            reminder: Some(none),
            ..EventChange::default()
        },
    );
    assert_eq!(split.split_off.map(|(_, new)| new.reminder), Some(none));
    assert_eq!(
        split.change.reminder, None,
        "the earlier part keeps its own"
    );
}

#[test]
fn changing_an_event_that_happens_once_changes_it_whatever_the_scope() {
    let once = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        Repeat::None,
        End::Never,
    );
    let written = edit(
        &once,
        date(2026, 11, 2).at(9, 0, 0, 0),
        Scope::This,
        titled("Dentist"),
    );
    assert_eq!(
        written,
        SeriesEdit {
            change: titled("Dentist"),
            ..SeriesEdit::default()
        }
    );
}

#[test]
fn this_and_following_ends_the_series_and_starts_one_with_the_rest() {
    let mut run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Week, 1),
        End::Count { count: 10 },
    );
    run.completable = true;
    let done = instant(date(2026, 11, 9).at(9, 30, 0, 0));
    run.completions
        .insert(key(date(2026, 11, 9).at(9, 0, 0, 0)), done);
    let later = instant(date(2026, 11, 23).at(9, 30, 0, 0));
    run.completions
        .insert(key(date(2026, 11, 23).at(9, 0, 0, 0)), later);
    run.overrides.insert(
        key(date(2026, 11, 30).at(9, 0, 0, 0)),
        Override {
            title: Some(Title::parse("Long run").unwrap()),
            ..Override::default()
        },
    );
    // From the 16th on, at 07:30 instead of 09:00.
    let written = edit(
        &run,
        date(2026, 11, 16).at(9, 0, 0, 0),
        Scope::Following,
        EventChange {
            when: Some(timed(date(2026, 11, 16).at(7, 30, 0, 0), 20)),
            ..titled("Early run")
        },
    );
    assert_eq!(written.change.end, Some(End::Count { count: 2 }));
    assert_eq!(
        written.removed_completions,
        [key(date(2026, 11, 23).at(9, 0, 0, 0))]
    );
    assert_eq!(
        written.removed_overrides,
        [key(date(2026, 11, 30).at(9, 0, 0, 0))]
    );
    let (id, new) = written.split_off.unwrap();
    assert_eq!(id, EventId::new(Uuid::from_u128(2)));
    assert_eq!(new.title.as_str(), "Early run");
    assert_eq!(new.when, timed(date(2026, 11, 16).at(7, 30, 0, 0), 20));
    assert_eq!(new.end, End::Count { count: 8 });
    assert!(new.completable);
    assert_eq!(
        new.completions,
        BTreeMap::from([(key(date(2026, 11, 23).at(7, 30, 0, 0)), later)])
    );
    assert_eq!(
        new.overrides.keys().copied().collect::<Vec<_>>(),
        [key(date(2026, 11, 30).at(7, 30, 0, 0))]
    );

    // From the first occurrence, there is nothing before it to keep: it is the whole series.
    let whole = edit(
        &run,
        date(2026, 11, 2).at(9, 0, 0, 0),
        Scope::Following,
        titled("Early run"),
    );
    assert_eq!(whole.split_off, None);
    assert_eq!(whole.change.title, Some(Title::parse("Early run").unwrap()));
}

#[test]
fn a_cycle_split_keeps_its_phase() {
    // Two days on, one off, from Monday 2 November: on 2, 3, 5, 6, 8, 9 ...
    let training = event(
        all_day(date(2026, 11, 2), 1),
        Repeat::Cycle {
            pattern: vec![true, true, false],
        },
        End::Never,
    );
    let written = edit(
        &training,
        date(2026, 11, 6).at(0, 0, 0, 0),
        Scope::Following,
        titled("Intervals"),
    );
    let (_, new) = written.split_off.unwrap();
    let split_off = new.into_event(EventId::new(Uuid::from_u128(2)));
    assert_eq!(
        starts_of(&expanded(&split_off, &days(date(2026, 11, 6), 4), LONG_AGO)),
        [
            date(2026, 11, 6).at(0, 0, 0, 0),
            date(2026, 11, 8).at(0, 0, 0, 0),
            date(2026, 11, 9).at(0, 0, 0, 0),
        ]
    );
}

#[test]
fn deleting_skips_one_ends_the_series_or_deletes_it() {
    let zones = TestZones::new();
    let run = event(
        timed(date(2026, 11, 2).at(9, 0, 0, 0), 20),
        every(Freq::Week, 1),
        End::Never,
    );
    let at = instant(date(2026, 11, 20).at(12, 0, 0, 0));
    let delete = |on: DateTime, scope| delete_scope(&run, key(on), scope, at, &zones, &home());
    let monday = date(2026, 11, 16).at(9, 0, 0, 0);
    assert_eq!(
        delete(monday, Scope::This).unwrap().overrides,
        [(
            key(monday),
            Override {
                cancelled: true,
                ..Override::default()
            }
        )]
    );
    let following = delete(monday, Scope::Following).unwrap();
    assert_eq!(
        following.change.end,
        Some(End::Until {
            date: date(2026, 11, 15)
        })
    );
    assert_eq!(following.deleted_at, None);
    assert_eq!(delete(monday, Scope::All).unwrap().deleted_at, Some(at));
    assert_eq!(
        delete(date(2026, 11, 2).at(9, 0, 0, 0), Scope::Following)
            .unwrap()
            .deleted_at,
        Some(at)
    );
    assert_eq!(
        delete(date(2026, 11, 17).at(9, 0, 0, 0), Scope::This),
        Err(EventError::NoSuchOccurrence)
    );
}
