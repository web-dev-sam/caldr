//! How an event repeats, when its series ends, and which original starts the series has in a window
//! of dates. Everything runs on civil dates at the event's own wall-clock time, so a daylight-saving
//! change never moves an occurrence: the zone is applied only when an occurrence is shown.

use std::ops::Range;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use serde::{Deserialize, Serialize};

/// How an event repeats.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Repeat {
    /// Happens once.
    #[default]
    None,
    /// The RFC 5545 subset Google writes or keeps.
    Rule(Rule),
    /// Day `k` after the first date is on when `pattern[k % pattern.len()]`: `[true, true, false]` is
    /// two days on, one off.
    Cycle { pattern: Vec<bool> },
    /// One pending occurrence, `days` after the last completion: see [`next_after_completed`]. Has no
    /// end.
    AfterCompleted { days: u32 },
}

/// The unit a [`Rule`] repeats in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum Freq {
    Day,
    Week,
    Month,
    Year,
}

/// A day of the week.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    /// Monday is 0.
    fn index(self) -> i64 {
        i64::from(jiff::civil::Weekday::from(self).to_monday_zero_offset())
    }
}

impl From<jiff::civil::Weekday> for Weekday {
    fn from(weekday: jiff::civil::Weekday) -> Self {
        match weekday {
            jiff::civil::Weekday::Monday => Self::Monday,
            jiff::civil::Weekday::Tuesday => Self::Tuesday,
            jiff::civil::Weekday::Wednesday => Self::Wednesday,
            jiff::civil::Weekday::Thursday => Self::Thursday,
            jiff::civil::Weekday::Friday => Self::Friday,
            jiff::civil::Weekday::Saturday => Self::Saturday,
            jiff::civil::Weekday::Sunday => Self::Sunday,
        }
    }
}

impl From<Weekday> for jiff::civil::Weekday {
    fn from(weekday: Weekday) -> Self {
        match weekday {
            Weekday::Monday => Self::Monday,
            Weekday::Tuesday => Self::Tuesday,
            Weekday::Wednesday => Self::Wednesday,
            Weekday::Thursday => Self::Thursday,
            Weekday::Friday => Self::Friday,
            Weekday::Saturday => Self::Saturday,
            Weekday::Sunday => Self::Sunday,
        }
    }
}

/// A weekday a rule picks (RFC 5545 `BYDAY`), optionally the nth one: `2` is the second, `-1` the
/// last, counted in the month for monthly rules and for yearly rules with months, else in the year.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ByWeekday {
    pub ordinal: Option<i8>,
    pub weekday: Weekday,
}

/// An RFC 5545 recurrence rule without its end, limited to the parts Google writes or keeps. Parts
/// left empty are taken from the first occurrence, as RFC 5545 says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub freq: Freq,
    /// Every `interval` days, weeks, months or years.
    pub interval: u32,
    pub by_weekday: Vec<ByWeekday>,
    /// Days of the month; negative counts from the end (`-1` is the last day).
    pub by_month_day: Vec<i8>,
    /// Months, 1 to 12.
    pub by_month: Vec<u8>,
    /// Which of each period's dates are kept: `1` the first, `-1` the last.
    pub by_set_pos: Vec<i16>,
    /// Where a week starts: decides which weeks a weekly rule with an interval above 1 lands in, and
    /// which week a weekly `by_set_pos` counts in.
    pub week_start: Weekday,
}

impl Rule {
    /// Every `interval` units, with nothing picked and weeks starting on Monday.
    #[must_use]
    pub fn every(freq: Freq, interval: u32) -> Self {
        Self {
            freq,
            interval,
            by_weekday: Vec::new(),
            by_month_day: Vec::new(),
            by_month: Vec::new(),
            by_set_pos: Vec::new(),
            week_start: Weekday::Monday,
        }
    }

