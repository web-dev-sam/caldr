use std::fs;
use std::time::{Duration, Instant};

use automerge::transaction::Transactable;
use caldr_core::{
    DayRange, EventInput, EventPatch, OccurrenceKey, Scope, TimeZoneName, TypeName, WhenInput,
    Zones,
};
use jiff::Timestamp;
use jiff::civil::{Date, date};
use uuid::Uuid;

use super::*;
use crate::TypeChange;
use crate::events::{map_at, read_string, write_new_event};
use crate::tests::{TestZones, open};
use crate::transfer::ICS_UID;

const HOME: &str = "Europe/Amsterdam";

fn name(text: &str) -> TypeName {
    TypeName::parse(text).unwrap()
}

fn new_event(type_id: caldr_core::TypeId, title: &str, day: Date) -> caldr_core::NewEvent {
    EventInput {
        type_id: Some(type_id),
        title: title.to_owned(),
        when: WhenInput::Timed {
            date: day.to_string(),
            time: "09:00".to_owned(),
            zone: HOME.to_owned(),
            duration: 30,
        },
        repeat: None,
        end: None,
        completable: None,
        location: String::new(),
        location_lat_lon: None,
        description: format!("Notes on {title}"),
        reminder: None,
    }
    .check(&TestZones)
    .unwrap()
}

/// Every occurrence in November 2026 as (title, type name, description), sorted.
fn november(store: &Store) -> Vec<(String, String, String)> {
    let home = TestZones.get(&TimeZoneName::new(HOME)).unwrap();
    let types = store.list_types().unwrap();
    let range = DayRange {
        first: date(2026, 11, 1),
        days: 30,
    };
    let mut found: Vec<_> = store
        .occurrences(range, &home, Timestamp::UNIX_EPOCH)
        .unwrap()
        .into_iter()
        .map(|found| {
            let kind = types.iter().find(|kind| kind.id == found.type_id).unwrap();
            (
                found.title.as_str().to_owned(),
                kind.name.as_str().to_owned(),
                found.description,
            )
        })
        .collect();
    found.sort();
    found
}

/// Exchanges sync messages until neither store has anything left to send.
fn sync(one: &mut Store, other: &mut Store) {
    let (mut one_state, mut other_state) = (State::new(), State::new());
    loop {
        let to_other = one.sync_message(&mut one_state);
        if let Some(message) = to_other.clone() {
            other
                .receive_sync_message(&mut other_state, message)
                .unwrap();
        }
        let to_one = other.sync_message(&mut other_state);
        if let Some(message) = to_one.clone() {
            one.receive_sync_message(&mut one_state, message).unwrap();
        }
        if to_other.is_none() && to_one.is_none() {
            break;
        }
    }
    assert!(one.is_in_sync_with(&one_state) && other.is_in_sync_with(&other_state));
}

#[test]
fn readying_to_share_creates_the_shared_maps_once() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    store.add_first_type().unwrap();
    assert_eq!(store.document_id().unwrap(), None);
    let id = store.prepare_to_share().unwrap();
    assert_eq!(store.document_id().unwrap(), Some(id.clone()));
    let heads = store.heads();
    assert_eq!(store.prepare_to_share().unwrap(), id);
    assert_eq!(store.heads(), heads);
    assert_eq!(open(&path).document_id().unwrap(), Some(id));
}

/// A moved event is found in its new week on the other device: the merge indexed it again.
#[test]
fn a_peer_s_changes_arrive_indexed_and_saved() {
    let folder = tempfile::tempdir().unwrap();
    let mut one = open(folder.path().join("one.automerge"));
    let work = one.add_type(name("Work")).unwrap();
    one.prepare_to_share().unwrap();
    let review = one
        .add_event(new_event(work.id, "Review", date(2026, 11, 2)))
        .unwrap();
    let other_path = folder.path().join("other.automerge");
    let mut other = open(&other_path);
    sync(&mut one, &mut other);
    assert_eq!(november(&other), november(&one));

    let moved = EventPatch {
        when: Some(WhenInput::Timed {
            date: "2026-12-02".to_owned(),
            time: "10:00".to_owned(),
            zone: HOME.to_owned(),
            duration: 30,
        }),
        ..EventPatch::default()
    };
    one.update_event(review.id, moved.check(&TestZones).unwrap())
        .unwrap();
    other
        .add_event(new_event(work.id, "Standup", date(2026, 11, 3)))
        .unwrap();
    sync(&mut one, &mut other);
    let expected = vec![(
        "Standup".to_owned(),
        "Work".to_owned(),
        "Notes on Standup".to_owned(),
    )];
    assert_eq!(november(&one), expected);
    assert_eq!(november(&other), expected);
    assert_eq!(november(&open(&other_path)), expected);
}

