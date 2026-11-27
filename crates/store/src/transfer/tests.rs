use caldr_core::{
    DayRange, EventInput, EventPatch, GridView, Repeat, Rule, TimeZoneName, WhenInput, Zones,
};
use caldr_ics::{import_calendar, parse};
use jiff::civil::{Weekday, date};
use jiff::tz::TimeZone;

use super::*;
use crate::tests::{TestZones, open};

const PERSONAL: &str = include_str!("../../../ics/tests/data/you@gmail.com.ics");
const KIDS: &str =
    include_str!("../../../ics/tests/data/c_8f3a0e1b2c@group.calendar.google.com.ics");
const HOME: &str = "Europe/Amsterdam";

fn home() -> TimeZone {
    TestZones.get(&TimeZoneName::new(HOME)).unwrap()
}

fn read(text: &str) -> CalendarImport {
    import_calendar(&parse(text).unwrap(), &TimeZoneName::new(HOME), &TestZones)
}

fn google() -> Vec<CalendarImport> {
    vec![read(PERSONAL), read(KIDS)]
}

fn counts(summaries: &[ImportSummary]) -> Vec<(&str, u32, u32, u32)> {
    summaries
        .iter()
        .map(|s| (s.kind.name.as_str(), s.added, s.updated, s.unchanged))
        .collect()
}

fn week_of(day: jiff::civil::Date) -> DayRange {
    GridView::Week.range(day, Weekday::Monday)
}

fn titles(store: &Store, range: DayRange) -> Vec<String> {
    let mut titles: Vec<_> = store
        .occurrences(range, &home(), Timestamp::UNIX_EPOCH)
        .unwrap()
        .into_iter()
        .map(|occurrence| occurrence.title.as_str().to_owned())
        .collect();
    titles.sort();
    titles
}

#[test]
fn importing_the_same_export_twice_adds_and_changes_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let calendars = google();
    let sizes: Vec<u32> = calendars
        .iter()
        .map(|c| u32::try_from(c.events.len()).unwrap())
        .collect();
    let first = store.import(calendars).unwrap();
    assert_eq!(
        counts(&first),
        [("Personal", sizes[0], 0, 0), ("Kids", sizes[1], 0, 0)]
    );
    let week = ["Swimming", "Swimming", "Yoga", "Yoga"];
    assert_eq!(titles(&store, week_of(date(2026, 1, 5))), week);

    let mut reopened = open(&path);
    let bytes = std::fs::read(&path).unwrap();
    let again = reopened.import(google()).unwrap();
    assert_eq!(
        counts(&again),
        [("Personal", 0, 0, sizes[0]), ("Kids", 0, 0, sizes[1])]
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "nothing to save");
    let types: Vec<_> = reopened
        .list_types()
        .unwrap()
        .into_iter()
        .map(|kind| kind.name.as_str().to_owned())
        .collect();
    assert_eq!(types, ["Kids", "Personal"]);
    assert_eq!(titles(&reopened, week_of(date(2026, 1, 5))), week);
}

#[test]
fn a_changed_file_updates_the_events_in_place() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    store.import(vec![read(PERSONAL)]).unwrap();
    let before = store.imported_uids(&HashSet::new()).unwrap();
    let changed = PERSONAL.replace("SUMMARY:Trip to the coast", "SUMMARY:Trip to the sea");
    let summary = store.import(vec![read(&changed)]).unwrap();
    assert_eq!(summary[0].updated, 1);
    assert_eq!(summary[0].added, 0);
    assert_eq!(
        store.imported_uids(&HashSet::new()).unwrap(),
        before,
        "same events"
    );
    assert!(titles(&store, week_of(date(2026, 7, 20))).contains(&"Trip to the sea".to_owned()));
}

#[test]
fn a_fresh_install_lends_its_untouched_first_type_to_the_first_calendar() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let first = store.add_first_type().unwrap().unwrap();
    let summaries = store.import(vec![read(KIDS), read(KIDS)]).unwrap();
    assert_eq!(summaries[0].kind.id, first.id);
    assert_eq!(summaries[0].kind.name.as_str(), "Kids");
    assert_eq!(store.list_types().unwrap(), [summaries[0].kind.clone()]);

    let folder = tempfile::tempdir().unwrap();
    let mut touched = open(folder.path().join("caldr.automerge"));
    let first = touched.add_first_type().unwrap().unwrap();
    touched
        .update_type(
            first.id,
            crate::TypeChange {
                name: None,
                color: Some(caldr_core::Color::Teal),
                default_reminder: None,
            },
        )
        .unwrap();
    let summaries = touched.import(vec![read(KIDS)]).unwrap();
    assert_ne!(summaries[0].kind.id, first.id);
    assert_eq!(touched.list_types().unwrap().len(), 2);
}