    fn check(&self) -> Result<(), RepeatError> {
        if self.interval == 0 {
            return Err(RepeatError::NoInterval);
        }
        for picked in &self.by_weekday {
            let Some(ordinal) = picked.ordinal else {
                continue;
            };
            let max = match self.freq {
                Freq::Day | Freq::Week => return Err(RepeatError::OrdinalNotAllowed),
                Freq::Year if self.by_month.is_empty() => 53,
                Freq::Month | Freq::Year => 5,
            };
            if ordinal == 0 || u32::from(ordinal.unsigned_abs()) > max {
                return Err(RepeatError::OrdinalOutOfRange { max });
            }
        }
        if !self.by_month_day.is_empty() && self.freq == Freq::Week {
            return Err(RepeatError::MonthDayWithWeekly);
        }
        if self
            .by_month_day
            .iter()
            .any(|&day| day == 0 || day.unsigned_abs() > 31)
        {
            return Err(RepeatError::MonthDayOutOfRange);
        }
        if self.by_month.iter().any(|month| !(1..=12).contains(month)) {
            return Err(RepeatError::MonthOutOfRange);
        }
        if self
            .by_set_pos
            .iter()
            .any(|&position| position == 0 || position.unsigned_abs() > 366)
        {
            return Err(RepeatError::SetPosOutOfRange);
        }
        Ok(())
    }
}

/// When a [`Repeat::Rule`] or [`Repeat::Cycle`] series stops. Never set for the other kinds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum End {
    #[default]
    Never,
    /// The last date an occurrence may start on, inclusive.
    Until { date: Date },
    /// How many occurrences the series has, counted from its first.
    Count { count: u32 },
}

/// Names one occurrence of a series by its original start, before any move: the same thing
/// `RECURRENCE-ID` names. All-day occurrences start at midnight.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(transparent)]
pub struct OccurrenceKey(DateTime);

impl OccurrenceKey {
    #[must_use]
    pub fn new(start: DateTime) -> Self {
        Self(start)
    }

    #[must_use]
    pub fn all_day(date: Date) -> Self {
        Self(date.to_datetime(jiff::civil::Time::midnight()))
    }

    #[must_use]
    pub fn start(self) -> DateTime {
        self.0
    }

    #[must_use]
    pub fn date(self) -> Date {
        self.0.date()
    }
}

/// Why a repeat was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RepeatError {
    #[error("a repeat happens every 1 or more days, weeks, months or years")]
    NoInterval,
    #[error("a repeat that ends after a number of times happens at least once")]
    NoCount,
    #[error("a pattern is {min} to {max} days long")]
    CycleLength { min: u32, max: u32 },
    #[error("a pattern needs at least one day on")]
    CycleAllOff,
    #[error("a repeat after completing waits at least one day")]
    NoDays,
    #[error("a repeat after completing has no end")]
    EndAfterCompleted,
    #[error("only a monthly or yearly repeat can pick the first, second or last weekday")]
    OrdinalNotAllowed,
    #[error("a weekday counts from 1 to {max}, or back from the end")]
    OrdinalOutOfRange { max: u32 },
    #[error("a weekly repeat cannot pick days of the month")]
    MonthDayWithWeekly,
    #[error("a day of the month is 1 to 31, or counts back from the end")]
    MonthDayOutOfRange,
    #[error("a month is 1 to 12")]
    MonthOutOfRange,
    #[error("a position is 1 to 366, or counts back from the end")]
    SetPosOutOfRange,
}

impl Repeat {
    /// The shortest cycle pattern, in days.
    pub const MIN_CYCLE: u32 = 2;
    /// The longest cycle pattern, in days.
    pub const MAX_CYCLE: u32 = 60;

    /// Refuses a repeat, or an end, that is not a series a person could mean.
    pub fn check(&self, end: End) -> Result<(), RepeatError> {
        match self {
            Self::None => Ok(()),
            Self::Rule(rule) => {
                rule.check()?;
                check_end(end)
            }
            Self::Cycle { pattern } => {
                let fits = u32::try_from(pattern.len())
                    .is_ok_and(|len| (Self::MIN_CYCLE..=Self::MAX_CYCLE).contains(&len));
                if !fits {
                    return Err(RepeatError::CycleLength {
                        min: Self::MIN_CYCLE,
                        max: Self::MAX_CYCLE,
                    });
                }
                if !pattern.contains(&true) {
                    return Err(RepeatError::CycleAllOff);
                }
                check_end(end)
            }
            Self::AfterCompleted { days } => {
                if *days == 0 {
                    return Err(RepeatError::NoDays);
                }
                if end != End::Never {
                    return Err(RepeatError::EndAfterCompleted);
                }
                Ok(())
            }
        }
    }
}

fn check_end(end: End) -> Result<(), RepeatError> {
    match end {
        End::Count { count: 0 } => Err(RepeatError::NoCount),
        _ => Ok(()),
    }
}

