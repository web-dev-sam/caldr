//! The mapping between read calendars and caldr's events: the synthetic Google export imports as
//! expected, and caldr's export reads back to the same occurrences.

use std::collections::BTreeMap;

use caldr_core::{
    ByWeekday, DayRange, End, Event, EventId, EventInput, Freq, Occurrence, OccurrenceKey,
    Override, Place, Reminder, ReminderSetting, Repeat, Rule, TimeZoneName, Title, TypeId, Weekday,
    When, Zones, expand,
};
use caldr_ics::{
    CalendarImport, ExportEvent, ImportedEvent, caldr_event_id, caldr_uid, export_events,
    import_calendar, parse, write,
};
use jiff::Timestamp;
use jiff::civil::{Date, date};
use jiff::tz::TimeZone;

const PERSONAL: &str = include_str!("data/you@gmail.com.ics");
const KIDS: &str = include_str!("data/c_8f3a0e1b2c@group.calendar.google.com.ics");
const STATUSES: &str = include_str!("data/statuses.ics");

#[expect(clippy::unwrap_used, reason = "test helper")]
fn own(minutes: u32) -> ReminderSetting {
    ReminderSetting::At(Reminder::new(minutes).unwrap())
}

struct Db;

impl Zones for Db {
    fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
        jiff::tz::db().get(name.as_str()).ok()
    }
}

fn zone(name: &str) -> TimeZoneName {
    TimeZoneName::new(name)
}

