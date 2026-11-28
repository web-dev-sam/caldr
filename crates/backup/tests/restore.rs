//! Backups end to end, through the store: made on the backup device, opened with the words, and
//! restored both ways.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers: a failure is a test failure"
)]

use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;

use automerge::sync::State;
use caldr_backup::{
    BackupError, Folder, Kind, MAX_BACKUP_SIZE, NewKey, OpenedBackup, SecretKey, Step,
    back_up_if_due, decrypt, encrypt, put_key, seal, snapshot,
};
use caldr_core::{DayRange, EventInput, NewEvent, TimeZoneName, TypeId, WhenInput, Zones};
use caldr_store::{BackupSummary, BroughtBack, Device, KEY_LEN, PairedDevice, Store, StoreError};
use flate2::Compression;
use flate2::write::DeflateEncoder;
use jiff::Timestamp;
use jiff::civil::date;
use jiff::tz::TimeZone;

const LAPTOP: &str = "aa11";
const PHONE: &str = "bb22";

struct Utc;

impl Zones for Utc {
    fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
        (name.as_str() == "UTC").then_some(TimeZone::UTC)
    }
}

fn now() -> Timestamp {
    "2026-11-28T09:15:00Z".parse().unwrap()
}

fn open(path: &Path) -> Store {
    Store::open(path, Utc, now()).unwrap()
}

fn event(type_id: TypeId, title: &str, day: i8) -> NewEvent {
    EventInput {
        type_id: Some(type_id),
        title: title.to_owned(),
        when: WhenInput::Timed {
            date: date(2026, 11, day).to_string(),
            time: "09:00".to_owned(),
            zone: "UTC".to_owned(),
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
    .check(&Utc)
    .unwrap()
}

fn titles(store: &Store) -> Vec<String> {
    let range = DayRange {
        first: date(2026, 11, 1),
        days: 30,
    };
    let mut titles: Vec<String> = store
        .occurrences(range, &TimeZone::UTC, now())
        .unwrap()
        .into_iter()
        .map(|found| found.title.as_str().to_owned())
        .collect();
    titles.sort();
    titles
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
            return;
        }
    }
}

/// A laptop holding "Dentist" and "Haircut", the backup key made there (so it is the backup
/// device), and the words it showed.
fn laptop(path: &Path) -> (Store, String) {
    let mut store = open(path);
    let kind = store.add_first_type().unwrap().unwrap();
    store.add_event(event(kind.id, "Dentist", 9)).unwrap();
    store.add_event(event(kind.id, "Haircut", 10)).unwrap();
    let key = NewKey::generate().unwrap();
    put_key(&mut store, &key.public, LAPTOP).unwrap();
    assert_eq!(store.backup_device().unwrap().as_deref(), Some(LAPTOP));
    (store, key.words.join(" "))
}

#[test]
fn a_backup_opens_with_its_key_and_no_other() {
    let key = NewKey::generate().unwrap();
    let sealed = encrypt(b"the calendar", &key.public).unwrap();
    assert_ne!(sealed.as_slice(), b"the calendar");
    let words = SecretKey::parse(&key.words.join(" ")).unwrap();
    assert_eq!(decrypt(&sealed, &words).unwrap(), b"the calendar");

    let other = SecretKey::parse(&NewKey::generate().unwrap().file_text).unwrap();
    let refused = decrypt(&sealed, &other).unwrap_err();
    assert!(matches!(refused, BackupError::WrongKey));
    assert_eq!(refused.to_string(), "That's not the key for this backup");
    assert!(matches!(
        decrypt(b"not a backup", &words),
        Err(BackupError::NotABackup)
    ));
}

#[test]
fn the_backup_device_backs_up_once_a_day_and_snapshots_apart() {
    let dir = tempfile::tempdir().unwrap();
    let (store, words) = laptop(&dir.path().join("caldr.automerge"));
    let agreed = store.backup_key().unwrap().unwrap();
    let store = Mutex::new(store);
    let folder = Folder::new(dir.path().join("backups"));

    let written = back_up_if_due(&store, &folder, LAPTOP, &agreed, "laptop", now()).unwrap();
    let written = written.unwrap();
    assert_eq!(
        back_up_if_due(&store, &folder, LAPTOP, &agreed, "laptop", now()).unwrap(),
        None
    );
    let snapped = snapshot(
        &mut store.lock().unwrap(),
        &folder,
        Step::Import,
        LAPTOP,
        &agreed,
        "laptop",
        now(),
    )
    .unwrap();
    assert!(snapped.is_some());
    let kinds: Vec<Kind> = folder
        .list()
        .unwrap()
        .into_iter()
        .map(|file| file.kind)
        .collect();
    assert_eq!(kinds.len(), 2);
    assert!(kinds.contains(&Kind::Backup));

    let key = SecretKey::parse(&words).unwrap();
    let sealed = std::fs::read(dir.path().join("backups").join(written)).unwrap();
    let opened = OpenedBackup::open(&sealed, &key).unwrap();
    assert_eq!(
        opened.summary,
        BackupSummary {
            types: 1,
            events: 2
        }
    );
}

