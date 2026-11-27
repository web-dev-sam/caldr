//! What the day, week and month views show: which days, and where each event sits on them. Everything
//! here is on the home zone's clock, passed in by the caller.

use jiff::civil::{Date, DateTime, Time, Weekday};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use serde::{Deserialize, Serialize};

use crate::TypeId;
use crate::event::{Event, EventId, Timing, Title, When};
use crate::place::Place;
use crate::repeat::{End, OccurrenceKey, Repeat};
use crate::series::Slot;

/// A view of the calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum GridView {
    Day,
    Week,
    Month,
}

/// A run of whole days: `first` and the days after it, `days` in all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayRange {
    pub first: Date,
    pub days: u32,
}

impl GridView {
    /// The days the view shows around `date`: that day, the week holding it, or the whole weeks
    /// holding its month; weeks start on `week_start`.
    #[must_use]
    pub fn range(self, date: Date, week_start: Weekday) -> DayRange {
        let week_of =
            |day: Date| day.saturating_sub(Span::new().days(day.weekday().since(week_start)));
        match self {
            Self::Day => DayRange {
                first: date,
                days: 1,
            },
            Self::Week => DayRange {
                first: week_of(date),
                days: 7,
            },
            Self::Month => {
                let (first, last) = (date.first_of_month(), date.last_of_month());
                let before = first.weekday().since(week_start).unsigned_abs();
                let after = 6 - last.weekday().since(week_start).unsigned_abs();
                DayRange {
                    first: week_of(first),
                    days: u32::from(before)
                        + u32::from(last.day().unsigned_abs())
                        + u32::from(after),
                }
            }
        }
    }

    /// The date the view moves to from `date`, one day, week or month on (`forward`) or back. Days and
    /// weeks keep the weekday, so switching to the day view after paging lands on the same weekday; a
    /// month lands on its first day.
    #[must_use]
    pub fn step(self, date: Date, forward: bool) -> Date {
        let sign = if forward { 1 } else { -1 };
        match self {
            Self::Day => date.saturating_add(Span::new().days(sign)),
            Self::Week => date.saturating_add(Span::new().weeks(sign)),
            Self::Month => date
                .first_of_month()
                .saturating_add(Span::new().months(sign)),
        }
    }
}

impl DayRange {
    #[must_use]
    pub fn dates(self) -> Vec<Date> {
        (0..self.days)
            .map(|offset| self.first.saturating_add(Span::new().days(offset)))
            .collect()
    }

    /// The day after the last one.
    #[must_use]
    pub fn end(self) -> Date {
        self.first.saturating_add(Span::new().days(self.days))
    }

    /// From the first day's midnight up to the end's, on the home zone's clock. A midnight that does not
    /// exist (a zone that springs forward at 00:00) is the first moment after the gap.
    #[must_use]
    pub fn instants(self, home: &TimeZone) -> (Timestamp, Timestamp) {
        let midnight = |date: Date| {
            home.to_ambiguous_timestamp(date.to_datetime(Time::midnight()))
                .compatible()
                .ok()
        };
        (
            midnight(self.first).unwrap_or(Timestamp::MIN),
            midnight(self.end()).unwrap_or(Timestamp::MAX),
        )
    }

    /// These days pinned to the home zone's clock, to check many events against.
    #[must_use]
    pub fn window(self, home: &TimeZone) -> Window {
        let (from, to) = self.instants(home);
        Window {
            from,
            to,
            first: self.first,
            end: self.end(),
        }
    }
}

/// A [`DayRange`] resolved on the home zone's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub(crate) from: Timestamp,
    pub(crate) to: Timestamp,
    pub(crate) first: Date,
    pub(crate) end: Date,
}

impl Window {
    /// Whether an event resolved to `timing` shows on any of these days.
    #[must_use]
    pub fn holds(&self, timing: &Timing) -> bool {
        match *timing {
            Timing::Timed { start, end } => {
                start < self.to && (end > self.from || (start == end && start >= self.from))
            }
            Timing::AllDay { first, end } => first < self.end && end > self.first,
        }
    }
}

/// One occurrence of an event on the grid's days, with the display fields the grid and the editor
/// need: an override's changes are already applied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent flags the grid and the editor read one by one, as sent"
)]
pub struct Occurrence {
    pub event_id: EventId,
    /// Names this occurrence to the series commands: its original start, before any move.
    pub key: OccurrenceKey,
    pub type_id: TypeId,
    pub title: Title,
    /// As this occurrence happens: on its own zone's clock.
    pub when: When,
    /// Whether the event repeats, so a change asks "this one, this and following, or all".
    pub series: bool,
    /// The event's repeat and when it ends, for the editor.
    pub repeat: Repeat,
    pub repeat_end: End,
    /// Where the series starts, on its own zone's clock (midnight for all-day): the editor's preview
    /// counts from it.
    pub series_start: DateTime,
    /// It can be checked off.
    pub completable: bool,
    pub completed: bool,
    /// Completable, not completed, and over.
    pub missed: bool,
    pub location: Option<Place>,
    pub description: String,
    /// On the home zone's clock; an all-day event runs from its first midnight to the one after its last
    /// day.
    pub start: DateTime,
    pub end: DateTime,
}

