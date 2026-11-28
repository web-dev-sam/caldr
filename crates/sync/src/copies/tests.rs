//! The rules a copy meets on the device keeping it, one test each, with the parts handed to the
//! session's receiving side as they would arrive.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use caldr_backup::{Folder, MAX_BACKUP_SIZE};
use caldr_core::{TimeZoneName, Zones};
use caldr_store::{Device, PairedDevice, Store};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tempfile::TempDir;
use tokio::sync::{broadcast, mpsc};

use super::*;
use crate::identity::Identity;
use crate::wire::{COPY_PART, Held};

struct NoZones;

impl Zones for NoZones {
    fn get(&self, _: &TimeZoneName) -> Option<TimeZone> {
        None
    }
}

/// The app's copies, over a backup folder in a test's directory.
struct FolderCopies {
    folder: Folder,
    keeping: AtomicBool,
}

impl Copies for FolderCopies {
    fn keeping(&self) -> bool {
        self.keeping.load(Ordering::SeqCst)
    }

    fn held(&self) -> Result<Vec<String>, String> {
        self.folder
            .backup_names()
            .map_err(|error| error.to_string())
    }

    fn offered(&self) -> Result<Vec<String>, String> {
        self.folder.offered().map_err(|error| error.to_string())
    }

    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        self.folder
            .read_backup(name)
            .map_err(|error| error.to_string())
    }

    fn max_size(&self) -> usize {
        usize::try_from(MAX_BACKUP_SIZE).unwrap()
    }

    fn keep(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.folder
            .keep_copy(name, bytes, Timestamp::now())
            .map_err(|error| error.to_string())
    }
}

/// The backup device's key, paired with the device under test.
const DESK: PublicKey = PublicKey([7; 32]);
const NAME: &str = "caldr-2026-11-28-0915Z-desk.age";

/// A device keeping copies (or not) of the backups of `backup_device`, and what it tells.
struct Keeper {
    _dir: TempDir,
    folder: PathBuf,
    copies: Arc<FolderCopies>,
    events: broadcast::Receiver<SyncEvent>,
    receiving: Receiving,
}

fn keeper(backup_device: PublicKey, keeping: bool) -> Keeper {
    let dir = tempfile::tempdir().unwrap();
    let mut device = Device::open(dir.path().join("device.json"));
    device
        .remember_paired(PairedDevice {
            key: DESK.0,
            name: "desk".to_owned(),
            addresses: Vec::new(),
        })
        .unwrap();
    let identity = Identity::load_or_create(&mut device).unwrap();
    let mut store = Store::open(
        dir.path().join("caldr.automerge"),
        NoZones,
        Timestamp::UNIX_EPOCH,
    )
    .unwrap();
    store.set_backup_device(&backup_device.to_string()).unwrap();
    let engine = Engine::new(
        Arc::new(Mutex::new(store)),
        Arc::new(Mutex::new(device)),
        identity,
        "laptop",
    );
    let folder = dir.path().join("backups");
    let copies = Arc::new(FolderCopies {
        folder: Folder::new(&folder),
        keeping: AtomicBool::new(keeping),
    });
    engine.keep_copies_in(copies.clone());
    Keeper {
        events: engine.subscribe(),
        receiving: Receiving::new(engine, DESK, Arc::new(|_| {})),
        folder,
        copies,
        _dir: dir,
    }
}

/// An age file of `len` bytes.
fn sealed(len: usize) -> Vec<u8> {
    let mut bytes = b"age-encryption.org/v1\n".to_vec();
    bytes.extend((0..len - bytes.len()).map(|n| u8::try_from(n % 251).unwrap()));
    bytes
}

/// `bytes` as the parts the backup device sends.
fn parts(name: &str, bytes: &[u8]) -> Vec<Part> {
    bytes
        .chunks(COPY_PART)
        .enumerate()
        .map(|(n, chunk)| Part {
            name: name.to_owned(),
            total: bytes.len(),
            offset: n * COPY_PART,
            bytes: chunk.to_vec(),
        })
        .collect()
}

impl Keeper {
    async fn send(&mut self, name: &str, bytes: &[u8]) {
        for part in parts(name, bytes) {
            self.receiving.part(part).await.unwrap();
        }
        self.receiving.settled().await;
    }

    /// What it told, in order; never more than the events' channel holds.
    fn told(&mut self) -> Vec<SyncEvent> {
        let mut told = Vec::new();
        loop {
            match self.events.try_recv() {
                Ok(event) => told.push(event),
                Err(broadcast::error::TryRecvError::Lagged(missed)) => {
                    panic!("{missed} events overflowed the channel")
                }
                Err(_) => return told,
            }
        }
    }

