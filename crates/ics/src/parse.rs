//! Components and properties to [`Calendar`].

use jiff::Timestamp;

use crate::error::ParseError;
use crate::lines::{self, Component, Line, Prop};
use crate::rrule::parse_rrule;
use crate::value::{parse_date, parse_date_time, parse_duration, unescape, utc_timestamp};
use crate::{
    Calendar, End, Event, Related, SkipReason, Skipped, Status, TimeValue, TimeZone, Trigger,
    XProperty,
};

/// Reads one `VCALENDAR` from UTF-8 text, with or without a byte-order mark. Fails only when the
/// text is not iCalendar at all, a line is malformed, or the file is past a size limit (lines,
/// components, nesting); a value that cannot be read becomes a [`Skipped`] note instead.
pub fn parse_bytes(bytes: &[u8]) -> Result<Calendar, ParseError> {
    parse_limited(bytes, lines::MAX_LINES).map(|(calendar, _)| calendar)
}

/// [`parse_bytes`] for text already in memory.
pub fn parse(text: &str) -> Result<Calendar, ParseError> {
    parse_bytes(text.as_bytes())
}

/// [`parse_bytes`] with at most `max_lines` content lines; also gives the number of lines read.
pub(crate) fn parse_limited(
    bytes: &[u8],
    max_lines: usize,
) -> Result<(Calendar, usize), ParseError> {
    let bytes = bytes.strip_prefix("\u{feff}".as_bytes()).unwrap_or(bytes);
    let lines = lines::unfold(bytes, max_lines)?;
    let root = lines::tree(&lines)?;
    Ok((calendar(&root, &lines), lines.len()))
}

/// What one component did not keep, and which single-valued properties it has read.
#[derive(Default)]
struct Notes<'p> {
    skipped: Vec<Skipped>,
    /// Only names of known single-valued properties, so it stays short.
    seen: Vec<&'p str>,
}

impl<'p> Notes<'p> {
    fn note(&mut self, prop: &Prop<'_>, reason: SkipReason) {
        self.skipped.push(Skipped {
            line: prop.line,
            property: prop.name.clone(),
            reason,
        });
    }

    fn seen(&self, name: &str) -> bool {
        self.seen.contains(&name)
    }

    /// Reads a single-valued property where it first appears, whether or not its value can be
    /// read; later ones are noted as repeated.
    fn once<T>(
        &mut self,
        slot: &mut Option<T>,
        prop: &'p Prop<'_>,
        read: impl FnOnce() -> Result<Option<T>, SkipReason>,
    ) {
        if self.seen(&prop.name) {
            self.note(prop, SkipReason::Repeated);
            return;
        }
        self.seen.push(&prop.name);
        match read() {
            Ok(value) => *slot = value,
            Err(reason) => self.note(prop, reason),
        }
    }
}

/// TEXT, with empty text read as absent.
fn text(prop: &Prop<'_>) -> Option<String> {
    Some(unescape(prop.value)).filter(|s| !s.is_empty())
}

fn calendar(root: &Component<'_>, lines: &[Line<'_>]) -> Calendar {
    let mut cal = Calendar::default();
    let mut notes = Notes::default();
    for prop in &root.props {
        match prop.name.as_str() {
            "PRODID" => notes.once(&mut cal.prod_id, prop, || Ok(text(prop))),
            "X-WR-CALNAME" => notes.once(&mut cal.name, prop, || Ok(text(prop))),
            "X-WR-TIMEZONE" => notes.once(&mut cal.time_zone, prop, || Ok(text(prop))),
            "VERSION" if prop.value == "2.0" => {}
            "VERSION" => notes.note(
                prop,
                SkipReason::Unsupported(format!("iCalendar version {}", prop.value)),
            ),
            "CALSCALE" if prop.value.eq_ignore_ascii_case("GREGORIAN") => {}
            "CALSCALE" => notes.note(
                prop,
                SkipReason::Unsupported(format!("the {} calendar", prop.value)),
            ),
            _ => notes.note(prop, SkipReason::NotUsed),
        }
    }
    cal.skipped = notes.skipped;
    for child in &root.children {
        match child.name.as_str() {
            "VEVENT" => cal.events.push(event(child)),
            "VTIMEZONE" => match time_zone(child, lines, &mut cal.skipped) {
                Some(zone) => cal.time_zones.push(zone),
                None => cal.skipped.push(component_note(
                    child,
                    SkipReason::Invalid("it has no TZID".into()),
                )),
            },
            _ => cal.skipped.push(component_note(child, SkipReason::NotUsed)),
        }
    }
    cal
}

fn component_note(component: &Component<'_>, reason: SkipReason) -> Skipped {
    Skipped {
        line: component.line,
        property: component.name.clone(),
        reason,
    }
}

