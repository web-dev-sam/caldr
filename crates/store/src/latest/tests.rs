//! Two devices edit while apart, then merge: the later edit shows on both, whatever Automerge picks.
//! The devices are a store and [`elsewhere`], a copy with a lower actor id: at equal times
//! Automerge picks the first store's value, so a test where the second edits later shows the rule
//! deciding, not Automerge.

use std::fs;

use automerge::sync::State;
use automerge::transaction::Transactable;
use automerge::{ActorId, AutoCommit, ROOT, ReadDoc};
use caldr_core::{
    Color, DayRange, End, Event, EventChange, EventId, EventInput, Freq, Minutes, OccurrenceKey,
    Place, Reminder, ReminderSetting, Repeat, Rule, Scope, TimeZoneName, Title, Type, TypeId,
    TypeName, When, WhenInput, Zones,
};
use jiff::Timestamp;
use jiff::civil::date;

use crate::events::{EVENTS, events_map, read_event};
use crate::tests::{TestZones, elsewhere, open, test_clock};
use crate::{Store, TYPES, TypeChange};

const HOME: &str = "Europe/Amsterdam";

fn ten() -> Timestamp {
    "2026-11-28T10:00:00Z".parse().unwrap()
}

fn five_past_ten() -> Timestamp {
    "2026-11-28T10:05:00Z".parse().unwrap()
}

/// A year ahead of [`five_past_ten`]: a device whose clock is wrong.
fn a_year_ahead() -> Timestamp {
    "2027-11-28T09:00:00Z".parse().unwrap()
}

fn type_name(text: &str) -> TypeName {
    TypeName::parse(text).unwrap()
}

fn title(text: &str) -> Title {
    Title::parse(text).unwrap()
}

fn timed(hour: i8) -> When {
    When::Timed {
        start: date(2026, 11, 30).at(hour, 0, 0, 0),
        zone: TimeZoneName::new(HOME),
        duration: Minutes::new(30).unwrap(),
    }
}

fn place(label: &str) -> Place {
    Place::parse(label, None).unwrap()
}

/// A store with a type and an event in it ("Dentist", Monday 30 November 09:00 at the clinic),
/// and a copy of it on a second device.
struct Apart {
    one: Store,
    other: Store,
    kind: TypeId,
    event: EventId,
    _folder: tempfile::TempDir,
}

fn apart() -> Apart {
    let folder = tempfile::tempdir().unwrap();
    let mut one = open(folder.path().join("caldr.automerge"));
    let kind = one.add_type(type_name("Health")).unwrap().id;
    let new = EventInput {
        type_id: Some(kind),
        title: "Dentist".to_owned(),
        when: WhenInput::Timed {
            date: "2026-11-30".to_owned(),
            time: "09:00".to_owned(),
            zone: HOME.to_owned(),
            duration: 30,
        },
        repeat: None,
        end: None,
        completable: None,
        location: "Clinic".to_owned(),
        location_lat_lon: None,
        description: String::new(),
        reminder: None,
    }
    .check(&TestZones)
    .unwrap();
    let event = one.add_event(new).unwrap().id;
    let other = elsewhere(&mut one, folder.path().join("elsewhere.automerge"));
    Apart {
        one,
        other,
        kind,
        event,
        _folder: folder,
    }
}

/// Exchanges sync messages until neither store has anything left to send: each merges the other's
/// changes.
pub(crate) fn sync(one: &mut Store, other: &mut Store) {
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
}

fn event(store: &Store, id: EventId) -> Event {
    let events = events_map(&store.doc).unwrap().unwrap();
    read_event(&store.doc, store.latest(), &events, id).unwrap()
}

fn kind(store: &Store, id: TypeId) -> Type {
    store
        .list_types()
        .unwrap()
        .into_iter()
        .find(|kind| kind.id == id)
        .unwrap()
}

/// The titles and times of Monday 30 November's occurrences, found through the index.
fn monday(store: &Store) -> Vec<(String, When)> {
    let home = TestZones.get(&TimeZoneName::new(HOME)).unwrap();
    let range = DayRange {
        first: date(2026, 11, 30),
        days: 1,
    };
    store
        .occurrences(range, &home, test_clock())
        .unwrap()
        .into_iter()
        .map(|found| (found.title.as_str().to_owned(), found.when))
        .collect()
}

