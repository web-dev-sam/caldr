//! The backup folder: backups and snapshots side by side, told apart by their names, each written
//! whole (a temporary file, then renamed) and rotated on its own.
//!
//! - A backup: `caldr-2026-11-28-0915Z-laptop.age`, at most [`KEPT_BACKUPS`].
//! - A snapshot before a risky step: `caldr-before-import-2026-11-28-0915Z-laptop.age`, at most
//!   [`KEPT_SNAPSHOTS`].
//!
//! The time is UTC, to the minute, and the name is the backup device's; when a backup was made is
//! read from the name, never from the file's times, which a copy changes. Files caldr did not name
//! exactly so, or that do not start as age files do, are left alone.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::{fmt, io};

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

use crate::BackupError;
use crate::place::{Directory, Place};

/// Backups kept; the next one deletes the oldest.
pub const KEPT_BACKUPS: usize = 14;
/// Snapshots before risky steps kept, apart from the backups.
pub const KEPT_SNAPSHOTS: usize = 3;
/// How old the last backup must be for caldr to make the next as it opens.
pub const BACKUP_EVERY: SignedDuration = SignedDuration::from_hours(24);

const PREFIX: &str = "caldr-";
const BEFORE: &str = "before-";
const EXTENSION: &str = ".age";
/// `2026-11-28-0915Z`.
const STAMP_LEN: usize = 16;
const STAMP_FORMAT: &str = "%Y-%m-%d-%H%M";
/// The most of the device's name a file name carries.
const MAX_NAME: usize = 40;
/// Room for the `-<n>` of a second file in a minute.
const SUFFIX_ROOM: usize = 11;
/// How far ahead of the clock a backup may be dated and still count as made: clocks drift.
const CLOCK_SLACK: SignedDuration = SignedDuration::from_mins(5);
/// What every age file starts with.
const AGE_HEADER: &[u8; 22] = b"age-encryption.org/v1\n";

/// One writer at a time in this process: two rotating at once could delete one file too many.
static WRITING: Mutex<()> = Mutex::new(());

/// The risky steps a snapshot is taken before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Import,
    Pairing,
    DeletingAType,
}

impl Step {
    const ALL: [Self; 3] = [Self::Import, Self::Pairing, Self::DeletingAType];

    /// The step as its snapshot's name says it.
    fn word(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Pairing => "pairing",
            Self::DeletingAType => "deleting-a-type",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Backup,
    /// `before` is `None` for a step this build does not know.
    Snapshot {
        before: Option<Step>,
    },
}

/// A backup or snapshot in the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupFile {
    pub name: String,
    /// What the folder's place finds it by: see [`Entry::id`](crate::Entry).
    pub id: String,
    pub kind: Kind,
    pub made_at: Timestamp,
}

/// What a backup's file name says: its kind and when it was made; `None` for any name but one
/// caldr gives, so a copy the person made (`… (copy).age`, `… - Copy.age`, a sync tool's conflict
/// copy) is never counted or rotated. For a file the system's picker hands over by name too.
#[must_use]
pub fn made_at(file_name: &str) -> Option<(Kind, Timestamp)> {
    let rest = file_name.strip_prefix(PREFIX)?.strip_suffix(EXTENSION)?;
    let (kind, rest) = match rest.strip_prefix(BEFORE) {
        Some(snapshot) => {
            let digit = snapshot.find(|c: char| c.is_ascii_digit())?;
            let word = snapshot[..digit].strip_suffix('-')?;
            if !is_step_word(word) {
                return None;
            }
            let before = Step::ALL.into_iter().find(|step| step.word() == word);
            (Kind::Snapshot { before }, &snapshot[digit..])
        }
        None => (Kind::Backup, rest),
    };
    let stamp = rest.get(..STAMP_LEN)?;
    let after = &rest[STAMP_LEN..];
    if !after.is_empty() && !after.strip_prefix('-').is_some_and(is_name_part) {
        return None;
    }
    let civil = DateTime::strptime(STAMP_FORMAT, stamp.strip_suffix('Z')?).ok()?;
    let at = civil.to_zoned(TimeZone::UTC).ok()?.timestamp();
    Some((kind, at))
}