impl Occurrence {
    /// The occurrence of `event` at `slot`, with the override at its key applied.
    #[must_use]
    pub fn new(event: &Event, slot: &Slot, home: &TimeZone) -> Self {
        let (start, end) = match slot.timing {
            Timing::Timed { start, end } => (home.to_datetime(start), home.to_datetime(end)),
            Timing::AllDay { first, end } => (
                first.to_datetime(Time::midnight()),
                end.to_datetime(Time::midnight()),
            ),
        };
        let changed = event.overrides.get(&slot.key);
        Self {
            event_id: event.id,
            key: slot.key,
            type_id: changed
                .and_then(|changed| changed.type_id)
                .unwrap_or(event.type_id),
            title: changed
                .and_then(|changed| changed.title.clone())
                .unwrap_or_else(|| event.title.clone()),
            when: slot.when.clone(),
            series: event.repeat != Repeat::None,
            repeat: event.repeat.clone(),
            repeat_end: event.end,
            series_start: match &event.when {
                When::Timed { start, .. } => *start,
                When::AllDay { start, .. } => start.to_datetime(Time::midnight()),
            },
            completable: event.completable,
            completed: slot.completed,
            missed: slot.missed,
            location: changed
                .and_then(|changed| changed.location.clone())
                .unwrap_or_else(|| event.location.clone()),
            description: changed
                .and_then(|changed| changed.description.clone())
                .unwrap_or_else(|| event.description.clone()),
            start,
            // NOTE: a short event starting in the repeated hour of a fall-back night can end earlier on
            // the clock than it starts (02:50 + 30 min is 02:20); it is shown at its start.
            end: end.max(start),
        }
    }

    /// All-day events and timed events of a day or more sit in the all-day lane.
    fn is_all_day(&self) -> bool {
        match &self.when {
            When::AllDay { .. } => true,
            When::Timed { duration, .. } => duration.get() >= MINUTES_PER_DAY,
        }
    }
}

const MINUTES_PER_DAY: u32 = 24 * 60;

const DAYS_PER_WEEK: usize = 7;

/// Blocks shorter than this are drawn this tall, so overlap is judged at this length too.
const SHORTEST_BLOCK_MINUTES: u32 = 20;

/// The day, week or month view: its days, the dates the arrows go to, and where each event sits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TimeGrid {
    pub view: GridView,
    pub days: Vec<Date>,
    pub previous: Date,
    pub next: Date,
    /// How many rows the all-day lane needs.
    pub all_day_rows: u32,
    pub all_day: Vec<AllDayBar>,
    pub timed: Vec<TimedBlock>,
}

/// An event in the all-day lane, spanning `days` columns from column `first_day`. In the month view the
/// columns run on from week to week (`first_day` 7 is the second week's first day), a bar never
/// crosses into the next week, and `row` counts within its week.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AllDayBar {
    pub occurrence: Occurrence,
    pub first_day: u32,
    pub days: u32,
    pub row: u32,
}

/// One day's part of a timed event: minutes since that day's midnight, `end_minute` up to 1440. Events
/// that overlap share the day's width: this one takes `column` of `columns`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TimedBlock {
    pub occurrence: Occurrence,
    pub day: u32,
    pub start_minute: u32,
    pub end_minute: u32,
    pub column: u32,
    pub columns: u32,
}

impl TimeGrid {
    /// Lays `occurrences` out on the days `view` shows around `date`. A timed event crossing midnight
    /// becomes one block per day; all-day events and timed ones of a day or more become bars in the
    /// all-day lane, cut at the end of each week in the month view.
    #[must_use]
    pub fn lay_out(
        view: GridView,
        date: Date,
        range: DayRange,
        mut occurrences: Vec<Occurrence>,
    ) -> Self {
        occurrences.sort_by(|a, b| {
            (a.start, b.end, a.title.as_str(), a.event_id).cmp(&(
                b.start,
                a.end,
                b.title.as_str(),
                b.event_id,
            ))
        });
        let days = range.dates();
        let (long, short): (Vec<_>, Vec<_>) =
            occurrences.into_iter().partition(Occurrence::is_all_day);
        let row_length = match view {
            GridView::Day | GridView::Week => days.len(),
            GridView::Month => DAYS_PER_WEEK,
        };
        let all_day = bars(&long, &days, row_length);
        let all_day_rows = all_day.iter().map(|bar| bar.row + 1).max().unwrap_or(0);
        Self {
            view,
            previous: view.step(date, false),
            next: view.step(date, true),
            all_day_rows,
            all_day,
            timed: blocks(&short, &days),
            days,
        }
    }
}

