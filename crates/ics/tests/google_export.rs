//! A synthetic Google Calendar export: two calendars, read on their own and from a zip, written
//! back and read again.

use std::io::{Cursor, Write as _};

use caldr_ics::{
    Calendar, End, Event, Freq, MemberError, ParseError, Problem, Related, RuleEnd, SkipReason,
    Skipped, Status, TimeValue, Until, WeekdayNum, ZipError, parse, parse_bytes, read_zip, write,
};
use jiff::ToSpan;
use jiff::civil::{Weekday, date};
use jiff::tz::Offset;
use zip::write::SimpleFileOptions;

const PERSONAL_NAME: &str = "you@gmail.com.ics";
const PERSONAL: &str = include_str!("data/you@gmail.com.ics");
const KIDS_NAME: &str = "c_8f3a0e1b2c@group.calendar.google.com.ics";
const KIDS: &str = include_str!("data/c_8f3a0e1b2c@group.calendar.google.com.ics");

fn berlin(year: i16, month: i8, day: i8, hour: i8, minute: i8) -> TimeValue {
    TimeValue::Zoned {
        tzid: "Europe/Berlin".into(),
        time: date(year, month, day).at(hour, minute, 0, 0),
    }
}

#[expect(clippy::unwrap_used, reason = "test helper: every date here is valid")]
fn utc(year: i16, month: i8, day: i8, hour: i8, minute: i8, second: i8) -> jiff::Timestamp {
    Offset::UTC
        .to_timestamp(date(year, month, day).at(hour, minute, second, 0))
        .unwrap()
}

fn by_summary<'a>(calendar: &'a Calendar, summary: &str) -> Vec<&'a Event> {
    calendar
        .events
        .iter()
        .filter(|e| e.summary.as_deref() == Some(summary))
        .collect()
}

fn skipped_names(skipped: &[Skipped]) -> Vec<&str> {
    skipped.iter().map(|s| s.property.as_str()).collect()
}

#[test]
fn reads_the_personal_calendar() {
    let cal = parse(PERSONAL).unwrap();
    assert_eq!(
        cal.prod_id.as_deref(),
        Some("-//Google Inc//Google Calendar 70.9054//EN")
    );
    assert_eq!(cal.name.as_deref(), Some("Personal"));
    assert_eq!(cal.time_zone.as_deref(), Some("Europe/Berlin"));
    assert_eq!(cal.time_zones.len(), 1);
    assert_eq!(cal.time_zones[0].tzid, "Europe/Berlin");
    assert!(cal.time_zones[0].iana);
    assert_eq!(
        cal.time_zones[0].definition[0],
        "X-LIC-LOCATION:Europe/Berlin"
    );
    assert_eq!(cal.time_zones[0].definition.len(), 15);
    assert_eq!(skipped_names(&cal.skipped), ["METHOD", "X-WR-CALDESC"]);
    assert_eq!(cal.events.len(), 7);

    // The changed and the cancelled instance come before their series.
    let yoga = by_summary(&cal, "Yoga");
    let [moved, cancelled, series] = yoga.as_slice() else {
        panic!("three Yoga events: {yoga:?}");
    };
    assert_eq!(moved.uid, series.uid);
    assert_eq!(moved.recurrence_id, Some(berlin(2026, 2, 11, 18, 30)));
    assert_eq!(moved.start, Some(berlin(2026, 2, 12, 19, 0)));
    assert_eq!(moved.description, None);
    assert_eq!(moved.sequence, Some(1));
    assert_eq!(moved.last_modified, Some(utc(2026, 2, 9, 12, 0, 0)));
    assert_eq!(cancelled.status, Some(Status::Cancelled));
    assert_eq!(cancelled.recurrence_id, Some(berlin(2026, 3, 4, 18, 30)));

    let rule = series.rrule.as_ref().unwrap();
    assert_eq!(rule.freq, Freq::Weekly);
    assert_eq!(rule.week_start, Some(Weekday::Sunday));
    assert_eq!(
        rule.end,
        Some(RuleEnd::Until(Until::Utc(utc(2026, 6, 30, 21, 59, 59))))
    );
    let mo_we: Vec<_> = [Weekday::Monday, Weekday::Wednesday]
        .map(|weekday| WeekdayNum {
            ordinal: None,
            weekday,
        })
        .into();
    assert_eq!(rule.by_day, mo_we);
    assert_eq!(
        series.exdates,
        [
            berlin(2026, 4, 6, 18, 30),
            berlin(2026, 5, 25, 18, 30),
            berlin(2026, 4, 8, 18, 30)
        ]
    );
    assert_eq!(
        series.description.as_deref(),
        Some(
            "Bring a mat, water and the 10-class card. Room 2 on the first floor; ring twice.\n\
             Cancel by phone if you can't make it."
        )
    );
    assert_eq!(series.end, Some(End::At(berlin(2026, 1, 5, 19, 30))));
    let reminder = series.reminder.unwrap();
    assert_eq!(reminder.offset, (-30).minutes().fieldwise());
    assert_eq!(reminder.related, Related::Start);
    assert_eq!(
        skipped_names(&series.skipped),
        ["CREATED", "TRANSP", "X-GOOGLE-CONFERENCE", "VALARM"]
    );
    let extra_alarm = series.skipped.last().unwrap();
    let second_alarm = PERSONAL.lines().position(|l| l == "ACTION:EMAIL").unwrap();
    assert_eq!(extra_alarm.line, second_alarm);
    assert_eq!(
        extra_alarm.reason,
        SkipReason::Unsupported("more than one reminder".into())
    );
}

