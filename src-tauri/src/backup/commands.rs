//! The backups page's commands for the backup key, the backup device and the folder; restoring is
//! in `restore`.
//!
//! The words of a new key cross to the page once and are kept nowhere.

use std::io::Write as _;

use caldr_backup::{BackupError, Folder, Kind, NewKey};
use caldr_store::Device;
use caldr_sync::PublicKey;
use jiff::Timestamp;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_fs::{FsExt, OpenOptions};

use super::{Backups, FolderChoice};
use crate::commands::on_worker;
use crate::error::{AppError, BackupFailure};

/// The key file "Save as file" suggests.
const KEY_FILE: &str = "caldr backup key.txt";

/// What the backups page shows.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupStatus {
    key: KeyState,
    /// The backup key's public half, for "I saved it" to name the key it was shown.
    public_key: Option<String>,
    /// The device the calendar names to make the backups; `null` before the first key.
    backup_device: Option<BackupDevice>,
    /// The devices that can be chosen: this one first, then the paired ones.
    devices: Vec<BackupDevice>,
    /// Something changed on another device that this one, the backup device, waits on.
    notice: Option<BackupNotice>,
    /// The folder this device writes backups to.
    folder: BackupFolder,
    /// When this device last made a backup, when it is the backup device.
    last_backup: Option<Timestamp>,
    /// This device keeps copies of the backup device's backups, in its folder.
    keeps_copies: bool,
    /// When the newest backup this device holds a copy of was made, when it keeps copies and is
    /// not the backup device.
    last_copy: Option<Timestamp>,
}

/// This device's backup folder, as the page shows it.
#[derive(Debug, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum BackupFolder {
    /// None chosen yet (a phone): no backups until one is.
    None,
    /// The backups go to `name`: a path, or the folder as the phone shows it (`Documents/caldr`).
    Chosen { name: String },
    /// The folder this phone chose can no longer be reached (its permission was taken back, or
    /// it was deleted): no backups until it is chosen again.
    Gone,
}

/// The backup key, as the reminder needs it.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum KeyState {
    /// No key made yet: no backups.
    None,
    /// Made, and nobody said they saved it.
    NotSaved,
    Saved,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupDevice {
    /// Its sync public key in hex: what `set_backup_device` takes.
    id: String,
    /// None for the backup device when it is no longer paired with this one: its name is unknown.
    name: Option<String>,
    this_device: bool,
    /// False for a device that has no folder to write to (a phone, so far): none are made.
    can_back_up: bool,
}

/// What the backup device waits on the person for.
#[derive(Debug, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum BackupNotice {
    /// The calendar's key is not the one this device backs up to: it stops until the person uses
    /// the new key (`use_new_backup_key`) or makes another.
    KeyChanged,
    /// This device made the backups, and another device chose `device` instead.
    DeviceChanged { device: BackupDevice },
}

/// A new key's private half, shown once: `words` in order, `file_text` for "Save as file", and the
/// public half it pairs with, for "I saved it".
#[derive(Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NewBackupKey {
    words: Vec<String>,
    file_text: String,
    public_key: String,
    status: BackupStatus,
}

impl From<BackupError> for AppError {
    fn from(error: BackupError) -> Self {
        let error = match error {
            BackupError::Store(error) => return Self::from(*error),
            error => error,
        };
        let failed = |message: String| {
            eprintln!("caldr backup: {error}");
            BackupFailure::Failed { message }
        };
        let reason = match &error {
            BackupError::WrongKey => BackupFailure::WrongKey,
            BackupError::NotABackup => BackupFailure::NotABackup,
            BackupError::Damaged => BackupFailure::Damaged,
            BackupError::WordCount { found } => BackupFailure::WordCount {
                expected: u32::try_from(caldr_backup::WORDS).unwrap_or(u32::MAX),
                found: u32::try_from(*found).unwrap_or(u32::MAX),
            },
            BackupError::UnknownWord { position } => BackupFailure::UnknownWord {
                position: u32::try_from(*position).unwrap_or(u32::MAX),
            },
            BackupError::WrongWords => BackupFailure::WrongWords,
            BackupError::DamagedKey => BackupFailure::DamagedKey,
            BackupError::BadPublicKey => BackupFailure::BadPublicKey,
            BackupError::NotEmpty => BackupFailure::NotEmpty,
            BackupError::Paired => BackupFailure::Paired,
            BackupError::Random => failed("Couldn't make a backup key".to_owned()),
            BackupError::Encrypt => failed("Couldn't lock the backup".to_owned()),
            // The system's own words ("os error 13") go to the log; the person gets the place.
            BackupError::ReadFolder { folder, .. } => {
                failed(format!("Couldn't read the backup folder {folder}"))
            }
            BackupError::Write { file, .. } => failed(format!("Couldn't write the backup {file}")),
            BackupError::ReadBackup { file, .. } => {
                failed(format!("Couldn't read the backup {file}"))
            }
            BackupError::RefusedCopy(_) => failed("Refused a copy of a backup".to_owned()),
            BackupError::Rotate { file, .. } => {
                failed(format!("Couldn't remove the old backup {file}"))
            }
            BackupError::Store(_) => unreachable!("answered above"),
        };
        Self::Backup { reason }
    }
}

