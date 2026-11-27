//! Series: their fields, check-offs, overrides and scoped edits, merged across devices.

use super::*;

/// Each occurrence in the week holding `day`, in order: its start, title and whether it is
/// checked off.
fn week(store: &Store, day: Date) -> Vec<(DateTime, String, bool)> {
    let mut found: Vec<_> = store
        .occurrences(week_of(day), &home(), NOW)
        .unwrap()
        .into_iter()
        .map(|found| {
            (
                found.start,
                found.title.as_str().to_owned(),
                found.completed,
            )
        })
        .collect();
    found.sort_by_key(|(start, ..)| *start);
    found
}

/// A second device holding a copy of `store`'s document; the two merge by actor id.
fn elsewhere(store: &mut Store, folder: &std::path::Path) -> Store {
    store.doc.set_actor(ActorId::from([0xFF; 16]));
    Store {
        path: folder.join("elsewhere.automerge"),
        doc: store.doc.fork().with_actor(ActorId::from([0x00; 16])),
        zones: Box::new(TestZones),
        index: build_index(&store.doc, &TestZones).unwrap(),
        saved_heads: Vec::new(),
    }
}

#[test]
fn a_series_persists_its_fields_and_an_older_event_opens_with_defaults() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let mut new = series(
        work.id,
        "Run",
        date(2026, 11, 2).at(7, 0, 0, 0),
        every(Freq::Week, 1),
        End::Count { count: 3 },
    );
    new.completable = true;
    let added = store.add_event(new).unwrap();
    assert_eq!(added.repeat, every(Freq::Week, 1));

    let reopened = open(&path);
    let found = reopened
        .occurrences(week_of(date(2026, 11, 9)), &home(), NOW)
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].key, key(date(2026, 11, 9).at(7, 0, 0, 0)));
    assert!(found[0].series && found[0].completable && !found[0].completed);
    assert_eq!(found[0].repeat, every(Freq::Week, 1));
    assert_eq!(found[0].repeat_end, End::Count { count: 3 });
    assert_eq!(week(&reopened, date(2026, 11, 16)).len(), 1);
    assert_eq!(week(&reopened, date(2026, 11, 23)).len(), 0);

    // An event as the build before series wrote it: no repeat, end, completable, overrides or
    // completions.
    let mut doc = AutoCommit::load(&fs::read(&path).unwrap()).unwrap();
    let events = events_map(&doc).unwrap().unwrap();
    let older = "00000000-0000-4000-8000-000000000001";
    let event = doc.put_object(&events, older, ObjType::Map).unwrap();
    doc.put(&event, TYPE_ID, work.id.to_string()).unwrap();
    doc.put(&event, TITLE, "Dentist").unwrap();
    let when = doc.put_object(&event, WHEN, ObjType::Map).unwrap();
    doc.put(&when, KIND, ALL_DAY).unwrap();
    doc.put(&when, START, "2026-11-10").unwrap();
    doc.put(&when, DAYS, 1_u64).unwrap();
    fs::write(&path, doc.save()).unwrap();

    let mut store = open(&path);
    let older = EventId::parse(older).unwrap();
    let dentist = || {
        open(&path)
            .occurrences(week_of(date(2026, 11, 9)), &home(), NOW)
            .unwrap()
            .into_iter()
            .find(|found| found.event_id == older)
            .unwrap()
    };
    let found = dentist();
    assert_eq!(
        (
            &found.repeat,
            found.repeat_end,
            found.series,
            found.completable
        ),
        (&Repeat::None, End::Never, false, false)
    );
    let day = OccurrenceKey::all_day(date(2026, 11, 10));
    assert!(matches!(
        store.complete_occurrence(older, day, NOW, &home()),
        Err(StoreError::Refused(EventError::NotCompletable))
    ));
    store
        .update_event(
            older,
            patch(EventPatch {
                completable: Some(true),
                ..EventPatch::default()
            }),
        )
        .unwrap();
    store.complete_occurrence(older, day, NOW, &home()).unwrap();
    assert!(dentist().completed);
}

