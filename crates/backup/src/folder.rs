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

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

use crate::BackupError;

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
    pub path: PathBuf,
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

/// Whether the file at `path` starts as every age file does: one caldr wrote, not merely named.
fn is_age_file(path: &Path) -> bool {
    let mut start = [0; AGE_HEADER.len()];
    File::open(path)
        .and_then(|mut file| file.read_exact(&mut start))
        .is_ok_and(|()| start == *AGE_HEADER)
}

/// The folder backups are written to.
#[derive(Debug, Clone)]
pub struct Folder {
    path: PathBuf,
}

impl Folder {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Every backup and snapshot in the folder, newest first; none when there is no folder yet.
    pub fn list(&self) -> Result<Vec<BackupFile>, BackupError> {
        let unreadable = |source| BackupError::ReadFolder {
            path: self.path.clone(),
            source,
        };
        let entries = match fs::read_dir(&self.path) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(unreadable(error)),
        };
        let mut found = Vec::new();
        for entry in entries {
            let entry = entry.map_err(unreadable)?;
            let Some((kind, at)) = entry.file_name().to_str().and_then(made_at) else {
                continue;
            };
            if !is_age_file(&entry.path()) {
                continue;
            }
            // Two made within a minute: the later written is the newer.
            let written = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            found.push((
                BackupFile {
                    path: entry.path(),
                    kind,
                    made_at: at,
                },
                written,
            ));
        }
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
    /// beyond [`KEPT_BACKUPS`]; answers the file written.
    pub fn write_backup(
        &self,
        sealed: &[u8],
        device: &str,
        at: Timestamp,
    ) -> Result<PathBuf, BackupError> {
        self.write(
            &file_name("", device, at),
            at,
            sealed,
            KEPT_BACKUPS,
            |kind| kind == Kind::Backup,
        )
    }

    /// Writes the snapshot `sealed`, taken at `at` before `step` by the device named `device`, then
    /// deletes the oldest beyond [`KEPT_SNAPSHOTS`]; answers the file written.
    pub fn write_snapshot(
        &self,
        sealed: &[u8],
        step: Step,
        device: &str,
        at: Timestamp,
    ) -> Result<PathBuf, BackupError> {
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
    ) -> Result<PathBuf, BackupError> {
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let target = self.unused(name);
        let failed = |source| BackupError::Write {
            path: target.clone(),
            source,
        };
        fs::create_dir_all(&self.path).map_err(failed)?;
        let partial = target.with_extension("age.partial");
        if let Err(error) =
            write_synced(&partial, sealed).and_then(|()| fs::rename(&partial, &target))
        {
            let _ = fs::remove_file(&partial);
            return Err(failed(error));
        }
        // The file just written is never deleted, and files dated past the clock (made while a
        // clock was wrong) count as the oldest: they go first, never the backups made since.
        let trusted = at.checked_add(CLOCK_SLACK).unwrap_or(at);
        let (mut newest_first, ahead): (Vec<BackupFile>, Vec<BackupFile>) = self
            .list()?
            .into_iter()
            .filter(|file| rotated(file.kind) && file.path != target)
            .partition(|file| file.made_at <= trusted);
        newest_first.extend(ahead);
        for old in newest_first.into_iter().skip(keep.saturating_sub(1)) {
            match fs::remove_file(&old.path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(BackupError::Rotate {
                        path: old.path,
                        source: error,
                    });
                }
                _ => {}
            }
        }
        Ok(target)
    }

    /// `name` in the folder, or with `-2`, `-3`… before its extension when a file has it already.
    fn unused(&self, name: &str) -> PathBuf {
        let path = self.path.join(name);
        if !path.exists() {
            return path;
        }
        let stem = name.strip_suffix(EXTENSION).unwrap_or(name);
        (2..u32::MAX)
            .map(|n| self.path.join(format!("{stem}-{n}{EXTENSION}")))
            .find(|path| !path.exists())
            .unwrap_or(path)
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

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests;
