use std::fs;

use jiff::SignedDuration;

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

/// The backup the device `desk` made `days` after the first morning.
fn backup_name(days: i64) -> String {
    super::super::file_name("", "desk", days_later(days))
}

fn refusal(result: Result<(), BackupError>) -> CopyRefusal {
    match result {
        Err(BackupError::RefusedCopy(why)) => why,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn a_copy_is_written_whole_under_its_name_and_offered_back() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    let name = backup_name(0);
    folder.keep_copy(&name, SEALED, morning()).unwrap();
    assert_eq!(fs::read(dir.path().join(&name)).unwrap(), SEALED);
    assert_eq!(folder.backup_names().unwrap(), vec![name.clone()]);
    assert_eq!(folder.read_backup(&name).unwrap(), SEALED);
    let leftovers: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name.to_string_lossy().ends_with(".partial"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

/// Snapshots, a name a person or a sync tool gave, or a path: none is a backup's name.
#[test]
fn a_copy_under_a_name_caldr_does_not_give_a_backup_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    for name in [
        "caldr-before-import-2026-11-28-0915Z-desk.age",
        "caldr-2026-11-28-0915Z-desk (copy).age",
        "../caldr-2026-11-28-0915Z-desk.age",
        "caldr-2026-11-28-0915Z-desk/../x.age",
        "notes.txt",
        "",
    ] {
        assert_eq!(
            refusal(folder.keep_copy(name, SEALED, morning())),
            CopyRefusal::Name,
            "{name}"
        );
    }
    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        0,
        "nothing was written"
    );
}

#[test]
fn a_copy_that_is_not_an_age_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    assert_eq!(
        refusal(folder.keep_copy(&backup_name(0), b"PK\x03\x04 a zip", morning())),
        CopyRefusal::NotAgeFile
    );
}

#[test]
fn a_copy_larger_than_a_backup_can_be_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    let mut huge = SEALED.to_vec();
    huge.resize(usize::try_from(MAX_BACKUP_SIZE).unwrap() + 1, 0);
    assert_eq!(
        refusal(folder.keep_copy(&backup_name(0), &huge, morning())),
        CopyRefusal::TooLarge
    );
}

/// A copy never replaces a file, caldr's or the person's: the same name sent again is refused, and
/// the file there keeps its bytes.
#[test]
fn a_copy_never_writes_over_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    let name = backup_name(0);
    folder.keep_copy(&name, SEALED, morning()).unwrap();
    let other = b"age-encryption.org/v1\n-> X25519 other\n";
    assert_eq!(
        refusal(folder.keep_copy(&name, other, morning())),
        CopyRefusal::Taken
    );
    assert_eq!(fs::read(dir.path().join(&name)).unwrap(), SEALED);
}

/// A name that differs only in case is the same file on a case-insensitive file system, and a
/// "… (1).age" rotation never counts on Android: refused like the same name.
#[test]
fn a_copy_named_like_a_file_but_for_case_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    let desk = super::super::file_name("", "Desk", morning());
    folder.keep_copy(&desk, SEALED, morning()).unwrap();
    let lower = super::super::file_name("", "desk", morning());
    assert_eq!(
        refusal(folder.keep_copy(&lower, SEALED, morning())),
        CopyRefusal::Taken
    );
    assert_eq!(folder.backup_names().unwrap(), vec![desk]);
}

/// Copies rotate with the backups at 14; one older than all 14 kept would go at once, so it is not
/// written at all.
#[test]
fn copies_rotate_at_fourteen_and_an_older_one_is_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    for day in 1..=15 {
        folder
            .keep_copy(&backup_name(day), SEALED, days_later(day))
            .unwrap();
    }
    let names = folder.backup_names().unwrap();
    assert_eq!(names.len(), KEPT_BACKUPS);
    assert_eq!(names.last(), Some(&backup_name(2)), "the oldest went");
    assert_eq!(
        refusal(folder.keep_copy(&backup_name(0), SEALED, days_later(15))),
        CopyRefusal::Older
    );
    assert_eq!(folder.backup_names().unwrap(), names);
}

/// The backup device offers its newest 14, oldest first, never a snapshot.
#[test]
fn the_newest_fourteen_backups_are_offered_oldest_first() {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::new(dir.path());
    for day in 0..14 {
        let name = backup_name(day);
        fs::create_dir_all(dir.path()).unwrap();
        fs::write(dir.path().join(name), SEALED).unwrap();
    }
    folder.write_backup(SEALED, "desk", days_later(14)).unwrap();
    folder
        .write_snapshot(SEALED, crate::Step::Import, "desk", days_later(14))
        .unwrap();
    let offered = folder.offered().unwrap();
    let expected: Vec<String> = (1..=14).map(backup_name).collect();
    assert_eq!(offered, expected);
}