#[test]
fn reads_the_personal_calendars_other_events() {
    let cal = parse(PERSONAL).unwrap();
    let drinks = by_summary(&cal, "Team drinks")[0];
    let rule = drinks.rrule.as_ref().unwrap();
    assert_eq!(rule.freq, Freq::Monthly);
    assert_eq!(rule.end, Some(RuleEnd::Count(6)));
    assert_eq!(
        rule.by_day,
        [WeekdayNum {
            ordinal: Some(-1),
            weekday: Weekday::Friday
        }]
    );
    assert_eq!(
        (drinks.description.as_ref(), drinks.location.as_ref()),
        (None, None)
    );
    assert_eq!(drinks.reminder.unwrap().offset, (-30).minutes().fieldwise());

    let birthday = by_summary(&cal, "Anna's birthday")[0];
    assert_eq!(birthday.rrule.as_ref().unwrap().freq, Freq::Yearly);
    assert_eq!(birthday.start, Some(TimeValue::Date(date(2026, 3, 14))));
    assert_eq!(birthday.reminder.unwrap().offset, (-1).day().fieldwise());

    let dentist = &cal.events[5];
    assert_eq!(
        dentist.summary.as_deref(),
        Some(
            "Zahnärztin Dr. Müller – Kontrolle und professionelle Zahnreinigung (bitte Versichertenkarte mitbringen)"
        )
    );
    assert_eq!(
        dentist.start,
        Some(TimeValue::Utc(utc(2026, 11, 26, 8, 0, 0)))
    );
    assert_eq!(
        dentist.location.as_deref(),
        Some("Hauptstraße 5, 10827 Berlin")
    );
    assert!(skipped_names(&dentist.skipped).contains(&"GEO"));

    let trip = by_summary(&cal, "Trip to the coast")[0];
    assert_eq!(trip.start, Some(TimeValue::Date(date(2026, 7, 20))));
    assert_eq!(trip.end, Some(End::At(TimeValue::Date(date(2026, 7, 25)))));
    assert_eq!(trip.rrule, None);
}