#[test]
fn only_the_backup_device_makes_backups_and_only_with_a_key() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = laptop(&dir.path().join("caldr.automerge"));
    let agreed = store.backup_key().unwrap().unwrap();
    let store = Mutex::new(store);
    assert_eq!(
        seal(&mut store.lock().unwrap(), PHONE, &agreed).unwrap(),
        None
    );
    let folder = Folder::new(dir.path().join("backups"));
    assert_eq!(
        back_up_if_due(&store, &folder, PHONE, &agreed, "phone", now()).unwrap(),
        None
    );
    assert_eq!(
        snapshot(
            &mut store.lock().unwrap(),
            &folder,
            Step::Pairing,
            PHONE,
            &agreed,
            "phone",
            now()
        )
        .unwrap(),
        None
    );
    assert_eq!(folder.list().unwrap(), []);

    let mut keyless = open(&dir.path().join("keyless.automerge"));
    assert_eq!(seal(&mut keyless, LAPTOP, &agreed).unwrap(), None);
}

/// A key the calendar got from elsewhere (a paired device can write any) is not used until this
/// device agrees to it: no backup, no snapshot.
#[test]
fn a_key_changed_elsewhere_stops_the_backups_until_agreed_to() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, _) = laptop(&dir.path().join("caldr.automerge"));
    let agreed = store.backup_key().unwrap().unwrap();
    let other = NewKey::generate().unwrap().public.to_string();
    store.set_backup_key(&other).unwrap();
    assert_eq!(seal(&mut store, LAPTOP, &agreed).unwrap(), None);
    let store = Mutex::new(store);
    let folder = Folder::new(dir.path().join("backups"));
    assert_eq!(
        back_up_if_due(&store, &folder, LAPTOP, &agreed, "laptop", now()).unwrap(),
        None
    );
    assert!(
        back_up_if_due(&store, &folder, LAPTOP, &other, "laptop", now())
            .unwrap()
            .is_some()
    );
}

/// "Haircut" deleted on the laptop, the delete synced to the phone: the phone brings it back from
/// the backup, and the laptop gets it back through sync.
#[test]
fn bringing_back_after_a_synced_delete_reaches_every_device() {
    let dir = tempfile::tempdir().unwrap();
    let laptop_path = dir.path().join("laptop.automerge");
    let (mut laptop, words) = laptop(&laptop_path);
    let phone_path = dir.path().join("phone.automerge");
    std::fs::copy(&laptop_path, &phone_path).unwrap();
    let mut phone = open(&phone_path);
    let agreed = laptop.backup_key().unwrap().unwrap();
    let store = Mutex::new(laptop);
    let folder = Folder::new(dir.path().join("backups"));
    let backup = back_up_if_due(&store, &folder, LAPTOP, &agreed, "laptop", now())
        .unwrap()
        .unwrap();
    laptop = store.into_inner().unwrap();

    let haircut = laptop
        .occurrences(
            DayRange {
                first: date(2026, 11, 10),
                days: 1,
            },
            &TimeZone::UTC,
            now(),
        )
        .unwrap()[0]
        .event_id;
    laptop.delete_event(haircut, now()).unwrap();
    sync(&mut laptop, &mut phone);
    assert_eq!(titles(&phone), ["Dentist"]);

    let key = SecretKey::parse(&words).unwrap();
    let sealed = std::fs::read(dir.path().join("backups").join(backup)).unwrap();
    let opened = OpenedBackup::open(&sealed, &key).unwrap();
    let brought = opened.bring_back(&mut phone).unwrap();
    assert_eq!(
        brought,
        BroughtBack {
            types: 0,
            events: 1
        }
    );
    assert_eq!(titles(&phone), ["Dentist", "Haircut"]);
    sync(&mut laptop, &mut phone);
    assert_eq!(titles(&laptop), ["Dentist", "Haircut"]);
}

#[test]
fn a_fresh_install_starts_from_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (store, words) = laptop(&dir.path().join("laptop.automerge"));
    let agreed = store.backup_key().unwrap().unwrap();
    let store = Mutex::new(store);
    let folder = Folder::new(dir.path().join("backups"));
    let backup = back_up_if_due(&store, &folder, LAPTOP, &agreed, "laptop", now())
        .unwrap()
        .unwrap();
    let sealed = std::fs::read(dir.path().join("backups").join(backup)).unwrap();

    let wrong = SecretKey::parse(&NewKey::generate().unwrap().file_text).unwrap();
    assert!(matches!(
        OpenedBackup::open(&sealed, &wrong),
        Err(BackupError::WrongKey)
    ));

    let path = dir.path().join("fresh.automerge");
    let mut fresh = open(&path);
    fresh.add_first_type().unwrap();
    let device = Device::open(dir.path().join("device.json"));
    let opened = OpenedBackup::open(&sealed, &SecretKey::parse(&words).unwrap()).unwrap();
    opened.start_from(&mut fresh, &device, PHONE).unwrap();
    assert_eq!(titles(&fresh), ["Dentist", "Haircut"]);
    assert_eq!(titles(&open(&path)), ["Dentist", "Haircut"]);
    // The laptop that made the backups is gone: this device makes them now.
    assert_eq!(fresh.backup_device().unwrap().as_deref(), Some(PHONE));
    // The calendar is not empty any more.
    assert!(matches!(
        opened.start_from(&mut fresh, &device, PHONE),
        Err(BackupError::NotEmpty)
    ));
}

