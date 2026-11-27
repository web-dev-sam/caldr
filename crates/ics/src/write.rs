//! [`Calendar`] to iCalendar text.

use crate::value::{escape, format_date, format_date_time, format_duration, format_utc};
use crate::{Calendar, End, Event, Related, Status, TimeValue, Trigger};

/// Content lines are folded to at most this many octets, line break excluded.
const FOLD_AT: usize = 75;

/// Writes a calendar as iCalendar text: CRLF line ends, lines folded at 75 octets on character
/// boundaries, TEXT escaped, `PRODID:-//caldr//EN`. [`TimeZone::iana`](crate::TimeZone::iana)
/// and every `skipped` list are not written.
#[must_use]
pub fn write(calendar: &Calendar) -> String {
    let mut out = Out(String::new());
    out.line("BEGIN:VCALENDAR");
    out.line("VERSION:2.0");
    out.line("PRODID:-//caldr//EN");
    out.line("CALSCALE:GREGORIAN");
    out.text("X-WR-CALNAME", calendar.name.as_deref());
    out.text("X-WR-TIMEZONE", calendar.time_zone.as_deref());
    for zone in &calendar.time_zones {
        out.line("BEGIN:VTIMEZONE");
        out.text("TZID", Some(&zone.tzid));
        for line in &zone.definition {
            out.line(line);
        }
        out.line("END:VTIMEZONE");
    }
    for event in &calendar.events {
        out.event(event);
    }
    out.line("END:VCALENDAR");
    out.0
}

struct Out(String);

impl Out {
    /// Appends one content line, folded.
    fn line(&mut self, line: &str) {
        let mut rest = line;
        let mut room = FOLD_AT;
        while rest.len() > room {
            let mut cut = room;
            while !rest.is_char_boundary(cut) {
                cut -= 1;
            }
            self.0.push_str(&rest[..cut]);
            self.0.push_str("\r\n ");
            rest = &rest[cut..];
            // The leading space of a continuation counts.
            room = FOLD_AT - 1;
        }
        self.0.push_str(rest);
        self.0.push_str("\r\n");
    }

    fn text(&mut self, name: &str, value: Option<&str>) {
        if let Some(value) = value {
            self.line(&format!("{name}:{}", escape(value)));
        }
    }

    fn time(&mut self, name: &str, value: &TimeValue) {
        self.times(name, std::slice::from_ref(value));
    }

    /// One line per run of values written with the same parameters.
    fn times(&mut self, name: &str, values: &[TimeValue]) {
        for run in values.chunk_by(|a, b| params(a) == params(b)) {
            let items: Vec<String> = run.iter().map(time_text).collect();
            self.line(&format!("{name}{}:{}", params(&run[0]), items.join(",")));
        }
    }

    fn event(&mut self, event: &Event) {
        self.line("BEGIN:VEVENT");
        self.text("UID", event.uid.as_deref());
        if let Some(stamp) = event.dtstamp {
            self.line(&format!("DTSTAMP:{}", format_utc(stamp)));
        }
        if let Some(id) = &event.recurrence_id {
            self.time("RECURRENCE-ID", id);
        }
        if let Some(start) = &event.start {
            self.time("DTSTART", start);
        }
        match &event.end {
            Some(End::At(end)) => self.time("DTEND", end),
            Some(End::Duration(duration)) => {
                self.line(&format!("DURATION:{}", format_duration(*duration)));
            }
            None => {}
        }
        if let Some(rule) = &event.rrule {
            self.line(&format!("RRULE:{rule}"));
        }
        self.times("EXDATE", &event.exdates);
        self.times("RDATE", &event.rdates);
        self.text("SUMMARY", event.summary.as_deref());
        self.text("DESCRIPTION", event.description.as_deref());
        self.text("LOCATION", event.location.as_deref());
        if let Some(status) = event.status {
            self.line(match status {
                Status::Tentative => "STATUS:TENTATIVE",
                Status::Confirmed => "STATUS:CONFIRMED",
                Status::Cancelled => "STATUS:CANCELLED",
            });
        }
        if let Some(sequence) = event.sequence {
            self.line(&format!("SEQUENCE:{sequence}"));
        }
        if let Some(modified) = event.last_modified {
            self.line(&format!("LAST-MODIFIED:{}", format_utc(modified)));
        }
        for property in &event.caldr {
            self.text(&property.name, Some(&property.value));
        }
        if let Some(trigger) = event.reminder {
            self.alarm(trigger);
        }
        self.line("END:VEVENT");
    }

    fn alarm(&mut self, trigger: Trigger) {
        self.line("BEGIN:VALARM");
        self.line("ACTION:DISPLAY");
        self.line("DESCRIPTION:Reminder");
        let related = match trigger.related {
            Related::Start => "",
            Related::End => ";RELATED=END",
        };
        self.line(&format!(
            "TRIGGER{related}:{}",
            format_duration(trigger.offset)
        ));
        self.line("END:VALARM");
    }
}

/// The parameters a value is written with: `;VALUE=DATE`, `;TZID=…` or none.
fn params(value: &TimeValue) -> String {
    match value {
        TimeValue::Date(_) => ";VALUE=DATE".to_owned(),
        TimeValue::Floating(_) | TimeValue::Utc(_) => String::new(),
        TimeValue::Zoned { tzid, .. } => {
            // A parameter value cannot hold a double quote, and must be quoted to hold `:;,`.
            let tzid = tzid.replace('"', "");
            if tzid.contains([':', ';', ',']) {
                format!(";TZID=\"{tzid}\"")
            } else {
                format!(";TZID={tzid}")
            }
        }
    }
}

fn time_text(value: &TimeValue) -> String {
    match value {
        TimeValue::Date(date) => format_date(*date),
        TimeValue::Floating(time) | TimeValue::Zoned { time, .. } => format_date_time(*time),
        TimeValue::Utc(timestamp) => format_utc(*timestamp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_at_75_octets_without_splitting_characters() {
        let mut out = Out(String::new());
        let long = format!("SUMMARY:{}", "äöü€😀".repeat(20));
        out.line(&long);
        let physical: Vec<&str> = out.0.split("\r\n").filter(|l| !l.is_empty()).collect();
        assert!(physical.len() > 1);
        assert!(physical.iter().all(|l| l.len() <= FOLD_AT), "{physical:?}");
        assert!(physical[1..].iter().all(|l| l.starts_with(' ')));
        let unfolded: String = physical
            .iter()
            .enumerate()
            .map(|(i, l)| if i == 0 { *l } else { &l[1..] })
            .collect();
        assert_eq!(unfolded, long);
    }

    #[test]
    fn short_lines_are_not_folded() {
        let mut out = Out(String::new());
        let exact = format!("X:{}", "a".repeat(FOLD_AT - 2));
        out.line(&exact);
        assert_eq!(out.0, format!("{exact}\r\n"));
    }
}
