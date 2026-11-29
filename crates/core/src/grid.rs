//! What the day, week and month views show: which days, and where each event sits on them. Everything
//! here is on the home zone's clock, passed in by the caller.

use std::cmp::Reverse;

use jiff::civil::{Date, DateTime, Time, Weekday};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use serde::{Deserialize, Serialize};

use crate::TypeId;
use crate::active_hours::ActiveHours;
use crate::event::{Event, EventId, Timing, Title, When, Zones};
use crate::place::Place;
use crate::reminder::ReminderSetting;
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
    /// The event's own reminder setting, for the editor: one per event, so the same on every
    /// occurrence of a series.
    pub reminder: ReminderSetting,
    /// On the home zone's clock; an all-day event runs from its first midnight to the one after its last
    /// day.
    pub start: DateTime,
    pub end: DateTime,
}

/// What became of one occurrence the editor holds, asked when it went from the days shown: where it
/// shows now, deleted with its event, or gone (cancelled, past the series' end, or no such event).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[expect(
    clippy::large_enum_variant,
    reason = "one answer, moved once to the frontend; never kept or collected"
)]
pub enum FoundOccurrence {
    Shown { occurrence: Occurrence },
    Deleted,
    Gone,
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
            reminder: event.reminder,
            start,
            // NOTE: a short event starting in the repeated hour of a fall-back night can end earlier on
            // the clock than it starts (02:50 + 30 min is 02:20); it is shown at its start.
            end: end.max(start),
        }
    }

    /// All-day events and timed events of a day or more sit in the all-day lane.
    fn is_all_day(&self) -> bool {
        sits_in_all_day_lane(&self.when)
    }
}

/// All-day events and timed events of a day or more sit in the all-day lane, not among the timed
/// blocks.
fn sits_in_all_day_lane(when: &When) -> bool {
    match when {
        When::AllDay { .. } => true,
        When::Timed { duration, .. } => duration.get() >= MINUTES_PER_DAY,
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
    /// The draft [`TimeGrid::lay_out`] was given, a piece per day it touches; empty without one.
    pub draft: Vec<DraftBlock>,
    /// The person's active hours: the day and week views draw them lighter and open at their start.
    pub active_hours: ActiveHours,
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

/// One day's part of the draft, laid out as a [`TimedBlock`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DraftBlock {
    pub day: u32,
    pub start_minute: u32,
    pub end_minute: u32,
    pub column: u32,
    pub columns: u32,
}

/// A new event not saved yet, on the home zone's clock, to be laid out among the events as if it
/// were saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Draft {
    start: DateTime,
    end: DateTime,
}

impl Draft {
    /// The draft `when` sets, on `home`'s clock. `None` for one that would sit in the all-day lane
    /// (all-day, or a day or more), which takes no column, or for a time outside jiff's range.
    #[must_use]
    pub fn new(when: &When, zones: &(impl Zones + ?Sized), home: &TimeZone) -> Option<Self> {
        if sits_in_all_day_lane(when) {
            return None;
        }
        match when.timing(zones)? {
            Timing::Timed { start, end } => {
                let start = home.to_datetime(start);
                Some(Self {
                    start,
                    end: home.to_datetime(end).max(start),
                })
            }
            Timing::AllDay { .. } => None,
        }
    }
}

impl TimeGrid {
    /// Lays `occurrences` out on the days `view` shows around `date`, leaving out those of the
    /// calendars this device hides (`hidden`; an id no calendar has matches nothing). A timed event
    /// crossing midnight becomes one block per day; all-day events and timed ones of a day or more
    /// become bars in the all-day lane, cut at the end of each week in the month view. A `draft`
    /// takes its columns among the timed blocks where the saved event would, however long it is,
    /// whatever its calendar.
    #[must_use]
    pub fn lay_out(
        view: GridView,
        date: Date,
        range: DayRange,
        mut occurrences: Vec<Occurrence>,
        hidden: &[TypeId],
        draft: Option<Draft>,
        active_hours: ActiveHours,
    ) -> Self {
        occurrences.retain(|occurrence| !hidden.contains(&occurrence.type_id));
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
        let (timed, draft) = blocks(&short, draft, &days);
        Self {
            view,
            previous: view.step(date, false),
            next: view.step(date, true),
            all_day_rows,
            all_day,
            timed,
            draft,
            days,
            active_hours,
        }
    }
}

