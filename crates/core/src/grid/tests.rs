use jiff::civil::date;
use uuid::Uuid;

use super::*;
use crate::event::tests::TestZones;
use crate::event::{EventInput, WhenInput};
use crate::series::expand;

const HOME: &str = "Europe/Amsterdam";

fn event(number: u128, title: &str, when: WhenInput, zones: &TestZones) -> Event {
    EventInput {
        type_id: Some(TypeId::new(Uuid::from_u128(1))),
        title: title.to_owned(),
        when,
        repeat: None,
        end: None,
        completable: None,
        location: String::new(),
        location_lat_lon: None,
        description: String::new(),
        reminder: None,
    }
    .check(zones)
    .unwrap()
    .into_event(EventId::new(Uuid::from_u128(number)))
}

fn timed(start: DateTime, zone: &str, duration: u32) -> WhenInput {
    WhenInput::Timed {
        date: start.date().to_string(),
        time: start.strftime("%H:%M").to_string(),
        zone: zone.to_owned(),
        duration,
    }
}

/// The occurrences the store would hand over for `range`, laid out.
fn grid(view: GridView, on: Date, events: Vec<Event>, zones: &TestZones) -> TimeGrid {
    grid_with_draft(view, on, events, None, zones)
}

/// As [`grid`], with the panel's draft `draft` laid out among the events.
fn grid_with_draft(
    view: GridView,
    on: Date,
    events: Vec<Event>,
    draft: Option<WhenInput>,
    zones: &TestZones,
) -> TimeGrid {
    grid_hiding(view, on, events, &[], draft, zones)
}

/// As [`grid_with_draft`], leaving out the calendars in `hidden`.
fn grid_hiding(
    view: GridView,
    on: Date,
    events: Vec<Event>,
    hidden: &[TypeId],
    draft: Option<WhenInput>,
    zones: &TestZones,
) -> TimeGrid {
    let home = zones.zone(HOME);
    let window = view.range(on, Weekday::Monday).window(&home);
    let occurrences = events
        .into_iter()
        .flat_map(|event| expand(&event, &window, Timestamp::UNIX_EPOCH, zones, &home))
        .collect();
    let draft = draft.and_then(|when| Draft::new(&when.check(zones).unwrap(), zones, &home));
    TimeGrid::lay_out(
        view,
        on,
        view.range(on, Weekday::Monday),
        occurrences,
        hidden,
        draft,
        ActiveHours::default(),
    )
}

fn spans(grid: &TimeGrid) -> Vec<(&str, u32, u32, u32)> {
    grid.timed
        .iter()
        .map(|block| {
            (
                block.occurrence.title.as_str(),
                block.day,
                block.start_minute,
                block.end_minute,
            )
        })
        .collect()
}

#[test]
fn a_week_starts_on_the_day_passed_in() {
    let thursday = date(2026, 11, 26);
    assert_eq!(
        GridView::Week.range(thursday, Weekday::Monday),
        DayRange {
            first: date(2026, 11, 23),
            days: 7
        }
    );
    assert_eq!(
        GridView::Week.range(thursday, Weekday::Sunday).first,
        date(2026, 11, 22)
    );
    assert_eq!(
        GridView::Week
            .range(date(2026, 11, 23), Weekday::Monday)
            .first,
        date(2026, 11, 23)
    );
    assert_eq!(
        GridView::Week
            .range(date(2026, 11, 29), Weekday::Monday)
            .first,
        date(2026, 11, 23)
    );
    assert_eq!(
        GridView::Day.range(thursday, Weekday::Monday),
        DayRange {
            first: thursday,
            days: 1
        }
    );
}

#[test]
fn the_arrows_move_a_day_or_a_week_and_keep_the_weekday() {
    let thursday = date(2026, 11, 26);
    assert_eq!(GridView::Week.step(thursday, true), date(2026, 12, 3));
    assert_eq!(GridView::Week.step(thursday, false), date(2026, 11, 19));
    assert_eq!(
        GridView::Day.step(date(2026, 12, 31), true),
        date(2027, 1, 1)
    );
    let grid = grid(GridView::Week, thursday, Vec::new(), &TestZones::new());
    assert_eq!(
        (grid.previous, grid.next, grid.days.len()),
        (date(2026, 11, 19), date(2026, 12, 3), 7)
    );
    assert_eq!(grid.days[0], date(2026, 11, 23));
}

