use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use super::*;
use crate::Entry;

/// What a test writes: it starts as every age file does.
const SEALED: &[u8] = b"age-encryption.org/v1\n-> X25519 test\n";

/// 2026-11-28 09:15 UTC.
fn morning() -> Timestamp {
    "2026-11-28T09:15:00Z".parse().unwrap()
}

fn days_later(days: i64) -> Timestamp {
    morning()
        .checked_add(SignedDuration::from_hours(24 * days))
        .unwrap()
}

fn names(folder: &Folder) -> Vec<String> {
    folder
        .list()
        .unwrap()
        .into_iter()
        .map(|file| file.name)
        .collect()
}

#[test]
fn file_names_say_the_kind_the_time_and_the_device() {
    let at = morning();
    assert_eq!(
        file_name("", "Wouter's laptop", at),
        "caldr-2026-11-28-0915Z-Wouter-s-laptop.age"
    );
    assert_eq!(
        file_name("before-deleting-a-type-", "", at),
        "caldr-before-deleting-a-type-2026-11-28-0915Z.age"
    );
    assert_eq!(
        made_at("caldr-2026-11-28-0915Z-Wouter-s-laptop.age"),
        Some((Kind::Backup, at))
    );
    let snapshot = Kind::Snapshot {
        before: Some(Step::DeletingAType),
    };
    assert_eq!(
        made_at("caldr-before-deleting-a-type-2026-11-28-0915Z-2.age"),
        Some((snapshot, at))
    );
    assert_eq!(
        made_at("caldr-before-moving-2026-11-28-0915Z.age"),
        Some((Kind::Snapshot { before: None }, at))
    );
    let long = file_name("", &"x".repeat(100), at);
    assert_eq!(made_at(&long), Some((Kind::Backup, at)));
}

/// Only what caldr itself names a file is counted, so rotation never deletes a copy the person
/// made, by hand or by a sync tool.
#[test]
fn names_caldr_does_not_give_are_refused() {
    for other in [
        "caldr-2026-11-28.age",
        "caldr-2026-11-28-0915Z.age.partial",
        "notes.age",
        "caldr-2026-11-28-0915Zlaptop.age",
        "caldr-2026-11-28-0915Z-laptop (copy).age",
        "caldr-2026-11-28-0915Z-laptop - Copy.age",
        "caldr-2026-11-28-0915Z-laptop keep.age",
        "caldr-2026-11-28-0915Z-laptop.sync-conflict-20261128-101010-ABCDEFG.age",
        "caldr-2026-11-28-0915Z-laptop--2.age",
        "caldr-2026-11-28-0915Z-.age",
        "caldr-before-Import-2026-11-28-0915Z.age",
        "caldr-before-any thing-2026-11-28-0915Z.age",
        "caldr-before--2026-11-28-0915Z.age",
    ] {
        assert_eq!(made_at(other), None, "{other}");
    }
    let too_long = format!("caldr-2026-11-28-0915Z-{}.age", "x".repeat(60));
    assert_eq!(made_at(&too_long), None);
}

#[test]
fn the_fifteenth_backup_deletes_the_oldest() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path().join("caldr"));
    for day in 0..15 {
        folder
            .write_backup(SEALED, "laptop", days_later(day))
            .unwrap();
    }
    let kept = folder.list().unwrap();
    assert_eq!(kept.len(), KEPT_BACKUPS);
    assert_eq!(kept[0].made_at, days_later(14));
    assert_eq!(kept[KEPT_BACKUPS - 1].made_at, days_later(1));
    assert_eq!(
        fs::read(dir.path().join("caldr").join(&kept[0].name)).unwrap(),
        SEALED
    );
}

#[test]
fn snapshots_rotate_at_three_apart_from_the_backups() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    folder.write_backup(SEALED, "laptop", morning()).unwrap();
    fs::write(dir.path().join("notes.txt"), "mine").unwrap();
    let steps = [
        Step::Import,
        Step::Pairing,
        Step::DeletingAType,
        Step::Import,
    ];
    for (day, step) in (1..).zip(steps) {
        folder
            .write_snapshot(SEALED, step, "laptop", days_later(day))
            .unwrap();
    }
    assert_eq!(
        names(&folder),
        [
            "caldr-before-import-2026-12-02-0915Z-laptop.age",
            "caldr-before-deleting-a-type-2026-12-01-0915Z-laptop.age",
            "caldr-before-pairing-2026-11-30-0915Z-laptop.age",
            "caldr-2026-11-28-0915Z-laptop.age",
        ]
    );
    assert!(dir.path().join("notes.txt").exists());
}

/// A file named as caldr names its backups, but not an age file, is no backup: never rotated.
#[test]
fn a_file_that_is_no_age_file_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    let impostor = dir.path().join("caldr-2026-11-20-0915Z-laptop.age");
    fs::write(&impostor, "my notes").unwrap();
    for day in 0..15 {
        folder
            .write_backup(SEALED, "laptop", days_later(day))
            .unwrap();
    }
    assert!(impostor.exists());
    assert_eq!(folder.list().unwrap().len(), KEPT_BACKUPS);
}