#[test]
fn reads_the_kids_calendar() {
    let cal = parse(KIDS).unwrap();
    assert_eq!(cal.name.as_deref(), Some("Kids"));
    let zones: Vec<_> = cal
        .time_zones
        .iter()
        .map(|z| (z.tzid.as_str(), z.iana))
        .collect();
    assert_eq!(
        zones,
        [("Europe/Berlin", true), ("W. Europe Standard Time", false)]
    );
    assert_eq!(skipped_names(&cal.skipped), ["METHOD", "VTODO"]);

    let swimming = by_summary(&cal, "Swimming")[0].rrule.as_ref().unwrap();
    assert_eq!(
        (swimming.interval, swimming.week_start),
        (2, Some(Weekday::Sunday))
    );

    let parents = by_summary(&cal, "Parents' evening")[0]
        .rrule
        .as_ref()
        .unwrap();
    assert_eq!(parents.freq, Freq::Monthly);
    assert_eq!(
        parents.by_day,
        [WeekdayNum {
            ordinal: Some(2),
            weekday: Weekday::Tuesday
        }]
    );
    assert_eq!(
        parents.end,
        Some(RuleEnd::Until(Until::Utc(utc(2026, 12, 31, 22, 59, 59))))
    );

    let pocket = by_summary(&cal, "Pocket money")[0].rrule.as_ref().unwrap();
    assert_eq!(pocket.by_month_day, [-1]);

    let school = by_summary(&cal, "School run")[0];
    assert_eq!(
        school.start,
        Some(TimeValue::Zoned {
            tzid: "W. Europe Standard Time".into(),
            time: date(2026, 4, 15).at(8, 0, 0, 0)
        })
    );
    assert_eq!(school.end, Some(End::Duration(45.minutes().fieldwise())));
    let rule = school.rrule.as_ref().unwrap();
    assert_eq!(rule.unsupported.len(), 1);
    assert_eq!(
        (
            rule.unsupported[0].name.as_str(),
            rule.unsupported[0].value.as_str()
        ),
        ("BYHOUR", "8")
    );
    assert_eq!(
        skipped_names(&school.skipped),
        ["X-MICROSOFT-CDO-BUSYSTATUS"]
    );
}

/// What writing keeps: everything but the skipped notes and the source's PRODID.
fn written_back(calendar: &Calendar) -> Calendar {
    let mut kept = calendar.clone();
    kept.prod_id = Some("-//caldr//EN".into());
    kept.skipped.clear();
    for event in &mut kept.events {
        event.skipped.clear();
    }
    kept
}

#[test]
fn writing_and_reading_again_gives_the_same_calendars() {
    for source in [PERSONAL, KIDS] {
        let first = parse(source).unwrap();
        let text = write(&first);
        assert!(text.ends_with("END:VCALENDAR\r\n"));
        assert!(
            text.split("\r\n")
                .all(|line| line.len() <= 75 && !line.contains('\n'))
        );
        assert!(text.contains("PRODID:-//caldr//EN\r\nCALSCALE:GREGORIAN\r\n"));
        let second = parse(&text).unwrap();
        assert_eq!(second, written_back(&first));
        assert_eq!(write(&second), text);
    }
}

#[test]
fn lists_and_alarms_are_written_in_standard_form() {
    let text = write(&parse(PERSONAL).unwrap());
    assert!(
        text.contains(
            "EXDATE;TZID=Europe/Berlin:20260406T183000,20260525T183000,20260408T183000\r\n"
        )
    );
    assert!(text.contains("RRULE:FREQ=WEEKLY;UNTIL=20260630T215959Z;BYDAY=MO,WE;WKST=SU\r\n"));
    assert!(
        text.contains(
            "BEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:Reminder\r\nTRIGGER:-PT30M\r\n"
        )
    );
    assert!(text.contains("DTSTART;VALUE=DATE:20260720\r\n"));
    assert!(text.contains("LOCATION:Hauptstraße 5\\, 10827 Berlin\r\n"));
}

#[test]
fn long_utf8_lines_fold_on_character_boundaries() {
    let summary = "Café ☕ – Geburtstag 🎂 ".repeat(12);
    let calendar = Calendar {
        events: vec![Event {
            uid: Some("long@example.com".into()),
            summary: Some(summary.clone()),
            description: Some(format!("{summary}\nzweite Zeile; mit, Zeichen\\")),
            start: Some(TimeValue::Floating(date(2026, 11, 26).at(9, 0, 0, 0))),
            ..Event::default()
        }],
        ..Calendar::default()
    };
    let text = write(&calendar);
    let lines: Vec<&str> = text.split("\r\n").collect();
    assert!(lines.iter().all(|line| line.len() <= 75), "{lines:?}");
    assert!(lines.iter().filter(|line| line.starts_with(' ')).count() > 4);
    assert_eq!(parse(&text).unwrap(), written_back(&calendar));
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    zip_with(files, zip::CompressionMethod::Deflated)
}