/// The original starts of a series that fall on a date in `window` (half-open), in order. `first` is
/// the event's start and, for a rule, always counts as the first occurrence, even on a day the rule
/// does not pick (RFC 5545); a cycle's first day follows its pattern. `Count` counts from the first
/// occurrence, not from the window; an `Until` date is inclusive. Dates a rule names but the calendar
/// lacks (Feb 30) are skipped. [`Repeat::AfterCompleted`] has no fixed starts: use
/// [`next_after_completed`]. Expects a checked repeat; an unchecked one never panics, but what it
/// yields is unspecified.
#[must_use]
pub fn starts(repeat: &Repeat, end: End, first: DateTime, window: Range<Date>) -> Vec<DateTime> {
    let mut found = Vec::new();
    walk(
        repeat,
        end,
        first.date(),
        day_number(window.start)..day_number(window.end),
        |day| {
            if let Some(date) = date_of(day) {
                found.push(date.to_datetime(first.time()));
            }
            true
        },
    );
    found
}

/// The start of a series' last occurrence; `None` when it has none (it never ends, or it repeats
/// after completion). The store turns a counted series into this date once when it indexes, so a
/// window query need not count from the series' start; [`starts`] gives the same answer with either
/// end. Walks the series once, at worst to the calendar's last date.
#[must_use]
pub fn last_start(repeat: &Repeat, end: End, first: DateTime) -> Option<DateTime> {
    match (repeat, end) {
        (Repeat::None, _) => return Some(first),
        (Repeat::AfterCompleted { .. }, _) | (_, End::Never) => return None,
        _ => {}
    }
    let mut last = None;
    walk(
        repeat,
        end,
        first.date(),
        day_number(first.date())..END_DAY,
        |day| {
            last = Some(day);
            true
        },
    );
    Some(date_of(last?)?.to_datetime(first.time()))
}

/// How far past its `from` a preview looks: a hundred years.
const PREVIEW_DAYS: i64 = 36_525;

/// Up to `count` starts at or after `from`, in order, for a preview. Looks a hundred years past
/// `from` at most, so a rule naming a date the calendar lacks (Feb 30) answers quickly with nothing.
/// A [`Repeat::AfterCompleted`] series has its one pending start, after `last_completion`, wherever
/// `from` is.
#[must_use]
pub fn next_starts(
    repeat: &Repeat,
    end: End,
    first: DateTime,
    from: DateTime,
    count: usize,
    last_completion: Option<Date>,
) -> Vec<DateTime> {
    if count == 0 {
        return Vec::new();
    }
    if let Repeat::AfterCompleted { days } = repeat {
        return next_after_completed(first, *days, last_completion)
            .into_iter()
            .collect();
    }
    let from_day = day_number(from.date());
    let horizon = from_day.saturating_add(PREVIEW_DAYS).min(END_DAY);
    let mut found = Vec::new();
    walk(repeat, end, first.date(), from_day..horizon, |day| {
        let Some(date) = date_of(day) else {
            return false;
        };
        let start = date.to_datetime(first.time());
        if start >= from {
            found.push(start);
        }
        found.len() < count
    });
    found
}

/// The one pending occurrence of a [`Repeat::AfterCompleted`] series: `first` until it is completed,
/// then `days` after the last completion's date at the same time of day. `None` past the calendar's
/// last date.
#[must_use]
pub fn next_after_completed(
    first: DateTime,
    days: u32,
    last_completion: Option<Date>,
) -> Option<DateTime> {
    let Some(completed) = last_completion else {
        return Some(first);
    };
    let date = date_of(day_number(completed) + i64::from(days))?;
    Some(date.to_datetime(first.time()))
}

/// The two series that "this and following" makes from one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeriesSplit {
    /// The old series' end: `None` when no occurrence comes before the split, so nothing of it is
    /// left. A counted series keeps a count, the occurrences before the split; any other ends on the
    /// day before.
    pub old: Option<End>,
    /// The end of the new series starting at the split: a count keeps what remains, any other end is
    /// kept.
    pub new: End,
    /// How the new series repeats: a cycle is turned so the split day is its first, keeping its
    /// phase; anything else repeats as before.
    pub repeat: Repeat,
}

