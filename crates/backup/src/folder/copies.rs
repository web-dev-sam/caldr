//! Copies of the backups on devices that are not the backup device: the backup device offers its
//! newest backups, a device keeping copies writes the ones it lacks into its own folder, where they
//! rotate with the rest. A copy device has no private key and never opens them.
//!
//! What arrives was sent by another device, whose key may have been stolen: a copy is kept only
//! under a name caldr gives a backup (snapshots are not copied), when it starts as an age file and
//! is no larger than a backup can be, and never over a file the folder has.

use std::sync::PoisonError;

use jiff::Timestamp;

use super::{AGE_HEADER, CLOCK_SLACK, Folder, KEPT_BACKUPS, Kind, WRITING, made_at};
use crate::{BackupError, MAX_BACKUP_SIZE};

/// Why a copy was not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CopyRefusal {
    #[error("not a name caldr gives a backup")]
    Name,
    #[error("not an age file")]
    NotAgeFile,
    #[error("larger than a backup can be")]
    TooLarge,
    #[error("the folder has a file by that name")]
    Taken,
    #[error("older than every backup kept, with the folder full")]
    Older,
}

impl Folder {
    /// The backups in the folder (copies among them) by name, newest first: what a device keeping
    /// copies holds.
    pub fn backup_names(&self) -> Result<Vec<String>, BackupError> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|file| file.kind == Kind::Backup)
            .map(|file| file.name)
            .collect())
    }

    /// The backups a device keeping copies may have: the newest [`KEPT_BACKUPS`], oldest first, so
    /// written in that order its own rotation ends on the newest.
    pub fn offered(&self) -> Result<Vec<String>, BackupError> {
        let mut names = self.backup_names()?;
        names.truncate(KEPT_BACKUPS);
        names.reverse();
        Ok(names)
    }

    /// The bytes of the backup `name`, to send as a copy.
    pub fn read_backup(&self, name: &str) -> Result<Vec<u8>, BackupError> {
        let file = self
            .list()?
            .into_iter()
            .find(|file| file.kind == Kind::Backup && file.name == name)
            .ok_or_else(|| BackupError::ReadBackup {
                file: format!("{}/{name}", self.shown()),
                source: std::io::ErrorKind::NotFound.into(),
            })?;
        let most = usize::try_from(MAX_BACKUP_SIZE).unwrap_or(usize::MAX);
        let bytes = self
            .place
            .read_start(&file.id, most.saturating_add(1))
            .map_err(|source| BackupError::ReadBackup {
                file: format!("{}/{name}", self.shown()),
                source,
            })?;
        if bytes.len() > most {
            return Err(BackupError::NotABackup);
        }
        Ok(bytes)
    }

    /// Keeps `sealed`, a copy of the backup device's backup `name`, written whole, then rotates the
    /// backups to [`KEPT_BACKUPS`] as at `now`. Refused ([`BackupError::RefusedCopy`]) unless the
    /// name is one caldr gives a backup, the bytes start as an age file and are no larger than
    /// [`MAX_BACKUP_SIZE`], the folder has no file by that name, and it is not older than every
    /// backup kept while the folder is full, as it would be deleted at once.
    pub fn keep_copy(&self, name: &str, sealed: &[u8], now: Timestamp) -> Result<(), BackupError> {
        let refused = |why| Err(BackupError::RefusedCopy(why));
        let Some((Kind::Backup, made)) = made_at(name) else {
            return refused(CopyRefusal::Name);
        };
        if u64::try_from(sealed.len()).map_or(true, |len| len > MAX_BACKUP_SIZE) {
            return refused(CopyRefusal::TooLarge);
        }
        if !sealed.starts_with(AGE_HEADER) {
            return refused(CopyRefusal::NotAgeFile);
        }
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        // Ignoring case: a case-insensitive file system would put the copy over that file, and the
        // storage framework would keep it as "… (1).age", which rotation never counts.
        let lower = name.to_lowercase();
        if self
            .names()?
            .iter()
            .any(|taken| taken.to_lowercase() == lower)
        {
            return refused(CopyRefusal::Taken);
        }
        let trusted = now.checked_add(CLOCK_SLACK).unwrap_or(now);
        let kept: Vec<Timestamp> = self
            .list()?
            .into_iter()
            .filter(|file| file.kind == Kind::Backup && file.made_at <= trusted)
            .map(|file| file.made_at)
            .collect();
        if kept
            .get(KEPT_BACKUPS - 1)
            .is_some_and(|oldest_kept| made < *oldest_kept)
        {
            return refused(CopyRefusal::Older);
        }
        self.write_rotating(name, now, sealed, KEPT_BACKUPS, |kind| kind == Kind::Backup)
    }
}

#[cfg(test)]
mod tests;
