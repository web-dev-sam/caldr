use caldr_core::{TimeZoneName, TypeName};
use caldr_ics::{read_zip, write_zip};

use super::*;

const PERSONAL: &str = include_str!("../../../crates/ics/tests/data/you@gmail.com.ics");
const KIDS: &str =
    include_str!("../../../crates/ics/tests/data/c_8f3a0e1b2c@group.calendar.google.com.ics");

fn google_export() -> Vec<u8> {
    write_zip(&[
        ("you@gmail.com.ics", PERSONAL),
        ("c_8f3a0e1b2c@group.calendar.google.com.ics", KIDS),
        ("broken.ics", "BEGIN:VCALENDAR\nVERSION:2.0\n"),
    ])
    .unwrap()
}

/// What `import_file` does once the fs plugin has read the file.
fn import_bytes(
    store: &mut Store,
    bytes: &[u8],
    file_name: &str,
) -> Result<ImportReport, AppError> {
    let home = TimeZoneName::new("Europe/Berlin");
    let read = read_calendar_file(bytes, Some(file_name), &home, &SystemZones)?;
    import(store, Some(file_name.to_owned()), read)
}

fn counts(report: &ImportReport) -> Vec<(String, u32, u32, u32)> {
    report
        .calendars
        .iter()
        .map(|c| {
            (
                c.kind.name.as_str().to_owned(),
                c.added,
                c.updated,
                c.unchanged,
            )
        })
        .collect()
}

#[test]
fn googles_export_zip_imports_once_and_reports_what_it_could_not() {
    let folder = tempfile::tempdir().unwrap();
    let zip = google_export();
    let mut store = Store::open(
        folder.path().join("caldr.automerge"),
        SystemZones,
        Timestamp::UNIX_EPOCH,
    )
    .unwrap();

    let first = import_bytes(&mut store, &zip, "you@gmail.com.zip").unwrap();
    assert_eq!(first.file_name.as_deref(), Some("you@gmail.com.zip"));
    assert_eq!(
        counts(&first),
        [
            ("Personal".to_owned(), 5, 0, 0),
            ("Kids".to_owned(), 4, 0, 0)
        ]
    );
    assert_eq!(first.unreadable.len(), 1);
    assert_eq!(first.unreadable[0].name, "broken");
    assert!(
        first.calendars[1]
            .notes
            .iter()
            .any(|note| note.what == "VTODO"),
        "the to-do is reported: {:?}",
        first.calendars[1].notes
    );

    let again = import_bytes(&mut store, &zip, "you@gmail.com.zip").unwrap();
    assert_eq!(
        counts(&again),
        [
            ("Personal".to_owned(), 0, 0, 5),
            ("Kids".to_owned(), 0, 0, 4)
        ]
    );
}

#[test]
fn a_file_that_is_no_calendar_is_refused_in_plain_words() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = Store::open(
        folder.path().join("caldr.automerge"),
        SystemZones,
        Timestamp::UNIX_EPOCH,
    )
    .unwrap();
    let refused = import_bytes(&mut store, b"shopping: milk", "notes.ics");
    assert!(matches!(refused, Err(AppError::NotACalendarFile)));
    let broken = import_bytes(&mut store, b"BEGIN:VCALENDAR\nBEGIN:VEVENT\n", "x.ics");
    assert!(matches!(
        broken,
        Err(AppError::UnreadableCalendarFile { .. })
    ));
    let all_broken = write_zip(&[
        ("a.ics", "BEGIN:VCALENDAR\nVERSION:2.0\n"),
        ("b.ics", "BEGIN:VCALENDAR\nBEGIN:VEVENT\n"),
    ])
    .unwrap();
    let refused = import_bytes(&mut store, &all_broken, "export.zip");
    assert!(
        matches!(&refused, Err(AppError::UnreadableCalendarFile { reason }) if reason.ends_with("(in a)")),
        "{refused:?}"
    );
    assert_eq!(store.list_types().unwrap(), []);
}

#[test]
fn everything_exports_as_a_zip_of_one_calendar_per_type() {
    let name = |text: &str| TypeName::parse(text).unwrap();
    let export = |text: &str| TypeExport {
        name: name(text),
        text: format!("BEGIN:VCALENDAR\nX-WR-CALNAME:{text}\nEND:VCALENDAR\n"),
    };
    let (file, bytes) =
        export_file(None, vec![export("Work"), export("work"), export("A/B")]).unwrap();
    assert_eq!(file, "caldr.zip");
    let names: Vec<_> = read_zip(&bytes)
        .unwrap()
        .into_iter()
        .map(|member| member.name)
        .collect();
    assert_eq!(names, ["Work.ics", "work (2).ics", "A-B.ics"]);
    assert_eq!(safe_name("Notes. "), "Notes");
    assert_eq!(safe_name("con"), "con-");
    assert_eq!(safe_name("COM3"), "COM3-");
    assert_eq!(safe_name("Common"), "Common");
    assert_eq!(safe_name(" ..."), "calendar");

    let work = TypeId::parse("00000000-0000-0000-0000-000000000000").unwrap();
    let (file, bytes) = export_file(Some(work), vec![export("Work")]).unwrap();
    assert_eq!(file, "Work.ics");
    assert!(bytes.starts_with(b"BEGIN:VCALENDAR"));
}