fn home() -> TimeZoneName {
    zone("Europe/Amsterdam")
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn import(text: &str) -> CalendarImport {
    import_calendar(&parse(text).unwrap(), &home(), &Db)
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn title(text: &str) -> Title {
    Title::parse(text).unwrap()
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn timed(start: jiff::civil::DateTime, zone_name: &str, minutes: u32) -> When {
    When::Timed {
        start,
        zone: zone(zone_name),
        duration: caldr_core::Minutes::new(minutes).unwrap(),
    }
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn all_day(start: Date, days: u32) -> When {
    When::AllDay {
        start,
        days: caldr_core::Days::new(days).unwrap(),
    }
}

fn rule(freq: Freq, interval: u32, days: &[(Option<i8>, Weekday)]) -> Rule {
    Rule {
        by_weekday: days
            .iter()
            .map(|&(ordinal, weekday)| ByWeekday { ordinal, weekday })
            .collect(),
        ..Rule::every(freq, interval)
    }
}

#[expect(clippy::panic, reason = "test helper")]
fn event<'a>(import: &'a CalendarImport, uid: &str) -> &'a ImportedEvent {
    import
        .events
        .iter()
        .find(|e| e.uid == uid)
        .unwrap_or_else(|| panic!("no event {uid} in {:#?}", import.events))
}

fn reported(import: &CalendarImport, what: &str) -> bool {
    import.report.iter().any(|line| line.what == what)
}

const YOGA: &str = "7kq2m4v1c9d8yoga0000000000@google.com";

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one assertion block per event of the file"
)]
fn imports_the_personal_calendar() {
    let personal = import(PERSONAL);
    assert_eq!(personal.name.as_deref(), Some("Personal"));
    let uids: Vec<&str> = personal.events.iter().map(|e| e.uid.as_str()).collect();
    assert_eq!(
        uids,
        [
            YOGA,
            "3b8n0drinks00000000000000@google.com",
            "1h5birthdayanna0000000000@google.com",
            "9p0dentist000000000000000@google.com",
            "5t2trip00000000000000000@google.com",
        ],
        "the series comes first because its changes do, and changes are not events of their own"
    );

    let yoga = event(&personal, YOGA);
    let at = |day: i8, hour: i8, minute: i8| date(2026, 2, day).at(hour, minute, 0, 0);
    assert_eq!(yoga.title, title("Yoga"));
    assert_eq!(
        yoga.when,
        timed(date(2026, 1, 5).at(18, 30, 0, 0), "Europe/Berlin", 60)
    );
    assert_eq!(
        yoga.repeat,
        Repeat::Rule(Rule {
            week_start: Weekday::Sunday,
            ..rule(
                Freq::Week,
                1,
                &[(None, Weekday::Monday), (None, Weekday::Wednesday)]
            )
        })
    );
    assert_eq!(
        yoga.end,
        End::Until {
            date: date(2026, 6, 30)
        },
        "UNTIL is 23:59:59 in Berlin, written in UTC"
    );
    assert_eq!(yoga.location, Place::parse("Studio Nord", None));
    assert_eq!(
        yoga.description,
        "Bring a mat, water and the 10-class card. Room 2 on the first floor; ring twice.\n\
         Cancel by phone if you can't make it."
    );
    assert_eq!(yoga.reminder, own(30));
    let cancelled = Override {
        cancelled: true,
        ..Override::default()
    };
    let expected = BTreeMap::from([
        (
            OccurrenceKey::new(at(11, 18, 30)),
            Override {
                when: Some(timed(at(12, 19, 0), "Europe/Berlin", 60)),
                // Google writes the whole instance: its empty DESCRIPTION means it has none.
                description: Some(String::new()),
                ..Override::default()
            },
        ),
        (
            OccurrenceKey::new(date(2026, 3, 4).at(18, 30, 0, 0)),
            cancelled.clone(),
        ),
        (
            OccurrenceKey::new(date(2026, 4, 6).at(18, 30, 0, 0)),
            cancelled.clone(),
        ),
        (
            OccurrenceKey::new(date(2026, 4, 8).at(18, 30, 0, 0)),
            cancelled.clone(),
        ),
        (
            OccurrenceKey::new(date(2026, 5, 25).at(18, 30, 0, 0)),
            cancelled,
        ),
    ]);
    assert_eq!(yoga.overrides, expected);

    let drinks = event(&personal, "3b8n0drinks00000000000000@google.com");
    assert_eq!(
        drinks.repeat,
        Repeat::Rule(rule(Freq::Month, 1, &[(Some(-1), Weekday::Friday)]))
    );
    assert_eq!(drinks.end, End::Count { count: 6 });
    assert_eq!(drinks.location, None, "an empty LOCATION is no place");
    assert_eq!(drinks.reminder, own(30));

    let birthday = event(&personal, "1h5birthdayanna0000000000@google.com");
    assert_eq!(birthday.when, all_day(date(2026, 3, 14), 1));
    assert_eq!(birthday.repeat, Repeat::Rule(Rule::every(Freq::Year, 1)));
    assert_eq!(birthday.reminder, own(24 * 60));

    let dentist = event(&personal, "9p0dentist000000000000000@google.com");
    assert_eq!(
        dentist.when,
        timed(date(2026, 11, 26).at(9, 0, 0, 0), "Europe/Berlin", 60),
        "a single event in UTC moves to X-WR-TIMEZONE at the same instant, not to the home zone"
    );
    assert_eq!(
        dentist.location,
        Place::parse("Hauptstraße 5, 10827 Berlin", None)
    );

    let trip = event(&personal, "5t2trip00000000000000000@google.com");
    assert_eq!(trip.when, all_day(date(2026, 7, 20), 5));
    assert_eq!(trip.repeat, Repeat::None);
    assert_eq!(
        trip.reminder,
        ReminderSetting::TypeDefault,
        "no VALARM: the type's default"
    );

    // What the syntax layer did not keep is reported, with its line.
    for what in ["METHOD", "X-WR-CALDESC", "CREATED", "TRANSP", "GEO"] {
        assert!(
            reported(&personal, what),
            "{what} in {:#?}",
            personal.report
        );
    }
    // Yoga's second alarm (an email) is reported; the first one is its reminder.
    assert!(personal.report.iter().any(|line| line.what == "VALARM"
        && line.uid.as_deref() == Some(YOGA)
        && line.why.contains("more than one reminder")));
    assert!(
        personal
            .report
            .iter()
            .all(|line| line.what != "RRULE" && line.what != "TZID"),
        "{:#?}",
        personal.report
    );
}

