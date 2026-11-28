//! Copies of the backups through sync: on the backup device, its backups to send; on a device that
//! keeps copies (its own choice, in `device.json`), the copies it holds and keeps, in its backup
//! folder. Sync carries them and checks who sends what (`caldr_sync::Copies`); the folder checks
//! each file (`caldr_backup::Folder::keep_copy`).

use caldr_backup::{Folder, MAX_BACKUP_SIZE};
use caldr_sync::Copies;
use jiff::Timestamp;

use super::{Backups, FolderChoice};

impl Backups {
    /// This device's backup folder, when it can be reached.
    fn reached(&self) -> Result<Folder, String> {
        match self.chosen_folder() {
            FolderChoice::Reached(folder) => Ok(folder),
            FolderChoice::None => Err("no backup folder is chosen".to_owned()),
            FolderChoice::Gone => Err("the backup folder can no longer be reached".to_owned()),
            FolderChoice::Unknown => {
                Err("the system did not answer about the backup folder".to_owned())
            }
        }
    }

    /// Tells sync the backups changed: each session says what this device holds, and the backup
    /// device sends what is missing.
    pub(crate) fn copies_changed(&self) {
        if let Some(engine) = self.shared.sync.get() {
            engine.copies_changed();
        }
    }

    /// Tells sync when the calendar names another backup device than before: the device that
    /// was it starts saying what it holds, the new one sends what is missing. Read under the
    /// store's lock, which is let go before sync is told.
    pub(crate) fn follow_backup_device(&self) {
        let chosen = match self.shared.lock().backup_device() {
            Ok(chosen) => chosen,
            Err(error) => {
                eprintln!("caldr backup: couldn't read the backup device: {error}");
                return;
            }
        };
        let changed = {
            let mut known = super::lock(&self.backup_device);
            let changed = *known != chosen;
            *known = chosen;
            changed
        };
        if changed {
            self.copies_changed();
        }
    }
}

impl Copies for Backups {
    fn keeping(&self) -> bool {
        self.device.lock().keeps_copies()
    }

    fn held(&self) -> Result<Vec<String>, String> {
        self.reached()?
            .backup_names()
            .map_err(|error| error.to_string())
    }

    fn offered(&self) -> Result<Vec<String>, String> {
        self.reached()?.offered().map_err(|error| error.to_string())
    }

    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        self.reached()?
            .read_backup(name)
            .map_err(|error| error.to_string())
    }

    fn max_size(&self) -> usize {
        usize::try_from(MAX_BACKUP_SIZE).unwrap_or(usize::MAX)
    }

    fn keep(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.reached()?
            .keep_copy(name, bytes, Timestamp::now())
            .map_err(|error| error.to_string())
    }
}