/// What Automerge itself shows under `key` of event `id`.
fn automerges_pick(store: &Store, id: EventId, key: &str) -> String {
    let events = events_map(&store.doc).unwrap().unwrap();
    let event = crate::events::map_at(&store.doc, &events, &id.to_string())
        .unwrap()
        .unwrap();
    let (value, _) = store.doc.get(&event, key).unwrap().unwrap();
    value.as_str().unwrap().to_owned()
}

#[test]
fn the_later_edit_of_each_field_shows_on_both_devices() {
    let Apart {
        mut one,
        mut other,
        kind: health,
        event: id,
        _folder,
    } = apart();
    let home = one.add_type(type_name("Home")).unwrap().id;
    let work = one.add_type(type_name("Work")).unwrap().id;
    sync(&mut one, &mut other);
    one.clock = ten;
    other.clock = five_past_ten;
    let fifteen = Reminder::new(15).unwrap();
    let thirty = Reminder::new(30).unwrap();
    one.update_event(
        id,
        EventChange {
            type_id: Some(home),
            title: Some(title("Dentist 10:00")),
            when: Some(timed(10)),
            completable: Some(true),
            location: Some(Some(place("Clinic, room 2"))),
            reminder: Some(ReminderSetting::At(fifteen)),
            ..EventChange::default()
        },
    )
    .unwrap();
    one.update_type(
        health,
        TypeChange {
            name: Some(type_name("Doctors")),
            color: Some(Color::Purple),
            default_reminder: Some(Some(fifteen)),
        },
    )
    .unwrap();
    other
        .update_event(
            id,
            EventChange {
                type_id: Some(work),
                title: Some(title("Dr. Meier")),
                when: Some(timed(11)),
                repeat: Some(Repeat::Rule(Rule::every(Freq::Week, 1))),
                end: Some(End::Never),
                completable: Some(true),
                location: Some(Some(place("Practice"))),
                reminder: Some(ReminderSetting::At(thirty)),
                ..EventChange::default()
            },
        )
        .unwrap();
    other
        .update_event(
            id,
            EventChange {
                completable: Some(false),
                ..EventChange::default()
            },
        )
        .unwrap();
    other
        .update_type(
            health,
            TypeChange {
                name: Some(type_name("Appointments")),
                color: Some(Color::Teal),
                default_reminder: Some(Some(thirty)),
            },
        )
        .unwrap();

    sync(&mut one, &mut other);

    for store in [&one, &other] {
        assert_eq!(automerges_pick(store, id, "title"), "Dentist 10:00");
        let shown = event(store, id);
        assert_eq!(shown.title.as_str(), "Dr. Meier");
        assert_eq!(shown.type_id, work);
        assert_eq!(shown.when, timed(11));
        assert_eq!(shown.repeat, Repeat::Rule(Rule::every(Freq::Week, 1)));
        assert!(!shown.completable);
        assert_eq!(shown.location, Some(place("Practice")));
        assert_eq!(shown.reminder, ReminderSetting::At(thirty));
        let health = kind(store, health);
        assert_eq!(health.name.as_str(), "Appointments");
        assert_eq!(health.color, Color::Teal);
        assert_eq!(health.default_reminder, Some(thirty));
        assert_eq!(monday(store), [("Dr. Meier".to_owned(), timed(11))]);
    }
    let reopened = open(&one.path);
    assert_eq!(event(&reopened, id), event(&one, id));
}

#[test]
fn equal_times_show_automerges_pick_on_both_devices() {
    let Apart {
        mut one,
        mut other,
        event: id,
        _folder,
        ..
    } = apart();
    let rename = |store: &mut Store, text: &str| {
        store
            .update_event(
                id,
                EventChange {
                    title: Some(title(text)),
                    ..EventChange::default()
                },
            )
            .unwrap();
    };
    rename(&mut one, "Dentist 10:00");
    rename(&mut other, "Dr. Meier");
    sync(&mut one, &mut other);
    for store in [&one, &other] {
        assert_eq!(event(store, id).title.as_str(), "Dentist 10:00");
    }
}