/// Two snapshots within a minute both stay, the second under a name of its own.
#[test]
fn a_second_file_in_the_same_minute_gets_a_name_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    let first = folder
        .write_snapshot(
            b"age-encryption.org/v1\none",
            Step::Import,
            "laptop",
            morning(),
        )
        .unwrap();
    let second = folder
        .write_snapshot(
            b"age-encryption.org/v1\ntwo",
            Step::Import,
            "laptop",
            morning(),
        )
        .unwrap();
    assert_ne!(first, second);
    assert!(second.ends_with("caldr-before-import-2026-11-28-0915Z-laptop-2.age"));
    assert_eq!(
        fs::read(dir.path().join(first)).unwrap(),
        b"age-encryption.org/v1\none"
    );
    assert_eq!(
        fs::read(dir.path().join(second)).unwrap(),
        b"age-encryption.org/v1\ntwo"
    );
    assert!(
        dir.path().read_dir().unwrap().count() == 2,
        "no partial file left"
    );
}

#[test]
fn a_backup_is_due_a_day_after_the_last() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path().join("not yet made"));
    assert!(folder.backup_due(morning()).unwrap());
    folder.write_backup(SEALED, "laptop", morning()).unwrap();
    // A snapshot is no backup.
    folder
        .write_snapshot(SEALED, Step::Import, "laptop", days_later(2))
        .unwrap();
    let almost = days_later(1)
        .checked_sub(SignedDuration::from_mins(1))
        .unwrap();
    assert!(!folder.backup_due(almost).unwrap());
    assert!(folder.backup_due(days_later(1)).unwrap());
}

/// Backups dated in the future, written while a clock was wrong, neither stop backups nor get the
/// new backup deleted in their place.
#[test]
fn backups_dated_in_the_future_do_not_stop_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    for day in 0..15 {
        folder
            .write_backup(SEALED, "laptop", days_later(365 + day))
            .unwrap();
    }
    assert!(folder.backup_due(morning()).unwrap());
    let written = folder.write_backup(SEALED, "laptop", morning()).unwrap();
    assert!(dir.path().join(written).exists());
    assert_eq!(folder.list().unwrap().len(), KEPT_BACKUPS);
    assert!(!folder.backup_due(morning()).unwrap());
    // A clock a minute fast is still a clock: that backup counts.
    let fast = morning().checked_add(SignedDuration::from_mins(1)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    folder.write_backup(SEALED, "laptop", fast).unwrap();
    assert!(!folder.backup_due(morning()).unwrap());
}

/// Backups dated past the clock go first in rotation: they never push out the backups made since.
#[test]
fn rotation_deletes_backups_dated_in_the_future_first() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    for day in 0..14 {
        folder
            .write_backup(SEALED, "laptop", days_later(365 + day))
            .unwrap();
    }
    for day in 0..14 {
        folder
            .write_backup(SEALED, "laptop", days_later(day))
            .unwrap();
    }
    let kept: Vec<Timestamp> = folder
        .list()
        .unwrap()
        .into_iter()
        .map(|file| file.made_at)
        .collect();
    let made_since: Vec<Timestamp> = (0..14).rev().map(days_later).collect();
    assert_eq!(kept, made_since);
}

/// A place that finds its files by ids of its own, as a phone's storage framework does by URIs.
#[derive(Default)]
struct Documents {
    /// Each file with its bytes.
    files: Mutex<Vec<(Entry, Vec<u8>)>>,
    writes: AtomicU64,
}

impl Place for Documents {
    fn entries(&self) -> io::Result<Vec<Entry>> {
        let files = self.files.lock().unwrap();
        Ok(files.iter().map(|(entry, _)| entry.clone()).collect())
    }

    fn read_start(&self, id: &str, len: usize) -> io::Result<Vec<u8>> {
        let files = self.files.lock().unwrap();
        let (_, bytes) = files
            .iter()
            .find(|(entry, _)| entry.id == id)
            .ok_or(io::ErrorKind::NotFound)?;
        Ok(bytes.iter().copied().take(len).collect())
    }

    fn write_whole(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let count = self.writes.fetch_add(1, Ordering::Relaxed);
        let entry = Entry {
            name: name.to_owned(),
            id: format!("document:{count}"),
            written: SystemTime::UNIX_EPOCH + Duration::from_secs(count),
        };
        self.files.lock().unwrap().push((entry, bytes.to_vec()));
        Ok(())
    }

    fn remove(&self, id: &str) -> io::Result<()> {
        let mut files = self.files.lock().unwrap();
        let before = files.len();
        files.retain(|(entry, _)| entry.id != id);
        if files.len() == before {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(())
    }

    fn shown(&self) -> String {
        "Documents/caldr".to_owned()
    }
}

/// A folder of another place counts, names and rotates its files as a directory does: by their
/// names, through the place's own ids.
#[test]
fn a_place_of_its_own_rotates_by_name() {
    let folder = Folder::at(Documents::default());
    for day in 0..15 {
        folder
            .write_backup(SEALED, "phone", days_later(day))
            .unwrap();
    }
    let second = folder
        .write_backup(SEALED, "phone", days_later(14))
        .unwrap();
    assert_eq!(second, "caldr-2026-12-12-0915Z-phone-2.age");
    let kept = folder.list().unwrap();
    assert_eq!(kept.len(), KEPT_BACKUPS);
    assert_eq!(kept[0].name, second, "the later written of a minute first");
    assert!(kept[0].id.starts_with("document:"));
    assert_eq!(kept[KEPT_BACKUPS - 1].made_at, days_later(2));
    assert_eq!(folder.shown(), "Documents/caldr");
}

/// A directory never puts a new file over one of the same name, and leaves no partial file.
#[test]
fn a_directory_never_writes_over_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let place = Directory(dir.path().to_path_buf());
    place.write_whole("caldr-x.age", SEALED).unwrap();
    let refused = place.write_whole("caldr-x.age", b"other").unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(dir.path().join("caldr-x.age")).unwrap(), SEALED);
    let mut left: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["caldr-x.age"]);
}