#[test]
fn a_calendar_goes_into_the_type_of_its_name() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let personal = store
        .add_type(TypeName::parse("personal").unwrap())
        .unwrap();
    let mut nameless = read(KIDS);
    nameless.name = None;
    let mut long = read(KIDS);
    long.name = Some("x".repeat(100));
    long.events.clear();
    let summaries = store.import(vec![read(PERSONAL), nameless, long]).unwrap();
    assert_eq!(summaries[0].kind, personal);
    assert_eq!(summaries[1].kind.name.as_str(), UNNAMED);
    assert_ne!(summaries[1].kind.color, personal.color);
    assert_eq!(summaries[2].kind.name.as_str(), "x".repeat(80));
    assert_eq!(store.list_types().unwrap().len(), 3);
}

#[test]
fn an_event_deleted_in_caldr_stays_deleted() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    store.import(vec![read(PERSONAL)]).unwrap();
    let dentist =
        store.imported_uids(&HashSet::new()).unwrap()["9p0dentist000000000000000@google.com"];
    store.delete_event(dentist, Timestamp::UNIX_EPOCH).unwrap();
    let summary = store.import(vec![read(PERSONAL)]).unwrap();
    assert_eq!(summary[0].added, 0);
    let line = summary[0].report.last().unwrap();
    assert!(line.summary.as_deref().unwrap().starts_with("Zahnärztin"));
    assert_eq!(line.why, "it was deleted in caldr, so it stays deleted");
    assert_eq!(
        titles(&store, week_of(date(2026, 11, 26))),
        Vec::<String>::new()
    );
}

/// Deleting a type drops the calendar: importing it again brings it in afresh, in a type of its
/// name, rather than finding every event deleted.
#[test]
fn a_calendar_whose_type_was_deleted_comes_in_afresh() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let first = store.import(vec![read(KIDS)]).unwrap();
    let kids = first[0].kind.clone();
    store.delete_type(kids.id, Timestamp::UNIX_EPOCH).unwrap();
    let week = week_of(date(2026, 1, 5));
    assert_eq!(titles(&store, week), Vec::<String>::new());

    let again = store.import(vec![read(KIDS)]).unwrap();
    assert_eq!(counts(&again), [("Kids", first[0].added, 0, 0)]);
    assert_ne!(again[0].kind.id, kids.id, "a new type");
    assert_eq!(again[0].report, first[0].report, "nothing said deleted");
    assert_eq!(titles(&store, week), ["Swimming", "Swimming"]);
    let third = store.import(vec![read(KIDS)]).unwrap();
    assert_eq!(counts(&third), [("Kids", 0, 0, first[0].added)]);
}

#[test]
fn caldrs_own_export_imports_back_onto_the_same_events() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let when = WhenInput::Timed {
        date: "2026-11-26".to_owned(),
        time: "09:00".to_owned(),
        zone: HOME.to_owned(),
        duration: 30,
    };
    let new = |title: &str, repeat: Option<Repeat>| {
        EventInput {
            type_id: Some(work.id),
            title: title.to_owned(),
            when: when.clone(),
            repeat,
            end: None,
            completable: None,
            location: "Office".to_owned(),
            location_lat_lon: None,
            description: "Bring notes".to_owned(),
            reminder: None,
        }
        .check(&TestZones)
        .unwrap()
    };
    let standup = store
        .add_event(new(
            "Standup",
            Some(Repeat::Rule(Rule::every(caldr_core::Freq::Week, 1))),
        ))
        .unwrap();
    store.add_event(new("Review", None)).unwrap();
    // Imported events export under their own UID and come back onto themselves too.
    store.import(vec![read(KIDS)]).unwrap();

    let exported = store
        .export(None, &TimeZoneName::new(HOME), Timestamp::UNIX_EPOCH)
        .unwrap();
    let names: Vec<_> = exported.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Kids", "Work"]);
    let calendars: Vec<_> = exported.iter().map(|e| read(&e.text)).collect();
    let kids_events = u32::try_from(read(KIDS).events.len()).unwrap();
    let again = store.import(calendars.clone()).unwrap();
    assert_eq!(
        counts(&again),
        [("Kids", 0, 0, kids_events), ("Work", 0, 0, 2)]
    );

    // The file has not changed since: caldr's own edit survives importing it again.
    let renamed = EventPatch {
        title: Some("Daily standup".to_owned()),
        ..EventPatch::default()
    }
    .check(&TestZones)
    .unwrap();
    store.update_event(standup.id, renamed).unwrap();
    let kept = store.import(calendars).unwrap();
    assert_eq!(counts(&kept)[1], ("Work", 0, 0, 2));
    assert_eq!(
        titles(&store, week_of(date(2026, 11, 26))),
        ["Daily standup", "Review", "Swimming", "Swimming"]
    );

    let only_work = store
        .export(
            Some(work.id),
            &TimeZoneName::new(HOME),
            Timestamp::UNIX_EPOCH,
        )
        .unwrap();
    assert_eq!(only_work.len(), 1);
    assert!(
        only_work[0]
            .text
            .contains(&caldr_ics::caldr_uid(standup.id))
    );
}