#[test]
fn adoption_keeps_each_device_s_types_and_events_once() {
    let folder = tempfile::tempdir().unwrap();
    let mut shown = open(folder.path().join("shown.automerge"));
    let personal = shown.add_first_type().unwrap().unwrap();
    let work = shown.add_type(name("Work")).unwrap();
    shown
        .add_event(new_event(personal.id, "Dentist", date(2026, 11, 4)))
        .unwrap();
    let imported = shown
        .add_event(new_event(work.id, "Offsite", date(2026, 11, 5)))
        .unwrap();
    put_field(&mut shown, imported.id, ICS_UID, "offsite@example.com");
    shown.prepare_to_share().unwrap();

    let joining_path = folder.path().join("joining.automerge");
    let mut joining = open(&joining_path);
    let own = joining.add_type(name("personal")).unwrap();
    let gym = joining.add_type(name("Gym")).unwrap();
    let run = joining
        .add_event(new_event(own.id, "Run", date(2026, 11, 6)))
        .unwrap();
    put_field(&mut joining, run.id, "from_a_newer_build", "kept");
    joining
        .add_event(new_event(gym.id, "Climb", date(2026, 11, 7)))
        .unwrap();
    let again = joining
        .add_event(new_event(own.id, "Offsite", date(2026, 11, 5)))
        .unwrap();
    put_field(&mut joining, again.id, ICS_UID, "offsite@example.com");

    joining.adopt(shown.doc.fork()).unwrap();
    let names: Vec<_> = joining
        .list_types()
        .unwrap()
        .into_iter()
        .map(|kind| (kind.id, kind.name.as_str().to_owned()))
        .collect();
    assert_eq!(
        names,
        [
            (personal.id, "Personal".to_owned()),
            (gym.id, "Gym".to_owned()),
            (work.id, "Work".to_owned()),
        ]
    );
    let expected: Vec<_> = [
        ("Climb", "Gym"),
        ("Dentist", "Personal"),
        ("Offsite", "Work"),
        ("Run", "Personal"),
    ]
    .into_iter()
    .map(|(title, kind)| {
        (
            title.to_owned(),
            kind.to_owned(),
            format!("Notes on {title}"),
        )
    })
    .collect();
    assert_eq!(november(&joining), expected);
    let events = events_map(&joining.doc).unwrap().unwrap();
    let run_map = crate::events::map_at(&joining.doc, &events, &run.id.to_string())
        .unwrap()
        .unwrap();
    assert_eq!(
        read_string(
            &joining.doc,
            joining.latest(),
            &run_map,
            "from_a_newer_build"
        )
        .unwrap(),
        Some("kept".to_owned())
    );
    assert_eq!(joining.document_id().unwrap(), shown.document_id().unwrap());

    let reopened = open(&joining_path);
    assert_eq!(november(&reopened), expected);
    // The two are one document now: what one adds reaches the other through the sync protocol.
    sync(&mut shown, &mut joining);
    assert_eq!(november(&shown), expected);
}

