//! Restoring a backup: the file and key pickers, what a backup holds, and the two ways back.
//!
//! The key (the words or a key file's text) comes from the person each time the file is opened;
//! nothing here keeps it.

use std::io::Read as _;

use caldr_backup::{MAX_BACKUP_SIZE, OpenedBackup, SecretKey, made_at};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

use super::Backups;
use crate::commands::on_worker;
use crate::error::{AppError, BackupFailure};

/// A key file is a few lines; anything larger is not one.
const MAX_KEY_FILE: u64 = 64 * 1024;

/// What a backup file holds, before restoring it.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupPreview {
    /// When it was made, as its file name says; `null` for a name caldr did not give.
    made_at: Option<Timestamp>,
    types: u32,
    events: u32,
    /// Whether the calendar here is empty, so it can start from the backup.
    calendar_empty: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum RestoreMode {
    BringBack,
    StartFrom,
}

/// What restoring did: the types and events brought back, or those the calendar now holds.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Restored {
    types: u32,
    events: u32,
}

/// The system's file picker for a backup file; answers its path (on Android a `content://` URI),
/// or `None` when nothing was picked.
#[tauri::command]
#[specta::specta]
pub(crate) async fn choose_backup_file(app: AppHandle) -> Result<Option<String>, AppError> {
    on_worker(move || {
        let dialog = app.dialog().file().set_title("Restore a backup");
        // Android filters by media type, and nothing types an `.age` file.
        #[cfg(desktop)]
        let dialog = dialog.add_filter("caldr backups", &["age"]);
        Ok(dialog.blocking_pick_file().map(|path| path.to_string()))
    })
    .await
}

/// The system's file picker for a key file; answers its text, for the key field, or `None` when
/// nothing was picked.
#[tauri::command]
#[specta::specta]
pub(crate) async fn read_key_file(app: AppHandle) -> Result<Option<String>, AppError> {
    on_worker(move || {
        let Some(path) = app
            .dialog()
            .file()
            .set_title("Load the backup key")
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let not_a_key = || AppError::Backup {
            reason: BackupFailure::NotAKeyFile,
        };
        let bytes = read_at_most(&app, &path.to_string(), MAX_KEY_FILE)?.ok_or_else(not_a_key)?;
        String::from_utf8(bytes).map(Some).map_err(|_| not_a_key())
    })
    .await
}

/// Opens the backup at `path` with `key` (the words or a key file's text) and says what it holds.
#[tauri::command]
#[specta::specta]
pub(crate) async fn open_backup(
    app: AppHandle,
    backups: State<'_, Backups>,
    path: String,
    key: String,
) -> Result<BackupPreview, AppError> {
    let backups = backups.inner().clone();
    on_worker(move || {
        let opened = open(&app, &path, &key)?;
        let made_at = app
            .path()
            .file_name(&path)
            .and_then(|name| made_at(&name))
            .map(|(_, at)| at);
        Ok(BackupPreview {
            made_at,
            types: opened.summary.types,
            events: opened.summary.events,
            calendar_empty: backups.shared.lock().is_empty()?,
        })
    })
    .await
}

/// Restores the backup at `path`, opened with `key`: brings back what the calendar lacks, or, on an
/// empty calendar of a device paired with none, starts from it (this device then makes the
/// backups, to the backup's key).
#[tauri::command]
#[specta::specta]
pub(crate) async fn restore_backup(
    app: AppHandle,
    backups: State<'_, Backups>,
    path: String,
    key: String,
    mode: RestoreMode,
) -> Result<Restored, AppError> {
    let backups = backups.inner().clone();
    on_worker(move || {
        let opened = open(&app, &path, &key)?;
        backups.shared.change(|store| match mode {
            RestoreMode::BringBack => {
                let brought = opened.bring_back(store)?;
                Ok(Restored {
                    types: brought.types,
                    events: brought.events,
                })
            }
            RestoreMode::StartFrom => {
                // The store's lock comes before the device's.
                let mut device = backups.device.lock();
                let this_device = Backups::this_device(&device)?;
                opened.start_from(store, &device, &this_device)?;
                device.set_backup_device_known(&this_device)?;
                if let Some(key) = store.backup_key()? {
                    device.set_backup_key_used(&key)?;
                }
                Ok(Restored {
                    types: opened.summary.types,
                    events: opened.summary.events,
                })
            }
        })
    })
    .await
}

/// The backup at `path`, opened with `key`.
fn open(app: &AppHandle, path: &str, key: &str) -> Result<OpenedBackup, AppError> {
    let key = SecretKey::parse(key)?;
    let sealed = read_at_most(app, path, MAX_BACKUP_SIZE)?.ok_or(AppError::Backup {
        reason: BackupFailure::TooLarge,
    })?;
    Ok(OpenedBackup::open(&sealed, &key)?)
}

/// The file at `path` (a path, or a URI the picker answered), or `None` when it is larger than
/// `max` bytes: its size is asked first, and no more than `max` bytes are read either way.
fn read_at_most(app: &AppHandle, path: &str, max: u64) -> Result<Option<Vec<u8>>, AppError> {
    let failed = |error: std::io::Error| {
        eprintln!("caldr backup: cannot read {path}: {error}");
        AppError::CouldNotReadFile
    };
    let Ok(file) = path.parse::<FilePath>();
    let mut options = OpenOptions::new();
    options.read(true);
    let file = app.fs().open(file, options).map_err(failed)?;
    let len = file.metadata().map_err(failed)?.len();
    if len > max {
        return Ok(None);
    }
    let mut bytes = Vec::with_capacity(usize::try_from(len).unwrap_or(0));
    file.take(max + 1).read_to_end(&mut bytes).map_err(failed)?;
    if u64::try_from(bytes.len()).map_or(true, |read| read > max) {
        return Ok(None);
    }
    Ok(Some(bytes))
}
