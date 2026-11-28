//! Backups in the app. On the backup device the calendar names, caldr backs up when the last
//! backup is over a day old (checked as it opens, every hour while it runs, and on a phone as its
//! activity comes back to the foreground), and takes a snapshot right before each risky step
//! changes the calendar: importing, pairing, deleting a type. The work is `caldr-backup`'s; this
//! module says where and as whom.
//!
//! The folder is the one chosen in this device's own settings, else `Documents/caldr` on the
//! desktop (`Documents/caldr dev` for a debug build, which has a calendar of its own). A phone has no
//! folder until one is picked with the system's folder picker, so it makes no backups yet.

use std::path::PathBuf;
use std::time::Duration;

use caldr_backup::{Folder, Step};
use caldr_store::{Device, Store};
use caldr_sync::PublicKey;
use jiff::Timestamp;
use tauri::{AppHandle, Manager, RunEvent};

use crate::Shared;
use crate::settings::DeviceState;

pub(crate) mod commands;
pub(crate) mod restore;

/// How often a running caldr asks whether a backup is due: a check is a folder listing.
const CHECK_EVERY: Duration = Duration::from_hours(1);

/// Back in the foreground (a phone's caldr after a while away), a backup may have come due.
pub(crate) fn on_run_event(app: &AppHandle, event: &RunEvent) {
    if crate::back_in_foreground(event)
        && let Some(backups) = app.try_state::<Backups>()
    {
        backups.check();
    }
}

/// The default folder's name inside the desktop's documents folder.
#[cfg(desktop)]
const FOLDER: &str = if cfg!(debug_assertions) {
    "caldr dev"
} else {
    "caldr"
};

/// Where and as whom this device writes backups.
#[derive(Clone)]
pub(crate) struct Backups {
    shared: Shared,
    device: DeviceState,
    /// The folder when none was chosen: `Documents/caldr` on the desktop, none on a phone.
    default_folder: Option<PathBuf>,
}

impl Backups {
    pub(crate) fn new(app: &AppHandle, shared: Shared, device: DeviceState) -> Self {
        Self {
            shared,
            device,
            default_folder: default_folder(app),
        }
    }

