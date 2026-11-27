//! This device's own state, never synced: `device.json` beside the document. It holds settings that
//! only make sense on one device (the tray, starting at login) and when reminders were shown up to.
//!
//! Fields this build does not know are kept when it rewrites the file, so a newer build's state
//! survives an older one. A file that does not read whole is refused and left as it is: caldr then runs
//! on the defaults and refuses to change a setting rather than overwrite it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceSettings {
    /// Closing the window hides caldr to the tray instead of quitting (desktop).
    pub close_to_tray: bool,
    /// caldr starts, in the tray, when the person logs in (desktop).
    pub start_at_login: bool,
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
    /// Reminders firing before this instant were shown or skipped (desktop's reminder timer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shown_up_to: Option<Timestamp>,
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
            shown_up_to: None,
            rest: Map::new(),
        }
    }
}

impl DeviceFile {
    fn settings(&self) -> DeviceSettings {
        DeviceSettings {
            close_to_tray: self.close_to_tray,
            start_at_login: self.start_at_login,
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
    /// leaves the defaults in force and every change refused; [`Device::refusal`] says why.
    #[must_use]
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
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

    /// Reminders firing before this instant were already shown or skipped; `None` before the first.
    #[must_use]
    pub fn reminders_shown_up_to(&self) -> Option<Timestamp> {
        self.file.shown_up_to
    }

    pub fn set_reminders_shown_up_to(&mut self, at: Timestamp) -> Result<(), DeviceError> {
        self.change(|file| file.shown_up_to = Some(at))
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
    crate::write_synced(&partial, &bytes)
        .and_then(|()| fs::rename(&partial, path))
        .map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("device.json");
        (dir, path)
    }

    #[test]
    fn without_a_file_the_defaults_apply_and_nothing_is_written() {
        let (_dir, path) = folder();
        let device = Device::open(&path);
        assert_eq!(
            device.settings(),
            DeviceSettings {
                close_to_tray: true,
                start_at_login: false
            }
        );
        assert_eq!(device.refusal(), None);
        assert!(!path.exists());
    }

    #[test]
    fn a_change_survives_reopening() {
        let (_dir, path) = folder();
        let mut device = Device::open(&path);
        device.set_close_to_tray(false).unwrap();
        device.set_start_at_login(true).unwrap();
        let settings = Device::open(&path).settings();
        assert!(!settings.close_to_tray);
        assert!(settings.start_at_login);
        let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["version"], 1);
        assert!(!path.with_extension("partial").exists());
    }

    #[test]
    fn fields_a_newer_build_wrote_are_kept() {
        let (_dir, path) = folder();
        fs::write(
            &path,
            r#"{"version":1,"start_at_login":true,"peers":[{"name":"phone"}]}"#,
        )
        .unwrap();
        let mut device = Device::open(&path);
        assert!(device.settings().close_to_tray, "a missing field defaults");
        assert!(device.settings().start_at_login);
        device.set_close_to_tray(false).unwrap();
        let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["peers"][0]["name"], "phone");
        assert_eq!(written["close_to_tray"], false);
        assert_eq!(written["start_at_login"], true);
    }

    #[test]
    fn when_reminders_were_shown_up_to_survives_reopening_and_a_setting_change() {
        let (_dir, path) = folder();
        let mut device = Device::open(&path);
        assert_eq!(device.reminders_shown_up_to(), None);
        let at: Timestamp = "2026-11-27T10:00:00Z".parse().unwrap();
        device.set_reminders_shown_up_to(at).unwrap();
        let mut reopened = Device::open(&path);
        assert_eq!(reopened.reminders_shown_up_to(), Some(at));
        reopened.set_start_at_login(true).unwrap();
        assert_eq!(Device::open(&path).reminders_shown_up_to(), Some(at));
        let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["shown_up_to"], "2026-11-27T10:00:00Z");
    }

    #[test]
    fn an_unreadable_file_is_refused_and_left_untouched() {
        let (_dir, path) = folder();
        for broken in [
            "{not json",
            r#"{"version":1,"close_to_tray":"yes"}"#,
            r#"{"close_to_tray":false}"#,
        ] {
            fs::write(&path, broken).unwrap();
            let mut device = Device::open(&path);
            assert!(device.refusal().is_some(), "{broken} should be refused");
            assert_eq!(device.settings(), DeviceSettings::default());
            assert!(matches!(
                device.set_start_at_login(true),
                Err(DeviceError::Unreadable { .. })
            ));
            assert_eq!(fs::read_to_string(&path).unwrap(), broken);
        }
    }

    #[test]
    fn a_file_from_a_newer_layout_is_refused_and_left_untouched() {
        let (_dir, path) = folder();
        let newer = r#"{"version":2,"close_to_tray":false}"#;
        fs::write(&path, newer).unwrap();
        let mut device = Device::open(&path);
        assert!(device.refusal().is_some());
        assert_eq!(device.settings(), DeviceSettings::default());
        assert!(matches!(
            device.set_close_to_tray(true),
            Err(DeviceError::Newer { version: 2, .. })
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), newer);
    }

    #[test]
    fn a_file_mended_since_start_is_read_again_before_a_change() {
        let (_dir, path) = folder();
        fs::write(&path, "{not json").unwrap();
        let mut device = Device::open(&path);
        fs::write(&path, r#"{"version":1,"close_to_tray":false,"peers":[]}"#).unwrap();
        device.set_start_at_login(true).unwrap();
        assert_eq!(device.refusal(), None);
        let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["close_to_tray"], false);
        assert_eq!(written["start_at_login"], true);
        assert_eq!(written["peers"], serde_json::json!([]));
    }
}