    fn refusals(&mut self) -> Vec<CopyRefusal> {
        self.told()
            .into_iter()
            .filter_map(|event| match event {
                SyncEvent::CopyRefused { why, .. } => Some(why),
                _ => None,
            })
            .collect()
    }

    fn files(&self) -> Vec<String> {
        files_in(&self.folder)
    }
}

fn files_in(folder: &Path) -> Vec<String> {
    let Ok(listing) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = listing
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn a_copy_from_the_backup_device_is_kept_byte_for_byte() {
    let mut laptop = keeper(DESK, true);
    let bytes = sealed(3 * COPY_PART + 17);
    laptop.send(NAME, &bytes).await;
    assert_eq!(
        laptop.told(),
        [SyncEvent::CopyKept {
            peer: DESK,
            name: NAME.to_owned()
        }]
    );
    assert_eq!(std::fs::read(laptop.folder.join(NAME)).unwrap(), bytes);
}

#[tokio::test]
async fn a_copy_from_a_device_that_is_not_the_backup_device_is_refused() {
    let mut laptop = keeper(PublicKey([9; 32]), true);
    laptop.send(NAME, &sealed(100)).await;
    assert_eq!(laptop.refusals(), [CopyRefusal::NotFromBackupDevice]);
    assert_eq!(laptop.files(), Vec::<String>::new());
}

#[tokio::test]
async fn a_copy_is_refused_while_this_device_keeps_none() {
    let mut laptop = keeper(DESK, false);
    laptop.send(NAME, &sealed(100)).await;
    assert_eq!(laptop.refusals(), [CopyRefusal::NotKeeping]);
    assert_eq!(laptop.files(), Vec::<String>::new());
}

/// The copy is checked again once whole: keeping copies turned off meanwhile refuses it.
#[tokio::test]
async fn a_copy_is_refused_when_keeping_stopped_while_it_arrived() {
    let mut laptop = keeper(DESK, true);
    let mut parts = parts(NAME, &sealed(2 * COPY_PART)).into_iter();
    laptop.receiving.part(parts.next().unwrap()).await.unwrap();
    laptop.copies.keeping.store(false, Ordering::SeqCst);
    for part in parts {
        laptop.receiving.part(part).await.unwrap();
    }
    laptop.receiving.settled().await;
    assert_eq!(laptop.refusals(), [CopyRefusal::NotKeeping]);
    assert_eq!(laptop.files(), Vec::<String>::new());
}

#[tokio::test]
async fn a_copy_under_a_name_that_is_not_a_backups_is_refused() {
    let mut laptop = keeper(DESK, true);
    for name in [
        "caldr-before-import-2026-11-28-0915Z-desk.age",
        "../caldr-2026-11-28-0915Z-desk.age",
        "device.json",
    ] {
        laptop.send(name, &sealed(100)).await;
    }
    let refusals = laptop.refusals();
    assert_eq!(refusals.len(), 3);
    for why in refusals {
        assert_eq!(
            why,
            CopyRefusal::Folder(
                "Refused a copy of a backup: not a name caldr gives a backup".to_owned()
            )
        );
    }
    assert_eq!(laptop.files(), Vec::<String>::new());
}

#[tokio::test]
async fn a_copy_that_is_not_an_age_file_is_refused() {
    let mut laptop = keeper(DESK, true);
    laptop.send(NAME, b"#!/bin/sh\nrm -rf ~\n").await;
    assert_eq!(
        laptop.refusals(),
        [CopyRefusal::Folder(
            "Refused a copy of a backup: not an age file".to_owned()
        )]
    );
    assert_eq!(laptop.files(), Vec::<String>::new());
}

/// A copy larger than a backup can be is refused at its first part, before any of it is held.
#[tokio::test]
async fn a_copy_larger_than_a_backup_can_be_is_refused_at_once() {
    let mut laptop = keeper(DESK, true);
    let first = Part {
        name: NAME.to_owned(),
        total: usize::try_from(MAX_BACKUP_SIZE).unwrap() + 1,
        offset: 0,
        bytes: sealed(COPY_PART),
    };
    laptop.receiving.part(first).await.unwrap();
    assert_eq!(laptop.refusals(), [CopyRefusal::TooLarge]);
    assert!(
        laptop
            .receiving
            .arriving
            .as_ref()
            .is_some_and(|arriving| arriving.bytes.is_none())
    );
}

#[tokio::test]
async fn a_copy_never_writes_over_a_file() {
    let mut laptop = keeper(DESK, true);
    std::fs::create_dir_all(&laptop.folder).unwrap();
    let mine = sealed(50);
    std::fs::write(laptop.folder.join(NAME), &mine).unwrap();
    laptop.send(NAME, &sealed(100)).await;
    assert_eq!(
        laptop.refusals(),
        [CopyRefusal::Folder(
            "Refused a copy of a backup: the folder has a file by that name".to_owned()
        )]
    );
    assert_eq!(std::fs::read(laptop.folder.join(NAME)).unwrap(), mine);
}

/// A session takes so many copies, then one more an hour.
#[tokio::test(start_paused = true)]
async fn a_session_takes_a_bounded_number_of_copies() {
    let mut laptop = keeper(DESK, true);
    let name = |n: usize| format!("caldr-2026-11-{:02}-0915Z-desk.age", n % 28 + 1);
    for n in 0..MAX_COPIES {
        laptop.send(&name(n), &sealed(100)).await;
    }
    assert_eq!(laptop.refusals(), Vec::<CopyRefusal>::new());
    laptop
        .send("caldr-2026-12-01-0915Z-desk.age", &sealed(100))
        .await;
    assert_eq!(laptop.refusals(), [CopyRefusal::TooMany]);
    tokio::time::advance(MORE_COPIES_EVERY).await;
    laptop
        .send("caldr-2026-12-02-0915Z-desk.age", &sealed(100))
        .await;
    assert_eq!(laptop.refusals(), Vec::<CopyRefusal>::new());
}

/// Parts out of place, or a copy cut short by the next, keep nothing of it.
#[tokio::test]
async fn parts_out_of_place_keep_nothing() {
    let mut laptop = keeper(DESK, true);
    let mut parts = parts(NAME, &sealed(3 * COPY_PART));
    parts.swap(1, 2);
    for part in parts {
        laptop.receiving.part(part).await.unwrap();
    }
    let other = "caldr-2026-11-29-0915Z-desk.age";
    let mut cut = self::parts(other, &sealed(2 * COPY_PART));
    cut.pop();
    for part in cut {
        laptop.receiving.part(part).await.unwrap();
    }
    laptop.send(NAME, &sealed(30)).await;
    assert_eq!(
        laptop.refusals(),
        [
            CopyRefusal::Unreadable("a part of a copy out of place".to_owned()),
            CopyRefusal::Unreadable("a copy cut short".to_owned()),
        ]
    );
    assert_eq!(laptop.files(), [NAME]);
}

/// The backup device's sending side, reading copies from the folder as the session's writer does.
struct Writer {
    sending: Sending,
    done: DoneSender,
    answers: mpsc::UnboundedReceiver<Done>,
}

impl Writer {
    fn new(engine: Engine, offer: &[&str]) -> Self {
        let (done, answers) = mpsc::unbounded_channel();
        let mut sending = Sending::new(engine, DESK);
        sending.follow(Plan {
            say: Held::default(),
            offer: offer.iter().map(|name| (*name).to_owned()).collect(),
            backing_up: true,
            offered: None,
        });
        Self {
            sending,
            done,
            answers,
        }
    }

    /// The next part, once the copy it is of was read.
    async fn next(&mut self) -> Option<Vec<u8>> {
        loop {
            if let Some(part) = self.sending.next_part(&self.done) {
                return Some(part);
            }
            if !self.sending.reading {
                return None;
            }
            let Some(Done::Read { name, read }) = self.answers.recv().await else {
                panic!("not a copy read");
            };
            self.sending.loaded(name, read);
        }
    }
}

/// A backup device whose folder can't be listed tells so once, however often the other device
/// says what it holds: its listing is not tried again until the backups change here.
#[tokio::test]
async fn a_folder_that_fails_is_told_once_however_often_the_other_device_says_what_it_holds() {
    let mut desk = keeper(DESK, false);
    // A file where the folder should be: listing it fails.
    std::fs::write(&desk.folder, b"").unwrap();
    let engine = desk.receiving.engine.clone();
    let me = engine.identity().public_key().to_string();
    engine
        .with_store(move |store| store.set_backup_device(&me))
        .await
        .unwrap()
        .unwrap();
    let (done, mut answers) = mpsc::unbounded_channel();
    let mut sending = Sending::new(engine, DESK);
    for n in 0..1000 {
        let theirs = vec![if n % 2 == 0 { NAME } else { "other" }.to_owned()];
        sending.start_plan(Some(theirs), n == 0, &done);
        let Some(Done::Planned(plan)) = answers.recv().await else {
            panic!("not a plan");
        };
        sending.follow(plan.unwrap());
    }
    let failed = desk
        .told()
        .into_iter()
        .filter(|event| matches!(event, SyncEvent::CopyFailed { .. }))
        .count();
    assert_eq!(failed, 1);
}

/// The backup device sends at most four parts ahead of what the other device said it took, so a
/// sync message never waits behind a copy filling the connection's buffers; a refusal stops it.
#[tokio::test]
async fn a_copy_goes_out_four_parts_ahead_of_what_was_taken() {
    let desk = keeper(DESK, false);
    std::fs::create_dir_all(&desk.folder).unwrap();
    std::fs::write(desk.folder.join(NAME), sealed(10 * COPY_PART)).unwrap();
    let mut writer = Writer::new(desk.receiving.engine.clone(), &[NAME]);
    let mut sent = 0;
    while writer.next().await.is_some() {
        sent += 1;
    }
    assert_eq!(sent, 4);
    writer.sending.heard(&Taken {
        name: NAME.to_owned(),
        received: Some(2 * COPY_PART),
    });
    while writer.next().await.is_some() {
        sent += 1;
    }
    assert_eq!(sent, 6);
    writer.sending.heard(&Taken::refused(NAME));
    assert!(writer.next().await.is_none());
    assert!(writer.sending.outgoing.is_none());
}

/// A device that stops saying it took the parts holds its copy back for [`COPY_STALL`] at most:
/// then the copy is dropped and told, and the next one goes.
#[tokio::test(start_paused = true)]
async fn a_copy_the_other_device_stalls_on_is_dropped_and_the_next_goes() {
    let mut desk = keeper(DESK, false);
    let next = "caldr-2026-11-29-0915Z-desk.age";
    std::fs::create_dir_all(&desk.folder).unwrap();
    std::fs::write(desk.folder.join(NAME), sealed(10 * COPY_PART)).unwrap();
    std::fs::write(desk.folder.join(next), sealed(100)).unwrap();
    let mut writer = Writer::new(desk.receiving.engine.clone(), &[NAME, next]);
    while writer.next().await.is_some() {}
    let stalls_at = writer.sending.stalls_at().unwrap();
    tokio::time::advance(COPY_STALL.checked_sub(Duration::from_secs(1)).unwrap()).await;
    assert!(writer.next().await.is_none());
    assert!(stalls_at > Instant::now());
    tokio::time::advance(Duration::from_secs(1)).await;
    assert!(writer.next().await.is_some());
    assert_eq!(
        writer
            .sending
            .outgoing
            .as_ref()
            .map(|outgoing| outgoing.name.as_str()),
        Some(next)
    );
    assert!(desk.told().iter().any(|event| matches!(
        event,
        SyncEvent::CopyFailed { why, .. } if why.contains(NAME)
    )));
}

/// A device sending nothing but bad messages about copies gets [`TOLD_REFUSALS`] told, then one
/// saying the rest are not, then silence: the log and the events' channel stay bounded.
#[tokio::test]
async fn refusals_told_in_a_session_are_bounded() {
    let mut laptop = keeper(DESK, true);
    for _ in 0..1000 {
        laptop
            .receiving
            .unreadable("an empty message about copies".to_owned());
    }
    let refusals = laptop.refusals();
    assert_eq!(refusals.len(), TOLD_REFUSALS + 1);
    assert_eq!(refusals.last(), Some(&CopyRefusal::Quieted));
}

/// A reason quoting what the other device sent is cut short.
#[tokio::test]
async fn a_long_reason_is_cut() {
    let mut laptop = keeper(DESK, true);
    laptop.receiving.unreadable("é".repeat(1000));
    let refusals = laptop.refusals();
    let [CopyRefusal::Unreadable(reason)] = refusals.as_slice() else {
        panic!("not one unreadable copy");
    };
    assert!(
        reason.len() <= MAX_REASON + '…'.len_utf8(),
        "{}",
        reason.len()
    );
    assert!(reason.ends_with('…'));
}

/// What the other device holds, said again unchanged, plans nothing anew.
#[test]
fn the_same_holdings_said_again_change_nothing() {
    let mut theirs = Theirs::default();
    let held = Held {
        keeping: true,
        held: vec![NAME.to_owned()],
    };
    theirs.hear(held.clone());
    assert!(std::mem::take(&mut theirs.changed));
    theirs.hear(held);
    assert!(!theirs.changed);
    theirs.hear(Held::default());
    assert!(theirs.changed);
}
