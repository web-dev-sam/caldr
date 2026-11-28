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
use caldr_store::Store;
use caldr_sync::PublicKey;
use jiff::Timestamp;
use tauri::{AppHandle, Manager, RunEvent};

use crate::Shared;
use crate::settings::DeviceState;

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
        tauri::async_runtime::spawn_blocking(move || {
            let Some((folder, this_device, name)) = backups.target() else {
                return;
            };
            let store = backups.shared.store();
            let now = Timestamp::now();
            if let Err(error) =
                caldr_backup::back_up_if_due(&store, &folder, &this_device, &name, now)
            {
                eprintln!("caldr backup: {error}");
            }
        });
    }

    /// Takes a snapshot before `step` when this device makes the backups: call it holding the
    /// store, right before the step changes it (it reads `device.json` meanwhile: the store's lock
    /// comes first). A snapshot that fails is logged, and the step goes on: it is undoable or adds
    /// without replacing.
    pub(crate) fn snapshot(&self, store: &mut Store, step: Step) {
        let Some((folder, this_device, name)) = self.target() else {
            return;
        };
        let now = Timestamp::now();
        if let Err(error) = caldr_backup::snapshot(store, &folder, step, &this_device, &name, now) {
            eprintln!("caldr backup: couldn't take the snapshot before {step:?}: {error}");
        }
    }

    /// The folder, this device's id (its sync key, as the calendar names the backup device) and its
    /// name; `None` without a folder, or without a sync key (`device.json` unreadable).
    fn target(&self) -> Option<(Folder, String, String)> {
        let device = self.device.lock();
        let folder = device
            .backup_folder()
            .or_else(|| self.default_folder.clone())?;
        let this_device = PublicKey(device.keys()?.public).to_string();
        let name = device.name().unwrap_or_else(crate::sync::default_name);
        Some((Folder::new(folder), this_device, name))
    }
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
