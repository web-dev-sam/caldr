//! This device's own state, never synced: `device.json` beside the document. It holds settings that
//! only make sense on one device (the tray, starting at login, the maps it opens places in, the
//! folder it writes backups to, the calendars it hides), when reminders were shown up to, and its
//! sync keys and paired devices (see [`pairing`]).
//!
//! Fields this build does not know are kept when it rewrites the file, so a newer build's state
//! survives an older one. A file that does not read whole is refused and left as it is: caldr then runs
//! on the defaults and refuses to change a setting rather than overwrite it.

mod pairing;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use caldr_core::{MapsChoice, Place, PrecipitationShown, TypeId};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use pairing::{DeviceKeys, KEY_LEN, PairedDevice};
use pairing::{StoredKeys, StoredPeer};

/// The file's layout version; a later build bumps it when a field changes meaning.
const VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum DeviceError {
    #[error("cannot read {}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("{} is not readable device state, so caldr leaves it as it is: {source}", path.display())]
    Unreadable {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("cannot write {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error(
        "{} was written by a newer caldr (layout {version}), so this one leaves it as it is",
        path.display()
    )]
    Newer { path: PathBuf, version: u32 },
}

/// The settings a device keeps for itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSettings {
    /// Closing the window hides caldr to the tray instead of quitting (desktop).
    pub close_to_tray: bool,
    /// caldr starts, in the tray, when the person logs in (desktop).
    pub start_at_login: bool,
    /// Where "Open in maps" shows a place.
    pub maps: MapsChoice,
    /// Where the weather is forecast for an event whose own place has no coordinates; always one
    /// with coordinates.
    pub weather_place: Option<Place>,
    /// How the event panel shows precipitation.
    pub precipitation: PrecipitationShown,
}