impl Backups {
    /// This device's id: its sync public key in hex; refused while `device.json` is unreadable.
    pub(super) fn this_device(device: &Device) -> Result<String, AppError> {
        device
            .keys()
            .map(|keys| PublicKey(keys.public).to_string())
            .ok_or(AppError::Backup {
                reason: BackupFailure::NoDeviceKey,
            })
    }

    /// The backups as the page shows them. Asks after the folder first, then reads the store, then
    /// the device (in that order), then lists the folder holding neither.
    fn status(&self) -> Result<BackupStatus, AppError> {
        let folder = self.chosen_folder();
        let (key, saved, chosen, without_folder) = {
            let store = self.shared.lock();
            (
                store.backup_key()?,
                store.backup_key_saved()?,
                store.backup_device()?,
                store.backup_device_without_folder()?,
            )
        };
        let reached = match &folder {
            FolderChoice::Reached(folder) => Some(folder),
            FolderChoice::None | FolderChoice::Gone | FolderChoice::Unknown => None,
        };
        let device = self.device.lock();
        let keeps_copies = device.keeps_copies();
        let this_device = device.keys().map(|keys| PublicKey(keys.public).to_string());
        let can_back_up = |id: &str, is_this: bool| {
            if is_this {
                reached.is_some()
            } else {
                without_folder.as_deref() != Some(id)
            }
        };
        let mut devices = Vec::new();
        if let Some(id) = &this_device {
            devices.push(BackupDevice {
                id: id.clone(),
                name: Some(device.name().unwrap_or_else(crate::sync::default_name)),
                this_device: true,
                can_back_up: can_back_up(id, true),
            });
        }
        devices.extend(device.paired_devices().into_iter().map(|paired| {
            let key = PublicKey(paired.key);
            let id = key.to_string();
            BackupDevice {
                name: Some(crate::sync::shown_name(&paired.name, key)),
                can_back_up: can_back_up(&id, false),
                id,
                this_device: false,
            }
        }));
        let backup_device = chosen.as_ref().map(|id| {
            devices
                .iter()
                .find(|device| &device.id == id)
                .cloned()
                .unwrap_or_else(|| BackupDevice {
                    id: id.clone(),
                    name: None,
                    this_device: false,
                    can_back_up: can_back_up(id, false),
                })
        });
        let is_backup_device = this_device.is_some() && chosen == this_device;
        // A device that can't make backups has nothing to wait on.
        let notice = if is_backup_device && reached.is_some() {
            match (device.backup_key_used(), &key) {
                (Some(agreed), Some(key)) if &agreed != key => Some(BackupNotice::KeyChanged),
                _ => None,
            }
        } else if !is_backup_device
            && reached.is_some()
            && this_device.is_some()
            && device.backup_device_known() == this_device
        {
            backup_device
                .clone()
                .map(|device| BackupNotice::DeviceChanged { device })
        } else {
            None
        };
        drop(device);
        let (last_backup, last_copy) = match reached {
            Some(folder) if is_backup_device => (last_backup(folder), None),
            Some(folder) if keeps_copies => (None, last_backup(folder)),
            _ => (None, None),
        };
        Ok(BackupStatus {
            key: match (&key, saved) {
                (None, _) => KeyState::None,
                (Some(_), false) => KeyState::NotSaved,
                (Some(_), true) => KeyState::Saved,
            },
            public_key: key,
            backup_device,
            devices,
            notice,
            folder: match folder {
                FolderChoice::None => BackupFolder::None,
                // NOTE: unreachable for now either way: choosing it again is the way out.
                FolderChoice::Gone | FolderChoice::Unknown => BackupFolder::Gone,
                FolderChoice::Reached(folder) => BackupFolder::Chosen {
                    name: folder.shown(),
                },
            },
            last_backup,
            keeps_copies,
            last_copy,
        })
    }
}

