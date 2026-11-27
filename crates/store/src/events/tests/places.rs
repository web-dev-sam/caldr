//! Past places: counted from the events that use them, coordinates from the newest located use.

use super::*;

fn add_at(store: &mut Store, type_id: TypeId, start: DateTime, place: Option<Place>) -> Event {
    let mut new = input(type_id, "Visit", at(start, 30));
    new.location = place;
    store.add_event(new).unwrap()
}

fn instant(at: DateTime) -> Timestamp {
    at.to_zoned(home()).unwrap().timestamp()
}

#[test]
fn past_places_count_the_uses_of_events_that_are_not_deleted() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap().id;
    let dam = LatLon::new(52.373, 4.893);
    let latest = date(2026, 11, 20).at(12, 0, 0, 0);
    add_at(
        &mut store,
        work,
        date(2026, 11, 2).at(9, 0, 0, 0),
        Place::parse("Dam", None),
    );
    add_at(
        &mut store,
        work,
        date(2026, 11, 10).at(9, 0, 0, 0),
        Place::parse("Dam", dam),
    );
    add_at(&mut store, work, latest, Place::parse("Dam", None));
    add_at(
        &mut store,
        work,
        date(2026, 11, 3).at(7, 0, 0, 0),
        Place::parse("Gym", None),
    );
    add_at(&mut store, work, date(2026, 11, 4).at(7, 0, 0, 0), None);
    let gone = add_at(
        &mut store,
        work,
        date(2026, 11, 5).at(7, 0, 0, 0),
        Place::parse("Clinic", None),
    );
    store.delete_event(gone.id, Timestamp::UNIX_EPOCH).unwrap();

    let mut past = store.past_places().unwrap();
    past.sort_by(|a, b| a.place.label.cmp(&b.place.label));
    assert_eq!(
        past,
        [
            PastPlace {
                place: Place::parse("Dam", dam).unwrap(),
                uses: 3,
                last_used: instant(latest),
            },
            PastPlace {
                place: Place::parse("Gym", None).unwrap(),
                uses: 1,
                last_used: instant(date(2026, 11, 3).at(7, 0, 0, 0)),
            },
        ]
    );
}

#[test]
fn past_place_coordinates_come_from_its_newest_located_use() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap().id;
    let older = LatLon::new(52.0, 4.0);
    let newer = LatLon::new(52.373, 4.893);
    let typed = date(2026, 11, 20).at(12, 0, 0, 0);
    add_at(&mut store, work, typed, Place::parse("Dam", None));
    add_at(
        &mut store,
        work,
        date(2026, 11, 2).at(9, 0, 0, 0),
        Place::parse("Dam", older),
    );
    add_at(
        &mut store,
        work,
        date(2026, 11, 10).at(9, 0, 0, 0),
        Place::parse("Dam", newer),
    );
    assert_eq!(
        store.past_places().unwrap(),
        [PastPlace {
            place: Place::parse("Dam", newer).unwrap(),
            uses: 3,
            last_used: instant(typed),
        }]
    );
}

/// Past places read only `location`: an event whose other fields this build cannot read, so that
/// its week fails to load, still counts.
#[test]
fn past_places_read_only_each_events_location() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut doc = AutoCommit::new();
    let events = doc.put_object(ROOT, EVENTS, ObjType::Map).unwrap();
    let id = "00000000-0000-4000-8000-000000000001";
    let event = doc.put_object(&events, id, ObjType::Map).unwrap();
    doc.put(&event, TITLE, 7_u64).unwrap();
    doc.put_object(&event, DESCRIPTION, ObjType::List).unwrap();
    let when = doc.put_object(&event, WHEN, ObjType::Map).unwrap();
    doc.put(&when, KIND, ALL_DAY).unwrap();
    doc.put(&when, START, "2026-11-26").unwrap();
    doc.put(&when, DAYS, 1_u64).unwrap();
    let location = doc.put_object(&event, LOCATION, ObjType::Map).unwrap();
    doc.put(&location, LABEL, "Library").unwrap();
    // Half a coordinate pair is no coordinates.
    doc.put(&location, LAT, 52.0).unwrap();
    fs::write(&path, doc.save()).unwrap();

    let store = open(&path);
    assert!(matches!(
        store.occurrences(week_of(date(2026, 11, 23)), &home(), NOW),
        Err(StoreError::InvalidEvent { .. })
    ));
    let past = store.past_places().unwrap();
    assert_eq!(past.len(), 1);
    assert_eq!(past[0].place, Place::parse("Library", None).unwrap());
    assert_eq!(past[0].uses, 1);
    assert_eq!(past[0].last_used, "2026-11-26T00:00:00Z".parse().unwrap());
}

#[test]
fn a_picked_place_keeps_its_coordinates_until_it_is_retyped() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap().id;
    let added = add_at(&mut store, work, date(2026, 11, 26).at(9, 0, 0, 0), None);
    let dam = LatLon::new(52.373, 4.893);
    store
        .update_event(
            added.id,
            patch(EventPatch {
                location: Some("Dam".to_owned()),
                location_lat_lon: dam,
                ..EventPatch::default()
            }),
        )
        .unwrap();
    let reopened = open(&path);
    let found = reopened
        .occurrences(week_of(date(2026, 11, 23)), &home(), NOW)
        .unwrap();
    assert_eq!(found[0].location, Place::parse("Dam", dam));

    let mut store = reopened;
    let updated = store
        .update_event(
            added.id,
            patch(EventPatch {
                location: Some("Dam".to_owned()),
                ..EventPatch::default()
            }),
        )
        .unwrap();
    assert_eq!(updated.location, Place::parse("Dam", None));
    assert_eq!(stored(&store, added.id, &[LOCATION, LAT]), None);
}