fn midnight(date: Date) -> DateTime {
    date.to_datetime(Time::midnight())
}

fn minutes_since(from: DateTime, to: DateTime) -> u32 {
    u32::try_from(to.duration_since(from).as_mins()).unwrap_or(0)
}

fn blocks(occurrences: &[Occurrence], days: &[Date]) -> Vec<TimedBlock> {
    let mut blocks = Vec::new();
    for (day, &date) in (0_u32..).zip(days) {
        let day_start = midnight(date);
        let day_end = midnight(date.saturating_add(Span::new().days(1)));
        let first = blocks.len();
        for occurrence in occurrences {
            let (start, end) = (occurrence.start, occurrence.end);
            let starts_today = start >= day_start && start < day_end;
            if !((start < day_end && end > day_start) || starts_today) {
                continue;
            }
            blocks.push(TimedBlock {
                occurrence: occurrence.clone(),
                day,
                start_minute: minutes_since(day_start, start.max(day_start)),
                end_minute: minutes_since(day_start, end.min(day_end)),
                column: 0,
                columns: 1,
            });
        }
        share_width(&mut blocks[first..]);
    }
    blocks
}

/// Gives overlapping blocks of one day their columns: each takes the leftmost column free at its start,
/// and every block in a run of overlapping blocks gets that run's column count.
fn share_width(blocks: &mut [TimedBlock]) {
    let shown_end = |block: &TimedBlock| {
        block
            .end_minute
            .max(block.start_minute + SHORTEST_BLOCK_MINUTES)
    };
    let mut run_start = 0;
    let mut run_end = 0;
    let mut column_ends: Vec<u32> = Vec::new();
    for index in 0..blocks.len() {
        let start = blocks[index].start_minute;
        if start >= run_end && index > run_start {
            close_run(&mut blocks[run_start..index], column_ends.len());
            run_start = index;
            column_ends.clear();
        }
        let end = shown_end(&blocks[index]);
        blocks[index].column = take_lane(&mut column_ends, start, end);
        run_end = if index == run_start {
            end
        } else {
            run_end.max(end)
        };
    }
    let count = column_ends.len();
    close_run(&mut blocks[run_start..], count);
}

fn close_run(run: &mut [TimedBlock], columns: usize) {
    let columns = u32::try_from(columns.max(1)).unwrap_or(u32::MAX);
    for block in run {
        block.columns = columns;
    }
}

/// The first lane free from `from` (whose last occupant ends by then), now taken until `until`; a new
/// lane when none is free.
fn take_lane(lane_ends: &mut Vec<u32>, from: u32, until: u32) -> u32 {
    let lane = if let Some(free) = lane_ends.iter().position(|&end| end <= from) {
        lane_ends[free] = until;
        free
    } else {
        lane_ends.push(until);
        lane_ends.len() - 1
    };
    u32::try_from(lane).unwrap_or(u32::MAX)
}

/// The all-day lane: a bar per event, cut at the end of every row of `row_length` days (a week, in the
/// month view) and carried on in the next, each row with lanes of its own.
fn bars(occurrences: &[Occurrence], days: &[Date], row_length: usize) -> Vec<AllDayBar> {
    let row_length = row_length.max(1);
    let mut bars = Vec::new();
    for (row, offset) in days.chunks(row_length).zip((0_u32..).step_by(row_length)) {
        let (Some(&first_shown), Some(&last_shown)) = (row.first(), row.last()) else {
            continue;
        };
        let index_of = |date: Date| {
            offset + u32::try_from(date.duration_since(first_shown).as_hours() / 24).unwrap_or(0)
        };
        let mut row_ends: Vec<u32> = Vec::new();
        for occurrence in occurrences {
            let first = occurrence.start.date();
            // The last day it touches: an end at midnight belongs to the day before.
            let last =
                if occurrence.end.time() == Time::midnight() && occurrence.end > occurrence.start {
                    occurrence.end.date().saturating_sub(Span::new().days(1))
                } else {
                    occurrence.end.date()
                };
            if last < first_shown || first > last_shown {
                continue;
            }
            let first_day = index_of(first.max(first_shown));
            let end_day = index_of(last.min(last_shown)) + 1;
            let lane = take_lane(&mut row_ends, first_day, end_day);
            bars.push(AllDayBar {
                occurrence: occurrence.clone(),
                first_day,
                days: end_day - first_day,
                row: lane,
            });
        }
    }
    bars
}

#[cfg(test)]
mod tests {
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
        let home = zones.zone(HOME);
        let window = view.range(on, Weekday::Monday).window(&home);
        let occurrences = events
            .into_iter()
            .flat_map(|event| expand(&event, &window, Timestamp::UNIX_EPOCH, zones, &home))
            .collect();
        TimeGrid::lay_out(view, on, view.range(on, Weekday::Monday), occurrences)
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
}
