use std::fs;

use caldr_core::{
    DayRange, EventId, EventInput, EventPatch, NewEvent, TimeZoneName, TypeName, WhenInput, Zones,
};
use jiff::civil::date;
use jiff::{SignedDuration, Timestamp};

use super::*;
use crate::tests::{TestZones, open, test_clock};

const HOME: &str = "Europe/Amsterdam";
const OLDER_FILE: &[u8] = include_bytes!("../../fixtures/two-devices-before-edit-times.automerge");

fn event(type_id: TypeId, title: &str, day: i8) -> NewEvent {
    EventInput {
        type_id: Some(type_id),
        title: title.to_owned(),
        when: WhenInput::Timed {
            date: date(2026, 11, day).to_string(),
            time: "09:00".to_owned(),
            zone: HOME.to_owned(),
            duration: 30,
        },
        repeat: None,
        end: None,
        completable: None,
        location: String::new(),
        location_lat_lon: None,
        description: String::new(),
        reminder: None,
    }
    .check(&TestZones)
    .unwrap()
}

/// The titles shown in November 2026, sorted.
fn titles(store: &Store) -> Vec<String> {
    let home = TestZones.get(&TimeZoneName::new(HOME)).unwrap();
    let range = DayRange {
        first: date(2026, 11, 1),
        days: 30,
    };
    let mut titles: Vec<String> = store
        .occurrences(range, &home, Timestamp::UNIX_EPOCH)
        .unwrap()
        .into_iter()
        .map(|found| found.title.as_str().to_owned())
        .collect();
    titles.sort();
    titles
}

fn type_names(store: &Store) -> Vec<String> {
    store
        .list_types()
        .unwrap()
        .into_iter()
        .map(|kind| kind.name.as_str().to_owned())
        .collect()
}

#[test]
fn backup_settings_start_unset_and_survive_reopening() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    assert_eq!(store.backup_key().unwrap(), None);
    assert_eq!(store.backup_device().unwrap(), None);
    store.set_backup_key("age1first").unwrap();
    store.set_backup_device("ab12").unwrap();
    store.set_backup_key("age1second").unwrap();
    let reopened = open(&path);
    assert_eq!(
        reopened.backup_key().unwrap().as_deref(),
        Some("age1second")
    );
    assert_eq!(reopened.backup_device().unwrap().as_deref(), Some("ab12"));
}

/// A file written before backups existed opens as it did, with no backup settings, and takes them.
#[test]
fn a_file_from_before_backups_opens_and_takes_the_settings() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    fs::write(&path, OLDER_FILE).unwrap();
    let mut store = open(&path);
    let types = type_names(&store);
    let shown = titles(&store);
    assert_eq!(store.backup_key().unwrap(), None);
    store.set_backup_key("age1key").unwrap();
    let reopened = open(&path);
    assert_eq!(reopened.backup_key().unwrap().as_deref(), Some("age1key"));
    assert_eq!(type_names(&reopened), types);
    assert_eq!(titles(&reopened), shown);
}

/// The reminder to save the key: off without a key, on for each new key until that key is marked
/// saved, and the mark survives reopening. Marking a key the calendar no longer holds (one replaced
/// meanwhile) marks nothing. An older file has no mark: its key reads as not saved.
#[test]
fn a_new_key_is_unsaved_until_marked_and_the_mark_survives_reopening() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    fs::write(&path, OLDER_FILE).unwrap();
    let mut store = open(&path);
    assert!(!store.backup_key_saved().unwrap());
    store.mark_backup_key_saved("age1first").unwrap();
    assert!(!store.backup_key_saved().unwrap());
    store.set_backup_key("age1first").unwrap();
    assert!(!store.backup_key_saved().unwrap());
    store.mark_backup_key_saved("age1first").unwrap();
    assert!(open(&path).backup_key_saved().unwrap());
    store.set_backup_key("age1second").unwrap();
    assert!(!open(&path).backup_key_saved().unwrap());
    store.mark_backup_key_saved("age1first").unwrap();
    assert!(!open(&path).backup_key_saved().unwrap());
    store.mark_backup_key_saved("age1second").unwrap();
    assert!(open(&path).backup_key_saved().unwrap());
}

/// Which backup device has no folder starts unset, and survives reopening.
#[test]
fn a_backup_device_without_a_folder_survives_reopening() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    assert_eq!(store.backup_device_without_folder().unwrap(), None);
    store.set_backup_device_without_folder("bb22").unwrap();
    assert_eq!(
        open(&path)
            .backup_device_without_folder()
            .unwrap()
            .as_deref(),
        Some("bb22")
    );
    store.set_backup_device_without_folder("").unwrap();
    assert_eq!(
        open(&path)
            .backup_device_without_folder()
            .unwrap()
            .as_deref(),
        Some("")
    );
}