    /// Checks now, then every [`CHECK_EVERY`] while caldr runs: a desktop in the tray may run for
    /// weeks without opening again.
    pub(crate) fn start(&self) {
        self.check();
        let backups = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(CHECK_EVERY).await;
                backups.check();
            }
        });
    }

    /// Backs up in the background when this device makes the backups and the last is over a day
    /// old. Also as the app comes back to the foreground.
    pub(crate) fn check(&self) {
        let backups = self.clone();
        tauri::async_runtime::spawn_blocking(move || backups.check_now());
    }

    /// [`Backups::check`] on this thread, for a command that answers the status after it: the
    /// first backup after a key or a device was chosen shows at once. Also notes in the calendar
    /// whether this device, being the backup device, has no folder, so the others can say so.
    pub(crate) fn check_now(&self) {
        self.note_folder();
        let Some(target) = self.target(&self.shared.lock()) else {
            return;
        };
        let store = self.shared.store();
        let now = Timestamp::now();
        if let Err(error) = caldr_backup::back_up_if_due(
            &store,
            &target.folder,
            &target.this_device,
            &target.agreed_key,
            &target.name,
            now,
        ) {
            eprintln!("caldr backup: {error}");
        }
    }

    /// Writes this device's id as the backup device without a folder when it is one, and clears
    /// its own id once it is not. Read under the lock first: only a change is written, and syncs.
    pub(crate) fn note_folder(&self) {
        let write = match self.folder_note() {
            Ok(write) => write,
            Err(error) => {
                eprintln!("caldr backup: couldn't read the backup folder note: {error:?}");
                return;
            }
        };
        let Some(note) = write else {
            return;
        };
        let written = self
            .shared
            .change(|store| Ok(store.set_backup_device_without_folder(&note)?));
        if let Err(error) = written {
            eprintln!("caldr backup: couldn't note the backup folder: {error:?}");
        }
    }

    /// After a paired device's changes: one may have made this device the backup device.
    pub(crate) fn note_folder_soon(&self) {
        let backups = self.clone();
        tauri::async_runtime::spawn_blocking(move || backups.note_folder());
    }

    /// What the calendar's note of a backup device without a folder should say now, when it
    /// should say something else: this device's id, or `""` to clear this device's own.
    fn folder_note(&self) -> Result<Option<String>, caldr_store::StoreError> {
        let store = self.shared.lock();
        let device = self.device.lock();
        let Some(keys) = device.keys() else {
            return Ok(None);
        };
        let this_device = PublicKey(keys.public).to_string();
        let is_backup_device = store.backup_device()?.as_deref() == Some(this_device.as_str());
        let lacks = is_backup_device && self.folder(&device).is_none();
        let is_noted =
            store.backup_device_without_folder()?.as_deref() == Some(this_device.as_str());
        Ok(if lacks && !is_noted {
            Some(this_device)
        } else if !lacks && is_noted {
            Some(String::new())
        } else {
            None
        })
    }

    /// Takes a snapshot before `step` when this device makes the backups: call it holding the
    /// store, right before the step changes it (it reads `device.json` meanwhile: the store's lock
    /// comes first). A snapshot that fails is logged, and the step goes on: it is undoable or adds
    /// without replacing.
    pub(crate) fn snapshot(&self, store: &mut Store, step: Step) {
        let Some(target) = self.target(store) else {
            return;
        };
        let now = Timestamp::now();
        if let Err(error) = caldr_backup::snapshot(
            store,
            &target.folder,
            step,
            &target.this_device,
            &target.agreed_key,
            &target.name,
            now,
        ) {
            eprintln!("caldr backup: couldn't take the snapshot before {step:?}: {error}");
        }
    }

    /// Where and as whom this device backs up, when it is the calendar's backup device, has a
    /// folder, a sync key (`device.json` readable) and a key it agreed to; `store` is held (its lock
    /// comes before the device's). The first key this device backs up to is agreed to without
    /// asking, and so is its being the backup device; a key changed since waits for the person
    /// (see `commands::use_new_backup_key`).
    fn target(&self, store: &Store) -> Option<Target> {
        let key = store.backup_key().ok()??;
        let backup_device = store.backup_device().ok()??;
        let mut device = self.device.lock();
        let this_device = PublicKey(device.keys()?.public).to_string();
        if backup_device != this_device {
            return None;
        }
        let folder = self.folder(&device)?;
        if device.backup_device_known().as_deref() != Some(this_device.as_str())
            && let Err(error) = device.set_backup_device_known(&this_device)
        {
            eprintln!("caldr backup: {error}");
        }
        // NOTE: a first key that can't be remembered is not used: the next check would take
        // whatever key the calendar holds then without asking.
        let agreed_key = if let Some(agreed) = device.backup_key_used() {
            agreed
        } else {
            if let Err(error) = device.set_backup_key_used(&key) {
                eprintln!("caldr backup: {error}");
                return None;
            }
            key
        };
        let name = device.name().unwrap_or_else(crate::sync::default_name);
        Some(Target {
            folder: Folder::new(folder),
            this_device,
            agreed_key,
            name,
        })
    }

    /// The folder this device writes backups to: the one chosen, else the platform's default.
    fn folder(&self, device: &Device) -> Option<PathBuf> {
        device
            .backup_folder()
            .or_else(|| self.default_folder.clone())
    }
}

/// Where and as whom this device backs up.
struct Target {
    folder: Folder,
    /// Its sync public key in hex, as the calendar names the backup device.
    this_device: String,
    /// The backup key's public half it agreed to.
    agreed_key: String,
    /// Its name, for the files'.
    name: String,
}

/// `Documents/caldr`, in the folder the desktop names for documents (`~/Documents` when it names
/// none).
#[cfg(desktop)]
fn default_folder(app: &AppHandle) -> Option<PathBuf> {
    let path = app.path();
    let documents = path
        .document_dir()
        .or_else(|_| path.home_dir().map(|home| home.join("Documents")))
        .ok()?;
    Some(documents.join(FOLDER))
}

/// A phone's folder is picked with the system's folder picker; until then there is none.
#[cfg(mobile)]
fn default_folder(_: &AppHandle) -> Option<PathBuf> {
    None
}
