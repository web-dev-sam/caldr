use super::*;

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
        .map(|file| file.path.file_name().unwrap().to_str().unwrap().to_owned())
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
    assert_eq!(fs::read(&kept[0].path).unwrap(), SEALED);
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
    assert_eq!(fs::read(first).unwrap(), b"age-encryption.org/v1\none");
    assert_eq!(fs::read(second).unwrap(), b"age-encryption.org/v1\ntwo");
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
    assert!(written.exists());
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
