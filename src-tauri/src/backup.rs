//! Backups in the app. On the backup device the calendar names, caldr backs up when the last
//! backup is over a day old (checked as it opens, every hour while it runs, and on a phone as its
//! activity comes back to the foreground), and takes a snapshot right before each risky step
//! changes the calendar: importing, pairing, deleting a type. The work is `caldr-backup`'s; this
//! module says where and as whom.
//!
//! The folder is the one chosen in this device's own settings, else `Documents/caldr` on the
//! desktop (`Documents/caldr dev` for a debug build, which has a calendar of its own). A phone has no
//! folder until one is picked with the system's folder picker (see `android`), and makes no backups
//! until then, nor once that folder can no longer be reached. A device that is not the backup
//! device may keep copies of the backups there, which sync brings (see `copies`).

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use caldr_backup::{Folder, Step};
use caldr_store::Store;
use caldr_sync::PublicKey;
use jiff::Timestamp;
use tauri::{AppHandle, Manager, RunEvent};

use crate::Shared;
use crate::settings::DeviceState;

#[cfg(target_os = "android")]
mod android;
pub(crate) mod commands;
mod copies;
pub(crate) mod restore;

#[cfg(target_os = "android")]
pub(crate) use android::plugin;

/// How often a running caldr asks whether a backup is due: a check is a folder listing.
const CHECK_EVERY: Duration = Duration::from_hours(1);

/// [`CHECK_EVERY`]; a debug build takes `CALDR_DEV_BACKUP_CHECK_SECS` instead, so a check after a
/// test removed the last backup comes within seconds (`just copies-check`).
fn check_every() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(secs) = std::env::var("CALDR_DEV_BACKUP_CHECK_SECS")
        .ok()
        .and_then(|secs| secs.parse::<u64>().ok())
    {
        // At least a second: zero would spin the check loop.
        return Duration::from_secs(secs.max(1));
    }
    CHECK_EVERY
}

/// Back in the foreground (a phone's caldr after a while away), a backup may have come due.
pub(crate) fn on_run_event(app: &AppHandle, event: &RunEvent) {
    if crate::back_in_foreground(event)
        && let Some(backups) = app.try_state::<Backups>()
    {
        backups.check();
    }
}

/// The default folder's name inside the documents folder: the desktop's, and the one a phone's
/// folder picker suggests.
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
    /// The backup device the calendar named when last looked at (see `copies`).
    backup_device: Arc<Mutex<Option<String>>>,
    /// The folder picker's and the granted folder's plugin.
    #[cfg(target_os = "android")]
    app: AppHandle,
}

/// This device's backup folder.
pub(crate) enum FolderChoice {
    /// None chosen: a phone before its folder picker, a desktop naming no documents folder.
    None,
    /// The folder chosen on this phone can no longer be reached: its grant was taken back or the
    /// folder deleted. Nothing is backed up until it is chosen again.
    #[cfg_attr(
        not(target_os = "android"),
        expect(dead_code, reason = "only a phone's folder is reached through a grant")
    )]
    Gone,
    /// Whether a phone's folder can be reached is not known: the system did not answer. Nothing
    /// is backed up, and the calendar's note is left as it is.
    #[cfg_attr(
        not(target_os = "android"),
        expect(dead_code, reason = "only a phone asks the system after its folder")
    )]
    Unknown,
    Reached(Folder),
}

impl Backups {
    pub(crate) fn new(app: &AppHandle, shared: Shared, device: DeviceState) -> Self {
        Self {
            shared,
            device,
            default_folder: default_folder(app),
            backup_device: Arc::new(Mutex::new(None)),
            #[cfg(target_os = "android")]
            app: app.clone(),
        }
    }

    /// Checks now, then every [`CHECK_EVERY`] while caldr runs: a desktop in the tray may run for
    /// weeks without opening again.
    pub(crate) fn start(&self) {
        self.check();
        let backups = self.clone();
        let every = check_every();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(every).await;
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
        self.follow_backup_device();
        // Asked once, holding no lock, for both the note and the backup.
        let folder = self.chosen_folder();
        self.note_folder(&folder);
        let Some(target) = self.target(&self.shared.lock(), folder) else {
            return;
        };
        let store = self.shared.store();
        let now = Timestamp::now();
        match caldr_backup::back_up_if_due(
            &store,
            &target.folder,
            &target.this_device,
            &target.agreed_key,
            &target.name,
            now,
        ) {
            // Each device keeping copies gets it.
            Ok(Some(_)) => self.copies_changed(),
            Ok(None) => {}
            Err(error) => eprintln!("caldr backup: {error}"),
        }
    }