#[test]
fn a_timed_event_across_midnight_is_one_block_per_day() {
    let zones = TestZones::new();
    let late = event(
        1,
        "Night train",
        timed(date(2026, 11, 24).at(22, 0, 0, 0), HOME, 600),
        &zones,
    );
    let grid = grid(GridView::Week, date(2026, 11, 26), vec![late], &zones);
    assert_eq!(
        spans(&grid),
        [
            ("Night train", 1, 22 * 60, 1440),
            ("Night train", 2, 0, 8 * 60)
        ]
    );
    assert_eq!(grid.all_day, []);
}

#[test]
fn an_event_crossing_into_the_shown_day_shows_only_its_part() {
    let zones = TestZones::new();
    let late = event(
        1,
        "Night train",
        timed(date(2026, 11, 24).at(22, 0, 0, 0), HOME, 600),
        &zones,
    );
    let grid = grid(GridView::Day, date(2026, 11, 25), vec![late], &zones);
    assert_eq!(spans(&grid), [("Night train", 0, 0, 8 * 60)]);
}

#[test]
fn an_event_ending_at_midnight_does_not_reach_the_next_day() {
    let zones = TestZones::new();
    let evening = event(
        1,
        "Party",
        timed(date(2026, 11, 24).at(21, 0, 0, 0), HOME, 180),
        &zones,
    );
    let grid = grid(GridView::Week, date(2026, 11, 26), vec![evening], &zones);
    assert_eq!(spans(&grid), [("Party", 1, 21 * 60, 1440)]);
}

#[test]
fn on_the_spring_forward_day_an_hour_spans_the_missing_hour_on_the_clock() {
    let zones = TestZones::new();
    let early = event(
        1,
        "Early",
        timed(date(2026, 3, 29).at(1, 30, 0, 0), HOME, 60),
        &zones,
    );
    // 02:30 does not exist that night: it starts at 03:30.
    let gap = event(
        2,
        "Gap",
        timed(date(2026, 3, 29).at(2, 30, 0, 0), HOME, 30),
        &zones,
    );
    let grid = grid(GridView::Day, date(2026, 3, 29), vec![early, gap], &zones);
    assert_eq!(
        spans(&grid),
        [
            ("Early", 0, 90, 3 * 60 + 30),
            ("Gap", 0, 3 * 60 + 30, 4 * 60)
        ]
    );
}

#[test]
fn on_the_fall_back_day_an_event_in_the_repeated_hour_starts_at_its_first_time() {
    let zones = TestZones::new();
    let twice = event(
        1,
        "Twice",
        timed(date(2026, 10, 25).at(2, 30, 0, 0), HOME, 90),
        &zones,
    );
    // Ends 90 minutes later, at 03:00 on the clock after it went back.
    let grid = grid(GridView::Day, date(2026, 10, 25), vec![twice], &zones);
    assert_eq!(spans(&grid), [("Twice", 0, 150, 180)]);
    let occurrence = &grid.timed[0].occurrence;
    assert_eq!(
        (occurrence.start, occurrence.end),
        (
            date(2026, 10, 25).at(2, 30, 0, 0),
            date(2026, 10, 25).at(3, 0, 0, 0)
        )
    );
}

#[test]
fn an_event_set_in_another_zone_shows_on_the_home_clock() {
    let zones = TestZones::new();
    // 09:00 in New York (UTC-5) is 15:00 in Amsterdam (UTC+1).
    let call = event(
        1,
        "Call",
        timed(date(2026, 11, 26).at(9, 0, 0, 0), "America/New_York", 30),
        &zones,
    );
    let grid = grid(GridView::Day, date(2026, 11, 26), vec![call], &zones);
    assert_eq!(spans(&grid), [("Call", 0, 15 * 60, 15 * 60 + 30)]);
    let occurrence = &grid.timed[0].occurrence;
    assert_eq!(occurrence.start, date(2026, 11, 26).at(15, 0, 0, 0));
    assert!(matches!(
        &occurrence.when,
        When::Timed { start, zone, .. }
            if *start == date(2026, 11, 26).at(9, 0, 0, 0) && zone.as_str() == "America/New_York"
    ));
}