#[test]
fn a_value_that_lost_can_be_put_back_and_a_clear_can_win() {
    let Apart {
        mut one,
        mut other,
        kind: health,
        event: id,
        _folder,
        ..
    } = apart();
    let fifteen = Reminder::new(15).unwrap();
    let default_reminder = |store: &mut Store, minutes: Option<Reminder>| {
        store
            .update_type(
                health,
                TypeChange {
                    default_reminder: Some(minutes),
                    ..TypeChange::default()
                },
            )
            .unwrap();
    };
    default_reminder(&mut one, Some(fifteen));
    sync(&mut one, &mut other);
    one.clock = ten;
    other.clock = five_past_ten;
    one.update_event(
        id,
        EventChange {
            title: Some(title("Dentist 10:00")),
            location: Some(Some(place("Practice"))),
            ..EventChange::default()
        },
    )
    .unwrap();
    default_reminder(&mut one, Some(Reminder::new(45).unwrap()));
    other
        .update_event(
            id,
            EventChange {
                title: Some(title("Dr. Meier")),
                location: Some(None),
                ..EventChange::default()
            },
        )
        .unwrap();
    default_reminder(&mut other, None);
    sync(&mut one, &mut other);
    for store in [&one, &other] {
        let shown = event(store, id);
        assert_eq!(shown.title.as_str(), "Dr. Meier");
        assert_eq!(shown.location, None, "the later clear wins over the place");
        assert_eq!(kind(store, health).default_reminder, None);
    }

    // The title that lost is what Automerge shows, so writing only what differs from Automerge's
    // value would write nothing.
    one.clock = five_past_ten;
    one.update_event(
        id,
        EventChange {
            title: Some(title("Dentist 10:00")),
            ..EventChange::default()
        },
    )
    .unwrap();
    sync(&mut one, &mut other);
    for store in [&one, &other] {
        assert_eq!(event(store, id).title.as_str(), "Dentist 10:00");
    }
}

/// A change between timed and all-day replaces the whole `when`; a map's edit time is the newest of
/// its own and its fields'. (A move inside the replaced map on another device is lost with that
/// map, whenever it was made: a change of kind takes the whole time.)
#[test]
fn times_replaced_on_both_devices_go_to_the_later_counting_edits_inside() {
    let all_day = |day: i8, days: u32| When::AllDay {
        start: date(2026, 11, day),
        days: caldr_core::Days::new(days).unwrap(),
    };
    let edit = |store: &mut Store, id: EventId, when: When| {
        store
            .update_event(
                id,
                EventChange {
                    when: Some(when),
                    ..EventChange::default()
                },
            )
            .unwrap();
    };
    for replaced_then_resized_last in [false, true] {
        let Apart {
            mut one,
            mut other,
            event: id,
            _folder,
            ..
        } = apart();
        // `other` makes it all-day at ten, then two days long at five past (or not at all).
        other.clock = ten;
        edit(&mut other, id, all_day(30, 1));
        if replaced_then_resized_last {
            other.clock = five_past_ten;
            edit(&mut other, id, all_day(30, 2));
        }
        // `one`, Automerge's pick, makes it all-day on another day in between.
        one.clock = || "2026-11-28T10:02:00Z".parse().unwrap();
        edit(&mut one, id, all_day(29, 1));
        sync(&mut one, &mut other);
        let expected = if replaced_then_resized_last {
            all_day(30, 2)
        } else {
            all_day(29, 1)
        };
        for store in [&one, &other] {
            assert_eq!(event(store, id).when, expected);
        }
    }
}