/// What the backup has and the calendar lost comes back: a deleted event, a deleted type with its
/// events, an event purged for good. An event changed since keeps its change; one added since stays.
#[test]
fn bringing_back_restores_what_is_missing_and_keeps_what_changed() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let work = store.add_first_type().unwrap().unwrap();
    let hobby = store.add_type(TypeName::parse("Hobby").unwrap()).unwrap();
    let deleted = store.add_event(event(work.id, "Deleted", 2)).unwrap();
    let changed = store.add_event(event(work.id, "Before", 3)).unwrap();
    let purged = store.add_event(event(work.id, "Purged", 4)).unwrap();
    store.add_event(event(hobby.id, "Climbing", 5)).unwrap();
    let backup = store.document_bytes();

    store.delete_event(deleted.id, test_clock()).unwrap();
    let edit = EventPatch {
        title: Some("After".to_owned()),
        ..EventPatch::default()
    };
    store
        .update_event(changed.id, edit.check(&TestZones).unwrap())
        .unwrap();
    store
        .delete_event(purged.id, Timestamp::UNIX_EPOCH)
        .unwrap();
    store.purge_deleted(test_clock()).unwrap();
    store.delete_type(hobby.id, test_clock()).unwrap();
    store.add_event(event(work.id, "Added since", 6)).unwrap();
    assert_eq!(titles(&store), ["Added since", "After"]);

    let brought = store.bring_back(&backup).unwrap();
    assert_eq!(
        brought,
        BroughtBack {
            types: 1,
            events: 3
        }
    );
    let expected = ["Added since", "After", "Climbing", "Deleted", "Purged"];
    assert_eq!(titles(&store), expected);
    assert_eq!(type_names(&store), ["Personal", "Hobby"]);
    // Saved, and nothing is brought back twice.
    let mut reopened = open(folder.path().join("caldr.automerge"));
    assert_eq!(titles(&reopened), expected);
    assert_eq!(
        reopened.bring_back(&backup).unwrap(),
        BroughtBack::default()
    );
}

#[test]
fn starting_from_a_backup_takes_its_calendar_on_an_empty_store_only() {
    let folder = tempfile::tempdir().unwrap();
    let mut source = open(folder.path().join("source.automerge"));
    let kind = source.add_first_type().unwrap().unwrap();
    source.add_event(event(kind.id, "Dentist", 9)).unwrap();
    source.set_backup_key("age1key").unwrap();
    let backup = source.document_bytes();

    let path = folder.path().join("caldr.automerge");
    let mut fresh = open(&path);
    fresh.add_first_type().unwrap();
    assert!(fresh.is_empty().unwrap());
    fresh.start_from(&backup).unwrap();
    assert_eq!(titles(&fresh), ["Dentist"]);
    assert_eq!(fresh.backup_key().unwrap().as_deref(), Some("age1key"));
    assert_eq!(titles(&open(&path)), ["Dentist"]);

    assert!(!fresh.is_empty().unwrap());
    assert!(matches!(
        fresh.start_from(&backup),
        Err(StoreError::NotEmpty)
    ));
    let mut renamed = open(folder.path().join("renamed.automerge"));
    let first = renamed.add_first_type().unwrap().unwrap();
    let change = crate::TypeChange {
        name: Some(TypeName::parse("Mine").unwrap()),
        ..crate::TypeChange::default()
    };
    renamed.update_type(first.id, change).unwrap();
    assert!(matches!(
        renamed.start_from(&backup),
        Err(StoreError::NotEmpty)
    ));
    assert_eq!(type_names(&renamed), ["Mine"]);
}

#[test]
fn a_backup_that_is_no_calendar_is_refused_and_changes_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let kind = store.add_first_type().unwrap().unwrap();
    let id: EventId = store.add_event(event(kind.id, "Kept", 10)).unwrap().id;
    let heads = store.heads();
    assert!(matches!(
        store.bring_back(b"not a calendar"),
        Err(StoreError::UnreadableBackup { .. })
    ));
    assert!(matches!(
        summarize_backup(b"not a calendar"),
        Err(StoreError::UnreadableBackup { .. })
    ));
    assert_eq!(store.heads(), heads);
    store.delete_event(id, test_clock()).unwrap();
    assert!(matches!(
        store.start_from(b"not a calendar"),
        Err(StoreError::NotEmpty)
    ));
}

#[test]
fn a_summary_counts_what_the_backup_shows() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let kind = store.add_first_type().unwrap().unwrap();
    store.add_event(event(kind.id, "One", 11)).unwrap();
    let gone = store.add_event(event(kind.id, "Gone", 12)).unwrap();
    store.add_event(event(kind.id, "Two", 13)).unwrap();
    store
        .delete_event(
            gone.id,
            test_clock()
                .checked_sub(SignedDuration::from_hours(1))
                .unwrap(),
        )
        .unwrap();
    let summary = summarize_backup(&store.document_bytes()).unwrap();
    assert_eq!(
        summary,
        BackupSummary {
            types: 1,
            events: 2
        }
    );
}
