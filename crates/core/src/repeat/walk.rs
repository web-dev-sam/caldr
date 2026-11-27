//! The engine: walking a series' occurrences as day numbers, jumping straight to a window.

use std::ops::Range;

use jiff::civil::Date;

use super::civil::{
    END_DAY, FIRST_DAY, YEARS, civil_from_days, day_number, days_from_civil, days_in_month,
    week_of, weekday_of,
};
use super::{ByWeekday, End, Freq, Repeat, Rule};

/// Calls `visit` with the day number of every occurrence starting in `window` (day numbers), in
/// order, until it returns false. A rule's first date always counts as its first occurrence, even
/// under an `Until` before it; a `Count` is counted from there, and an `Until` date is inclusive.
pub(super) fn walk(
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