/// Two devices' edits can merge into a repeat after completion with an end, or a one-off with an
/// end (one set the end, the other the repeat): the event still shows, its fields settled.
#[test]
fn a_merged_series_that_no_device_wrote_still_shows_settled() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let plants = store
        .add_event(series(
            work.id,
            "Water the plants",
            date(2026, 11, 23).at(9, 0, 0, 0),
            every(Freq::Week, 1),
            End::Count { count: 3 },
        ))
        .unwrap();
    let once = store
        .add_event(input(
            work.id,
            "Dentist",
            at(date(2026, 11, 24).at(9, 0, 0, 0), 30),
        ))
        .unwrap();
    let events = events_map(&store.doc).unwrap().unwrap();
    let (plants_map, once_map) = (
        map_at(&store.doc, &events, &plants.id.to_string())
            .unwrap()
            .unwrap(),
        map_at(&store.doc, &events, &once.id.to_string())
            .unwrap()
            .unwrap(),
    );
    store
        .doc
        .put(&plants_map, REPEAT, r#"{"kind":"afterCompleted","days":3}"#)
        .unwrap();
    store
        .doc
        .put(&once_map, END, r#"{"kind":"count","count":2}"#)
        .unwrap();
    store.save().unwrap();

    let reopened = open(&path);
    let mut found = reopened
        .occurrences(week_of(date(2026, 11, 23)), &home(), NOW)
        .unwrap();
    found.sort_by_key(|found| found.start);
    assert_eq!(
        found
            .iter()
            .map(|found| (found.title.as_str(), found.repeat_end, found.completable))
            .collect::<Vec<_>>(),
        [
            ("Water the plants", End::Never, true),
            ("Dentist", End::Never, false),
        ]
    );
}

/// Each check-off is a key of its own on the event: two devices checking off different
/// occurrences both keep theirs.
#[test]
fn two_devices_checking_off_different_occurrences_both_keep_theirs() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let mut new = series(
        work.id,
        "Stretch",
        date(2026, 11, 2).at(7, 0, 0, 0),
        every(Freq::Day, 1),
        End::Never,
    );
    new.completable = true;
    let added = store.add_event(new).unwrap();
    let mut other = elsewhere(&mut store, folder.path());
    let monday = key(date(2026, 11, 2).at(7, 0, 0, 0));
    let tuesday = key(date(2026, 11, 3).at(7, 0, 0, 0));
    let at: Timestamp = "2026-11-03T08:00:00Z".parse().unwrap();
    store
        .complete_occurrence(added.id, monday, at, &home())
        .unwrap();
    other
        .complete_occurrence(added.id, tuesday, at, &home())
        .unwrap();
    store.doc.merge(&mut other.doc).unwrap();
    store.save().unwrap();

    let mut store = open(&path);
    let done: Vec<bool> = week(&store, date(2026, 11, 2))
        .into_iter()
        .map(|(.., completed)| completed)
        .collect();
    assert_eq!(done, [true, true, false, false, false, false, false]);

    assert!(matches!(
        store.complete_occurrence(added.id, key(date(2026, 11, 4).at(8, 0, 0, 0)), at, &home()),
        Err(StoreError::Refused(EventError::NoSuchOccurrence))
    ));
    store.uncomplete_occurrence(added.id, monday).unwrap();
    let entry = |store: &Store, day| stored(store, added.id, &[&completion_field(day)]);
    assert_eq!(entry(&store, monday), None);
    assert_eq!(
        entry(&open(&path), tuesday).as_deref(),
        Some("\"2026-11-03T08:00:00Z\"")
    );
}

/// Each override field is its own entry: a move on one device and a rename on another of the
/// same occurrence, both its first change, merge.
#[test]
fn a_move_and_a_rename_of_one_occurrence_on_two_devices_both_survive() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let added = store
        .add_event(series(
            work.id,
            "Run",
            date(2026, 11, 2).at(7, 0, 0, 0),
            every(Freq::Week, 1),
            End::Never,
        ))
        .unwrap();
    let mut other = elsewhere(&mut store, folder.path());
    let monday = key(date(2026, 11, 9).at(7, 0, 0, 0));
    store
        .edit_occurrence(
            added.id,
            monday,
            Scope::This,
            patch(EventPatch {
                when: Some(at(date(2026, 11, 10).at(18, 0, 0, 0), 30)),
                ..EventPatch::default()
            }),
            &home(),
        )
        .unwrap();
    other
        .edit_occurrence(
            added.id,
            monday,
            Scope::This,
            patch(EventPatch {
                title: Some("Long run".to_owned()),
                ..EventPatch::default()
            }),
            &home(),
        )
        .unwrap();
    store.doc.merge(&mut other.doc).unwrap();
    store.save().unwrap();

    let mut store = open(&path);
    assert_eq!(
        week(&store, date(2026, 11, 9)),
        [(
            date(2026, 11, 10).at(18, 0, 0, 0),
            "Long run".to_owned(),
            false
        )]
    );

    // Skipping one, and undoing it.
    let next = key(date(2026, 11, 16).at(7, 0, 0, 0));
    store
        .delete_occurrence(added.id, next, Scope::This, NOW, &home())
        .unwrap();
    assert_eq!(week(&open(&path), date(2026, 11, 16)).len(), 0);
    store.restore_occurrence(added.id, next).unwrap();
    assert_eq!(week(&open(&path), date(2026, 11, 16)).len(), 1);
}

