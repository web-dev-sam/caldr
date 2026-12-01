use automerge::transaction::Transactable;
use automerge::{AutoCommit, ROOT, ReadDoc};
use caldr_core::{MoveStep, TypeId, TypeName};
use std::fs;
use uuid::Uuid;

use crate::latest::tests::sync;
use crate::tests::{elsewhere, open};
use crate::{NAME, PLACE, Store, StoreError, TYPES};

fn name(text: &str) -> TypeName {
    TypeName::parse(text).unwrap()
}

fn names(store: &Store) -> Vec<String> {
    store
        .list_types()
        .unwrap()
        .into_iter()
        .map(|kind| kind.name.as_str().to_owned())
        .collect()
}

#[test]
fn types_list_in_the_order_added_and_keep_a_move_after_reopening() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    store.add_type(name("Personal")).unwrap();
    let birthdays = store.add_type(name("Birthdays")).unwrap();
    let work = store.add_type(name("Work")).unwrap();
    assert_eq!(names(&store), ["Personal", "Birthdays", "Work"]);

    store.move_type(work.id, MoveStep::Up).unwrap();
    store.move_type(birthdays.id, MoveStep::Down).unwrap();
    assert_eq!(names(&store), ["Personal", "Work", "Birthdays"]);
    store.move_type(work.id, MoveStep::Up).unwrap();
    assert_eq!(names(&open(&path)), ["Work", "Personal", "Birthdays"]);
}

#[test]
fn a_type_at_the_end_it_moves_towards_stays_and_nothing_is_written() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let personal = store.add_type(name("Personal")).unwrap();
    let work = store.add_type(name("Work")).unwrap();
    let heads = store.doc.get_heads();
    store.move_type(personal.id, MoveStep::Up).unwrap();
    store.move_type(work.id, MoveStep::Down).unwrap();
    assert_eq!(store.doc.get_heads(), heads);
    assert_eq!(names(&store), ["Personal", "Work"]);
}

#[test]
fn moving_a_type_that_does_not_exist_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let missing = TypeId::new(Uuid::from_u128(7));
    assert!(matches!(
        store.move_type(missing, MoveStep::Up),
        Err(StoreError::NoSuchType { id }) if id == missing
    ));
    let work = store.add_type(name("Work")).unwrap();
    store.add_type(name("Home")).unwrap();
    store
        .delete_type(work.id, jiff::Timestamp::UNIX_EPOCH)
        .unwrap();
    assert!(matches!(
        store.move_type(work.id, MoveStep::Up),
        Err(StoreError::NoSuchType { .. })
    ));
}

/// Types written before the list had an order list by name, as they did; the first move places
/// them all, and a type added after them goes last.
#[test]
fn types_from_before_places_list_by_name_until_the_first_move() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut older = AutoCommit::new();
    let types = older
        .put_object(ROOT, TYPES, automerge::ObjType::Map)
        .unwrap();
    for (id, type_name) in [(1, "Work"), (2, "Birthdays"), (3, "Personal")] {
        let key = TypeId::new(Uuid::from_u128(id)).to_string();
        let kind = older
            .put_object(&types, key, automerge::ObjType::Map)
            .unwrap();
        older.put(&kind, NAME, type_name).unwrap();
        older.put(&kind, "color", "blue").unwrap();
    }
    fs::write(&path, older.save()).unwrap();

    let mut store = open(&path);
    assert_eq!(names(&store), ["Birthdays", "Personal", "Work"]);
    store.add_type(name("Errands")).unwrap();
    assert_eq!(names(&store), ["Birthdays", "Personal", "Work", "Errands"]);

    let personal = TypeId::new(Uuid::from_u128(3));
    store.move_type(personal, MoveStep::Up).unwrap();
    let reopened = open(&path);
    assert_eq!(
        names(&reopened),
        ["Personal", "Birthdays", "Work", "Errands"]
    );
    let (_, types) = reopened.doc.get(ROOT, TYPES).unwrap().unwrap();
    for item in reopened.doc.map_range(&types, ..) {
        assert!(
            reopened.doc.get(item.id(), PLACE).unwrap().is_some(),
            "every type has a place"
        );
    }
}

/// Each device moves another type; after syncing both moves show, alike on both.
#[test]
fn moves_of_different_types_on_two_devices_both_survive_the_merge() {
    let folder = tempfile::tempdir().unwrap();
    let mut desk = open(folder.path().join("desk.automerge"));
    let a = desk.add_type(name("A")).unwrap();
    desk.add_type(name("B")).unwrap();
    desk.add_type(name("C")).unwrap();
    let d = desk.add_type(name("D")).unwrap();
    let mut phone = elsewhere(&mut desk, folder.path().join("phone.automerge"));

    desk.move_type(d.id, MoveStep::Up).unwrap();
    phone.move_type(a.id, MoveStep::Down).unwrap();
    sync(&mut desk, &mut phone);

    assert_eq!(names(&desk), ["B", "A", "D", "C"]);
    assert_eq!(names(&phone), names(&desk));
}
