//! Deleting a type with its events, and undoing it.

use super::*;
use crate::TypeChange;

fn dentist_and_gym(store: &mut Store, work: TypeId, home: TypeId) -> (EventId, EventId, EventId) {
    let thursday = |hour| at(date(2026, 11, 26).at(hour, 0, 0, 0), 20);
    let dentist = store
        .add_event(input(work, "Dentist", thursday(9)))
        .unwrap();
    let review = store
        .add_event(input(work, "Review", thursday(11)))
        .unwrap();
    let gym = store.add_event(input(home, "Gym", thursday(18))).unwrap();
    (dentist.id, review.id, gym.id)
}

#[test]
fn a_deleted_type_takes_its_events_and_comes_back_with_them() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let home = store.add_type(TypeName::parse("Home").unwrap()).unwrap();
    let (_, review, _) = dentist_and_gym(&mut store, work.id, home.id);
    let week = week_of(date(2026, 11, 23));
    // Deleted on its own before: undoing the type's delete must not bring it back.
    store
        .delete_event(review, "2026-11-20T08:00:00Z".parse().unwrap())
        .unwrap();
    assert_eq!(store.type_event_count(work.id).unwrap(), 1);

    store
        .delete_type(work.id, "2026-11-26T10:00:00Z".parse().unwrap())
        .unwrap();
    assert_eq!(store.list_types().unwrap(), std::slice::from_ref(&home));
    assert_eq!(titles(&store, week), ["Gym"]);
    let mut reopened = open(&path);
    assert_eq!(reopened.list_types().unwrap(), std::slice::from_ref(&home));
    assert_eq!(titles(&reopened, week), ["Gym"]);

    reopened.restore_type(work.id).unwrap();
    assert_eq!(reopened.list_types().unwrap(), [work.clone(), home.clone()]);
    assert_eq!(titles(&reopened, week), ["Dentist", "Gym"]);
    let reopened = open(&path);
    assert_eq!(reopened.list_types().unwrap(), [work, home]);
    assert_eq!(titles(&reopened, week), ["Dentist", "Gym"]);
}

#[test]
fn the_last_type_is_not_deleted_and_nothing_is_written() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let saved = fs::read(&path).unwrap();

    let refused = store.delete_type(work.id, NOW);
    assert!(matches!(refused, Err(StoreError::LastType)), "{refused:?}");
    assert_eq!(store.list_types().unwrap(), [work]);
    assert_eq!(fs::read(&path).unwrap(), saved);
}

#[test]
fn a_deleted_type_takes_no_events_and_no_changes() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    store.add_type(TypeName::parse("Home").unwrap()).unwrap();
    store.delete_type(work.id, NOW).unwrap();

    let added = store.add_event(input(
        work.id,
        "Dentist",
        at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
    ));
    assert!(
        matches!(added, Err(StoreError::NoSuchType { .. })),
        "{added:?}"
    );
    let renamed = store.update_type(
        work.id,
        TypeChange {
            name: Some(TypeName::parse("Job").unwrap()),
            ..TypeChange::default()
        },
    );
    assert!(
        matches!(renamed, Err(StoreError::NoSuchType { .. })),
        "{renamed:?}"
    );
    assert!(matches!(
        store.type_event_count(work.id),
        Err(StoreError::NoSuchType { .. })
    ));
}

#[test]
fn opening_purges_a_type_deleted_more_than_30_days_before_with_its_events() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let home = store.add_type(TypeName::parse("Home").unwrap()).unwrap();
    let (dentist, _, gym) = dentist_and_gym(&mut store, work.id, home.id);
    let now: Timestamp = "2026-12-31T12:00:00Z".parse().unwrap();
    store
        .delete_type(work.id, now - SignedDuration::from_hours(31 * 24))
        .unwrap();
    drop(store);

    let mut purged = Store::open(&path, TestZones, now).unwrap();
    let types = purged.types_map().unwrap().unwrap();
    assert!(
        map_at(&purged.doc, &types, &work.id.to_string())
            .unwrap()
            .is_none()
    );
    let events = events_map(&purged.doc).unwrap().unwrap();
    assert!(
        map_at(&purged.doc, &events, &dentist.to_string())
            .unwrap()
            .is_none()
    );
    assert!(
        map_at(&purged.doc, &events, &gym.to_string())
            .unwrap()
            .is_some()
    );
    assert!(matches!(
        purged.restore_type(work.id),
        Err(StoreError::NoSuchType { .. })
    ));
}
