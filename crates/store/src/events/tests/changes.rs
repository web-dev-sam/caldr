//! Adding, changing, deleting and purging events, and changes from two devices merging.

use caldr_core::FoundOccurrence;

use super::*;

#[test]
fn an_added_event_shows_in_its_week_after_reopening() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let mut new = input(
        work.id,
        "Dentist",
        at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
    );
    new.location = Place::parse("Main street 1", LatLon::new(52.37, 4.89));
    new.description = "Bring the card".to_owned();
    let added = store.add_event(new).unwrap();

    let reopened = open(&path);
    let found = reopened
        .occurrences(week_of(date(2026, 11, 23)), &home(), NOW)
        .unwrap();
    assert_eq!(found.len(), 1);
    let occurrence = &found[0];
    assert_eq!(occurrence.event_id, added.id);
    assert_eq!(occurrence.type_id, work.id);
    assert_eq!(occurrence.title.as_str(), "Dentist");
    assert_eq!(occurrence.when, added.when);
    assert_eq!(occurrence.location, added.location);
    assert_eq!(occurrence.description, "Bring the card");
    assert_eq!(
        (occurrence.start, occurrence.end),
        (
            date(2026, 11, 26).at(9, 0, 0, 0),
            date(2026, 11, 26).at(9, 20, 0, 0)
        )
    );
    assert_eq!(
        titles(&reopened, week_of(date(2026, 11, 30))),
        Vec::<String>::new()
    );
}

#[test]
fn an_event_of_a_type_that_does_not_exist_is_refused_and_writes_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let missing = TypeId::new(Uuid::from_u128(9));
    let new = input(
        missing,
        "Dentist",
        at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
    );
    assert!(matches!(
        store.add_event(new),
        Err(StoreError::NoSuchType { id }) if id == missing
    ));
    assert!(!path.exists());
}

#[test]
fn an_update_moves_the_event_and_persists() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let home_type = store.add_type(TypeName::parse("Home").unwrap()).unwrap();
    let added = store
        .add_event(input(
            work.id,
            "Dentist",
            at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
        ))
        .unwrap();

    let updated = store
        .update_event(
            added.id,
            patch(EventPatch {
                type_id: Some(home_type.id),
                title: Some("Dentist (moved)".to_owned()),
                when: Some(WhenInput::AllDay {
                    date: "2026-12-02".to_owned(),
                    days: 2,
                }),
                location: Some("Clinic".to_owned()),
                location_lat_lon: None,
                description: Some("Ask about the bill".to_owned()),
                ..EventPatch::default()
            }),
        )
        .unwrap();
    assert_eq!(updated.type_id, home_type.id);
    assert_eq!(updated.location, Place::parse("Clinic", None));

    let reopened = open(&path);
    assert_eq!(
        titles(&reopened, week_of(date(2026, 11, 23))),
        Vec::<String>::new()
    );
    let found = reopened
        .occurrences(week_of(date(2026, 11, 30)), &home(), NOW)
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title.as_str(), "Dentist (moved)");
    assert_eq!(found[0].description, "Ask about the bill");
    assert_eq!(found[0].when, updated.when);

    let mut store = reopened;
    store
        .update_event(
            added.id,
            patch(EventPatch {
                location: Some(String::new()),
                ..EventPatch::default()
            }),
        )
        .unwrap();
    assert_eq!(stored(&store, added.id, &[LOCATION]), None);
}

#[test]
fn updating_or_deleting_an_event_that_does_not_exist_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let missing = EventId::new(Uuid::from_u128(7));
    let change = patch(EventPatch {
        title: Some("Lunch".to_owned()),
        ..EventPatch::default()
    });
    assert!(matches!(
        store.update_event(missing, change),
        Err(StoreError::NoSuchEvent { id }) if id == missing
    ));
    assert!(matches!(
        store.delete_event(missing, Timestamp::UNIX_EPOCH),
        Err(StoreError::NoSuchEvent { .. })
    ));
    assert!(matches!(
        store.restore_event(missing),
        Err(StoreError::NoSuchEvent { .. })
    ));
}