#[test]
fn imports_the_kids_calendar_and_reports_what_it_cannot_keep() {
    let kids = import(KIDS);
    assert_eq!(kids.name.as_deref(), Some("Kids"));
    assert_eq!(kids.events.len(), 4);

    let swimming = event(&kids, "2s9swim0000000000000000000@google.com");
    assert_eq!(
        swimming.repeat,
        Repeat::Rule(Rule {
            week_start: Weekday::Sunday,
            ..rule(
                Freq::Week,
                2,
                &[(None, Weekday::Tuesday), (None, Weekday::Thursday)]
            )
        })
    );
    let parents = event(&kids, "4e1parents000000000000000@google.com");
    assert_eq!(
        parents.repeat,
        Repeat::Rule(rule(Freq::Month, 1, &[(Some(2), Weekday::Tuesday)]))
    );
    assert_eq!(
        parents.end,
        End::Until {
            date: date(2026, 12, 31)
        }
    );
    let pocket = event(&kids, "8m3pocketmoney00000000000@google.com");
    assert_eq!(pocket.when, all_day(date(2026, 1, 31), 1));
    assert_eq!(
        pocket.repeat,
        Repeat::Rule(Rule {
            by_month_day: vec![-1],
            ..Rule::every(Freq::Month, 1)
        })
    );

    // A Windows zone name: the wall-clock time is kept, in the calendar's zone. BYHOUR names the
    // start's own hour, so the rule is exact without it.
    let school = event(&kids, "6r7schoolrun0000000000000@google.com");
    assert_eq!(
        school.when,
        timed(date(2026, 4, 15).at(8, 0, 0, 0), "Europe/Berlin", 45)
    );
    assert_eq!(school.repeat, Repeat::Rule(Rule::every(Freq::Day, 1)));
    assert_eq!(school.end, End::Count { count: 5 });
    assert!(kids.report.iter().any(|line| line.what == "TZID"
        && line.uid.as_deref() == Some(school.uid.as_str())
        && line.why.contains("W. Europe Standard Time")));
    for what in ["VTODO", "X-MICROSOFT-CDO-BUSYSTATUS"] {
        assert!(reported(&kids, what), "{what} in {:#?}", kids.report);
    }
}

#[test]
fn the_imported_weeks_show_the_expected_occurrences() {
    let personal = import(PERSONAL);
    let yoga = into_event(event(&personal, YOGA), id(1));
    let starts = |first: Date, days: u32| -> Vec<jiff::civil::DateTime> {
        occurrences(&yoga, first, days)
            .into_iter()
            .map(|o| o.start)
            .collect()
    };
    // Home is Amsterdam, the same clock as Berlin.
    assert_eq!(
        starts(date(2026, 2, 9), 7),
        [
            date(2026, 2, 9).at(18, 30, 0, 0),
            date(2026, 2, 12).at(19, 0, 0, 0)
        ],
        "Wednesday moved to Thursday"
    );
    assert_eq!(
        starts(date(2026, 3, 2), 7),
        [date(2026, 3, 2).at(18, 30, 0, 0)],
        "Wednesday cancelled"
    );
    assert_eq!(
        starts(date(2026, 4, 6), 7),
        [],
        "Easter Monday and the Wednesday after excluded, from two EXDATE lines"
    );
    assert_eq!(
        starts(date(2026, 6, 29), 7),
        [date(2026, 6, 29).at(18, 30, 0, 0)],
        "ends on 30 June, a Tuesday"
    );
}

#[test]
fn importing_the_same_file_again_gives_the_same_events() {
    for text in [PERSONAL, KIDS] {
        assert_eq!(import(text), import(text));
    }
}