#[test]
fn an_event_in_another_zone_can_move_to_another_home_day() {
    let zones = TestZones::new();
    // 20:00 in New York is 02:00 the next day in Amsterdam.
    let late = event(
        1,
        "Late call",
        timed(date(2026, 11, 25).at(20, 0, 0, 0), "America/New_York", 60),
        &zones,
    );
    let grid = grid(GridView::Week, date(2026, 11, 26), vec![late], &zones);
    assert_eq!(spans(&grid), [("Late call", 3, 120, 180)]);
}

#[test]
fn overlapping_events_sit_side_by_side() {
    let zones = TestZones::new();
    let at = |hour, minute| date(2026, 11, 26).at(hour, minute, 0, 0);
    let events = vec![
        event(1, "A", timed(at(9, 0), HOME, 60), &zones),
        event(2, "B", timed(at(9, 30), HOME, 60), &zones),
        event(3, "C", timed(at(10, 0), HOME, 60), &zones),
        event(4, "D", timed(at(12, 0), HOME, 30), &zones),
        // Five minutes long, drawn as if twenty: E and F overlap on screen.
        event(5, "E", timed(at(14, 0), HOME, 5), &zones),
        event(6, "F", timed(at(14, 10), HOME, 30), &zones),
    ];
    let grid = grid(GridView::Day, date(2026, 11, 26), events, &zones);
    let columns: Vec<_> = grid
        .timed
        .iter()
        .map(|block| (block.occurrence.title.as_str(), block.column, block.columns))
        .collect();
    assert_eq!(
        columns,
        [
            ("A", 0, 2),
            ("B", 1, 2),
            ("C", 0, 2),
            ("D", 0, 1),
            ("E", 0, 2),
            ("F", 1, 2)
        ]
    );
}

fn columns(grid: &TimeGrid) -> Vec<(&str, u32, u32)> {
    grid.timed
        .iter()
        .map(|block| (block.occurrence.title.as_str(), block.column, block.columns))
        .collect()
}

fn draft_pieces(grid: &TimeGrid) -> Vec<(u32, u32, u32, u32, u32)> {
    grid.draft
        .iter()
        .map(|piece| {
            (
                piece.day,
                piece.start_minute,
                piece.end_minute,
                piece.column,
                piece.columns,
            )
        })
        .collect()
}

#[test]
fn a_draft_sits_beside_the_events_it_overlaps_as_a_saved_event_would() {
    let zones = TestZones::new();
    let on = date(2026, 11, 26);
    let at = |hour, minute| on.at(hour, minute, 0, 0);
    let events = vec![
        event(1, "Dentist", timed(at(9, 0), HOME, 30), &zones),
        event(2, "Meeting", timed(at(9, 10), HOME, 50), &zones),
        event(3, "Lunch", timed(at(12, 0), HOME, 60), &zones),
    ];
    let laid = grid_with_draft(
        GridView::Day,
        on,
        events.clone(),
        Some(timed(at(9, 20), HOME, 20)),
        &zones,
    );
    assert_eq!(
        columns(&laid),
        [("Dentist", 0, 3), ("Meeting", 1, 3), ("Lunch", 0, 1)]
    );
    assert_eq!(draft_pieces(&laid), [(0, 560, 580, 2, 3)]);
    assert_eq!(draft_pieces(&grid(GridView::Day, on, events, &zones)), []);
}

#[test]
fn a_draft_goes_where_its_saved_event_would_sort() {
    let zones = TestZones::new();
    let on = date(2026, 11, 26);
    let at = |hour, minute| on.at(hour, minute, 0, 0);
    let standup = || vec![event(1, "Standup", timed(at(9, 0), HOME, 15), &zones)];
    // Ending later than the event starting with it, it comes first, as it will once saved.
    let longer = grid_with_draft(
        GridView::Day,
        on,
        standup(),
        Some(timed(at(9, 0), HOME, 20)),
        &zones,
    );
    assert_eq!(columns(&longer), [("Standup", 1, 2)]);
    assert_eq!(draft_pieces(&longer), [(0, 540, 560, 0, 2)]);
    // Tied on start and end, it goes last. Once saved, its title and id decide, so the two may swap.
    let as_long = grid_with_draft(
        GridView::Day,
        on,
        standup(),
        Some(timed(at(9, 0), HOME, 15)),
        &zones,
    );
    assert_eq!(columns(&as_long), [("Standup", 0, 2)]);
    assert_eq!(draft_pieces(&as_long), [(0, 540, 555, 1, 2)]);
}