    /// Writes this device's id as the backup device without a folder when it is one, and clears
    /// its own id once it is not; `folder` is this device's, asked just before. Read under the lock
    /// first: only a change is written, and syncs.
    pub(crate) fn note_folder(&self, folder: &FolderChoice) {
        let write = match self.folder_note(folder) {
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
        tauri::async_runtime::spawn_blocking(move || {
            backups.follow_backup_device();
            backups.note_folder(&backups.chosen_folder());
        });
    }

    /// What the calendar's note of a backup device without a folder should say now, when it
    /// should say something else: this device's id, or `""` to clear this device's own.
    fn folder_note(
        &self,
        folder: &FolderChoice,
    ) -> Result<Option<String>, caldr_store::StoreError> {
        let lacks_folder = match folder {
            FolderChoice::Reached(_) => false,
            FolderChoice::None | FolderChoice::Gone => true,
            FolderChoice::Unknown => return Ok(None),
        };
        let Some(this_device) = self.device.lock().keys().map(|keys| PublicKey(keys.public)) else {
            return Ok(None);
        };
        let this_device = this_device.to_string();
        let (is_backup_device, is_noted) = {
            let store = self.shared.lock();
            (
                store.backup_device()?.as_deref() == Some(this_device.as_str()),
                store.backup_device_without_folder()?.as_deref() == Some(this_device.as_str()),
            )
        };
        let lacks = is_backup_device && lacks_folder;
        Ok(if lacks && !is_noted {
            Some(this_device)
        } else if !lacks && is_noted {
            Some(String::new())
        } else {
            None
        })
    }

    /// Takes a snapshot before `step` when this device makes the backups: call it holding the
    /// store, right before the step changes it (it reads `device.json` and asks after a phone's
    /// folder meanwhile: the store's lock comes first). A snapshot that fails is logged, and the
    /// step goes on: it is undoable or adds without replacing.
    pub(crate) fn snapshot(&self, store: &mut Store, step: Step) {
        let Some(target) = self.target(store, self.chosen_folder()) else {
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

    /// Where and as whom this device backs up, when it is the calendar's backup device, has
    /// reached `folder`, a sync key (`device.json` readable) and a key it agreed to; `store` is held
    /// (its lock comes before the device's). The first key this device backs up to is agreed to
    /// without asking, and so is its being the backup device; a key changed since waits for the
    /// person (see `commands::use_new_backup_key`).
    fn target(&self, store: &Store, folder: FolderChoice) -> Option<Target> {
        let FolderChoice::Reached(folder) = folder else {
            return None;
        };
        let key = store.backup_key().ok()??;
        let backup_device = store.backup_device().ok()??;
        let mut device = self.device.lock();
        let this_device = PublicKey(device.keys()?.public).to_string();
        if backup_device != this_device {
            return None;
        }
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
            folder,
            this_device,
            agreed_key,
            name,
        })
    }

    /// This device's backup folder: the one chosen in its settings (on a phone the URI its folder
    /// picker granted), else the platform's default. A phone's folder is asked after, so call it
    /// holding no lock but the store's.
    pub(crate) fn chosen_folder(&self) -> FolderChoice {
        let chosen = self.device.lock().backup_folder();
        let Some(chosen) = chosen.or_else(|| self.default_folder.clone()) else {
            return FolderChoice::None;
        };
        #[cfg(target_os = "android")]
        return match android::reach(&self.app, &chosen.to_string_lossy()) {
            Ok(Some(folder)) => FolderChoice::Reached(folder),
            Ok(None) => FolderChoice::Gone,
            Err(error) => {
                eprintln!("caldr backup: couldn't ask after the backup folder: {error}");
                FolderChoice::Unknown
            }
        };
        #[cfg(not(target_os = "android"))]
        FolderChoice::Reached(Folder::new(chosen))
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

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