#[test]
fn a_broken_stamp_is_not_reported_since_no_stamp_is_kept() {
    // As a municipal waste calendar writes it: DTSTAMP without its Z.
    let text = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
        BEGIN:VEVENT\r\nUID:grau-2026-01-02@mags.de\r\nSUMMARY:Restmüll\r\n\
        DTSTART;VALUE=DATE:20260102\r\nDTEND;VALUE=DATE:20260103\r\n\
        DTSTAMP:20261109T183141\r\nLAST-MODIFIED:20261109T183141\r\nSEQUENCE:x\r\n\
        END:VEVENT\r\nEND:VCALENDAR\r\n";
    let imported = import(text);
    assert_eq!(
        event(&imported, "grau-2026-01-02@mags.de").when,
        all_day(date(2026, 1, 2), 1)
    );
    assert_eq!(imported.report, []);
}

#[test]
fn overrides_without_their_series_and_extra_dates_become_events_of_their_own() {
    let text = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nX-WR-TIMEZONE:Europe/Berlin\r\n\
        BEGIN:VEVENT\r\nUID:lonely\r\nRECURRENCE-ID;TZID=Europe/Berlin:20270104T090000\r\n\
        DTSTART;TZID=Europe/Berlin:20270105T100000\r\nDURATION:PT1H\r\nSUMMARY:Moved\r\nEND:VEVENT\r\n\
        BEGIN:VEVENT\r\nUID:extra\r\nDTSTART;TZID=Europe/Berlin:20270104T090000\r\nDURATION:PT30M\r\n\
        RRULE:FREQ=WEEKLY;COUNT=3\r\nRDATE;TZID=Europe/Berlin:20270106T090000,20270111T090000\r\n\
        SUMMARY:\r\nEND:VEVENT\r\n\
        BEGIN:VEVENT\r\nUID:hourly\r\nDTSTART:20270104T090000Z\r\nRRULE:FREQ=HOURLY\r\n\
        SUMMARY:Ping\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let imported = import(text);
    let uids: Vec<&str> = imported.events.iter().map(|e| e.uid.as_str()).collect();
    assert_eq!(
        uids,
        [
            "lonely/Europe/Berlin:20270104T090000",
            "extra",
            "extra/20270106T090000",
            "hourly"
        ],
        "an RDATE on a date the rule has (11 Jan) adds nothing"
    );
    let lonely = &imported.events[0];
    assert_eq!(
        lonely.when,
        timed(date(2027, 1, 5).at(10, 0, 0, 0), "Europe/Berlin", 60)
    );
    assert_eq!(imported.events[1].title, title("Untitled"));
    assert_eq!(imported.events[2].title, title("Untitled"));
    assert_eq!(
        imported.events[2].when,
        timed(date(2027, 1, 6).at(9, 0, 0, 0), "Europe/Berlin", 30)
    );
    let hourly = &imported.events[3];
    assert_eq!(hourly.repeat, Repeat::None, "only its first date");
    assert_eq!(
        hourly.when,
        timed(date(2027, 1, 4).at(10, 0, 0, 0), "Europe/Berlin", 1),
        "happening once, it moves to the calendar's zone like any single event in UTC; no end \
         is the shortest event"
    );
    for what in [
        "RECURRENCE-ID",
        "SUMMARY",
        "RDATE 2027-01-06 09:00",
        "RRULE",
        "DTEND",
    ] {
        assert!(
            reported(&imported, what),
            "{what} in {:#?}",
            imported.report
        );
    }
}

// --- Round trip: caldr's events, exported and imported again, have the same occurrences. ---