#[test]
fn a_file_is_read_by_what_it_holds_and_named_after_itself_when_nameless() {
    let home = TimeZoneName::new(HOME);
    let nameless = PERSONAL.replace("X-WR-CALNAME:Personal\n", "");
    assert!(nameless.len() < PERSONAL.len(), "the name was taken out");
    let file = read_calendar_file(
        nameless.as_bytes(),
        Some("/tmp/Family.ics"),
        &home,
        &TestZones,
    )
    .unwrap();
    assert_eq!(file.calendars[0].name.as_deref(), Some("Family"));
    let unnamed = read_calendar_file(nameless.as_bytes(), None, &home, &TestZones).unwrap();
    assert_eq!(unnamed.calendars[0].name, None);

    for not_a_calendar in [&b""[..], b"hello", b"\xff\xfe\x00", b"PK\x03\x04truncated"] {
        let read = read_calendar_file(not_a_calendar, Some("x.ics"), &home, &TestZones);
        assert!(
            matches!(
                read,
                Err(FileError::NotACalendar | FileError::Unreadable(_))
            ),
            "{not_a_calendar:?}"
        );
    }
    assert_eq!(
        read_calendar_file(b"hello", None, &home, &TestZones),
        Err(FileError::NotACalendar)
    );
    assert_eq!(stem("export/you@gmail.com.ics"), "you@gmail.com");
}

#[test]
fn a_series_moved_in_the_file_takes_its_check_offs_along() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let standup = store
        .add_event(
            EventInput {
                type_id: Some(work.id),
                title: "Standup".to_owned(),
                when: WhenInput::Timed {
                    date: "2026-11-26".to_owned(),
                    time: "09:00".to_owned(),
                    zone: HOME.to_owned(),
                    duration: 30,
                },
                repeat: Some(Repeat::Rule(Rule::every(caldr_core::Freq::Week, 1))),
                end: None,
                completable: Some(true),
                location: String::new(),
                location_lat_lon: None,
                description: String::new(),
                reminder: None,
            }
            .check(&TestZones)
            .unwrap(),
        )
        .unwrap();
    let second = OccurrenceKey::new(date(2026, 12, 3).at(9, 0, 0, 0));
    store
        .complete_occurrence(standup.id, second, Timestamp::UNIX_EPOCH, &home())
        .unwrap();
    let exported = store
        .export(
            Some(work.id),
            &TimeZoneName::new(HOME),
            Timestamp::UNIX_EPOCH,
        )
        .unwrap();
    let moved = exported[0].text.replace(":20261126T09", ":20261126T10");
    assert_ne!(moved, exported[0].text, "the start moved");
    let summary = store.import(vec![read(&moved)]).unwrap();
    assert_eq!(counts(&summary), [("Work", 0, 1, 0)]);
    let week = store
        .occurrences(week_of(date(2026, 12, 3)), &home(), Timestamp::UNIX_EPOCH)
        .unwrap();
    assert_eq!(week.len(), 1);
    assert_eq!(week[0].start, date(2026, 12, 3).at(10, 0, 0, 0));
    assert!(week[0].completed, "the check-off moved with its occurrence");
}

#[test]
fn a_uid_in_two_calendars_of_one_import_goes_into_the_first() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let mut copy = read(PERSONAL);
    copy.name = Some("Shared".to_owned());
    let events = copy.events.len();
    let summaries = store.import(vec![read(PERSONAL), copy]).unwrap();
    assert_eq!(summaries[1].added + summaries[1].unchanged, 0);
    let notes: Vec<_> = summaries[1]
        .report
        .iter()
        .filter(|line| line.why == "it is also in Personal; imported there only")
        .collect();
    assert_eq!(notes.len(), events);
    assert_eq!(notes[0].what, "the event");
}

#[test]
fn a_renamed_type_keeps_receiving_its_calendar() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let first = store.import(vec![read(PERSONAL)]).unwrap();
    let me = store
        .update_type(
            first[0].kind.id,
            crate::TypeChange {
                name: Some(TypeName::parse("Me").unwrap()),
                ..crate::TypeChange::default()
            },
        )
        .unwrap();
    let again = store.import(vec![read(PERSONAL)]).unwrap();
    assert_eq!(again[0].kind, me);
    assert_eq!(store.list_types().unwrap(), [me]);
}

#[test]
fn an_import_whose_save_failed_is_saved_by_the_next() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("later").join("caldr.automerge");
    let mut store = open(&path);
    assert!(matches!(
        store.import(vec![read(PERSONAL)]),
        Err(StoreError::Write { .. })
    ));
    std::fs::create_dir(folder.path().join("later")).unwrap();
    let again = store.import(vec![read(PERSONAL)]).unwrap();
    assert_eq!(again[0].added, 0, "already in the document");
    let reopened = open(&path);
    assert_eq!(reopened.list_types().unwrap().len(), 1);
    assert_eq!(
        titles(&reopened, week_of(date(2026, 7, 20))),
        ["Trip to the coast"]
    );
}
