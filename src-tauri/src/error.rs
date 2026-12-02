use caldr_core::{ActiveHoursError, EventError, NameError, ReminderError};
use caldr_store::{DeviceError, StoreError};
use caldr_sync::SyncError;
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
    /// Every event needs a type, so the last one is not deleted.
    LastType,
    InvalidEvent {
        reason: EventError,
    },
    /// No event has that id in this device's document.
    NoSuchEvent,
    /// The active hours typed were refused.
    InvalidActiveHours {
        reason: ActiveHoursError,
    },
    Storage {
        message: String,
    },
    WorkerStopped,
    /// The system would not open the maps app or the browser.
    CouldNotOpenMaps,
    /// Only web and email links are opened.
    NotALink,
    /// The weather's default place must have coordinates: one picked from location search.
    PlaceWithoutCoordinates,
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
    /// Sync, pairing or a change to the paired devices was refused or failed.
    Sync {
        reason: SyncFailure,
    },
    /// Making a backup key, choosing the backup device, or restoring was refused or failed.
    Backup {
        reason: BackupFailure,
    },
}

/// Why a backup key, the backup device or a restore did not work out, for the person to act on.
#[derive(Debug, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum BackupFailure {
    WrongKey,
    NotABackup,
    /// The file is larger than any caldr backup; it was not read.
    TooLarge,
    Damaged,
    WordCount {
        expected: u32,
        found: u32,
    },
    /// The word at `position` (from 1) is not one of the key's words.
    UnknownWord {
        position: u32,
    },
    /// Every word is a key word, but together they are not a key.
    WrongWords,
    DamagedKey,
    /// The file picked as a key is not one: too large, or not text.
    NotAKeyFile,
    /// The calendar's public key does not read: a new one is needed.
    BadPublicKey,
    NotEmpty,
    Paired,
    /// No paired device has that id.
    NoSuchDevice,
    /// `device.json` does not read, so this device has no id to back up as.
    NoDeviceKey,
    /// The rest, in `message`'s words: the folder, the random source.
    Failed {
        message: String,
    },
}

/// Why sync, pairing or a change to the paired devices did not happen, for the person to act on.
#[derive(Debug, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum SyncFailure {
    /// `device.json` does not read, so which devices are paired is not known; `message` says why.
    Off {
        message: String,
    },
    /// Sync could not open its network port; the log says why.
    NotListening,
    /// A typed code is not eight digits.
    BadCode,
    /// A scanned code is not a caldr pairing link.
    BadInvitation,
    /// No device on the network shows the code typed.
    NotFound,
    /// More than one device on the network shows the first two digits of the code typed, so it
    /// goes to none of them: each would test a guess of the code.
    SeveralShowing,
    /// None of the addresses of the device to pair with answered.
    Unreachable,
    /// The other device refused the code: wrong, or its attempts were used up.
    CodeRefused,
    /// The other device no longer shows that code or QR code.
    PairingClosed,
    /// The device answering a QR code is not the one that showed it.
    WrongDevice,
    /// The two devices hold different calendars.
    DifferentCalendar,
    /// This device syncs with others, so it cannot join another group.
    AlreadyPaired,
    /// The other device is answering too many connections at once.
    Busy,
    TimedOut,
    /// The other device speaks another version of caldr's sync.
    Incompatible,
    /// The other device does not know this one.
    NotPaired,
    /// No paired device has that id.
    NoSuchDevice,
    NameEmpty,
    NameTooLong {
        max: u32,
    },
    /// The connection failed or broke off; the log says how.
    ConnectionFailed,
    /// The phone's owner did not let caldr reach devices on the local network (Android 17 and later).
    NoLocalNetwork,
}

impl From<SyncFailure> for AppError {
    fn from(reason: SyncFailure) -> Self {
        Self::Sync { reason }
    }
}

impl From<SyncError> for AppError {
    fn from(error: SyncError) -> Self {
        let reason = match error {
            SyncError::Store(error) => return Self::from(*error),
            SyncError::Device(error) => return Self::from(error),
            SyncError::Worker => return Self::WorkerStopped,
            SyncError::BadCode => SyncFailure::BadCode,
            SyncError::BadInvitation(_) => SyncFailure::BadInvitation,
            SyncError::WrongCode | SyncError::PairingRefused => SyncFailure::CodeRefused,
            SyncError::PairingClosed => SyncFailure::PairingClosed,
            SyncError::WrongDevice { .. } => SyncFailure::WrongDevice,
            SyncError::DifferentCalendar => SyncFailure::DifferentCalendar,
            SyncError::AlreadyPaired => SyncFailure::AlreadyPaired,
            SyncError::Busy => SyncFailure::Busy,
            SyncError::TimedOut => SyncFailure::TimedOut,
            SyncError::Incompatible(_) => SyncFailure::Incompatible,
            SyncError::UnknownDevice(_) => SyncFailure::NotPaired,
            error @ (SyncError::Io(_)
            | SyncError::Closed
            | SyncError::Noise(_)
            | SyncError::Protocol(_)
            | SyncError::TooLarge
            | SyncError::Random(_)) => {
                eprintln!("caldr sync: {error}");
                SyncFailure::ConnectionFailed
            }
        };
        Self::Sync { reason }
    }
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

impl From<ActiveHoursError> for AppError {
    fn from(reason: ActiveHoursError) -> Self {
        Self::InvalidActiveHours { reason }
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
            StoreError::LastType => return Self::LastType,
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