#[test]
fn a_document_not_readied_to_share_is_refused_and_nothing_changes() {
    let folder = tempfile::tempdir().unwrap();
    let mut shown = open(folder.path().join("shown.automerge"));
    shown.add_first_type().unwrap();
    let joining_path = folder.path().join("joining.automerge");
    let mut joining = open(&joining_path);
    let own = joining.add_first_type().unwrap().unwrap();
    joining
        .add_event(new_event(own.id, "Run", date(2026, 11, 6)))
        .unwrap();
    let before = fs::read(&joining_path).unwrap();
    let refused = joining.adopt(shown.doc.fork());
    assert!(matches!(
        refused,
        Err(StoreError::NotShared { key: EVENTS })
    ));
    assert_eq!(fs::read(&joining_path).unwrap(), before);
    assert_eq!(november(&joining).len(), 1);
}

/// A device paired again into the document it already holds keeps its own unsynced edits.
#[test]
fn adopting_the_same_document_again_merges() {
    let folder = tempfile::tempdir().unwrap();
    let mut shown = open(folder.path().join("shown.automerge"));
    let personal = shown.add_first_type().unwrap().unwrap();
    shown.prepare_to_share().unwrap();
    let dentist = shown
        .add_event(new_event(personal.id, "Dentist", date(2026, 11, 4)))
        .unwrap();
    let mut joining = open(folder.path().join("joining.automerge"));
    joining.adopt(shown.doc.fork()).unwrap();

    let renamed = EventPatch {
        title: Some("Dentist at 9".to_owned()),
        ..EventPatch::default()
    };
    joining
        .update_event(dentist.id, renamed.check(&TestZones).unwrap())
        .unwrap();
    shown
        .add_event(new_event(personal.id, "Haircut", date(2026, 11, 9)))
        .unwrap();
    joining.adopt(shown.doc.fork()).unwrap();
    let titles: Vec<_> = november(&joining)
        .into_iter()
        .map(|(title, ..)| title)
        .collect();
    assert_eq!(titles, ["Dentist at 9", "Haircut"]);
}

/// Merges a raw document's changes into `store` until one is refused or nothing is left; returns
/// the refusal.
fn merge_from(raw: &mut AutoCommit, store: &mut Store) -> Option<StoreError> {
    let (mut raw_state, mut store_state) = (State::new(), State::new());
    loop {
        let to_store = raw.sync().generate_sync_message(&mut raw_state);
        if let Some(message) = to_store.clone()
            && let Err(error) = store.receive_sync_message(&mut store_state, message)
        {
            return Some(error);
        }
        let to_raw = store.sync_message(&mut store_state);
        if let Some(message) = to_raw.clone() {
            raw.sync()
                .receive_sync_message(&mut raw_state, message)
                .unwrap();
        }
        if to_store.is_none() && to_raw.is_none() {
            return None;
        }
    }
}

/// A change a stolen key's holder could make, and what it is called in a failure.
type Attack<'a> = (&'a str, Box<dyn Fn(&mut AutoCommit)>);

/// A paired device whose key was stolen sends changes that would leave the calendar unopenable:
/// each is undone in memory, never saved, and the calendar still opens.
#[test]
fn a_merge_that_would_damage_the_calendar_is_undone_and_never_saved() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(name("Work")).unwrap();
    let review = store
        .add_event(new_event(work.id, "Review", date(2026, 11, 2)))
        .unwrap();
    store.prepare_to_share().unwrap();
    let expected = november(&store);
    let saved = fs::read(&path).unwrap();
    let heads = store.heads();

    let events = events_map(&store.doc).unwrap().unwrap();
    let types = root_map(&store.doc, TYPES).unwrap().unwrap();
    let event = map_at(&store.doc, &events, &review.id.to_string())
        .unwrap()
        .unwrap();
    let kind = map_at(&store.doc, &types, &work.id.to_string())
        .unwrap()
        .unwrap();
    let attacks: [Attack; 4] = [
        (
            "events as a value",
            Box::new(|doc| doc.put(ROOT, EVENTS, 1).unwrap()),
        ),
        (
            "another events map",
            Box::new(|doc| {
                doc.put_object(ROOT, EVENTS, ObjType::Map).unwrap();
            }),
        ),
        ("a type without a name", {
            let kind = kind.clone();
            Box::new(move |doc| doc.put(&kind, "name", "").unwrap())
        }),
        ("a shown event without a title", {
            let event = event.clone();
            Box::new(move |doc| doc.put(&event, "title", 5).unwrap())
        }),
    ];
    for (what, attack) in attacks {
        let mut evil = store.doc.fork();
        attack(&mut evil);
        let refused = merge_from(&mut evil, &mut store);
        assert!(
            matches!(
                refused,
                Some(
                    StoreError::BadMerge { .. }
                        | StoreError::InvalidType { .. }
                        | StoreError::InvalidEvent { .. }
                )
            ),
            "{what}: {refused:?}"
        );
        assert_eq!(store.heads(), heads, "{what}");
        assert_eq!(november(&store), expected, "{what}");
        assert_eq!(fs::read(&path).unwrap(), saved, "{what}");
    }
    // A later change of its own saves nothing of what was refused.
    store.add_type(name("Gym")).unwrap();
    let reopened = open(&path);
    assert_eq!(november(&reopened), expected);
    assert_eq!(reopened.list_types().unwrap().len(), 2);
}