#[test]
fn a_draft_across_midnight_is_a_piece_per_day_and_one_for_the_all_day_lane_none() {
    let zones = TestZones::new();
    let on = date(2026, 11, 26);
    let late = grid_with_draft(
        GridView::Week,
        on,
        Vec::new(),
        Some(timed(on.at(23, 0, 0, 0), HOME, 120)),
        &zones,
    );
    assert_eq!(
        draft_pieces(&late),
        [(3, 1380, 1440, 0, 1), (4, 0, 60, 0, 1)]
    );
    let all_day = grid_with_draft(
        GridView::Week,
        on,
        Vec::new(),
        Some(WhenInput::AllDay {
            date: on.to_string(),
            days: 1,
        }),
        &zones,
    );
    assert_eq!(draft_pieces(&all_day), []);
    // A day or more: saved, it would sit in the all-day lane, so it takes no column either.
    let day_long = grid_with_draft(
        GridView::Week,
        on,
        Vec::new(),
        Some(timed(on.at(9, 0, 0, 0), HOME, 24 * 60)),
        &zones,
    );
    assert_eq!(draft_pieces(&day_long), []);
}

/// A hidden calendar's events, timed and all-day, are left out and take no column; the draft shows
/// whatever its calendar. An id no calendar has hides nothing.
#[test]
fn the_events_of_a_hidden_calendar_are_left_out() {
    let zones = TestZones::new();
    let on = date(2026, 11, 26);
    let work = TypeId::new(Uuid::from_u128(2));
    let in_work = |mut event: Event| {
        event.type_id = work;
        event
    };
    let events = || {
        vec![
            event(1, "Lunch", timed(on.at(12, 0, 0, 0), HOME, 60), &zones),
            in_work(event(
                2,
                "Review",
                timed(on.at(12, 0, 0, 0), HOME, 60),
                &zones,
            )),
            in_work(event(
                3,
                "Offsite",
                WhenInput::AllDay {
                    date: on.to_string(),
                    days: 1,
                },
                &zones,
            )),
        ]
    };
    let draft = || Some(timed(on.at(12, 0, 0, 0), HOME, 30));
    let hidden = grid_hiding(GridView::Week, on, events(), &[work], draft(), &zones);
    assert_eq!(spans(&hidden), [("Lunch", 3, 720, 780)]);
    assert_eq!(hidden.all_day.len(), 0);
    assert_eq!(hidden.all_day_rows, 0);
    assert_eq!(
        hidden.timed[0].columns, 2,
        "Lunch shares its time with the draft alone"
    );
    assert_eq!(draft_pieces(&hidden).len(), 1);
    let unknown = TypeId::new(Uuid::from_u128(9));
    let shown = grid_hiding(GridView::Week, on, events(), &[unknown], draft(), &zones);
    assert_eq!(spans(&shown).len(), 2);
    assert_eq!(shown.all_day.len(), 1);
}