fn midnight(date: Date) -> DateTime {
    date.to_datetime(Time::midnight())
}

fn minutes_since(from: DateTime, to: DateTime) -> u32 {
    u32::try_from(to.duration_since(from).as_mins()).unwrap_or(0)
}

/// What a piece of a day's layout belongs to.
#[derive(Clone, Copy)]
enum Source<'a> {
    Event(&'a Occurrence),
    Draft,
}

/// One day's part of an occurrence or of the draft, in minutes since that day's midnight.
struct Piece<'a> {
    source: Source<'a>,
    day: u32,
    start_minute: u32,
    end_minute: u32,
    column: u32,
    columns: u32,
}

fn blocks(
    occurrences: &[Occurrence],
    draft: Option<Draft>,
    days: &[Date],
) -> (Vec<TimedBlock>, Vec<DraftBlock>) {
    // NOTE: the draft goes where the saved event would sort: after the events starting before it, or
    // as early and ending no earlier. Tied on start and end, it goes last; once saved, its title and id
    // decide, so it may swap with them.
    let at = draft.map_or(occurrences.len(), |draft| {
        occurrences.partition_point(|occurrence| {
            (occurrence.start, Reverse(occurrence.end)) <= (draft.start, Reverse(draft.end))
        })
    });
    let (before, after) = occurrences.split_at(at);
    let event = |occurrence| (Source::Event(occurrence), occurrence.start, occurrence.end);
    let spans: Vec<(Source<'_>, DateTime, DateTime)> = before
        .iter()
        .map(event)
        .chain(draft.map(|draft| (Source::Draft, draft.start, draft.end)))
        .chain(after.iter().map(event))
        .collect();
    let mut pieces = Vec::new();
    for (day, &date) in (0_u32..).zip(days) {
        let day_start = midnight(date);
        let day_end = midnight(date.saturating_add(Span::new().days(1)));
        let first = pieces.len();
        for &(source, start, end) in &spans {
            let starts_today = start >= day_start && start < day_end;
            if !((start < day_end && end > day_start) || starts_today) {
                continue;
            }
            pieces.push(Piece {
                source,
                day,
                start_minute: minutes_since(day_start, start.max(day_start)),
                end_minute: minutes_since(day_start, end.min(day_end)),
                column: 0,
                columns: 1,
            });
        }
        share_width(&mut pieces[first..]);
    }
    let mut timed = Vec::new();
    let mut drafts = Vec::new();
    for piece in pieces {
        match piece.source {
            Source::Event(occurrence) => timed.push(TimedBlock {
                occurrence: occurrence.clone(),
                day: piece.day,
                start_minute: piece.start_minute,
                end_minute: piece.end_minute,
                column: piece.column,
                columns: piece.columns,
            }),
            Source::Draft => drafts.push(DraftBlock {
                day: piece.day,
                start_minute: piece.start_minute,
                end_minute: piece.end_minute,
                column: piece.column,
                columns: piece.columns,
            }),
        }
    }
    (timed, drafts)
}

/// Gives overlapping pieces of one day their columns: each takes the leftmost column free at its start,
/// and every piece in a run of overlapping pieces gets that run's column count.
fn share_width(pieces: &mut [Piece<'_>]) {
    let shown_end = |piece: &Piece<'_>| {
        piece
            .end_minute
            .max(piece.start_minute + SHORTEST_BLOCK_MINUTES)
    };
    let mut run_start = 0;
    let mut run_end = 0;
    let mut column_ends: Vec<u32> = Vec::new();
    for index in 0..pieces.len() {
        let start = pieces[index].start_minute;
        if start >= run_end && index > run_start {
            close_run(&mut pieces[run_start..index], column_ends.len());
            run_start = index;
            column_ends.clear();
        }
        let end = shown_end(&pieces[index]);
        pieces[index].column = take_lane(&mut column_ends, start, end);
        run_end = if index == run_start {
            end
        } else {
            run_end.max(end)
        };
    }
    let count = column_ends.len();
    close_run(&mut pieces[run_start..], count);
}

fn close_run(run: &mut [Piece<'_>], columns: usize) {
    let columns = u32::try_from(columns.max(1)).unwrap_or(u32::MAX);
    for piece in run {
        piece.columns = columns;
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
mod tests;