/// When the newest backup in `folder` was made; none when it holds none or does not read.
fn last_backup(folder: &Folder) -> Option<Timestamp> {
    match folder.list() {
        Ok(files) => files
            .into_iter()
            .find(|file| file.kind == Kind::Backup)
            .map(|file| file.made_at),
        Err(error) => {
            eprintln!("caldr backup: {error}");
            None
        }
    }
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn backup_status(backups: State<'_, Backups>) -> Result<BackupStatus, AppError> {
    let backups = backups.inner().clone();
    on_worker(move || backups.status()).await
}

/// Makes a new backup key, which replaces the calendar's on every device and is unsaved until
/// `confirm_backup_key_saved`; this device backs up to it without asking. The key is made and
/// agreed to on this device before the calendar gets it, so a failed write leaves no key in the
/// calendar whose words nobody saw. Answers its private half, to be shown once.
#[tauri::command]
#[specta::specta]
pub(crate) async fn make_backup_key(backups: State<'_, Backups>) -> Result<NewBackupKey, AppError> {
    let backups = backups.inner().clone();
    on_worker(move || {
        let key = NewKey::generate()?;
        let public_key = key.public.to_string();
        backups.shared.change(|store| {
            let mut device = backups.device.lock();
            let this_device = Backups::this_device(&device)?;
            let agreed_before = device.backup_key_used();
            device.set_backup_key_used(&public_key)?;
            if let Err(error) = caldr_backup::put_key(store, &key.public, &this_device) {
                // The key never reached the calendar: this device agrees to the one before.
                if let Err(undo) = device.restore_backup_key_used(agreed_before) {
                    eprintln!("caldr backup: couldn't put back the key agreed to: {undo}");
                }
                return Err(error.into());
            }
            if store.backup_device()?.as_deref() == Some(this_device.as_str()) {
                device.set_backup_device_known(&this_device)?;
            }
            Ok(())
        })?;
        backups.check_now();
        Ok(NewBackupKey {
            words: key.words.to_vec(),
            file_text: key.file_text.to_string(),
            public_key,
            status: backups.status()?,
        })
    })
    .await
}

/// The person saved the backup key `key` (its public half, as the page showed it): the reminder
/// stops on every device. A key replaced meanwhile is not marked.
#[tauri::command]
#[specta::specta]
pub(crate) async fn confirm_backup_key_saved(
    backups: State<'_, Backups>,
    key: String,
) -> Result<BackupStatus, AppError> {
    let backups = backups.inner().clone();
    on_worker(move || {
        backups
            .shared
            .change(|store| Ok(store.mark_backup_key_saved(&key)?))?;
        backups.status()
    })
    .await
}

/// This device backs up to the key the calendar holds now, made on another device.
#[tauri::command]
#[specta::specta]
pub(crate) async fn use_new_backup_key(
    backups: State<'_, Backups>,
) -> Result<BackupStatus, AppError> {
    let backups = backups.inner().clone();
    on_worker(move || {
        {
            let store = backups.shared.lock();
            if let Some(key) = store.backup_key()? {
                backups.device.lock().set_backup_key_used(&key)?;
            }
        }
        backups.check_now();
        backups.status()
    })
    .await
}

/// The person takes note that another device makes the backups now.
#[tauri::command]
#[specta::specta]
pub(crate) async fn keep_backup_device(
    backups: State<'_, Backups>,
) -> Result<BackupStatus, AppError> {
    let backups = backups.inner().clone();
    on_worker(move || {
        {
            let store = backups.shared.lock();
            if let Some(chosen) = store.backup_device()? {
                backups.device.lock().set_backup_device_known(&chosen)?;
            }
        }
        backups.status()
    })
    .await
}

/// Makes the device `id` (this one or a paired one, as the status lists them) the one that makes
/// the backups, on every device.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_backup_device(
    backups: State<'_, Backups>,
    id: String,
) -> Result<BackupStatus, AppError> {
    let backups = backups.inner().clone();
    on_worker(move || {
        backups.shared.change(|store| {
            let mut device = backups.device.lock();
            let known = Backups::this_device(&device).ok().as_ref() == Some(&id)
                || device
                    .paired_devices()
                    .iter()
                    .any(|paired| PublicKey(paired.key).to_string() == id);
            if !known {
                return Err(AppError::Backup {
                    reason: BackupFailure::NoSuchDevice,
                });
            }
            store.set_backup_device(&id)?;
            device.set_backup_device_known(&id)?;
            Ok(())
        })?;
        backups.check_now();
        backups.status()
    })
    .await
}

