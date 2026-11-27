//! Value types (RFC 5545 §3.3): DATE, DATE-TIME, DURATION and TEXT, both ways.

use std::fmt::Write as _;

use jiff::civil::{Date, DateTime};
use jiff::tz::Offset;
use jiff::{Span, SpanFieldwise, Timestamp};

/// A DATE-TIME as written: wall-clock time and whether it ended in `Z`.
pub(crate) struct ParsedDateTime {
    pub time: DateTime,
    pub utc: bool,
}

fn digits(s: &str) -> Option<i16> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// `YYYYMMDD`.
pub(crate) fn parse_date(s: &str) -> Option<Date> {
    if s.len() != 8 {
        return None;
    }
    let year = digits(s.get(0..4)?)?;
    let month = i8::try_from(digits(s.get(4..6)?)?).ok()?;
    let day = i8::try_from(digits(s.get(6..8)?)?).ok()?;
    Date::new(year, month, day).ok()
}

/// `YYYYMMDDTHHMMSS` with an optional trailing `Z`.
pub(crate) fn parse_date_time(s: &str) -> Option<ParsedDateTime> {
    // Byte offsets below are only character boundaries in ASCII text.
    if !s.is_ascii() {
        return None;
    }
    let (s, utc) = match s.strip_suffix(['Z', 'z']) {
        Some(rest) => (rest, true),
        None => (s, false),
    };
    if s.len() != 15 || !s[8..9].eq_ignore_ascii_case("T") {
        return None;
    }
    let date = parse_date(&s[..8])?;
    let hour = i8::try_from(digits(s.get(9..11)?)?).ok()?;
    let minute = i8::try_from(digits(s.get(11..13)?)?).ok()?;
    let second = i8::try_from(digits(s.get(13..15)?)?).ok()?;
    let time = jiff::civil::Time::new(hour, minute, second, 0).ok()?;
    Some(ParsedDateTime {
        time: date.to_datetime(time),
        utc,
    })
}

pub(crate) fn utc_timestamp(time: DateTime) -> Option<Timestamp> {
    Offset::UTC.to_timestamp(time).ok()
}

pub(crate) fn format_date(date: Date) -> String {
    format!("{:04}{:02}{:02}", date.year(), date.month(), date.day())
}

pub(crate) fn format_date_time(time: DateTime) -> String {
    format!(
        "{}T{:02}{:02}{:02}",
        format_date(time.date()),
        time.hour(),
        time.minute(),
        time.second()
    )
}

pub(crate) fn format_utc(timestamp: Timestamp) -> String {
    format!("{}Z", format_date_time(Offset::UTC.to_datetime(timestamp)))
}

/// `[+-]P…`: weeks, or days and hours, minutes, seconds, in either case. Years, months and
/// fractions are not part of the iCalendar grammar and are refused.
pub(crate) fn parse_duration(s: &str) -> Option<SpanFieldwise> {
    let s = s.to_ascii_uppercase();
    let body = s.strip_prefix(['+', '-']).unwrap_or(&s);
    // jiff also reads its friendly format ("30m") and fractions ("PT1.5H"); iCalendar has neither.
    let designators_only = body
        .bytes()
        .all(|b| b.is_ascii_digit() || b"PWDTHMS".contains(&b));
    if !body.starts_with('P') || !designators_only {
        return None;
    }
    let span: Span = s.parse().ok()?;
    (span.get_years() == 0 && span.get_months() == 0).then_some(span.fieldwise())
}

pub(crate) fn format_duration(duration: SpanFieldwise) -> String {
    let span = duration.0;
    let mut out = String::new();
    if span.is_negative() {
        out.push('-');
    }
    out.push('P');
    let span = span.abs();
    let weeks = i64::from(span.get_weeks());
    let days = i64::from(span.get_days());
    let (hours, minutes, seconds) = (
        i64::from(span.get_hours()),
        span.get_minutes(),
        span.get_seconds(),
    );
    if weeks != 0 && days == 0 && hours == 0 && minutes == 0 && seconds == 0 {
        let _ = write!(out, "{weeks}W");
        return out;
    }
    let days = weeks * 7 + days;
    if days != 0 {
        let _ = write!(out, "{days}D");
    }
    if hours != 0 || minutes != 0 || seconds != 0 || days == 0 {
        out.push('T');
        if hours != 0 {
            let _ = write!(out, "{hours}H");
        }
        if minutes != 0 {
            let _ = write!(out, "{minutes}M");
        }
        if seconds != 0 || (hours == 0 && minutes == 0) {
            let _ = write!(out, "{seconds}S");
        }
    }
    out
}

/// Undoes TEXT escaping: `\\`, `\;`, `\,`, `\n` and `\N`. An unknown escape keeps its character.
pub(crate) fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// TEXT escaping; line breaks of any kind become `\n`.
pub(crate) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {
                if chars.peek() != Some(&'\n') {
                    out.push_str("\\n");
                }
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests;
