//! Encrypted backups of the calendar, so it survives losing a device or uninstalling caldr.
//!
//! A backup is the whole document (`caldr.automerge`, never `device.json`) locked with `age` to the
//! backup key's public half, which the document itself holds ([`key`]). One device, the backup
//! device the document names, makes them: as caldr opens when the last is over a day old, and a
//! snapshot before each risky step ([`folder`]). Devices that keep copies of them write those the
//! backup device sends into their own folder ([`Folder::keep_copy`]). Restoring needs the private
//! half the person kept: [`OpenedBackup::bring_back`] for everyday mistakes,
//! [`OpenedBackup::start_from`] after losing everything.
//!
//! Error messages are plain sentences a person can be shown.
#![forbid(unsafe_code)]

mod folder;
mod key;
mod place;

use std::io;
use std::sync::{Mutex, MutexGuard, PoisonError};

use caldr_store::{
    BackupSummary, BroughtBack, Device, MAX_INFLATED, Store, StoreError, summarize_backup,
};
use jiff::Timestamp;

pub use folder::{
    BACKUP_EVERY, BackupFile, CopyRefusal, Folder, KEPT_BACKUPS, KEPT_SNAPSHOTS, Kind, Step,
    made_at,
};
pub use key::{NewKey, PublicKey, SecretKey, WORDS};
pub use place::{Entry, Place};

#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    #[error("That's not the key for this backup")]
    WrongKey,
    #[error("That file is not a caldr backup")]
    NotABackup,
    #[error("The backup file is damaged")]
    Damaged,
    #[error("The key is {WORDS} words; that was {found}")]
    WordCount { found: usize },
    /// Names the word's place, never the word: the words are the key.
    #[error("Word {position} isn't one of the key's words")]
    UnknownWord { position: usize },
    /// Every word is one of the list, but they are not a key: one is wrong or two are swapped.
    #[error("One of the words is wrong or out of place")]
    WrongWords,
    #[error("The key in that file is damaged")]
    DamagedKey,
    #[error("The calendar's backup key is damaged: make a new one")]
    BadPublicKey,
    #[error("Couldn't make a backup key")]
    Random,
    #[error("Couldn't lock the backup")]
    Encrypt,
    #[error("Only an empty calendar can start from a backup")]
    NotEmpty,
    #[error("Unpair this device before starting from a backup")]
    Paired,
    #[error("Couldn't read the backup folder {folder}: {source}")]
    ReadFolder { folder: String, source: io::Error },
    #[error("Couldn't write the backup {file}: {source}")]
    Write { file: String, source: io::Error },
    #[error("Couldn't remove the old backup {file}: {source}")]
    Rotate { file: String, source: io::Error },
    #[error("Couldn't read the backup {file}: {source}")]
    ReadBackup { file: String, source: io::Error },
    /// A copy the backup device sent, not kept.
    #[error("Refused a copy of a backup: {0}")]
    RefusedCopy(CopyRefusal),
    /// Boxed: a store error is large.
    #[error(transparent)]
    Store(Box<StoreError>),
}

impl From<StoreError> for BackupError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::UnreadableBackup { .. } => Self::NotABackup,
            StoreError::NotEmpty => Self::NotEmpty,
            error => Self::Store(Box::new(error)),
        }
    }
}

/// Locks `plaintext` to `key`.
pub fn encrypt(plaintext: &[u8], key: &PublicKey) -> Result<Vec<u8>, BackupError> {
    age::encrypt(key.recipient(), plaintext).map_err(|_| BackupError::Encrypt)
}

/// Opens `sealed`, a backup file's bytes, with `key`.
pub fn decrypt(sealed: &[u8], key: &SecretKey) -> Result<Vec<u8>, BackupError> {
    age::decrypt(key.identity(), sealed).map_err(|error| match error {
        age::DecryptError::NoMatchingKeys => BackupError::WrongKey,
        // A payload cut short or changed: a half-downloaded copy, a flipped bit.
        age::DecryptError::DecryptionFailed
        | age::DecryptError::InvalidMac
        | age::DecryptError::Io(_) => BackupError::Damaged,
        _ => BackupError::NotABackup,
    })
}

/// Stores the public half of a backup key just made ([`NewKey::generate`]) in the calendar, where
/// it replaces one made before: backups from now on are locked to it, those before still need the
/// old key. When no device makes backups yet, `this_device` (its sync public key in hex) becomes
/// the one. Make the key first and agree to it on the device before: a failure here then leaves
/// no key in the calendar whose words nobody saw.
pub fn put_key(store: &mut Store, key: &PublicKey, this_device: &str) -> Result<(), BackupError> {
    store.set_backup_key(&key.to_string())?;
    if store.backup_device()?.is_none() {
        store.set_backup_device(this_device)?;
    }
    Ok(())
}

