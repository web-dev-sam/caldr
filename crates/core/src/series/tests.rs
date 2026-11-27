use jiff::civil::{DateTime, date};
use uuid::Uuid;

use super::*;
use crate::event::tests::TestZones;
use crate::{DayRange, Days, Freq, GridView, Minutes, Rule, TimeZoneName};

const HOME: &str = "Europe/Amsterdam";

fn home() -> TimeZone {
    TestZones::new().zone(HOME)
}

fn timed_in(zone: &str, start: DateTime, minutes: u32) -> When {
    When::Timed {
        start,
        zone: TimeZoneName::new(zone),
        duration: Minutes::new(minutes).unwrap(),
    }
}

fn timed(start: DateTime, minutes: u32) -> When {
    timed_in(HOME, start, minutes)
}

fn all_day(start: Date, days: u32) -> When {
    When::AllDay {
        start,
        days: Days::new(days).unwrap(),
    }
}

fn event(when: When, repeat: Repeat, end: End) -> Event {
    NewEvent {
        type_id: TypeId::new(Uuid::from_u128(1)),
        title: Title::parse("Run").unwrap(),
        when,
        repeat,
        end,
        completable: false,
        location: None,
        description: String::new(),
        reminder: crate::ReminderSetting::TypeDefault,
        overrides: BTreeMap::new(),
        completions: BTreeMap::new(),
    }
    .into_event(EventId::new(Uuid::from_u128(1)))
}

fn every(freq: Freq, interval: u32) -> Repeat {
    Repeat::Rule(Rule::every(freq, interval))
}

fn week_of(day: Date) -> Window {
    GridView::Week
        .range(day, jiff::civil::Weekday::Monday)
        .window(&home())
}

fn days(first: Date, days: u32) -> Window {
    DayRange { first, days }.window(&home())
}

fn instant(at: DateTime) -> Timestamp {
    home().to_zoned(at).unwrap().timestamp()
}

fn expanded(event: &Event, window: &Window, now: DateTime) -> Vec<Occurrence> {
    let mut found = expand(event, window, instant(now), &TestZones::new(), &home());
    found.sort_by_key(|occurrence| occurrence.start);
    found
}

/// Each occurrence's start on the home clock.
fn starts_of(found: &[Occurrence]) -> Vec<DateTime> {
    found.iter().map(|occurrence| occurrence.start).collect()
}

fn key(at: DateTime) -> OccurrenceKey {
    OccurrenceKey::new(at)
}

const LONG_AGO: DateTime = date(2000, 1, 1).at(0, 0, 0, 0);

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

fn edit(event: &Event, at: DateTime, scope: Scope, change: EventChange) -> SeriesEdit {
    edit_scope(
        event,
        key(at),
        scope,
        change,
        EventId::new(Uuid::from_u128(2)),
        &TestZones::new(),
        &home(),
    )
    .unwrap()
}

fn titled(title: &str) -> EventChange {
    EventChange {
        title: Some(Title::parse(title).unwrap()),
        ..EventChange::default()
    }
}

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