/// A step as a snapshot's name says it: lowercase ASCII words joined by single `-`.
fn is_step_word(word: &str) -> bool {
    word.split('-')
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_lowercase()))
}

/// What [`file_name`] writes after the time: the device's name (runs of letters and digits joined
/// by single `-`, at most [`MAX_NAME`] characters), the `-<n>` of a second file in a minute, or
/// both.
fn is_name_part(text: &str) -> bool {
    text.chars().count() <= MAX_NAME + SUFFIX_ROOM
        && text
            .split('-')
            .all(|run| !run.is_empty() && run.chars().all(char::is_alphanumeric))
}

/// Whether the file `id` starts as every age file does: one caldr wrote, not merely named.
fn is_age_file(place: &dyn Place, id: &str) -> bool {
    place
        .read_start(id, AGE_HEADER.len())
        .is_ok_and(|start| start == AGE_HEADER)
}

/// The folder backups are written to.
#[derive(Clone)]
pub struct Folder {
    place: Arc<dyn Place>,
}

impl fmt::Debug for Folder {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Folder({})", self.place.shown())
    }
}

impl Folder {
    /// The directory at `path`, made when the first backup is written.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self::at(Directory(path.into()))
    }

    /// A folder some other place keeps: on a phone, one the system's storage framework reaches.
    pub fn at(place: impl Place + 'static) -> Self {
        Self {
            place: Arc::new(place),
        }
    }

    /// The folder as a person knows it.
    #[must_use]
    pub fn shown(&self) -> String {
        self.place.shown()
    }

    /// Every backup and snapshot in the folder, newest first; none when there is no folder yet.
    pub fn list(&self) -> Result<Vec<BackupFile>, BackupError> {
        let entries = self
            .place
            .entries()
            .map_err(|source| BackupError::ReadFolder {
                folder: self.shown(),
                source,
            })?;
        let mut found: Vec<(BackupFile, _)> = entries
            .into_iter()
            .filter_map(|entry| {
                let (kind, made_at) = made_at(&entry.name)?;
                is_age_file(self.place.as_ref(), &entry.id).then(|| {
                    let written = entry.written;
                    let file = BackupFile {
                        name: entry.name,
                        id: entry.id,
                        kind,
                        made_at,
                    };
                    (file, written)
                })
            })
            .collect();
        found.sort_by(|(one, one_written), (other, other_written)| {
            (other.made_at, other_written).cmp(&(one.made_at, one_written))
        });
        Ok(found.into_iter().map(|(file, _)| file).collect())
    }
    /// Whether a backup is due at `now`: none was made in the last [`BACKUP_EVERY`]. A backup dated
    /// after `now` (beyond [`CLOCK_SLACK`]), made while a clock was wrong, does not count: it
    /// would stop backups until that date.
    pub fn backup_due(&self, now: Timestamp) -> Result<bool, BackupError> {
        let trusted = now.checked_add(CLOCK_SLACK).unwrap_or(now);
        let last = self
            .list()?
            .into_iter()
            .find(|file| file.kind == Kind::Backup && file.made_at <= trusted);
        Ok(last.is_none_or(|last| {
            last.made_at
                .checked_add(BACKUP_EVERY)
                .is_ok_and(|due| now >= due)
        }))
    }

    /// Writes the backup `sealed` made at `at` by the device named `device`, then deletes the oldest
    /// beyond [`KEPT_BACKUPS`]; answers the name of the file written.
    pub fn write_backup(
        &self,
        sealed: &[u8],
        device: &str,
        at: Timestamp,
    ) -> Result<String, BackupError> {
        self.write(
            &file_name("", device, at),
            at,
            sealed,
            KEPT_BACKUPS,
            |kind| kind == Kind::Backup,
        )
    }

    /// Writes the snapshot `sealed`, taken at `at` before `step` by the device named `device`, then
    /// deletes the oldest beyond [`KEPT_SNAPSHOTS`]; answers the name of the file written.
    pub fn write_snapshot(
        &self,
        sealed: &[u8],
        step: Step,
        device: &str,
        at: Timestamp,
    ) -> Result<String, BackupError> {
        let before = format!("{BEFORE}{}-", step.word());
        self.write(
            &file_name(&before, device, at),
            at,
            sealed,
            KEPT_SNAPSHOTS,
            |kind| matches!(kind, Kind::Snapshot { .. }),
        )
    }

    fn write(
        &self,
        name: &str,
        at: Timestamp,
        sealed: &[u8],
        keep: usize,
        rotated: impl Fn(Kind) -> bool,
    ) -> Result<String, BackupError> {
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let target = self.unused(name)?;
        self.write_rotating(&target, at, sealed, keep, rotated)?;
        Ok(target)
    }

    /// Writes `sealed` as `target`, then deletes the oldest of the files `rotated` counts beyond
    /// `keep`; call it holding [`WRITING`].
    fn write_rotating(
        &self,
        target: &str,
        at: Timestamp,
        sealed: &[u8],
        keep: usize,
        rotated: impl Fn(Kind) -> bool,
    ) -> Result<(), BackupError> {
        let shown_file = |name: &str| format!("{}/{name}", self.shown());
        self.place
            .write_whole(target, sealed)
            .map_err(|source| BackupError::Write {
                file: shown_file(target),
                source,
            })?;
        // The file just written is never deleted, and files dated past the clock (made while a
        // clock was wrong) count as the oldest: they go first, never the backups made since.
        let trusted = at.checked_add(CLOCK_SLACK).unwrap_or(at);
        let (mut newest_first, ahead): (Vec<BackupFile>, Vec<BackupFile>) = self
            .list()?
            .into_iter()
            .filter(|file| rotated(file.kind) && file.name != target)
            .partition(|file| file.made_at <= trusted);
        newest_first.extend(ahead);
        for old in newest_first.into_iter().skip(keep.saturating_sub(1)) {
            match self.place.remove(&old.id) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(BackupError::Rotate {
                        file: shown_file(&old.name),
                        source: error,
                    });
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The names of every file in the folder, caldr's or not.
    fn names(&self) -> Result<HashSet<String>, BackupError> {
        Ok(self
            .place
            .entries()
            .map_err(|source| BackupError::ReadFolder {
                folder: self.shown(),
                source,
            })?
            .into_iter()
            .map(|entry| entry.name)
            .collect())
    }

    /// `name`, or with `-2`, `-3`… before its extension when the folder has a file by that name.
    fn unused(&self, name: &str) -> Result<String, BackupError> {
        let taken = self.names()?;
        if !taken.contains(name) {
            return Ok(name.to_owned());
        }
        let stem = name.strip_suffix(EXTENSION).unwrap_or(name);
        Ok((2..u32::MAX)
            .map(|n| format!("{stem}-{n}{EXTENSION}"))
            .find(|name| !taken.contains(name))
            .unwrap_or_else(|| name.to_owned()))
    }
}

/// `caldr-<before><stamp>-<device>.age`; the device's name only as far as file systems take it.
fn file_name(before: &str, device: &str, at: Timestamp) -> String {
    let stamp = at.to_zoned(TimeZone::UTC).strftime(STAMP_FORMAT);
    let mut name = String::new();
    for c in device.chars() {
        if name.chars().count() >= MAX_NAME {
            break;
        }
        if c.is_alphanumeric() {
            name.push(c);
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }
    let name = name.trim_end_matches('-');
    if name.is_empty() {
        format!("{PREFIX}{before}{stamp}Z{EXTENSION}")
    } else {
        format!("{PREFIX}{before}{stamp}Z-{name}{EXTENSION}")
    }
}

mod copies;

pub use copies::CopyRefusal;

#[cfg(test)]
mod tests;