#[test]
fn an_edit_dated_far_ahead_loses_to_a_dated_edit_made_before_it() {
    let Apart {
        mut one,
        mut other,
        event: id,
        _folder,
        ..
    } = apart();
    one.clock = a_year_ahead;
    other.clock = five_past_ten;
    let rename = |store: &mut Store, text: &str| {
        store
            .update_event(
                id,
                EventChange {
                    title: Some(title(text)),
                    ..EventChange::default()
                },
            )
            .unwrap();
    };
    rename(&mut other, "Dr. Meier");
    rename(&mut one, "Dentist 10:00");
    sync(&mut one, &mut other);
    assert_eq!(event(&other, id).title.as_str(), "Dr. Meier");
    // The device whose clock is ahead shows its own edit until its clock is right again, and
    // the others show it once their clocks reach its time.
    assert_eq!(event(&one, id).title.as_str(), "Dentist 10:00");
    other.clock = a_year_ahead;
    assert_eq!(event(&other, id).title.as_str(), "Dentist 10:00");
}

/// A field dated far ahead inside a time does not count, but the time's other edits do: one such
/// field must not leave the whole time undated.
#[test]
fn a_field_dated_far_ahead_inside_a_time_leaves_the_rest_of_it_dated() {
    let Apart {
        mut one,
        mut other,
        event: id,
        _folder: folder,
        ..
    } = apart();
    let all_day = |day: i8, days: u32| When::AllDay {
        start: date(2026, 11, day),
        days: caldr_core::Days::new(days).unwrap(),
    };
    let edit = |store: &mut Store, when: When| {
        store
            .update_event(
                id,
                EventChange {
                    when: Some(when),
                    ..EventChange::default()
                },
            )
            .unwrap();
    };
    other.clock = || "2026-11-28T09:50:00Z".parse().unwrap();
    edit(&mut other, all_day(29, 1));
    one.clock = ten;
    edit(&mut one, all_day(30, 1));
    // A third device, its clock a year ahead, makes `one`'s time two days long.
    let mut ahead = elsewhere(&mut one, folder.path().join("ahead.automerge"));
    ahead.doc.set_actor(ActorId::from([0x77; 16]));
    ahead.clock = a_year_ahead;
    edit(&mut ahead, all_day(30, 2));
    sync(&mut one, &mut ahead);
    sync(&mut one, &mut other);
    for store in [&mut one, &mut other] {
        store.clock = five_past_ten;
        assert_eq!(event(store, id).when, all_day(30, 2));
    }
}

/// Both devices move one occurrence of a series apart, each writing a time of its own for it; the
/// one moved again inside its time shows. A later move inside that time keeps it shown while the
/// move is being written, in the index too, though the move has no change, so no time, yet.
#[test]
fn a_move_inside_the_shown_time_of_an_occurrence_keeps_it_shown() {
    let Apart {
        mut one,
        mut other,
        event: id,
        _folder,
        ..
    } = apart();
    one.update_event(
        id,
        EventChange {
            repeat: Some(Repeat::Rule(Rule::every(Freq::Week, 1))),
            end: Some(End::Never),
            ..EventChange::default()
        },
    )
    .unwrap();
    sync(&mut one, &mut other);
    let second = OccurrenceKey::new(date(2026, 12, 7).at(9, 0, 0, 0));
    let at = |hour: i8| When::Timed {
        start: date(2026, 12, 7).at(hour, 0, 0, 0),
        zone: TimeZoneName::new(HOME),
        duration: Minutes::new(30).unwrap(),
    };
    let home = TestZones.get(&TimeZoneName::new(HOME)).unwrap();
    let move_to = |store: &mut Store, hour: i8| {
        let change = EventChange {
            when: Some(at(hour)),
            ..EventChange::default()
        };
        store
            .edit_occurrence(id, second, Scope::This, change, &home)
            .unwrap();
    };
    let shown = |store: &Store| {
        let range = DayRange {
            first: date(2026, 12, 7),
            days: 1,
        };
        let indexed: Vec<When> = store
            .occurrences(range, &home, test_clock())
            .unwrap()
            .into_iter()
            .map(|found| found.when)
            .collect();
        let read = event(store, id).overrides[&second].when.clone();
        (indexed, read)
    };
    other.clock = ten;
    move_to(&mut other, 10);
    one.clock = || "2026-11-28T10:02:00Z".parse().unwrap();
    move_to(&mut one, 11);
    other.clock = five_past_ten;
    move_to(&mut other, 12);
    sync(&mut one, &mut other);
    for store in [&one, &other] {
        assert_eq!(shown(store), (vec![at(12)], Some(at(12))));
    }

    one.clock = || "2026-11-28T10:10:00Z".parse().unwrap();
    move_to(&mut one, 13);
    assert_eq!(shown(&one), (vec![at(13)], Some(at(13))));
    sync(&mut one, &mut other);
    assert_eq!(shown(&other), (vec![at(13)], Some(at(13))));
}