/// Splits a series at the occurrence `at` for "this and following". `at` must be one of the
/// series' occurrences.
#[must_use]
pub fn split_until(repeat: &Repeat, end: End, first: DateTime, at: OccurrenceKey) -> SeriesSplit {
    let mut earlier: u32 = 0;
    walk(
        repeat,
        end,
        first.date(),
        day_number(first.date())..day_number(at.date()),
        |_| {
            earlier = earlier.saturating_add(1);
            true
        },
    );
    let old = if earlier == 0 {
        None
    } else {
        match end {
            End::Count { .. } => Some(End::Count { count: earlier }),
            End::Never | End::Until { .. } => {
                date_of(day_number(at.date()) - 1).map(|date| End::Until { date })
            }
        }
    };
    let new = match end {
        End::Count { count } => End::Count {
            count: count.saturating_sub(earlier).max(1),
        },
        other => other,
    };
    let repeat = match repeat {
        Repeat::Cycle { pattern } if !pattern.is_empty() => {
            let mut pattern = pattern.clone();
            let shift = usize::try_from(day_number(at.date()) - day_number(first.date()))
                .map_or(0, |days| days % pattern.len());
            pattern.rotate_left(shift);
            Repeat::Cycle { pattern }
        }
        other => other.clone(),
    };
    SeriesSplit { old, new, repeat }
}

/// Moves a series' overrides or completions after its time of day changed: each key goes to the same
/// date at `first`'s time, and one whose date is no longer an occurrence of the series (`repeat`,
/// `end`, starting at `first`) is dropped. An [`Repeat::AfterCompleted`] series keeps all of them.
pub fn rekey<V>(
    entries: impl IntoIterator<Item = (OccurrenceKey, V)>,
    repeat: &Repeat,
    end: End,
    first: DateTime,
) -> Vec<(OccurrenceKey, V)> {
    let moved: Vec<(OccurrenceKey, V)> = entries
        .into_iter()
        .map(|(key, value)| (OccurrenceKey(key.date().to_datetime(first.time())), value))
        .collect();
    if matches!(repeat, Repeat::AfterCompleted { .. }) {
        return moved;
    }
    let days = moved.iter().map(|(key, _)| day_number(key.date()));
    let (Some(from), Some(last)) = (days.clone().min(), days.max()) else {
        return moved;
    };
    let mut occurring = Vec::new();
    walk(repeat, end, first.date(), from..last + 1, |day| {
        occurring.push(day);
        true
    });
    moved
        .into_iter()
        .filter(|(key, _)| occurring.binary_search(&day_number(key.date())).is_ok())
        .collect()
}

/// Whether an occurrence of a completable event was missed: it has ended and was not completed.
#[must_use]
pub fn is_missed(occurrence_end: Timestamp, now: Timestamp, completed: bool) -> bool {
    !completed && occurrence_end <= now
}

/// Calls `visit` with the day number of every occurrence starting in `window` (day numbers), in
/// order, until it returns false. A rule's first date always counts as its first occurrence, even
/// under an `Until` before it; a `Count` is counted from there, and an `Until` date is inclusive.
fn walk(
    repeat: &Repeat,
    end: End,
    first: Date,
    window: Range<i64>,
    mut visit: impl FnMut(i64) -> bool,
) {
    let first_day = day_number(first);
    if let Repeat::None = repeat {
        if window.contains(&first_day) {
            visit(first_day);
        }
        return;
    }
    let from = window.start.max(first_day);
    let mut to = window.end;
    let mut count = None;
    match end {
        End::Never => {}
        End::Until { date } => to = to.min(day_number(date).max(first_day) + 1),
        End::Count { count: 0 } => return,
        End::Count { count: limit } => count = Some(limit),
    }
    if from >= to {
        return;
    }
    match repeat {
        Repeat::None | Repeat::AfterCompleted { .. } => {}
        Repeat::Rule(rule) => match count {
            None => walk_rule(rule, first, from, to, visit),
            Some(limit) => {
                let mut seen = 0;
                walk_rule(rule, first, first_day, to, |day| {
                    seen += 1;
                    (day < from || visit(day)) && seen < limit
                });
            }
        },
        Repeat::Cycle { pattern } => walk_cycle(pattern, first_day, from..to, count, visit),
    }
}