#[test]
fn a_deleted_event_is_hidden_kept_and_can_be_restored() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let week = week_of(date(2026, 11, 23));
    let added = store
        .add_event(input(
            work.id,
            "Dentist",
            at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
        ))
        .unwrap();
    let at: Timestamp = "2026-11-26T10:00:00Z".parse().unwrap();
    store.delete_event(added.id, at).unwrap();
    assert_eq!(titles(&store, week), Vec::<String>::new());

    let mut reopened = open(&path);
    assert_eq!(titles(&reopened, week), Vec::<String>::new());
    assert_eq!(
        stored(&reopened, added.id, &[DELETED_AT]).as_deref(),
        Some("\"2026-11-26T10:00:00Z\"")
    );
    reopened.restore_event(added.id).unwrap();
    assert_eq!(titles(&reopened, week), ["Dentist"]);
    assert_eq!(titles(&open(&path), week), ["Dentist"]);
}

/// Opening purges what was deleted more than 30 days before, by its own key: the other events,
/// the types and a recent delete stay as they were.
#[test]
fn opening_purges_events_deleted_more_than_30_days_before() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let week = week_of(date(2026, 11, 23));
    let event = |store: &mut Store, title: &str| {
        store
            .add_event(input(
                work.id,
                title,
                at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
            ))
            .unwrap()
    };
    let old = event(&mut store, "Old");
    let recent = event(&mut store, "Recent");
    event(&mut store, "Kept");
    let now: Timestamp = "2026-12-31T12:00:00Z".parse().unwrap();
    store
        .delete_event(old.id, now - SignedDuration::from_hours(31 * 24))
        .unwrap();
    store
        .delete_event(recent.id, now - SignedDuration::from_hours(29 * 24))
        .unwrap();
    drop(store);
    let saved = fs::read(&path).unwrap();

    let mut purged = Store::open(&path, TestZones, now).unwrap();
    let events = events_map(&purged.doc).unwrap().unwrap();
    assert!(
        map_at(&purged.doc, &events, &old.id.to_string())
            .unwrap()
            .is_none()
    );
    assert!(stored(&purged, recent.id, &[DELETED_AT]).is_some());
    assert_eq!(titles(&purged, week), ["Kept"]);
    assert_eq!(purged.list_types().unwrap(), [work]);
    assert_eq!(fs::read(&path).unwrap(), saved, "opening writes nothing");

    purged.add_type(TypeName::parse("Home").unwrap()).unwrap();
    drop(purged);
    let reopened = open(&path);
    let events = events_map(&reopened.doc).unwrap().unwrap();
    assert!(
        map_at(&reopened.doc, &events, &old.id.to_string())
            .unwrap()
            .is_none()
    );
    assert!(stored(&reopened, recent.id, &[DELETED_AT]).is_some());
}

/// A rename on one device and a resize plus typing in the description on another all survive the
/// merge. Were `update_event` to rewrite unchanged fields, the side with the higher actor id would
/// win them and the other side's edits would be lost.
#[test]
fn an_update_writes_only_what_changed_and_merges_with_another_device() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let mut new = input(
        work.id,
        "Dentist",
        at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
    );
    new.description = "Bring the card".to_owned();
    let added = store.add_event(new).unwrap();
    let other = store
        .add_event(input(
            work.id,
            "Lunch",
            at(date(2026, 11, 26).at(12, 0, 0, 0), 60),
        ))
        .unwrap();
    store.doc.set_actor(ActorId::from([0xFF; 16]));
    let mut elsewhere = Store {
        path: folder.path().join("elsewhere.automerge"),
        doc: store.doc.fork().with_actor(ActorId::from([0x00; 16])),
        zones: Box::new(TestZones),
        index: HashMap::new(),
        saved_heads: Vec::new(),
    };
    elsewhere
        .update_event(
            added.id,
            patch(EventPatch {
                title: Some("Dentist (Dr. Bos)".to_owned()),
                description: Some("Bring the insurance card".to_owned()),
                ..EventPatch::default()
            }),
        )
        .unwrap();

    // Sends every field, as the panel does after a resize and a note; only two differ.
    store
        .update_event(
            added.id,
            patch(EventPatch {
                type_id: Some(work.id),
                title: Some("Dentist".to_owned()),
                when: Some(at(date(2026, 11, 26).at(9, 0, 0, 0), 45)),
                location: Some(String::new()),
                location_lat_lon: None,
                description: Some("Bring the card, 10 min early".to_owned()),
                ..EventPatch::default()
            }),
        )
        .unwrap();
    store.doc.merge(&mut elsewhere.doc).unwrap();

    assert_eq!(
        stored(&store, added.id, &[TITLE]).as_deref(),
        Some("\"Dentist (Dr. Bos)\"")
    );
    assert_eq!(
        stored(&store, added.id, &[WHEN, DURATION]).as_deref(),
        Some("45")
    );
    assert_eq!(
        stored(&store, added.id, &[DESCRIPTION]).as_deref(),
        Some("Bring the insurance card, 10 min early")
    );
    assert_eq!(
        stored(&store, other.id, &[TITLE]).as_deref(),
        Some("\"Lunch\"")
    );
}