#[expect(
    clippy::unwrap_used,
    reason = "test helper: writing to memory cannot fail"
)]
fn zip_with(files: &[(&str, &[u8])], method: zip::CompressionMethod) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(method);
    for (name, bytes) in files {
        if name.ends_with('/') {
            writer.add_directory(*name, options).unwrap();
        } else {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn reads_every_calendar_in_the_export_zip() {
    let bytes = zip_of(&[
        ("export/", b""),
        (PERSONAL_NAME, PERSONAL.as_bytes()),
        ("__MACOSX/._you@gmail.com.ics", b"\0\x05\x16\x07"),
        ("README.txt", b"not a calendar"),
        (KIDS_NAME, KIDS.replace('\n', "\r\n").as_bytes()),
    ]);
    let members = read_zip(&bytes).unwrap();
    let names: Vec<_> = members.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, [PERSONAL_NAME, KIDS_NAME]);
    assert_eq!(
        members[0].calendar.as_ref().unwrap(),
        &parse(PERSONAL).unwrap()
    );
    assert_eq!(members[1].calendar.as_ref().unwrap(), &parse(KIDS).unwrap());
}

#[test]
fn a_bad_calendar_in_a_zip_fails_alone() {
    let bytes = zip_of(&[
        (
            "broken.ics",
            b"BEGIN:VCALENDAR\r\nSUMMARY\r\nEND:VCALENDAR\r\n",
        ),
        (
            "latin1.ics",
            b"BEGIN:VCALENDAR\r\nSUMMARY:Caf\xe9\r\nEND:VCALENDAR\r\n",
        ),
        (KIDS_NAME, KIDS.as_bytes()),
    ]);
    let members = read_zip(&bytes).unwrap();
    assert!(matches!(
        &members[0].calendar,
        Err(MemberError::Parse(ParseError::Malformed {
            line: 2,
            problem: Problem::MissingColon
        }))
    ));
    assert!(matches!(
        &members[1].calendar,
        Err(MemberError::Parse(ParseError::NotUtf8 { line: 2 }))
    ));
    assert!(members[2].calendar.is_ok());
    assert_eq!(
        members[1].calendar.as_ref().unwrap_err().to_string(),
        "line 2 is not UTF-8 text"
    );
}

#[test]
fn refuses_what_is_not_a_zip_of_calendars() {
    assert!(matches!(
        read_zip(PERSONAL.as_bytes()),
        Err(ZipError::Unreadable(_))
    ));
    assert!(matches!(
        read_zip(b"PK\x03\x04truncated"),
        Err(ZipError::Unreadable(_))
    ));
    let no_calendars = zip_of(&[("notes.txt", b"hello")]);
    assert!(matches!(
        read_zip(&no_calendars),
        Err(ZipError::NoCalendars)
    ));
}

#[test]
fn refuses_zips_storing_one_file_under_several_names() {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file(KIDS_NAME, SimpleFileOptions::default())
        .unwrap();
    writer.write_all(KIDS.as_bytes()).unwrap();
    writer.shallow_copy_file(KIDS_NAME, "copy.ics").unwrap();
    let bytes = writer.finish().unwrap().into_inner();
    assert!(matches!(read_zip(&bytes), Err(ZipError::Overlapping)));
}

#[test]
fn unpacked_bytes_are_budgeted_across_all_files() {
    // Each file alone is within the budget; both together are not. Stored, to keep the test fast.
    let filler = vec![b'X'; 40 * 1024 * 1024];
    let bytes = zip_with(
        &[("a.ics", &filler), ("b.ics", &filler)],
        zip::CompressionMethod::Stored,
    );
    assert!(matches!(read_zip(&bytes), Err(ZipError::TooLarge { .. })));
    let one = zip_with(&[("a.ics", &filler)], zip::CompressionMethod::Stored);
    assert!(matches!(
        read_zip(&one).unwrap()[0].calendar,
        Err(MemberError::Parse(ParseError::Malformed {
            problem: Problem::NotACalendar,
            ..
        }))
    ));
}

#[test]
fn lines_are_budgeted_across_all_files() {
    // 1.2 million lines each: either file alone reads, both together are past the budget.
    let big = format!(
        "BEGIN:VCALENDAR\n{}END:VCALENDAR\n",
        "X:1\n".repeat(1_200_000)
    );
    let one = zip_of(&[("a.ics", big.as_bytes())]);
    assert_eq!(
        read_zip(&one).unwrap()[0]
            .calendar
            .as_ref()
            .unwrap()
            .skipped
            .len(),
        1_200_000
    );
    let two = zip_of(&[("a.ics", big.as_bytes()), ("b.ics", big.as_bytes())]);
    assert!(matches!(read_zip(&two), Err(ZipError::TooLarge { .. })));
}

#[test]
fn refuses_text_that_is_not_a_calendar() {
    assert_eq!(
        parse("hello\nworld"),
        Err(ParseError::Malformed {
            line: 1,
            problem: Problem::NotACalendar
        })
    );
    let unclosed = PERSONAL.replacen("END:VEVENT\n", "", 1);
    assert_eq!(
        parse(&unclosed).unwrap_err().to_string(),
        format!(
            "line {}: END:VCALENDAR where END:VEVENT was expected",
            PERSONAL.lines().count() - 1
        )
    );
    let bom = format!("\u{feff}{KIDS}");
    assert_eq!(parse_bytes(bom.as_bytes()).unwrap(), parse(KIDS).unwrap());
}

#[test]
fn values_that_cannot_be_read_are_noted_not_fatal() {
    let text = "BEGIN:VCALENDAR\n\
                BEGIN:VEVENT\n\
                UID:a\n\
                UID:b\n\
                DTSTART:2026-03-14\n\
                DTEND;VALUE=DATE:20260315\n\
                DURATION:PT1H\n\
                STATUS:MAYBE\n\
                RRULE:FREQ=FORTNIGHTLY\n\
                RDATE;VALUE=PERIOD:20260101T090000Z/PT1H\n\
                RECURRENCE-ID;RANGE=THISANDFUTURE:20260101T090000Z\n\
                LAST-MODIFIED:20260101T090000\n\
                BEGIN:VALARM\n\
                TRIGGER;VALUE=DATE-TIME:20260101T080000Z\n\
                REPEAT:2\n\
                END:VALARM\n\
                END:VEVENT\n\
                END:VCALENDAR\n";
    let event = &parse(text).unwrap().events[0];
    assert_eq!(event.uid.as_deref(), Some("a"));
    assert_eq!(event.start, None);
    assert_eq!(event.end, Some(End::At(TimeValue::Date(date(2026, 3, 15)))));
    assert_eq!(
        event.recurrence_id,
        Some(TimeValue::Utc(utc(2026, 1, 1, 9, 0, 0)))
    );
    assert_eq!(event.reminder, None);
    let notes: Vec<_> = event
        .skipped
        .iter()
        .map(|s| (s.line, s.property.as_str(), s.reason.to_string()))
        .collect();
    assert_eq!(
        notes,
        [
            (4, "UID", "it appears more than once; only the first one is read".to_owned()),
            (5, "DTSTART", "its value is not valid: \"2026-03-14\" is not a time such as 20260314T090000".to_owned()),
            (7, "DURATION", "its value is not valid: an event has either DTEND or DURATION, not both".to_owned()),
            (8, "STATUS", "its value is not valid: \"MAYBE\" is not TENTATIVE, CONFIRMED or CANCELLED".to_owned()),
            (9, "RRULE", "its value is not valid: FREQ has \"FORTNIGHTLY\"".to_owned()),
            (10, "RDATE", "a list of periods is not supported".to_owned()),
            (11, "RECURRENCE-ID", "changing this and all later instances is not supported".to_owned()),
            (12, "LAST-MODIFIED", "its value is not valid: \"20260101T090000\" is not a UTC time such as 20260314T090000Z".to_owned()),
            (14, "TRIGGER", "a reminder at a fixed time is not supported".to_owned()),
            (15, "REPEAT", "caldr does not use it".to_owned()),
        ]
    );
}

#[test]
fn the_first_of_a_single_valued_property_wins_even_when_invalid() {
    let text = [
        "BEGIN:VCALENDAR",
        "BEGIN:VTIMEZONE",
        "TZID:Europe/Berlin",
        "TZID:Europe/Paris",
        "BEGIN:STANDARD",
        "TZOFFSETFROM:+0100",
        "TZOFFSETTO:+0100",
        "DTSTART:19701025T030000",
        "END:STANDARD",
        "END:VTIMEZONE",
        "BEGIN:VEVENT",
        "DTSTART:bad",
        "DTSTART:20260101T090000Z",
        "DTEND:20260101T100000Z",
        "DTEND:20260101T110000Z",
        "DESCRIPTION:",
        "DESCRIPTION:second",
        "BEGIN:VALARM",
        "ACTION:EMAIL",
        "TRIGGER:-PT10M",
        "BEGIN:X-NESTED",
        "END:X-NESTED",
        "END:VALARM",
        "END:VEVENT",
        "END:VCALENDAR",
    ]
    .join("\r\n");
    let cal = parse(&text).unwrap();
    let event = &cal.events[0];
    assert_eq!(event.start, None);
    assert_eq!(
        event.end,
        Some(End::At(TimeValue::Utc(utc(2026, 1, 1, 10, 0, 0))))
    );
    assert_eq!(event.description, None);
    assert_eq!(event.reminder.unwrap().offset, (-10).minutes().fieldwise());
    let notes: Vec<_> = event
        .skipped
        .iter()
        .map(|s| (s.line, s.property.as_str(), s.reason.clone()))
        .collect();
    let invalid_start = SkipReason::Invalid("\"bad\" is not a time such as 20260314T090000".into());
    assert_eq!(
        notes,
        [
            (12, "DTSTART", invalid_start),
            (13, "DTSTART", SkipReason::Repeated),
            (15, "DTEND", SkipReason::Repeated),
            (17, "DESCRIPTION", SkipReason::Repeated),
            (
                19,
                "ACTION",
                SkipReason::Unsupported("a reminder of kind EMAIL".into())
            ),
            (21, "X-NESTED", SkipReason::NotUsed),
        ]
    );

    // A second TZID is noted and not written back.
    assert_eq!(cal.time_zones[0].tzid, "Europe/Berlin");
    assert!(
        cal.time_zones[0]
            .definition
            .iter()
            .all(|line| !line.starts_with("TZID"))
    );
    assert_eq!(
        cal.skipped,
        [Skipped {
            line: 4,
            property: "TZID".into(),
            reason: SkipReason::Repeated
        }]
    );
    assert_eq!(write(&cal).matches("TZID:").count(), 1);
}

#[test]
fn hostile_dates_and_nesting_are_refused_without_panicking() {
    let event = |dtstart: &str| {
        format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:{dtstart}\nEND:VEVENT\nEND:VCALENDAR\n")
    };
    for bad in ["1234567é123456", "1234567é123456Z", "2026010éT183000"] {
        let cal = parse(&event(bad)).unwrap();
        assert_eq!(cal.events[0].start, None, "{bad}");
        assert!(matches!(
            cal.events[0].skipped[0].reason,
            SkipReason::Invalid(_)
        ));
    }
    let deep = format!(
        "BEGIN:VCALENDAR\n{}{}END:VCALENDAR\n",
        "BEGIN:X\n".repeat(50_000),
        "END:X\n".repeat(50_000)
    );
    assert_eq!(
        parse(&deep),
        Err(ParseError::Malformed {
            line: 9,
            problem: Problem::TooDeep { limit: 8 }
        })
    );
}