fn walk_cycle(
    pattern: &[bool],
    first_day: i64,
    window: Range<i64>,
    count: Option<u32>,
    mut visit: impl FnMut(i64) -> bool,
) {
    let on = pattern.iter().filter(|&&on| on).count();
    if on == 0 {
        return;
    }
    let limit = count.map(|count| usize::try_from(count).unwrap_or(usize::MAX));
    for day in window {
        let Ok(k) = usize::try_from(day - first_day) else {
            continue;
        };
        let position = k % pattern.len();
        if !pattern[position] {
            continue;
        }
        if let Some(limit) = limit {
            let before = (k / pattern.len()).saturating_mul(on)
                + pattern[..position].iter().filter(|&&on| on).count();
            if before >= limit {
                return;
            }
        }
        if !visit(day) {
            return;
        }
    }
}

/// Calls `visit` with the day number of each occurrence of `rule` in `[from, to)`, in order, until it
/// returns false. `from` is at or after `first`. Jumps straight to the period holding `from`.
fn walk_rule(rule: &Rule, first: Date, from: i64, to: i64, mut visit: impl FnMut(i64) -> bool) {
    // RFC 5545: the start is the first occurrence, whether or not the rule picks it.
    let first_day = day_number(first);
    if from == first_day && from < to && !visit(first_day) {
        return;
    }
    // RFC 5545: what a rule leaves out comes from its first occurrence.
    let first_weekday = [ByWeekday {
        ordinal: None,
        weekday: first.weekday().into(),
    }];
    let first_month_day = [first.day()];
    let first_month = [first.month().unsigned_abs()];
    let nothing_picked = rule.by_weekday.is_empty() && rule.by_month_day.is_empty();
    let filter = Filter {
        by_weekday: if nothing_picked && rule.freq == Freq::Week {
            &first_weekday
        } else {
            &rule.by_weekday
        },
        by_month_day: if nothing_picked && matches!(rule.freq, Freq::Month | Freq::Year) {
            &first_month_day
        } else {
            &rule.by_month_day
        },
        by_month: if nothing_picked && rule.freq == Freq::Year && rule.by_month.is_empty() {
            &first_month
        } else {
            &rule.by_month
        },
        ordinals_in_year: rule.freq == Freq::Year && rule.by_month.is_empty(),
    };
    let periods = Periods::new(rule, first);
    let mut days = Vec::new();
    let mut picked = Vec::new();
    let mut index = periods.index_of(from).max(0);
    while let Some(period) = periods.get(index) {
        if period.start >= to {
            return;
        }
        // Positions count the whole period; without them only the asked days need a look.
        let look = if rule.by_set_pos.is_empty() {
            period.start.max(from)..period.end.min(to)
        } else {
            period
        };
        days.clear();
        days.extend(look.filter(|&day| filter.matches(day)));
        if !rule.by_set_pos.is_empty() {
            picked.clear();
            picked.extend(rule.by_set_pos.iter().filter_map(|&position| {
                let back = usize::from(position.unsigned_abs());
                let at = if position > 0 {
                    back - 1
                } else {
                    days.len().checked_sub(back)?
                };
                days.get(at).copied()
            }));
            picked.sort_unstable();
            picked.dedup();
            std::mem::swap(&mut days, &mut picked);
        }
        for &day in &days {
            if day >= to {
                return;
            }
            if day >= from && day != first_day && !visit(day) {
                return;
            }
        }
        index += 1;
    }
}

/// What a rule keeps of a period's days, its defaults filled in.
struct Filter<'a> {
    by_weekday: &'a [ByWeekday],
    by_month_day: &'a [i8],
    by_month: &'a [u8],
    /// Ordinals count weekdays in the year rather than the month.
    ordinals_in_year: bool,
}

impl Filter<'_> {
    fn matches(&self, day: i64) -> bool {
        let (year, month, month_day) = civil_from_days(day);
        if !self.by_month.is_empty() && !self.by_month.iter().any(|&m| i64::from(m) == month) {
            return false;
        }
        let month_len = days_in_month(year, month);
        if !self.by_month_day.is_empty()
            && !self.by_month_day.iter().any(|&picked| {
                let picked = i64::from(picked);
                if picked > 0 {
                    picked == month_day
                } else {
                    month_len + picked + 1 == month_day
                }
            })
        {
            return false;
        }
        if self.by_weekday.is_empty() {
            return true;
        }
        let weekday = weekday_of(day);
        let (index, len) = if self.ordinals_in_year {
            let start = days_from_civil(year, 1, 1);
            (day - start, days_from_civil(year + 1, 1, 1) - start)
        } else {
            (month_day - 1, month_len)
        };
        let nth = index / 7 + 1;
        let nth_last = -((len - 1 - index) / 7 + 1);
        self.by_weekday.iter().any(|picked| {
            picked.weekday.index() == weekday
                && picked.ordinal.is_none_or(|ordinal| {
                    let ordinal = i64::from(ordinal);
                    ordinal == nth || ordinal == nth_last
                })
        })
    }
}