/// A paired device starting from a backup would hold a calendar its paired devices refuse.
#[test]
fn a_paired_device_does_not_start_from_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (store, words) = laptop(&dir.path().join("laptop.automerge"));
    let agreed = store.backup_key().unwrap().unwrap();
    let sealed = seal(&mut { store }, LAPTOP, &agreed).unwrap().unwrap();
    let mut device = Device::open(dir.path().join("device.json"));
    device
        .remember_paired(PairedDevice {
            key: [7; KEY_LEN],
            name: "tablet".to_owned(),
            addresses: Vec::new(),
        })
        .unwrap();
    let path = dir.path().join("fresh.automerge");
    let mut fresh = open(&path);
    fresh.add_first_type().unwrap();
    let opened = OpenedBackup::open(&sealed, &SecretKey::parse(&words).unwrap()).unwrap();
    let refused = opened.start_from(&mut fresh, &device, PHONE).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "Unpair this device before starting from a backup"
    );
    assert!(fresh.is_empty().unwrap());
}

/// With `device.json` unreadable, whether the device is paired is not known: refused alike.
#[test]
fn a_device_whose_pairing_is_unknown_does_not_start_from_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (store, words) = laptop(&dir.path().join("laptop.automerge"));
    let agreed = store.backup_key().unwrap().unwrap();
    let sealed = seal(&mut { store }, LAPTOP, &agreed).unwrap().unwrap();
    let device_path = dir.path().join("device.json");
    std::fs::write(&device_path, "{ not json").unwrap();
    let device = Device::open(&device_path);
    assert!(device.refusal().is_some());
    let mut fresh = open(&dir.path().join("fresh.automerge"));
    fresh.add_first_type().unwrap();
    let opened = OpenedBackup::open(&sealed, &SecretKey::parse(&words).unwrap()).unwrap();
    assert!(matches!(
        opened.start_from(&mut fresh, &device, PHONE),
        Err(BackupError::Paired)
    ));
    assert!(fresh.is_empty().unwrap());
}

/// A file cut short (a half-downloaded copy) or changed on the way is damaged, not "no backup".
#[test]
fn a_backup_cut_short_or_changed_is_damaged() {
    let key = NewKey::generate().unwrap();
    let words = SecretKey::parse(&key.words.join(" ")).unwrap();
    let sealed = encrypt(&vec![7; 200_000], &key.public).unwrap();
    let cut = &sealed[..sealed.len() - 1000];
    assert!(matches!(decrypt(cut, &words), Err(BackupError::Damaged)));
    let mut changed = sealed.clone();
    let last = changed.len() - 10;
    changed[last] ^= 1;
    assert!(matches!(
        decrypt(&changed, &words),
        Err(BackupError::Damaged)
    ));
}

/// Anyone holding the calendar's public key can make a backup file: one whose calendar holds a
/// compressed column that inflates past any calendar is refused before Automerge reads it.
#[test]
fn a_backup_crafted_to_inflate_without_end_is_refused() {
    let mut zeros = DeflateEncoder::new(Vec::new(), Compression::fast());
    zeros.write_all(&vec![0; (65 << 20) as usize]).unwrap();
    let column = zeros.finish().unwrap();
    // A document chunk: no actors, no heads, one compressed change column, no op columns.
    let mut data = vec![0, 0, 1, 0b1000];
    leb128(&mut data, column.len());
    data.push(0);
    data.extend(&column);
    let mut document = vec![0x85, 0x6f, 0x4a, 0x83, 0, 0, 0, 0, 0];
    leb128(&mut document, data.len());
    document.extend(&data);
    // Refused for what it inflates to, not for being cut or malformed.
    match caldr_store::summarize_backup(&document) {
        Err(StoreError::UnreadableBackup { reason }) => {
            assert_eq!(reason, "compressed data past the size limit");
        }
        other => panic!("{other:?}"),
    }

    let key = NewKey::generate().unwrap();
    let sealed = encrypt(&document, &key.public).unwrap();
    let words = SecretKey::parse(&key.words.join(" ")).unwrap();
    assert!(matches!(
        OpenedBackup::open(&sealed, &words),
        Err(BackupError::NotABackup)
    ));
    let too_large = vec![0; usize::try_from(MAX_BACKUP_SIZE).unwrap() + 1];
    assert!(matches!(
        OpenedBackup::open(&too_large, &words),
        Err(BackupError::NotABackup)
    ));
}

fn leb128(out: &mut Vec<u8>, mut value: usize) {
    loop {
        let byte = u8::try_from(value & 0x7f).unwrap();
        value >>= 7;
        out.push(if value == 0 { byte } else { byte | 0x80 });
        if value == 0 {
            return;
        }
    }
}