/// Written by the build before edits were dated: one event and its type, renamed differently on
/// two devices, then merged. Every change in it has no time.
const OLDER_FILE: &[u8] = include_bytes!("../../fixtures/two-devices-before-edit-times.automerge");
const OLDER_EVENT: &str = "eaab3fd5-be51-41d4-bc64-06a0529c7f94";
const OLDER_TYPE: &str = "91ce65b8-68ed-4a7d-af34-3c04f390fa20";

#[test]
fn an_older_file_opens_shows_automerges_pick_and_takes_edits() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    fs::write(&path, OLDER_FILE).unwrap();
    let id = EventId::parse(OLDER_EVENT).unwrap();
    let type_id = TypeId::parse(OLDER_TYPE).unwrap();
    let mut store = open(&path);
    assert!(store.times.by_change.is_empty(), "no change has a time");

    let picked = automerges_pick(&store, id, "title");
    assert!(["Dentist 10:00", "Dr. Meier"].contains(&picked.as_str()));
    assert_eq!(event(&store, id).title.as_str(), picked);
    let types = store.doc.get(ROOT, TYPES).unwrap().unwrap().1;
    let stored_type = store.doc.get(&types, OLDER_TYPE).unwrap().unwrap().1;
    let type_pick = store.doc.get(&stored_type, "name").unwrap().unwrap().0;
    assert_eq!(
        kind(&store, type_id).name.as_str(),
        type_pick.as_str().unwrap()
    );
    assert_eq!(monday(&store).len(), 1);

    store
        .update_event(
            id,
            EventChange {
                title: Some(title("Dentist, Dr. Meier")),
                ..EventChange::default()
            },
        )
        .unwrap();
    store
        .update_type(
            type_id,
            TypeChange {
                name: Some(type_name("Doctors")),
                ..TypeChange::default()
            },
        )
        .unwrap();
    let reopened = open(&path);
    assert_eq!(event(&reopened, id).title.as_str(), "Dentist, Dr. Meier");
    assert_eq!(kind(&reopened, type_id).name.as_str(), "Doctors");
}

#[test]
fn an_edit_from_an_older_build_loses_to_a_dated_one_both_ways() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    fs::write(&path, OLDER_FILE).unwrap();
    let id = EventId::parse(OLDER_EVENT).unwrap();
    let mut store = open(&path);
    store.doc.set_actor(ActorId::from([0x00; 16]));
    // An older build on another device renames it too, with the higher actor id: Automerge picks
    // its title. Older builds commit without a time.
    let mut older = AutoCommit::load(OLDER_FILE)
        .unwrap()
        .with_actor(ActorId::from([0xFF; 16]));
    let events = older.get(ROOT, EVENTS).unwrap().unwrap().1;
    let stored = older.get(&events, OLDER_EVENT).unwrap().unwrap().1;
    older.put(&stored, "title", "Dentist (old phone)").unwrap();
    older.commit();
    store
        .update_event(
            id,
            EventChange {
                title: Some(title("Dentist, Dr. Meier")),
                ..EventChange::default()
            },
        )
        .unwrap();

    // The older device's document, opened by a newer build, and this device sync: each merges
    // the other's edit.
    let phone_path = folder.path().join("phone.automerge");
    fs::write(&phone_path, older.save()).unwrap();
    let mut phone = open(&phone_path);
    sync(&mut store, &mut phone);
    for store in [&store, &phone] {
        assert_eq!(automerges_pick(store, id, "title"), "Dentist (old phone)");
        assert_eq!(event(store, id).title.as_str(), "Dentist, Dr. Meier");
    }
}