/// The periods of a rule, numbered from the one holding its first date: day numbers `[start, end)`.
struct Periods {
    freq: Freq,
    interval: i64,
    first_day: i64,
    first_week: i64,
    first_month: i64,
    first_year: i64,
    week_start: i64,
}

impl Periods {
    fn new(rule: &Rule, first: Date) -> Self {
        let first_day = day_number(first);
        let week_start = rule.week_start.index();
        Self {
            freq: rule.freq,
            interval: i64::from(rule.interval.max(1)),
            first_day,
            first_week: week_of(first_day, week_start),
            first_month: i64::from(first.year()) * 12 + i64::from(first.month()) - 1,
            first_year: i64::from(first.year()),
            week_start,
        }
    }

    /// The period holding `day`, negative before the first.
    fn index_of(&self, day: i64) -> i64 {
        let units = match self.freq {
            Freq::Day => day - self.first_day,
            Freq::Week => (week_of(day, self.week_start) - self.first_week) / 7,
            Freq::Month => {
                let (year, month, _) = civil_from_days(day);
                year * 12 + month - 1 - self.first_month
            }
            Freq::Year => civil_from_days(day).0 - self.first_year,
        };
        units.div_euclid(self.interval)
    }

    /// Period `index`, cut to the calendar's dates (a week may cross its first or last); `None`
    /// wholly outside it.
    fn get(&self, index: i64) -> Option<Range<i64>> {
        let units = index.checked_mul(self.interval)?;
        let period = match self.freq {
            Freq::Day => {
                let start = self.first_day.checked_add(units)?;
                start..start + 1
            }
            Freq::Week => {
                let start = self.first_week.checked_add(units.checked_mul(7)?)?;
                start..start + 7
            }
            Freq::Month => {
                let month = self.first_month.checked_add(units)?;
                let (year, month) = (month.div_euclid(12), month.rem_euclid(12) + 1);
                if !YEARS.contains(&year) {
                    return None;
                }
                let start = days_from_civil(year, month, 1);
                start..start + days_in_month(year, month)
            }
            Freq::Year => {
                let year = self.first_year.checked_add(units)?;
                if !YEARS.contains(&year) {
                    return None;
                }
                days_from_civil(year, 1, 1)..days_from_civil(year + 1, 1, 1)
            }
        };
        let period = period.start.max(FIRST_DAY)..period.end.min(END_DAY);
        (!period.is_empty()).then_some(period)
    }
}

/// The years jiff's civil dates cover.
const YEARS: std::ops::RangeInclusive<i64> = -9999..=9999;
const FIRST_DAY: i64 = days_from_civil(-9999, 1, 1);
const END_DAY: i64 = days_from_civil(10_000, 1, 1);

/// Days since 1970-01-01 in the proleptic Gregorian calendar (Howard Hinnant's `days_from_civil`).
const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The inverse of [`days_from_civil`]: (year, month, day).
const fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

fn day_number(date: Date) -> i64 {
    days_from_civil(
        i64::from(date.year()),
        i64::from(date.month()),
        i64::from(date.day()),
    )
}

fn date_of(days: i64) -> Option<Date> {
    let (year, month, day) = civil_from_days(days);
    Date::new(
        i16::try_from(year).ok()?,
        i8::try_from(month).ok()?,
        i8::try_from(day).ok()?,
    )
    .ok()
}

/// Monday is 0; 1970-01-01 was a Thursday.
const fn weekday_of(days: i64) -> i64 {
    (days + 3).rem_euclid(7)
}

/// The first day of the week holding `days`.
const fn week_of(days: i64, week_start: i64) -> i64 {
    days - (weekday_of(days) - week_start).rem_euclid(7)
}

const fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests;