impl Default for DeviceSettings {
    fn default() -> Self {
        DeviceFile::default().settings()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DeviceFile {
    version: u32,
    #[serde(default = "yes")]
    close_to_tray: bool,
    #[serde(default)]
    start_at_login: bool,
    /// A [`MapsChoice`] as written; a value this build does not know reads as the default and stays in
    /// the file until this setting is changed here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    maps: Option<Value>,
    /// A [`Place`] with coordinates as written; one this build cannot read reads as none and stays in
    /// the file until this setting is changed here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    weather_place: Option<Value>,
    /// A [`PrecipitationShown`] as written, kept like `maps`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    precipitation: Option<Value>,
    /// Reminders firing before this instant were shown or skipped (desktop's reminder timer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shown_up_to: Option<Timestamp>,
    /// This device's sync key pair, made the first time sync needs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    keys: Option<StoredKeys>,
    /// What paired devices list this one as, once the person named it; the system's name otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// The devices this one syncs with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    paired: Vec<StoredPeer>,
    /// The folder the backups are written to when this device makes them; the platform's default
    /// (the desktop's `Documents/caldr`) when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backup_folder: Option<PathBuf>,
    /// The backup key's public half this device last agreed to back up to: a key the calendar
    /// holds that differs (made on another device, or by a paired device that should not) stops
    /// its backups until the person chooses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backup_key_used: Option<String>,
    /// The backup device (its sync public key in hex) this device last agreed to: when it was this
    /// one and the calendar names another, the person is told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backup_device_known: Option<String>,
    /// This device keeps copies of the backups the backup device sends, in its backup folder.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    keeps_copies: bool,
    /// The calendars (types) this device leaves out of its views; an id no calendar has (one
    /// deleted, or not synced here yet) hides nothing. Their reminders still fire.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hidden_types: Vec<TypeId>,
    /// Whatever a newer build wrote, written back unchanged.
    #[serde(flatten)]
    rest: Map<String, Value>,
}

fn yes() -> bool {
    true
}

impl Default for DeviceFile {
    fn default() -> Self {
        Self {
            version: VERSION,
            close_to_tray: true,
            start_at_login: false,
            maps: None,
            weather_place: None,
            precipitation: None,
            shown_up_to: None,
            keys: None,
            name: None,
            paired: Vec::new(),
            backup_folder: None,
            backup_key_used: None,
            backup_device_known: None,
            keeps_copies: false,
            hidden_types: Vec::new(),
            rest: Map::new(),
        }
    }
}

impl DeviceFile {
    fn settings(&self) -> DeviceSettings {
        DeviceSettings {
            close_to_tray: self.close_to_tray,
            start_at_login: self.start_at_login,
            maps: self
                .maps
                .as_ref()
                .and_then(|maps| MapsChoice::deserialize(maps).ok())
                .unwrap_or_default(),
            weather_place: self
                .weather_place
                .as_ref()
                .and_then(|place| Place::deserialize(place).ok())
                .filter(|place| place.lat_lon.is_some()),
            precipitation: self
                .precipitation
                .as_ref()
                .and_then(|shown| PrecipitationShown::deserialize(shown).ok())
                .unwrap_or_default(),
        }
    }
}

/// `device.json`, read once at start and rewritten whole on each change.
#[derive(Debug)]
pub struct Device {
    path: PathBuf,
    file: DeviceFile,
    /// Why the file on disk was refused; while set, nothing is written over it.
    refused: Option<String>,
}

impl Device {
    /// Reads the file, or starts from the defaults when there is none. A file that does not read whole
    /// leaves the defaults in force and every change refused; [`Device::refusal`] says why. Either
    /// way, a file others could read is made its owner's alone: it may hold the private key.
    #[must_use]
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        keep_private(&path);
        match read(&path) {
            Ok(file) => Self {
                path,
                file: file.unwrap_or_default(),
                refused: None,
            },
            Err(error) => Self {
                path,
                file: DeviceFile::default(),
                refused: Some(error.to_string()),
            },
        }
    }

    #[must_use]
    pub fn settings(&self) -> DeviceSettings {
        self.file.settings()
    }

    /// Why the file on disk was refused, if it was.
    #[must_use]
    pub fn refusal(&self) -> Option<&str> {
        self.refused.as_deref()
    }

    pub fn set_close_to_tray(&mut self, on: bool) -> Result<(), DeviceError> {
        self.change(|file| file.close_to_tray = on)
    }

    pub fn set_start_at_login(&mut self, on: bool) -> Result<(), DeviceError> {
        self.change(|file| file.start_at_login = on)
    }

    pub fn set_maps(&mut self, maps: MapsChoice) -> Result<(), DeviceError> {
        let maps = serde_json::to_value(maps).ok();
        self.change(|file| file.maps = maps)
    }

    /// Sets or clears the weather's default place. The caller checks it has coordinates.
    pub fn set_weather_place(&mut self, place: Option<&Place>) -> Result<(), DeviceError> {
        let place = place.and_then(|place| serde_json::to_value(place).ok());
        self.change(|file| file.weather_place = place)
    }

    pub fn set_precipitation(&mut self, shown: PrecipitationShown) -> Result<(), DeviceError> {
        let shown = serde_json::to_value(shown).ok();
        self.change(|file| file.precipitation = shown)
    }

    /// Reminders firing before this instant were already shown or skipped; `None` before the first.
    #[must_use]
    pub fn reminders_shown_up_to(&self) -> Option<Timestamp> {
        self.file.shown_up_to
    }

    pub fn set_reminders_shown_up_to(&mut self, at: Timestamp) -> Result<(), DeviceError> {
        self.change(|file| file.shown_up_to = Some(at))
    }

    /// The folder the person chose for the backups, if they chose one.
    #[must_use]
    pub fn backup_folder(&self) -> Option<PathBuf> {
        self.file.backup_folder.clone()
    }

    /// Writes the backups to `folder` from now on; `None` goes back to the platform's default.
    pub fn set_backup_folder(&mut self, folder: Option<PathBuf>) -> Result<(), DeviceError> {
        self.change(|file| file.backup_folder = folder)
    }

    /// The backup key's public half this device last agreed to back up to.
    #[must_use]
    pub fn backup_key_used(&self) -> Option<String> {
        self.file.backup_key_used.clone()
    }

    pub fn set_backup_key_used(&mut self, key: &str) -> Result<(), DeviceError> {
        self.change(|file| file.backup_key_used = Some(key.to_owned()))
    }

    /// Puts back what [`Device::backup_key_used`] answered before a change that did not go
    /// through: a key, or none.
    pub fn restore_backup_key_used(&mut self, key: Option<String>) -> Result<(), DeviceError> {
        self.change(|file| file.backup_key_used = key)
    }

    /// The backup device this device last agreed to, as its sync public key in hex.
    #[must_use]
    pub fn backup_device_known(&self) -> Option<String> {
        self.file.backup_device_known.clone()
    }

    pub fn set_backup_device_known(&mut self, device: &str) -> Result<(), DeviceError> {
        self.change(|file| file.backup_device_known = Some(device.to_owned()))
    }

    /// Whether this device keeps copies of the backup device's backups.
    #[must_use]
    pub fn keeps_copies(&self) -> bool {
        self.file.keeps_copies
    }

    pub fn set_keeps_copies(&mut self, on: bool) -> Result<(), DeviceError> {
        self.change(|file| file.keeps_copies = on)
    }

    /// The calendars this device leaves out of its views.
    #[must_use]
    pub fn hidden_types(&self) -> &[TypeId] {
        &self.file.hidden_types
    }

    /// Hides calendar `id` from this device's views, or shows it again; already so, nothing is
    /// written.
    pub fn set_type_hidden(&mut self, id: TypeId, hidden: bool) -> Result<(), DeviceError> {
        if self.file.hidden_types.contains(&id) == hidden {
            return Ok(());
        }
        self.change(|file| {
            file.hidden_types.retain(|hidden_id| *hidden_id != id);
            if hidden {
                file.hidden_types.push(id);
            }
        })
    }

    /// Writes the changed state, then keeps it: a failed write leaves memory as the disk is.
    fn change(&mut self, edit: impl FnOnce(&mut DeviceFile)) -> Result<(), DeviceError> {
        if self.refused.is_some() {
            // The file may have been mended since: read it again, never write over it unread.
            self.file = read(&self.path)?.unwrap_or_default();
            self.refused = None;
        }
        let mut next = self.file.clone();
        edit(&mut next);
        write(&self.path, &next)?;
        self.file = next;
        Ok(())
    }
}

/// The file's state, `None` when there is no file yet.
fn read(path: &Path) -> Result<Option<DeviceFile>, DeviceError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(DeviceError::Read {
                path: path.to_owned(),
                source,
            });
        }
    };
    let file: DeviceFile =
        serde_json::from_slice(&bytes).map_err(|source| DeviceError::Unreadable {
            path: path.to_owned(),
            source,
        })?;
    if file.version > VERSION {
        // Its fields may mean something else now: neither trust them nor write over them.
        return Err(DeviceError::Newer {
            path: path.to_owned(),
            version: file.version,
        });
    }
    Ok(Some(file))
}

/// Writes beside the file, then renames over it: a crash leaves the old file or the new one whole.
fn write(path: &Path, file: &DeviceFile) -> Result<(), DeviceError> {
    let failed = |source| DeviceError::Write {
        path: path.to_owned(),
        source,
    };
    let bytes = serde_json::to_vec_pretty(file).map_err(|error| failed(error.into()))?;
    let partial = path.with_extension("partial");
    write_private(&partial, &bytes)
        .and_then(|()| fs::rename(&partial, path))
        .map_err(failed)
}

/// Makes an existing file readable by its owner alone (on Unix); one written by an older build may
/// not be. Failing that changes nothing else: the file is still read as it is.
fn keep_private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(metadata) = fs::metadata(path)
            && metadata.permissions().mode() & 0o077 != 0
        {
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Writes `bytes` to a new file only its owner can read (on Unix, Android included): the file holds
/// the device's private key, and its folder may be open to other users of the computer.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // A file left by a crash would keep its own permissions when opened again: start afresh.
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    io::Write::write_all(&mut file, bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests;