/// Types the same in name but not in colour or default reminder stay two types, so no event
/// changes colour or loses its reminder; a moved occurrence keeps a type that exists.
#[test]
fn adoption_keeps_a_type_that_differs_and_points_moved_occurrences_at_kept_types() {
    let folder = tempfile::tempdir().unwrap();
    let mut shown = open(folder.path().join("shown.automerge"));
    shown.add_first_type().unwrap();
    let shown_work = shown.add_type(name("work")).unwrap();
    shown.prepare_to_share().unwrap();

    let mut joining = open(folder.path().join("joining.automerge"));
    joining.add_first_type().unwrap();
    let work = joining.add_type(name("Work")).unwrap();
    assert_eq!(work.color, shown_work.color, "alike but for the reminder");
    let reminder = caldr_core::Reminder::new(15).unwrap();
    joining
        .update_type(
            work.id,
            TypeChange {
                default_reminder: Some(Some(reminder)),
                ..TypeChange::default()
            },
        )
        .unwrap();
    let gym = joining.add_type(name("Gym")).unwrap();
    let personal = joining.list_types().unwrap()[0].clone();
    let mut series = new_event(gym.id, "Climb", date(2026, 11, 2));
    series.repeat = caldr_core::Repeat::Rule(caldr_core::Rule::every(caldr_core::Freq::Week, 1));
    let climb = joining.add_event(series).unwrap();
    let moved = EventPatch {
        type_id: Some(personal.id),
        ..EventPatch::default()
    };
    let home = TestZones.get(&TimeZoneName::new(HOME)).unwrap();
    joining
        .edit_occurrence(
            climb.id,
            OccurrenceKey::new(date(2026, 11, 9).at(9, 0, 0, 0)),
            Scope::This,
            moved.check(&TestZones).unwrap(),
            &home,
        )
        .unwrap();

    joining.adopt(shown.doc.fork()).unwrap();
    let types = joining.list_types().unwrap();
    let names: Vec<_> = types.iter().map(|kind| kind.name.as_str()).collect();
    let mut names = names;
    names.sort_unstable();
    assert_eq!(names, ["Gym", "Personal", "Work", "work"]);
    assert!(
        types
            .iter()
            .any(|kind| kind.id == work.id && kind.default_reminder == Some(reminder))
    );
    let ids: Vec<_> = types.iter().map(|kind| kind.id).collect();
    let found = joining
        .occurrences(
            DayRange {
                first: date(2026, 11, 1),
                days: 30,
            },
            &home,
            Timestamp::UNIX_EPOCH,
        )
        .unwrap();
    assert_eq!(found.len(), 5, "weekly on Mondays in November");
    for occurrence in &found {
        assert!(ids.contains(&occurrence.type_id), "{occurrence:?}");
    }
    let shown_personal = shown.list_types().unwrap()[0].clone();
    let on_ninth = found
        .iter()
        .find(|occurrence| occurrence.start.date() == date(2026, 11, 9))
        .unwrap();
    assert_eq!(on_ninth.type_id, shown_personal.id, "Personal was alike");
}

