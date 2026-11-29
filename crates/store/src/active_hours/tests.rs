use std::fs;

use automerge::transaction::Transactable;
use automerge::{AutoCommit, ObjType, ReadDoc, ScalarValue, Value};
use caldr_core::TypeName;
use jiff::Timestamp;

use super::*;
use crate::TYPES;
use crate::latest::tests::sync;
use crate::tests::{elsewhere, open};

const OLDER_FILE: &[u8] = include_bytes!("../../fixtures/two-devices-before-edit-times.automerge");

fn hours(start: &str, end: &str) -> ActiveHours {
    ActiveHours::parse(start, end).unwrap()
}

fn ten() -> Timestamp {
    "2026-11-28T10:00:00Z".parse().unwrap()
}

fn five_past_ten() -> Timestamp {
    "2026-11-28T10:05:00Z".parse().unwrap()
}

#[test]
fn active_hours_start_at_the_default_and_survive_reopening() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    assert_eq!(store.active_hours().unwrap(), ActiveHours::default());
    store.set_active_hours(hours("07:00", "23:00")).unwrap();
    store.set_active_hours(hours("06:30", "22:15")).unwrap();
    assert_eq!(open(&path).active_hours().unwrap(), hours("06:30", "22:15"));
}

/// A file written before active hours existed opens as it did, with the default, and takes them.
#[test]
fn a_file_from_before_active_hours_opens_with_the_default_and_takes_them() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    fs::write(&path, OLDER_FILE).unwrap();
    let mut store = open(&path);
    let types = store.list_types().unwrap();
    assert_eq!(store.active_hours().unwrap(), ActiveHours::default());
    store.set_active_hours(hours("09:00", "17:00")).unwrap();
    let reopened = open(&path);
    assert_eq!(reopened.active_hours().unwrap(), hours("09:00", "17:00"));
    assert_eq!(reopened.list_types().unwrap(), types);
}

/// The hours changed on two devices apart: after they sync, both show the later edit, both ends of
/// it, never one end from each.
#[test]
fn the_later_change_of_the_hours_shows_on_both_devices() {
    let folder = tempfile::tempdir().unwrap();
    let mut one = open(folder.path().join("caldr.automerge"));
    one.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let mut other = elsewhere(&mut one, folder.path().join("elsewhere.automerge"));
    // Automerge alone would pick `one`'s value (the higher actor id); `other` edits later.
    one.clock = ten;
    other.clock = five_past_ten;
    other.set_active_hours(hours("06:00", "22:00")).unwrap();
    one.set_active_hours(hours("09:00", "17:00")).unwrap();
    sync(&mut one, &mut other);
    assert_eq!(one.active_hours().unwrap(), hours("06:00", "22:00"));
    assert_eq!(other.active_hours().unwrap(), hours("06:00", "22:00"));
}

/// What a newer build may write there reads as the default and stays until the hours are changed.
#[test]
fn hours_this_build_cannot_read_show_the_default_and_are_kept() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut newer = AutoCommit::new();
    newer.put_object(ROOT, TYPES, ObjType::Map).unwrap();
    let hours_map = newer.put_object(ROOT, ACTIVE_HOURS, ObjType::Map).unwrap();
    newer.put(&hours_map, "monday", "08:00-18:00").unwrap();
    fs::write(&path, newer.save()).unwrap();

    let mut store = open(&path);
    assert_eq!(store.active_hours().unwrap(), ActiveHours::default());
    store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let reopened = open(&path);
    assert!(matches!(
        reopened.doc.get(ROOT, ACTIVE_HOURS).unwrap(),
        Some((Value::Object(ObjType::Map), _))
    ));

    store.set_active_hours(hours("10:00", "18:00")).unwrap();
    let reopened = open(&path);
    assert!(matches!(
        reopened.doc.get(ROOT, ACTIVE_HOURS).unwrap(),
        Some((Value::Scalar(text), _)) if *text == ScalarValue::Str("10:00-18:00".into())
    ));
    assert_eq!(reopened.active_hours().unwrap(), hours("10:00", "18:00"));
}
