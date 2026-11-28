use std::sync::LazyLock;

use automerge::ActorId;
use caldr_core::TimeZoneName;
use jiff::tz::TimeZone;

use super::*;

/// Amsterdam's rules as a POSIX string, so the tests read no zone database; parsed once, as the
/// device's database caches its zones.
static AMSTERDAM: LazyLock<TimeZone> =
    LazyLock::new(|| TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap());

pub(crate) struct TestZones;

impl Zones for TestZones {
    fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
        match name.as_str() {
            "Europe/Amsterdam" | "Europe/Berlin" => Some(AMSTERDAM.clone()),
            "UTC" => Some(TimeZone::UTC),
            _ => None,
        }
    }
}

/// The clock every test store reads unless a test sets its own (2026-11-28 12:00 UTC): edits made
/// apart in a test then carry equal times, and conflicts fall to Automerge's pick, the higher actor
/// id.
pub(crate) fn test_clock() -> Timestamp {
    Timestamp::constant(1_795_867_200, 0)
}

pub(crate) fn open(path: impl Into<PathBuf>) -> Store {
    let mut store = Store::open(path, TestZones, Timestamp::UNIX_EPOCH).unwrap();
    store.clock = test_clock;
    store
}

/// A second device holding a copy of `store`'s document, with the same clock. `store` takes the
/// higher actor id, so Automerge picks its value when the two conflict at equal times.
pub(crate) fn elsewhere(store: &mut Store, path: PathBuf) -> Store {
    store.commit();
    store.doc.set_actor(ActorId::from([0xFF; 16]));
    let mut doc = store.doc.fork().with_actor(ActorId::from([0x00; 16]));
    let times = EditTimes::of(&mut doc);
    let index = events::build_index(&doc, Latest::new(&times, test_clock()), &TestZones).unwrap();
    Store {
        path,
        doc,
        times,
        clock: store.clock,
        zones: Box::new(TestZones),
        index,
        saved_heads: Vec::new(),
    }
}

fn name(text: &str) -> TypeName {
    TypeName::parse(text).unwrap()
}

fn stored_field(store: &Store, id: TypeId, field: &str) -> Option<String> {
    autosurgeon::hydrate_path(
        &store.doc,
        &ROOT,
        [TYPES.into(), id.to_string().as_str().into(), field.into()],
    )
    .unwrap()
}

#[test]
fn a_missing_file_opens_as_no_types() {
    let folder = tempfile::tempdir().unwrap();
    let store = open(folder.path().join("caldr.automerge"));
    assert_eq!(store.list_types().unwrap(), []);
}

#[test]
fn added_types_are_listed_after_reopening() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(name("Work")).unwrap();
    let home = store.add_type(name("Home")).unwrap();

    let reopened = open(&path);
    assert_eq!(reopened.list_types().unwrap(), [home, work]);
}

#[test]
fn a_document_without_types_gets_one_and_only_once() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let first = store.add_first_type().unwrap().unwrap();
    assert_eq!(
        (first.name.as_str(), first.color),
        (FIRST_TYPE, Color::Slate)
    );
    assert_eq!(store.add_first_type().unwrap(), None);

    let mut reopened = open(&path);
    assert_eq!(reopened.add_first_type().unwrap(), None);
    assert_eq!(reopened.list_types().unwrap(), [first]);
}

#[test]
fn each_new_type_gets_the_least_used_colour() {
    let folder = tempfile::tempdir().unwrap();
    let mut store = open(folder.path().join("caldr.automerge"));
    let work = store.add_type(name("Work")).unwrap();
    let home = store.add_type(name("Home")).unwrap();
    assert_eq!((work.color, home.color), (Color::Slate, Color::Red));
}

#[test]
fn an_updated_type_is_listed_after_reopening() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(name("Work")).unwrap();
    let home = store.add_type(name("Home")).unwrap();

    let renamed = store
        .update_type(
            work.id,
            TypeChange {
                name: Some(name("Job")),
                color: None,
                default_reminder: None,
            },
        )
        .unwrap();
    let recoloured = store
        .update_type(
            home.id,
            TypeChange {
                name: None,
                color: Some(Color::Teal),
                default_reminder: None,
            },
        )
        .unwrap();
    assert_eq!((renamed.name.as_str(), renamed.color), ("Job", work.color));
    assert_eq!(
        (recoloured.name.as_str(), recoloured.color),
        ("Home", Color::Teal)
    );

    let reopened = open(&path);
    assert_eq!(reopened.list_types().unwrap(), [recoloured, renamed]);
}

#[test]
fn updating_a_type_that_does_not_exist_is_refused_and_writes_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let missing = TypeId::new(Uuid::from_u128(7));
    let change = TypeChange {
        name: Some(name("Work")),
        color: None,
        default_reminder: None,
    };
    assert!(matches!(
        store.update_type(missing, change.clone()),
        Err(StoreError::NoSuchType { id }) if id == missing
    ));
    store.add_type(name("Home")).unwrap();
    assert!(matches!(
        store.update_type(missing, change),
        Err(StoreError::NoSuchType { .. })
    ));
    assert_eq!(open(&path).list_types().unwrap().len(), 1);
}