/// The system's folder picker, then the backups go to the folder picked: on a phone the folder
/// granted, which stays granted across restarts. Cancelled, nothing changes.
#[tauri::command]
#[specta::specta]
pub(crate) async fn choose_backup_folder(
    app: AppHandle,
    backups: State<'_, Backups>,
) -> Result<BackupStatus, AppError> {
    let backups = backups.inner().clone();
    on_worker(move || {
        #[cfg(desktop)]
        if let Some(picked) = app
            .dialog()
            .file()
            .set_title("Backup folder")
            .blocking_pick_folder()
        {
            let folder = picked.into_path().map_err(|error| {
                eprintln!("caldr backup: the picked folder has no path: {error}");
                AppError::CouldNotReadFile
            })?;
            backups.device.lock().set_backup_folder(Some(folder))?;
            backups.check_now();
            backups.copies_changed();
        }
        // The URI the folder picker granted, kept as the folder in this device's settings.
        #[cfg(target_os = "android")]
        {
            let previous = backups
                .device
                .lock()
                .backup_folder()
                .map(|tree| tree.to_string_lossy().into_owned());
            if let Some(tree) = super::android::choose(&app, previous.as_deref())? {
                backups
                    .device
                    .lock()
                    .set_backup_folder(Some(std::path::PathBuf::from(&tree)))?;
                // Given back only once the new folder is kept.
                if let Some(previous) = previous.filter(|previous| *previous != tree) {
                    super::android::release(&app, &previous);
                }
                backups.check_now();
                backups.copies_changed();
            }
        }
        #[cfg(not(any(desktop, target_os = "android")))]
        let _ = app;
        backups.status()
    })
    .await
}

/// This device keeps copies of the backup device's backups in its backup folder from now on, or
/// stops: each device decides for itself. A phone keeps them once it has a folder.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_keep_copies(
    backups: State<'_, Backups>,
    on: bool,
) -> Result<BackupStatus, AppError> {
    let backups = backups.inner().clone();
    on_worker(move || {
        backups.device.lock().set_keeps_copies(on)?;
        backups.copies_changed();
        backups.status()
    })
    .await
}

/// Writes a new key's file text where the system's save dialog says, readable by its owner alone
/// on the desktop. Answers the file's name, or `None` when the dialog was cancelled.
#[tauri::command]
#[specta::specta]
pub(crate) async fn save_backup_key(
    app: AppHandle,
    text: String,
) -> Result<Option<String>, AppError> {
    on_worker(move || {
        let Some(path) = app
            .dialog()
            .file()
            .set_title("Save the backup key")
            .set_file_name(KEY_FILE)
            .add_filter("Text file", &["txt"])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        app.fs()
            .open(path.clone(), options)
            .and_then(|mut file| {
                #[cfg(all(desktop, unix))]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
                }
                file.write_all(text.as_bytes())
            })
            .map_err(|error| {
                eprintln!("caldr backup: cannot write the key file: {error}");
                AppError::CouldNotWriteFile
            })?;
        Ok(Some(
            app.path()
                .file_name(&path.to_string())
                .unwrap_or_else(|| KEY_FILE.to_owned()),
        ))
    })
    .await
}