/// The document and the calendar's backup key, when `this_device` (its sync public key in hex) is
/// the backup device and the calendar's key is `agreed_key`, the one this device agreed to: a key
/// changed elsewhere (a paired device can write any) waits for the person to agree.
fn to_seal(
    store: &mut Store,
    this_device: &str,
    agreed_key: &str,
) -> Result<Option<(Vec<u8>, String)>, BackupError> {
    let Some(key) = store.backup_key()? else {
        return Ok(None);
    };
    if key != agreed_key || store.backup_device()?.as_deref() != Some(this_device) {
        return Ok(None);
    }
    Ok(Some((store.document_bytes(), key)))
}

/// The document locked to the calendar's backup key, when `this_device` (its sync public key in
/// hex) is the backup device and the key is `agreed_key`; `None` otherwise.
pub fn seal(
    store: &mut Store,
    this_device: &str,
    agreed_key: &str,
) -> Result<Option<Vec<u8>>, BackupError> {
    let Some((plaintext, key)) = to_seal(store, this_device, agreed_key)? else {
        return Ok(None);
    };
    encrypt(&plaintext, &PublicKey::parse(&key)?).map(Some)
}

/// One backup check at a time in this process, from asking whether one is due to writing it: two
/// overlapping checks (the hourly one, the app coming back) would both find it due and both write.
static CHECKING: Mutex<()> = Mutex::new(());

/// Makes a backup in `folder` when one is due at `now` (see [`Folder::backup_due`]) and this device
/// makes them (see [`seal`]); `device` is its name, for the file's. The store is locked only to
/// take the document, not while it is encrypted. Answers the name of the file written.
pub fn back_up_if_due(
    store: &Mutex<Store>,
    folder: &Folder,
    this_device: &str,
    agreed_key: &str,
    device: &str,
    now: Timestamp,
) -> Result<Option<String>, BackupError> {
    let _checking = CHECKING.lock().unwrap_or_else(PoisonError::into_inner);
    if !folder.backup_due(now)? {
        return Ok(None);
    }
    let taken = to_seal(&mut lock(store), this_device, agreed_key)?;
    let Some((plaintext, key)) = taken else {
        return Ok(None);
    };
    let sealed = encrypt(&plaintext, &PublicKey::parse(&key)?)?;
    folder.write_backup(&sealed, device, now).map(Some)
}

/// Takes a snapshot in `folder` before `step` when this device makes backups (see [`seal`]); call
/// it holding the store, right before the step changes it, once the step is sure to go ahead.
/// Answers the name of the file written.
pub fn snapshot(
    store: &mut Store,
    folder: &Folder,
    step: Step,
    this_device: &str,
    agreed_key: &str,
    device: &str,
    now: Timestamp,
) -> Result<Option<String>, BackupError> {
    let Some(sealed) = seal(store, this_device, agreed_key)? else {
        return Ok(None);
    };
    folder.write_snapshot(&sealed, step, device, now).map(Some)
}

/// The largest backup file opened: a calendar's [`MAX_INFLATED`], with room for age's header and
/// its 16 bytes per 64 KiB.
pub const MAX_BACKUP_SIZE: u64 = MAX_INFLATED + (1 << 20);

/// A backup opened with its key, to show what it holds before restoring it.
pub struct OpenedBackup {
    plaintext: Vec<u8>,
    pub summary: BackupSummary,
}

impl OpenedBackup {
    /// Opens `sealed`, a backup file's bytes, with `key`; refused when it is not a caldr backup
    /// (larger than [`MAX_BACKUP_SIZE`], or not a calendar Automerge can safely load), is damaged,
    /// or the key is not its key. Anyone holding the calendar's public key can make a backup file.
    pub fn open(sealed: &[u8], key: &SecretKey) -> Result<Self, BackupError> {
        if u64::try_from(sealed.len()).map_or(true, |len| len > MAX_BACKUP_SIZE) {
            return Err(BackupError::NotABackup);
        }
        let plaintext = decrypt(sealed, key)?;
        let summary = summarize_backup(&plaintext)?;
        Ok(Self { plaintext, summary })
    }

    /// "Bring back what's missing": see [`Store::bring_back`].
    pub fn bring_back(&self, store: &mut Store) -> Result<BroughtBack, BackupError> {
        Ok(store.bring_back(&self.plaintext)?)
    }

    /// "Start from this backup" (see [`Store::start_from`]), on an empty calendar of a device that
    /// is paired with none: a paired device would hold a calendar its paired devices refuse to sync
    /// with. Refused too while `device.json` is unreadable, as whether it is paired is not known.
    /// `this_device` (its sync public key in hex) then makes the backups: the device that made
    /// them is gone.
    pub fn start_from(
        &self,
        store: &mut Store,
        device: &Device,
        this_device: &str,
    ) -> Result<(), BackupError> {
        if device.refusal().is_some() || !device.paired_devices().is_empty() {
            return Err(BackupError::Paired);
        }
        store.start_from(&self.plaintext)?;
        store.set_backup_device(this_device)?;
        Ok(())
    }
}

fn lock(store: &Mutex<Store>) -> MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(PoisonError::into_inner)
}