/// An empty device's untouched "Personal" is not copied in beside the shown calendar's own, whose
/// colour differs; a first type that was renamed, recoloured or holds an event is.
#[test]
fn adoption_leaves_out_only_an_untouched_first_type() {
    let untouched = caldr_core::Color::least_used([]);
    let others: Vec<_> = caldr_core::Color::ALL
        .into_iter()
        .filter(|color| *color != untouched)
        .collect();
    let folder = tempfile::tempdir().unwrap();
    let mut shown = open(folder.path().join("shown.automerge"));
    let personal = shown.add_first_type().unwrap().unwrap();
    shown
        .update_type(
            personal.id,
            TypeChange {
                color: Some(others[0]),
                ..TypeChange::default()
            },
        )
        .unwrap();
    shown.prepare_to_share().unwrap();
    let shown_types = shown.list_types().unwrap();

    let mut empty = open(folder.path().join("empty.automerge"));
    empty.add_first_type().unwrap();
    empty.adopt(shown.doc.fork()).unwrap();
    assert_eq!(empty.list_types().unwrap(), shown_types);

    let renamed = TypeChange {
        name: Some(name("Home")),
        ..TypeChange::default()
    };
    let recoloured = TypeChange {
        color: Some(others[1]),
        ..TypeChange::default()
    };
    for (case, change, with_event) in [
        ("renamed", Some(renamed), false),
        ("recoloured", Some(recoloured), false),
        ("with an event", None, true),
    ] {
        let mut joining = open(folder.path().join(format!("{case}.automerge")));
        let own = joining.add_first_type().unwrap().unwrap();
        if let Some(change) = change {
            joining.update_type(own.id, change).unwrap();
        }
        if with_event {
            joining
                .add_event(new_event(own.id, "Run", date(2026, 11, 6)))
                .unwrap();
        }
        let kept = joining.list_types().unwrap()[0].clone();
        joining.adopt(shown.doc.fork()).unwrap();
        let types = joining.list_types().unwrap();
        assert_eq!(types.len(), 2, "{case}");
        assert!(types.contains(&kept), "{case}");
        assert!(types.contains(&shown_types[0]), "{case}");
    }
}

/// The same imported event on both devices is kept once, with the check-offs of both.
#[test]
fn adoption_combines_the_check_offs_of_an_event_both_devices_imported() {
    let folder = tempfile::tempdir().unwrap();
    let mut shown = open(folder.path().join("shown.automerge"));
    let personal = shown.add_first_type().unwrap().unwrap();
    let mut new = new_event(personal.id, "Water plants", date(2026, 11, 2));
    new.repeat = caldr_core::Repeat::Rule(caldr_core::Rule::every(caldr_core::Freq::Week, 1));
    new.completable = true;
    let theirs = shown.add_event(new.clone()).unwrap();
    put_field(&mut shown, theirs.id, ICS_UID, "plants@example.com");
    put_field(
        &mut shown,
        theirs.id,
        "completed/2026-11-02T09:00:00",
        "2026-11-02T10:00:00Z",
    );
    shown.prepare_to_share().unwrap();

    let mut joining = open(folder.path().join("joining.automerge"));
    let own = joining.add_first_type().unwrap().unwrap();
    new.type_id = own.id;
    let mine = joining.add_event(new).unwrap();
    put_field(&mut joining, mine.id, ICS_UID, "plants@example.com");
    put_field(
        &mut joining,
        mine.id,
        "completed/2026-11-09T09:00:00",
        "2026-11-09T10:00:00Z",
    );
    put_field(
        &mut joining,
        mine.id,
        "completed/2026-11-02T09:00:00",
        "2026-11-02T11:00:00Z",
    );

    joining.adopt(shown.doc.fork()).unwrap();
    let found = november(&joining);
    assert_eq!(found.len(), 5, "one series, not two");
    let events = events_map(&joining.doc).unwrap().unwrap();
    let kept = map_at(&joining.doc, &events, &theirs.id.to_string())
        .unwrap()
        .unwrap();
    let completed = |key: &str| read_string(&joining.doc, joining.latest(), &kept, key).unwrap();
    assert_eq!(
        completed("completed/2026-11-02T09:00:00").as_deref(),
        Some("2026-11-02T10:00:00Z"),
        "the shown device's own check-off stays"
    );
    assert_eq!(
        completed("completed/2026-11-09T09:00:00").as_deref(),
        Some("2026-11-09T10:00:00Z"),
        "the joining device's check-off is added"
    );
}