#[test]
fn all_day_and_day_long_events_are_bars_in_their_own_lane() {
    let zones = TestZones::new();
    let all_day = |start: Date, days| WhenInput::AllDay {
        date: start.to_string(),
        days,
    };
    let events = vec![
        // Starts the week before; runs Monday to Wednesday of this one.
        event(1, "Trip", all_day(date(2026, 11, 21), 5), &zones),
        event(2, "Birthday", all_day(date(2026, 11, 24), 1), &zones),
        // 24 hours from Saturday noon: Saturday and Sunday.
        event(
            3,
            "Hike",
            timed(date(2026, 11, 28).at(12, 0, 0, 0), HOME, 24 * 60),
            &zones,
        ),
        // Into next week.
        event(4, "Course", all_day(date(2026, 11, 26), 7), &zones),
        event(5, "Next week", all_day(date(2026, 11, 30), 1), &zones),
    ];
    let grid = grid(GridView::Week, date(2026, 11, 26), events, &zones);
    let bars: Vec<_> = grid
        .all_day
        .iter()
        .map(|bar| {
            (
                bar.occurrence.title.as_str(),
                bar.first_day,
                bar.days,
                bar.row,
            )
        })
        .collect();
    assert_eq!(
        bars,
        [
            ("Trip", 0, 3, 0),
            ("Birthday", 1, 1, 1),
            ("Course", 3, 4, 0),
            ("Hike", 5, 2, 1)
        ]
    );
    assert_eq!(grid.all_day_rows, 2);
    assert_eq!(grid.timed, []);
}

#[test]
fn the_week_holding_a_daylight_saving_change_covers_its_seven_days() {
    let zones = TestZones::new();
    let home = zones.zone(HOME);
    let range = GridView::Week.range(date(2026, 3, 29), Weekday::Monday);
    let (from, to) = range.instants(&home);
    assert_eq!(from.to_string(), "2026-03-22T23:00:00Z");
    assert_eq!(to.to_string(), "2026-03-29T22:00:00Z");
}

#[test]
fn a_month_shows_the_whole_weeks_holding_it() {
    // November 2026 starts on a Sunday and ends on a Monday: six weeks, 26 October to 6 December.
    let november = GridView::Month.range(date(2026, 11, 26), Weekday::Monday);
    assert_eq!(
        november,
        DayRange {
            first: date(2026, 10, 26),
            days: 42
        }
    );
    assert_eq!(november.end(), date(2026, 12, 7));
    // February 2027 runs Monday 1 to Sunday 28: exactly four weeks.
    assert_eq!(
        GridView::Month.range(date(2027, 2, 14), Weekday::Monday),
        DayRange {
            first: date(2027, 2, 1),
            days: 28
        }
    );
    assert_eq!(
        GridView::Month
            .range(date(2027, 2, 14), Weekday::Sunday)
            .first,
        date(2027, 1, 31)
    );
}

#[test]
fn the_month_arrows_land_on_the_first_of_the_month() {
    assert_eq!(
        GridView::Month.step(date(2027, 1, 31), true),
        date(2027, 2, 1)
    );
    assert_eq!(
        GridView::Month.step(date(2027, 1, 31), false),
        date(2026, 12, 1)
    );
    let grid = grid(
        GridView::Month,
        date(2026, 11, 26),
        Vec::new(),
        &TestZones::new(),
    );
    assert_eq!(
        (grid.previous, grid.next, grid.days.len()),
        (date(2026, 10, 1), date(2026, 12, 1), 42)
    );
}

#[test]
fn in_the_month_a_bar_stops_at_the_end_of_its_week_and_goes_on_in_the_next() {
    let zones = TestZones::new();
    let all_day = |start: Date, days| WhenInput::AllDay {
        date: start.to_string(),
        days,
    };
    let events = vec![
        // Saturday 21 to Tuesday 24 November: the end of the fourth week, the start of the fifth.
        event(1, "Trip", all_day(date(2026, 11, 21), 4), &zones),
        event(2, "Birthday", all_day(date(2026, 11, 24), 1), &zones),
        event(
            3,
            "Standup",
            timed(date(2026, 11, 24).at(9, 0, 0, 0), HOME, 20),
            &zones,
        ),
    ];
    let grid = grid(GridView::Month, date(2026, 11, 1), events, &zones);
    let bars: Vec<_> = grid
        .all_day
        .iter()
        .map(|bar| {
            (
                bar.occurrence.title.as_str(),
                bar.first_day,
                bar.days,
                bar.row,
            )
        })
        .collect();
    assert_eq!(
        bars,
        [
            ("Trip", 26, 2, 0),
            ("Trip", 28, 2, 0),
            ("Birthday", 29, 1, 1)
        ]
    );
    assert_eq!(grid.all_day_rows, 2);
    assert_eq!(spans(&grid), [("Standup", 29, 540, 560)]);
}
