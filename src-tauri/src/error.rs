use caldr_core::{EventError, NameError, ReminderError};
use caldr_store::{DeviceError, StoreError};
use serde::Serialize;
use specta::Type;

/// What a command answers instead of its result; the frontend decodes it with the generated schema.
#[derive(Debug, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum AppError {
    InvalidName {
        reason: NameError,
    },
    /// A type's default reminder was refused.
    InvalidReminder {
        reason: ReminderError,
    },
    /// No type has that id in this device's document.
    NoSuchType,
    InvalidEvent {
        reason: EventError,
    },
    /// No event has that id in this device's document.
    NoSuchEvent,
    Storage {
        message: String,
    },
    WorkerStopped,
    /// The system would not open the maps app or the browser.
    CouldNotOpenMaps,
    /// Only web and email links are opened.
    NotALink,
    /// The system would not open the browser or the mail app.
    CouldNotOpenLink,
    /// The system would not add or remove caldr from the programs started at login.
    CouldNotChangeStartAtLogin,
    /// This device's settings file could not be written, or was unreadable and is left as it is.
    CouldNotSaveSetting {
        message: String,
    },
    /// The picked or dropped file could not be opened or read.
    CouldNotReadFile,
    /// The file holds no calendar: not iCalendar text, nor a zip with `.ics` files in it.
    NotACalendarFile,
    /// The file is a calendar file caldr cannot read; `reason` says where and why, as a phrase.
    UnreadableCalendarFile {
        reason: String,
    },
    /// The exported file could not be written where the save dialog said.
    CouldNotWriteFile,
}

impl From<NameError> for AppError {
    fn from(reason: NameError) -> Self {
        Self::InvalidName { reason }
    }
}

impl From<ReminderError> for AppError {
    fn from(reason: ReminderError) -> Self {
        Self::InvalidReminder { reason }
    }
}

impl From<DeviceError> for AppError {
    fn from(error: DeviceError) -> Self {
        eprintln!("caldr device state: {error}");
        Self::CouldNotSaveSetting {
            message: error.to_string(),
        }
    }
}

impl From<EventError> for AppError {
    fn from(reason: EventError) -> Self {
        Self::InvalidEvent { reason }
    }
}

impl From<StoreError> for AppError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::NoSuchType { .. } => return Self::NoSuchType,
            StoreError::NoSuchEvent { .. } => return Self::NoSuchEvent,
            StoreError::Refused(reason) => return Self::InvalidEvent { reason },
            _ => {}
        }
        eprintln!("caldr storage: {error}");
        Self::Storage {
            message: error.to_string(),
        }
    }
}