/// A rename on one device and a recolour of the same type on another both survive the merge. Were
/// `update_type` to rewrite the unchanged name too, the recolouring side (given the higher actor id)
/// would win the name and the rename would be lost.
#[test]
fn an_update_writes_only_the_fields_it_changes() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(name("Work")).unwrap();
    let other = store.add_type(name("Home")).unwrap();
    store.doc.set_actor(ActorId::from([0xFF; 16]));
    let mut elsewhere = store.doc.fork().with_actor(ActorId::from([0x00; 16]));
    let (_, elsewhere_types) = elsewhere.get(ROOT, TYPES).unwrap().unwrap();
    let (_, elsewhere_work) = elsewhere
        .get(&elsewhere_types, work.id.to_string())
        .unwrap()
        .unwrap();
    elsewhere.put(&elsewhere_work, NAME, "Job").unwrap();

    store
        .update_type(
            work.id,
            TypeChange {
                name: None,
                color: Some(Color::Purple),
                default_reminder: None,
            },
        )
        .unwrap();
    store.doc.merge(&mut elsewhere).unwrap();

    assert_eq!(stored_field(&store, work.id, NAME).as_deref(), Some("Job"));
    assert_eq!(
        stored_field(&store, work.id, COLOR).as_deref(),
        Some("purple")
    );
    assert_eq!(
        stored_field(&store, other.id, COLOR).as_deref(),
        Some(other.color.name())
    );
}

#[test]
fn a_file_that_is_not_automerge_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    fs::write(&path, b"not automerge").unwrap();
    assert!(matches!(
        Store::open(&path, TestZones, Timestamp::UNIX_EPOCH),
        Err(StoreError::NotADocument { .. })
    ));
}

#[test]
fn a_damaged_document_is_refused_and_left_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    store.add_type(name("Work")).unwrap();
    store.add_type(name("Home")).unwrap();
    let saved = fs::read(&path).unwrap();

    let mut flipped = saved.clone();
    flipped[saved.len() / 2] ^= 0xFF;
    let torn = saved[..saved.len() - 8].to_vec();
    for damaged in [flipped, torn] {
        fs::write(&path, &damaged).unwrap();
        assert!(matches!(
            Store::open(&path, TestZones, Timestamp::UNIX_EPOCH),
            Err(StoreError::NotADocument { .. })
        ));
        assert_eq!(fs::read(&path).unwrap(), damaged);
    }
}

#[test]
fn fields_this_build_does_not_know_survive_its_changes() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let key = "00000000-0000-4000-8000-000000000001";
    let mut newer = AutoCommit::new();
    let types = newer.put_object(ROOT, TYPES, ObjType::Map).unwrap();
    let kind = newer.put_object(&types, key, ObjType::Map).unwrap();
    newer.put(&kind, NAME, "Work").unwrap();
    newer.put(&kind, COLOR, "magenta").unwrap();
    newer.put(&kind, "default_reminder", "PT10M").unwrap();
    fs::write(&path, newer.save()).unwrap();

    let mut store = open(&path);
    let work = store.list_types().unwrap()[0].clone();
    assert_eq!((work.name, work.color), (name("Work"), Color::Slate));
    store.add_type(name("Home")).unwrap();
    store
        .update_type(
            work.id,
            TypeChange {
                name: Some(name("Job")),
                color: None,
                default_reminder: None,
            },
        )
        .unwrap();

    let reopened = open(&path);
    assert_eq!(
        stored_field(&reopened, work.id, "default_reminder").as_deref(),
        Some("PT10M")
    );
    assert_eq!(
        stored_field(&reopened, work.id, COLOR).as_deref(),
        Some("magenta")
    );
    assert_eq!(reopened.list_types().unwrap().len(), 2);
}

#[test]
fn a_default_reminder_is_set_kept_and_cleared() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(name("Work")).unwrap();
    assert_eq!(work.default_reminder, None);
    let stored = |store: &Store| {
        let (_, kind) = store.type_map(work.id, &work.id.to_string()).unwrap();
        match store.doc.get(&kind, DEFAULT_REMINDER).unwrap() {
            Some((Value::Scalar(value), _)) => Some(value.into_owned()),
            _ => None,
        }
    };
    assert_eq!(
        stored(&store),
        None,
        "a new type writes no default reminder"
    );
    let fifteen = Reminder::new(15).unwrap();
    let set = store
        .update_type(
            work.id,
            TypeChange {
                default_reminder: Some(Some(fifteen)),
                ..TypeChange::default()
            },
        )
        .unwrap();
    assert_eq!(set.default_reminder, Some(fifteen));
    let mut reopened = open(&path);
    assert_eq!(
        reopened.list_types().unwrap()[0].default_reminder,
        Some(fifteen)
    );
    let renamed = reopened
        .update_type(
            work.id,
            TypeChange {
                name: Some(name("Job")),
                ..TypeChange::default()
            },
        )
        .unwrap();
    assert_eq!(renamed.default_reminder, Some(fifteen), "a rename keeps it");
    let cleared = reopened
        .update_type(
            work.id,
            TypeChange {
                default_reminder: Some(None),
                ..TypeChange::default()
            },
        )
        .unwrap();
    assert_eq!(cleared.default_reminder, None);
    let reopened = open(&path);
    assert_eq!(reopened.list_types().unwrap()[0].default_reminder, None);
    // A null rather than no key, so a clear later than a default set elsewhere wins over it.
    assert_eq!(stored(&reopened), Some(ScalarValue::Null));
}