#[test]
fn fields_and_events_this_build_does_not_know_survive_its_changes() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    fs::write(&path, store.doc.save()).unwrap();
    let mut newer = AutoCommit::load(&fs::read(&path).unwrap()).unwrap();
    let events = newer.put_object(ROOT, EVENTS, ObjType::Map).unwrap();
    let known = "00000000-0000-4000-8000-000000000001";
    let event = newer.put_object(&events, known, ObjType::Map).unwrap();
    newer.put(&event, TYPE_ID, work.id.to_string()).unwrap();
    newer.put(&event, TITLE, "Water the plants").unwrap();
    let when = newer.put_object(&event, WHEN, ObjType::Map).unwrap();
    newer.put(&when, KIND, ALL_DAY).unwrap();
    newer.put(&when, START, "2026-11-26").unwrap();
    newer.put(&when, DAYS, 1_u64).unwrap();
    newer.put(&event, "completable", true).unwrap();
    // A kind this build does not know: left out of the week, and left in the document.
    let unknown = "00000000-0000-4000-8000-000000000002";
    let floating = newer.put_object(&events, unknown, ObjType::Map).unwrap();
    newer.put(&floating, TITLE, "Someday").unwrap();
    let when = newer.put_object(&floating, WHEN, ObjType::Map).unwrap();
    newer.put(&when, KIND, "floating").unwrap();
    newer.put(&when, START, "2026-11-26").unwrap();
    fs::write(&path, newer.save()).unwrap();

    let mut store = open(&path);
    let week = week_of(date(2026, 11, 23));
    assert_eq!(titles(&store, week), ["Water the plants"]);
    let known = EventId::parse(known).unwrap();
    store
        .update_event(
            known,
            patch(EventPatch {
                title: Some("Water the ferns".to_owned()),
                ..EventPatch::default()
            }),
        )
        .unwrap();
    store
        .add_event(input(
            work.id,
            "Lunch",
            at(date(2026, 11, 26).at(12, 0, 0, 0), 60),
        ))
        .unwrap();

    let reopened = open(&path);
    assert_eq!(titles(&reopened, week), ["Lunch", "Water the ferns"]);
    assert_eq!(
        stored(&reopened, known, &["completable"]).as_deref(),
        Some("true")
    );
    let unknown = EventId::parse(unknown).unwrap();
    assert_eq!(
        stored(&reopened, unknown, &[WHEN, KIND]).as_deref(),
        Some("\"floating\"")
    );
}

#[test]
fn one_occurrence_is_found_where_it_moved_or_said_deleted_or_gone() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let thursday = date(2026, 11, 26).at(9, 0, 0, 0);
    let added = store
        .add_event(input(work.id, "Dentist", at(thursday, 20)))
        .unwrap();
    store
        .update_event(
            added.id,
            patch(EventPatch {
                when: Some(at(date(2026, 12, 8).at(10, 0, 0, 0), 20)),
                ..EventPatch::default()
            }),
        )
        .unwrap();

    let found = store
        .find_occurrence(added.id, OccurrenceKey::new(thursday), &home(), NOW)
        .unwrap();
    let FoundOccurrence::Shown { occurrence } = found else {
        panic!("the moved event is found: {found:?}")
    };
    assert_eq!(occurrence.start, date(2026, 12, 8).at(10, 0, 0, 0));

    store.delete_event(added.id, NOW).unwrap();
    assert_eq!(
        store
            .find_occurrence(added.id, OccurrenceKey::new(thursday), &home(), NOW)
            .unwrap(),
        FoundOccurrence::Deleted
    );
    let missing = EventId::new(uuid::Uuid::nil());
    assert_eq!(
        store
            .find_occurrence(missing, OccurrenceKey::new(thursday), &home(), NOW)
            .unwrap(),
        FoundOccurrence::Gone
    );
}