#[test]
fn this_and_following_ends_the_series_and_adds_the_rest_as_a_new_event() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let mut new = series(
        work.id,
        "Run",
        date(2026, 11, 2).at(7, 0, 0, 0),
        every(Freq::Week, 1),
        End::Never,
    );
    new.completable = true;
    let added = store.add_event(new).unwrap();
    let later = key(date(2026, 11, 23).at(7, 0, 0, 0));
    store
        .complete_occurrence(added.id, later, NOW, &home())
        .unwrap();
    store
        .edit_occurrence(
            added.id,
            key(date(2026, 11, 16).at(7, 0, 0, 0)),
            Scope::Following,
            patch(EventPatch {
                title: Some("Early run".to_owned()),
                when: Some(at(date(2026, 11, 16).at(6, 30, 0, 0), 30)),
                ..EventPatch::default()
            }),
            &home(),
        )
        .unwrap();

    let reopened = open(&path);
    assert_eq!(
        week(&reopened, date(2026, 11, 9)),
        [(date(2026, 11, 9).at(7, 0, 0, 0), "Run".to_owned(), false)]
    );
    assert_eq!(
        week(&reopened, date(2026, 11, 16)),
        [(
            date(2026, 11, 16).at(6, 30, 0, 0),
            "Early run".to_owned(),
            false
        )]
    );
    assert_eq!(
        week(&reopened, date(2026, 11, 23)),
        [(
            date(2026, 11, 23).at(6, 30, 0, 0),
            "Early run".to_owned(),
            true
        )]
    );
    assert_eq!(
        stored(&reopened, added.id, &[END]).as_deref(),
        Some(r#""{"kind":"until","date":"2026-11-15"}""#)
    );
    assert_eq!(
        stored(&reopened, added.id, &[&completion_field(later)]),
        None
    );
    assert_eq!(reopened.index.len(), 2);
}

#[test]
fn this_and_following_on_a_deleted_series_keeps_both_parts_deleted() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let added = store
        .add_event(series(
            work.id,
            "Run",
            date(2026, 11, 2).at(7, 0, 0, 0),
            every(Freq::Week, 1),
            End::Never,
        ))
        .unwrap();
    store.delete_event(added.id, NOW).unwrap();
    store
        .edit_occurrence(
            added.id,
            key(date(2026, 11, 16).at(7, 0, 0, 0)),
            Scope::Following,
            patch(EventPatch {
                when: Some(at(date(2026, 11, 16).at(6, 30, 0, 0), 30)),
                ..EventPatch::default()
            }),
            &home(),
        )
        .unwrap();

    let reopened = open(&path);
    for monday in [date(2026, 11, 9), date(2026, 11, 16), date(2026, 11, 23)] {
        assert_eq!(week(&reopened, monday), []);
    }
    assert_eq!(reopened.index.len(), 0);
}

#[test]
fn all_at_a_new_time_moves_the_check_offs_and_deleting_ends_or_removes_the_series() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let mut new = series(
        work.id,
        "Run",
        date(2026, 11, 2).at(7, 0, 0, 0),
        every(Freq::Week, 1),
        End::Never,
    );
    new.completable = true;
    let added = store.add_event(new).unwrap();
    store
        .complete_occurrence(
            added.id,
            key(date(2026, 11, 9).at(7, 0, 0, 0)),
            NOW,
            &home(),
        )
        .unwrap();
    store
        .edit_occurrence(
            added.id,
            key(date(2026, 11, 16).at(7, 0, 0, 0)),
            Scope::All,
            patch(EventPatch {
                when: Some(at(date(2026, 11, 16).at(8, 15, 0, 0), 30)),
                ..EventPatch::default()
            }),
            &home(),
        )
        .unwrap();
    let reopened = open(&path);
    assert_eq!(
        week(&reopened, date(2026, 11, 2)),
        [(date(2026, 11, 2).at(8, 15, 0, 0), "Run".to_owned(), false)]
    );
    assert_eq!(
        week(&reopened, date(2026, 11, 9)),
        [(date(2026, 11, 9).at(8, 15, 0, 0), "Run".to_owned(), true)]
    );

    let mut store = reopened;
    let monday = key(date(2026, 11, 16).at(8, 15, 0, 0));
    store
        .delete_occurrence(added.id, monday, Scope::Following, NOW, &home())
        .unwrap();
    assert_eq!(week(&open(&path), date(2026, 11, 9)).len(), 1);
    assert_eq!(week(&open(&path), date(2026, 11, 16)).len(), 0);
    let at: Timestamp = "2026-11-20T12:00:00Z".parse().unwrap();
    store
        .delete_occurrence(
            added.id,
            key(date(2026, 11, 9).at(8, 15, 0, 0)),
            Scope::All,
            at,
            &home(),
        )
        .unwrap();
    assert_eq!(week(&open(&path), date(2026, 11, 9)).len(), 0);
    store.restore_event(added.id).unwrap();
    assert_eq!(week(&open(&path), date(2026, 11, 9)).len(), 1);
}