#[expect(clippy::unwrap_used, reason = "test helper")]
fn id(n: u8) -> EventId {
    EventId::parse(&format!("00000000-0000-4000-8000-0000000000{n:02x}")).unwrap()
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn type_id() -> TypeId {
    TypeId::parse("00000000-0000-4000-8000-00000000ffff").unwrap()
}

/// An event made the way the app makes one: from the frontend's input, checked.
#[expect(clippy::unwrap_used, reason = "test helper")]
fn made(n: u8, name: &str, when: serde_json::Value, repeat: Repeat, end: End) -> Event {
    let mut fields = serde_json::json!({
        "typeId": type_id(),
        "title": name,
        "location": "Somewhere 1",
        "description": "Line one\nline two, with; punctuation",
    });
    fields["when"] = when;
    let mut input: EventInput = serde_json::from_value(fields).unwrap();
    input.repeat = Some(repeat);
    input.end = Some(end.into());
    input.check(&Db).unwrap().into_event(id(n))
}

fn at(date: &str, time: &str, zone: &str, minutes: u32) -> serde_json::Value {
    serde_json::json!({ "kind": "timed", "date": date, "time": time, "zone": zone, "duration": minutes })
}

fn days(date: &str, days: u32) -> serde_json::Value {
    serde_json::json!({ "kind": "allDay", "date": date, "days": days })
}

fn into_event(imported: &ImportedEvent, id: EventId) -> Event {
    imported.new_event(type_id()).into_event(id)
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn occurrences(event: &Event, first: Date, days: u32) -> Vec<Occurrence> {
    let home = Db.get(&home()).unwrap();
    let window = DayRange { first, days }.window(&home);
    let now = Timestamp::from_second(1_700_000_000).unwrap();
    expand(event, &window, now, &Db, &home)
}

/// An occurrence as compared: key, title, when, place, description.
type Shown = (Option<OccurrenceKey>, Title, When, Option<Place>, String);

/// The 2027 occurrences still to come, as shown. A single event's key is left out: an export
/// writes its override into the event itself, so it comes back keyed by where it now is.
fn year_2027(event: &Event) -> Vec<Shown> {
    let series = event.repeat != Repeat::None;
    occurrences(event, date(2027, 1, 1), 365)
        .into_iter()
        .filter(|o| !o.completed)
        .map(|o| {
            (
                series.then_some(o.key),
                o.title,
                o.when,
                o.location,
                o.description,
            )
        })
        .collect()
}

fn key(date: Date, hour: i8, minute: i8) -> OccurrenceKey {
    OccurrenceKey::new(date.at(hour, minute, 0, 0))
}

#[expect(clippy::too_many_lines, reason = "one event of every kind")]
#[expect(clippy::unwrap_used, reason = "test helper")]
fn every_kind() -> Vec<Event> {
    let mut weekly = made(
        1,
        "Every other Monday and Wednesday",
        at("2026-11-02", "18:30", "Europe/Berlin", 60),
        Repeat::Rule(Rule {
            week_start: Weekday::Sunday,
            ..rule(
                Freq::Week,
                2,
                &[(None, Weekday::Monday), (None, Weekday::Wednesday)],
            )
        }),
        End::Until {
            date: date(2027, 10, 31),
        },
    );
    weekly.overrides = BTreeMap::from([
        (
            key(date(2027, 1, 11), 18, 30),
            Override {
                cancelled: true,
                ..Override::default()
            },
        ),
        (
            key(date(2027, 1, 13), 18, 30),
            Override {
                when: Some(timed(date(2027, 1, 14).at(7, 0, 0, 0), "Europe/Berlin", 90)),
                title: Some(title("Moved")),
                ..Override::default()
            },
        ),
        (
            key(date(2027, 3, 29), 18, 30),
            Override {
                location: Some(None),
                description: Some(String::new()),
                ..Override::default()
            },
        ),
    ]);
    let mut cycle = made(
        6,
        "Two on, one off",
        at("2026-12-20", "07:00", "Europe/Berlin", 30),
        Repeat::Cycle {
            pattern: vec![true, true, false],
        },
        End::Count { count: 100 },
    );
    cycle.overrides = BTreeMap::from([
        (
            key(date(2027, 1, 1), 7, 0),
            Override {
                cancelled: true,
                ..Override::default()
            },
        ),
        (
            key(date(2027, 1, 3), 7, 0),
            Override {
                when: Some(timed(date(2027, 1, 3).at(9, 0, 0, 0), "Europe/Berlin", 30)),
                ..Override::default()
            },
        ),
    ]);
    let mut after = made(
        8,
        "Water the plants",
        at("2027-01-02", "08:00", "Europe/Berlin", 10),
        Repeat::AfterCompleted { days: 5 },
        End::Never,
    );
    after.completions = BTreeMap::from([(
        key(date(2027, 1, 2), 8, 0),
        Timestamp::from_second(1_798_880_000).unwrap_or_default(),
    )]);
    let mut moved_once = made(
        12,
        "Moved once",
        at("2027-05-05", "12:00", "Europe/Berlin", 20),
        Repeat::None,
        End::Never,
    );
    moved_once.overrides = BTreeMap::from([(
        key(date(2027, 5, 5), 12, 0),
        Override {
            when: Some(timed(date(2027, 5, 6).at(13, 0, 0, 0), "Europe/Berlin", 20)),
            ..Override::default()
        },
    )]);
    let mut all_day_weekly = made(
        15,
        "Weekend away",
        days("2027-01-02", 2),
        Repeat::Rule(rule(Freq::Week, 1, &[(None, Weekday::Saturday)])),
        End::Never,
    );
    all_day_weekly.overrides = BTreeMap::from([
        (
            OccurrenceKey::all_day(date(2027, 1, 9)),
            Override {
                cancelled: true,
                ..Override::default()
            },
        ),
        (
            OccurrenceKey::all_day(date(2027, 1, 16)),
            Override {
                when: Some(all_day(date(2027, 1, 17), 1)),
                ..Override::default()
            },
        ),
    ]);
    let mut events = vec![
        weekly,
        made(
            2,
            "Last Friday",
            at("2026-10-30", "17:00", "Europe/Berlin", 120),
            Repeat::Rule(rule(Freq::Month, 1, &[(Some(-1), Weekday::Friday)])),
            End::Count { count: 20 },
        ),
        made(
            3,
            "New year away",
            days("2026-12-30", 3),
            Repeat::Rule(Rule::every(Freq::Year, 1)),
            End::Never,
        ),
        made(
            4,
            "Last weekday of the month",
            at("2026-01-30", "16:00", "Europe/Berlin", 45),
            Repeat::Rule(Rule {
                by_set_pos: vec![-1],
                ..rule(
                    Freq::Month,
                    1,
                    &[
                        (None, Weekday::Monday),
                        (None, Weekday::Tuesday),
                        (None, Weekday::Wednesday),
                        (None, Weekday::Thursday),
                        (None, Weekday::Friday),
                    ],
                )
            }),
            End::Never,
        ),
        made(
            5,
            "Every three days",
            at("2026-12-31", "21:15", "Europe/Berlin", 15),
            Repeat::Rule(Rule::every(Freq::Day, 3)),
            End::Until {
                date: date(2027, 9, 1),
            },
        ),
        cycle,
        made(
            7,
            "Off first",
            days("2027-01-01", 1),
            Repeat::Cycle {
                pattern: vec![false, true, false, false, true],
            },
            End::Until {
                date: date(2027, 8, 1),
            },
        ),
        after,
        made(
            9,
            "Call New York",
            at("2027-03-10", "22:00", "America/New_York", 120),
            Repeat::None,
            End::Never,
        ),
        made(
            10,
            "Tokyo standup",
            at("2027-01-04", "09:00", "Asia/Tokyo", 15),
            Repeat::Rule(rule(Freq::Week, 1, &[(None, Weekday::Monday)])),
            End::Never,
        ),
        made(
            11,
            "Summer trip",
            days("2027-07-20", 5),
            Repeat::None,
            End::Never,
        ),
        moved_once,
        made(
            13,
            "Last day of the month",
            days("2027-01-31", 1),
            Repeat::Rule(Rule {
                by_month_day: vec![-1],
                ..Rule::every(Freq::Month, 1)
            }),
            End::Never,
        ),
        made(
            14,
            "Written in UTC",
            at("2027-01-05", "06:00", "UTC", 30),
            Repeat::Rule(rule(Freq::Week, 1, &[(None, Weekday::Tuesday)])),
            End::Count { count: 30 },
        ),
        all_day_weekly,
        made(
            16,
            "Starts on a day the rule does not pick",
            at("2027-01-06", "10:00", "Europe/Berlin", 30),
            Repeat::Rule(rule(Freq::Week, 1, &[(None, Weekday::Monday)])),
            End::Count { count: 10 },
        ),
    ];
    events[1].reminder = ReminderSetting::None;
    events[2].reminder = ReminderSetting::At(Reminder::new(60).unwrap());
    events
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn export_then_import(events: &[Event], export_home: &str) -> (String, CalendarImport) {
    let exports: Vec<ExportEvent<'_>> = events
        .iter()
        .map(|event| ExportEvent {
            event,
            ics_uid: None,
            type_default: Reminder::new(15).ok(),
        })
        .collect();
    let stamp = Timestamp::from_second(1_800_000_000).unwrap();
    let calendar = export_events(&exports, "Everything", &zone(export_home), stamp, &Db);
    let text = write(&calendar);
    let imported = import_calendar(&parse(&text).unwrap(), &home(), &Db);
    (text, imported)
}

#[test]
fn export_then_import_gives_the_same_occurrences_over_a_year() {
    // Exported from a home zone on the importer's clock, and from one hours away.
    for export_home in ["Europe/Berlin", "America/New_York"] {
        same_occurrences_after_a_round_trip(export_home);
    }
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn same_occurrences_after_a_round_trip(export_home: &str) {
    let events = every_kind();
    let (text, imported) = export_then_import(&events, export_home);
    assert!(imported.report.is_empty(), "{:#?}", imported.report);
    assert_eq!(imported.name.as_deref(), Some("Everything"));
    assert!(text.contains(&format!("X-WR-TIMEZONE:{export_home}")));
    assert!(text.contains("X-CALDR-CYCLE:0/YYN"), "the cycle's parts");
    assert!(text.contains(";INTERVAL=3"));
    assert!(text.contains("X-CALDR-AFTER-COMPLETED:5"));
    assert!(!text.contains("BEGIN:VTIMEZONE"));
    assert!(!text.contains("TZID=UTC"), "UTC is written as UTC");
    for written in [
        "DTSTART:20270105T060000Z",
        "EXDATE;VALUE=DATE:20270109",
        "RECURRENCE-ID;VALUE=DATE:20270116",
        "RDATE;TZID=Europe/Berlin:20270106T100000",
        "X-CALDR-REMINDER:NONE",
        "X-CALDR-REMINDER:DEFAULT",
    ] {
        assert!(text.contains(written), "{written} in\n{text}");
    }
    assert_eq!(
        imported.events.len(),
        events.len(),
        "{:#?}",
        imported.events
    );
    for (original, back) in events.iter().zip(&imported.events) {
        assert_eq!(back.uid, caldr_uid(original.id));
        assert_eq!(caldr_event_id(&back.uid), Some(original.id));
        assert_eq!(back.reminder, original.reminder);
        let again = into_event(back, original.id);
        let expected = year_2027(original);
        assert!(!expected.is_empty(), "{}", original.title.as_str());
        assert_eq!(year_2027(&again), expected, "{}", original.title.as_str());
        match &original.repeat {
            // A count becomes the date of the last occurrence.
            Repeat::Cycle { .. } => assert_eq!(again.repeat, original.repeat),
            // Exported as its pending occurrence: its completions stay in caldr.
            Repeat::AfterCompleted { .. } => {
                assert_eq!(again.repeat, original.repeat);
                assert_eq!(
                    again.when,
                    timed(date(2027, 1, 7).at(8, 0, 0, 0), "Europe/Berlin", 10)
                );
            }
            _ => {
                assert_eq!((&again.repeat, again.end), (&original.repeat, original.end));
            }
        }
    }
    // The cycle's count came back as the date of its last occurrence.
    let cycle = &events[5];
    let last = caldr_core::last_start(&cycle.repeat, cycle.end, date(2026, 12, 20).at(7, 0, 0, 0));
    assert_eq!(
        imported.events[5].end,
        End::Until {
            date: last.unwrap().date()
        }
    );
    // Exporting what was imported reads back the same again.
    let reimported: Vec<Event> = imported
        .events
        .iter()
        .zip(&events)
        .map(|(back, original)| into_event(back, original.id))
        .collect();
    let (_, twice) = export_then_import(&reimported, export_home);
    assert_eq!(
        twice.events, imported.events,
        "the same uids and fields again"
    );
}

#[test]
fn a_cycle_changed_elsewhere_imports_as_its_parts() {
    let events = every_kind();
    let cycle = &events[5];
    let exports = [ExportEvent {
        event: cycle,
        ics_uid: Some("cycle@example.com"),
        type_default: None,
    }];
    let stamp = Timestamp::UNIX_EPOCH;
    let mut calendar = export_events(&exports, "C", &zone("Europe/Berlin"), stamp, &Db);
    // Someone renamed one part in another calendar app.
    let part = calendar.events.iter_mut().find(|e| {
        e.uid.as_deref() == Some("cycle@example.com/cycle-1") && e.recurrence_id.is_none()
    });
    if let Some(part) = part {
        part.summary = Some("Renamed".into());
    }
    let imported = import_calendar(&calendar, &home(), &Db);
    let uids: Vec<&str> = imported.events.iter().map(|e| e.uid.as_str()).collect();
    assert_eq!(
        uids,
        ["cycle@example.com/cycle-0", "cycle@example.com/cycle-1"]
    );
    assert!(
        reported(&imported, "X-CALDR-CYCLE"),
        "{:#?}",
        imported.report
    );
    // Still the same days, over the two parts.
    let mut days: Vec<Option<OccurrenceKey>> = imported
        .events
        .iter()
        .flat_map(|e| year_2027(&into_event(e, cycle.id)))
        .map(|(key, ..)| key)
        .collect();
    days.sort();
    let expected: Vec<Option<OccurrenceKey>> =
        year_2027(cycle).into_iter().map(|(key, ..)| key).collect();
    assert_eq!(days, expected);
}

#[test]
fn cancelled_events_are_left_out_and_tentative_ones_kept_with_a_note() {
    let imported = import(STATUSES);
    let uids: Vec<&str> = imported.events.iter().map(|e| e.uid.as_str()).collect();
    assert_eq!(
        uids,
        ["maybe@google.com", "same-day@google.com"],
        "the cancelled series goes, its changed occurrence with it"
    );
    let line = |uid: &str, what: &str| {
        imported
            .report
            .iter()
            .find(|line| line.uid.as_deref() == Some(uid) && line.what == what)
            .map(|line| line.why.as_str())
    };
    assert_eq!(
        line("moved-of-cancelled@google.com", "STATUS"),
        Some("the event is cancelled; neither it nor its changed occurrences were imported")
    );
    assert_eq!(
        line("maybe@google.com", "STATUS"),
        Some("caldr has no tentative events; it was imported as confirmed")
    );
    assert_eq!(
        event(&imported, "same-day@google.com").when,
        all_day(date(2027, 1, 6), 1)
    );
    assert_eq!(
        line("same-day@google.com", "DTEND"),
        Some("it ends when it starts; it was given one day")
    );
}