/// The first `TZID` names the zone; any other is noted and left out of the definition.
fn time_zone(
    component: &Component<'_>,
    lines: &[Line<'_>],
    skipped: &mut Vec<Skipped>,
) -> Option<TimeZone> {
    let mut tzids = component.props.iter().filter(|p| p.name == "TZID");
    let tzid = tzids.next()?;
    let mut tzid_lines = vec![tzid.line];
    for repeated in tzids {
        tzid_lines.push(repeated.line);
        skipped.push(Skipped {
            line: repeated.line,
            property: repeated.name.clone(),
            reason: SkipReason::Repeated,
        });
    }
    let name = unescape(tzid.value);
    Some(TimeZone {
        iana: jiff::tz::db().get(&name).is_ok(),
        tzid: name,
        definition: lines[component.body.clone()]
            .iter()
            .filter(|line| !tzid_lines.contains(&line.no))
            .map(|line| line.text.clone().into_owned())
            .collect(),
    })
}

fn event(component: &Component<'_>) -> Event {
    let mut ev = Event::default();
    let mut notes = Notes::default();
    for prop in &component.props {
        match prop.name.as_str() {
            "UID" => notes.once(&mut ev.uid, prop, || Ok(text(prop))),
            "SUMMARY" => notes.once(&mut ev.summary, prop, || Ok(text(prop))),
            "DESCRIPTION" => notes.once(&mut ev.description, prop, || Ok(text(prop))),
            "LOCATION" => notes.once(&mut ev.location, prop, || Ok(text(prop))),
            "DTSTART" => notes.once(&mut ev.start, prop, || time_value(prop).map(Some)),
            "RECURRENCE-ID" => {
                if prop
                    .param("RANGE")
                    .is_some_and(|r| r.eq_ignore_ascii_case("THISANDFUTURE"))
                {
                    notes.note(
                        prop,
                        SkipReason::Unsupported("changing this and all later instances".into()),
                    );
                }
                notes.once(&mut ev.recurrence_id, prop, || time_value(prop).map(Some));
            }
            "DTEND" if notes.seen("DURATION") => notes.note(prop, end_twice()),
            "DURATION" if notes.seen("DTEND") => notes.note(prop, end_twice()),
            "DTEND" => notes.once(&mut ev.end, prop, || {
                time_value(prop).map(|t| Some(End::At(t)))
            }),
            "DURATION" => notes.once(&mut ev.end, prop, || {
                parse_duration(prop.value)
                    .map(|d| Some(End::Duration(d)))
                    .ok_or_else(|| invalid_duration(prop))
            }),
            "RRULE" => notes.once(&mut ev.rrule, prop, || {
                parse_rrule(prop.value)
                    .map(Some)
                    .map_err(SkipReason::Invalid)
            }),
            "EXDATE" => match time_values(prop) {
                Ok(values) => ev.exdates.extend(values),
                Err(reason) => notes.note(prop, reason),
            },
            "RDATE" => match time_values(prop) {
                Ok(values) => ev.rdates.extend(values),
                Err(reason) => notes.note(prop, reason),
            },
            "STATUS" => notes.once(&mut ev.status, prop, || status(prop).map(Some)),
            "SEQUENCE" => notes.once(&mut ev.sequence, prop, || {
                prop.value.parse().map(Some).map_err(|_| {
                    SkipReason::Invalid(format!("\"{}\" is not a whole number", prop.value))
                })
            }),
            "LAST-MODIFIED" => notes.once(&mut ev.last_modified, prop, || utc(prop).map(Some)),
            "DTSTAMP" => notes.once(&mut ev.dtstamp, prop, || utc(prop).map(Some)),
            name if name.starts_with("X-CALDR-") => ev.caldr.push(XProperty {
                name: prop.name.clone(),
                value: unescape(prop.value),
            }),
            _ => notes.note(prop, SkipReason::NotUsed),
        }
    }
    ev.skipped = notes.skipped;
    let mut first_alarm = true;
    for child in &component.children {
        if child.name != "VALARM" {
            ev.skipped.push(component_note(child, SkipReason::NotUsed));
        } else if first_alarm {
            first_alarm = false;
            alarm(child, &mut ev);
        } else {
            let reason = SkipReason::Unsupported("more than one reminder".into());
            ev.skipped.push(component_note(child, reason));
        }
    }
    ev
}

fn end_twice() -> SkipReason {
    SkipReason::Invalid("an event has either DTEND or DURATION, not both".into())
}

/// The first `VALARM`: its trigger is kept, whatever its action.
fn alarm(alarm: &Component<'_>, ev: &mut Event) {
    match trigger(alarm) {
        Ok(trigger) => ev.reminder = Some(trigger),
        Err(note) => ev.skipped.push(note),
    }
    let mut notes = Notes::default();
    for prop in &alarm.props {
        match prop.name.as_str() {
            "ACTION" if prop.value.eq_ignore_ascii_case("DISPLAY") => {}
            "ACTION" => notes.note(
                prop,
                SkipReason::Unsupported(format!("a reminder of kind {}", prop.value)),
            ),
            "DESCRIPTION" | "SUMMARY" | "TRIGGER" => {}
            _ => notes.note(prop, SkipReason::NotUsed),
        }
    }
    ev.skipped.append(&mut notes.skipped);
    for child in &alarm.children {
        ev.skipped.push(component_note(child, SkipReason::NotUsed));
    }
}

fn invalid_duration(prop: &Prop<'_>) -> SkipReason {
    SkipReason::Invalid(format!(
        "\"{}\" is not a duration such as PT30M",
        prop.value
    ))
}

/// A DATE or DATE-TIME value of `prop`, with its `VALUE` and `TZID` parameters.
fn time_value(prop: &Prop<'_>) -> Result<TimeValue, SkipReason> {
    let mut values = time_values(prop)?;
    match values.len() {
        1 => Ok(values.remove(0)),
        _ => Err(SkipReason::Invalid("expected one date or time".into())),
    }
}

/// A comma-separated list of DATE or DATE-TIME values sharing `prop`'s parameters.
fn time_values(prop: &Prop<'_>) -> Result<Vec<TimeValue>, SkipReason> {
    let value_type = prop.param("VALUE").map(str::to_ascii_uppercase);
    let tzid = prop.param("TZID");
    let date = match value_type.as_deref() {
        Some("DATE") => true,
        None | Some("DATE-TIME") => false,
        Some("PERIOD") => return Err(SkipReason::Unsupported("a list of periods".into())),
        Some(other) => {
            return Err(SkipReason::Invalid(format!(
                "VALUE={other} is not a date or time"
            )));
        }
    };
    prop.value
        .split(',')
        .map(|item| {
            if date || (value_type.is_none() && item.len() == 8) {
                return parse_date(item).map(TimeValue::Date).ok_or_else(|| {
                    SkipReason::Invalid(format!("\"{item}\" is not a date such as 20260314"))
                });
            }
            let parsed = parse_date_time(item).ok_or_else(|| bad_time(item))?;
            Ok(match (parsed.utc, tzid) {
                (true, _) => {
                    TimeValue::Utc(utc_timestamp(parsed.time).ok_or_else(|| bad_time(item))?)
                }
                (false, Some(tzid)) => TimeValue::Zoned {
                    tzid: tzid.to_owned(),
                    time: parsed.time,
                },
                (false, None) => TimeValue::Floating(parsed.time),
            })
        })
        .collect()
}

fn bad_time(item: &str) -> SkipReason {
    SkipReason::Invalid(format!("\"{item}\" is not a time such as 20260314T090000"))
}

/// A DATE-TIME that must be in UTC.
fn utc(prop: &Prop<'_>) -> Result<Timestamp, SkipReason> {
    parse_date_time(prop.value)
        .filter(|parsed| parsed.utc)
        .and_then(|parsed| utc_timestamp(parsed.time))
        .ok_or_else(|| {
            SkipReason::Invalid(format!(
                "\"{}\" is not a UTC time such as 20260314T090000Z",
                prop.value
            ))
        })
}

fn status(prop: &Prop<'_>) -> Result<Status, SkipReason> {
    match prop.value.to_ascii_uppercase().as_str() {
        "TENTATIVE" => Ok(Status::Tentative),
        "CONFIRMED" => Ok(Status::Confirmed),
        "CANCELLED" => Ok(Status::Cancelled),
        _ => Err(SkipReason::Invalid(format!(
            "\"{}\" is not TENTATIVE, CONFIRMED or CANCELLED",
            prop.value
        ))),
    }
}

/// The `TRIGGER` of a `VALARM`, when it is a duration.
fn trigger(alarm: &Component<'_>) -> Result<Trigger, Skipped> {
    let Some(prop) = alarm.props.iter().find(|p| p.name == "TRIGGER") else {
        return Err(component_note(
            alarm,
            SkipReason::Invalid("the reminder has no TRIGGER".into()),
        ));
    };
    let fail = |reason| Skipped {
        line: prop.line,
        property: prop.name.clone(),
        reason,
    };
    if prop
        .param("VALUE")
        .is_some_and(|v| v.eq_ignore_ascii_case("DATE-TIME"))
        || parse_date_time(prop.value).is_some()
    {
        return Err(fail(SkipReason::Unsupported(
            "a reminder at a fixed time".into(),
        )));
    }
    let offset = parse_duration(prop.value).ok_or_else(|| fail(invalid_duration(prop)))?;
    let related = match prop.param("RELATED") {
        Some(related) if related.eq_ignore_ascii_case("END") => Related::End,
        _ => Related::Start,
    };
    Ok(Trigger { offset, related })
}