/// How long a merge takes and what saving the whole file after it costs, at 1 000 and 10 000
/// events with a real history: each event added in a change of its own and edited twice. One
/// device edits one event, the other receives it. The figures decide whether saves become
/// incremental (`--release -- --nocapture` prints them).
#[test]
fn a_merge_and_its_save_stay_quick_on_a_large_document() {
    for count in [1_000_u32, 10_000] {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("caldr.automerge");
        let mut one = open(&path);
        let work = one.add_type(name("Work")).unwrap();
        one.prepare_to_share().unwrap();
        let events = one.map_at_root(EVENTS).unwrap();
        for number in 0..count {
            let day = date(2024, 1, 1)
                .checked_add(jiff::Span::new().days(i64::from(number % 1_400)))
                .unwrap();
            let new = new_event(work.id, &format!("Event {number}"), day);
            let id = EventId::new(Uuid::from_u128(u128::from(number) + 1));
            write_new_event(&mut one.doc, &events, id, &new).unwrap();
            one.doc.commit();
            let event = map_at(&one.doc, &events, &id.to_string()).unwrap().unwrap();
            one.doc
                .put(&event, "title", format!("Event {number}, moved"))
                .unwrap();
            one.doc.commit();
            one.doc.put(&event, "completable", true).unwrap();
            one.doc.commit();
        }
        one.save().unwrap();
        let size = fs::metadata(&path).unwrap().len();
        let opening = Instant::now();
        drop(open(&path));
        let opened = opening.elapsed();

        let mut other = open(folder.path().join("other.automerge"));
        let first = Instant::now();
        sync(&mut one, &mut other);
        let first = first.elapsed();

        let edited = EventPatch {
            title: Some("Edited".to_owned()),
            ..EventPatch::default()
        };
        other
            .update_event(
                EventId::new(Uuid::from_u128(7)),
                edited.check(&TestZones).unwrap(),
            )
            .unwrap();
        let mut other_state = State::new();
        let mut one_state = State::new();
        loop {
            let to_one = other.sync_message(&mut other_state);
            let Some(message) = to_one else { break };
            let merging = Instant::now();
            let changed = one.receive_sync_message(&mut one_state, message).unwrap();
            let merged = merging.elapsed();
            if changed {
                let saving = Instant::now();
                one.save().unwrap();
                let saved = saving.elapsed();
                // What undoing a refused merge would cost, the two ways it could be done.
                let before = one.saved_heads.clone();
                let forking = Instant::now();
                drop(one.doc.fork_at(&before).unwrap());
                let forked = forking.elapsed();
                let loading = Instant::now();
                drop(AutoCommit::load(&fs::read(&path).unwrap()).unwrap());
                let loaded = loading.elapsed();
                println!(
                    "{count} events, {size} bytes: open {opened:?}, first sync {first:?}, merging \
                     one edit {merged:?} (its save included), saving the whole file again \
                     {saved:?}, undoing by fork_at {forked:?}, by loading the file {loaded:?}"
                );
                // Generous for a debug build on a busy machine; the record holds release figures.
                assert!(merged < Duration::from_secs(5), "merge took {merged:?}");
            }
            if let Some(reply) = one.sync_message(&mut one_state) {
                other.receive_sync_message(&mut other_state, reply).unwrap();
            }
        }
        assert!(first < Duration::from_secs(60), "first sync took {first:?}");
    }
}

fn put_field(store: &mut Store, id: EventId, key: &str, value: &str) {
    let events = events_map(&store.doc).unwrap().unwrap();
    let event = map_at(&store.doc, &events, &id.to_string())
        .unwrap()
        .unwrap();
    store.doc.put(&event, key, value).unwrap();
    store.save().unwrap();
}
