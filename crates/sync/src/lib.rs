//! LAN sync between a person's own devices, with no server: device keys, pairing, encrypted sessions
//! and the Automerge sync protocol, over any transport that carries frames ([`FrameRead`],
//! [`FrameWrite`]). Sockets and discovery are the app's; tests run over `tokio::io::duplex`.
//!
//! A device pairs once, by QR code or a typed code, and adopts the document of the device it joins
//! with its own types and events copied in, so every paired device holds one document. From then on a
//! session with a paired device syncs until both hold the same, then pushes each change as it happens.
//! The backup device sends copies of its backups the same way to devices that keep them.
#![forbid(unsafe_code)]

mod channel;
mod copies;
mod engine;
mod guard;
mod handshakes;
mod identity;
mod joining;
mod pairing;
mod session;
mod transport;
mod wire;

use std::io;

use caldr_store::{DeviceError, StoreError};

pub use channel::FRAME_TIMEOUT;
pub use copies::{COPY_STALL, Copies, CopyRefusal, MAX_COPIES, MORE_COPIES_EVERY};
pub use engine::{Engine, HANDSHAKE_TIMEOUT, MAX_CONNECTING, SyncEvent};
pub use handshakes::Join;
pub use identity::{Identity, PublicKey};
pub use pairing::{Invitation, PAIRING_ATTEMPTS, PAIRING_LIFETIME, PairingCode, PairingWindow};
pub use session::Session;
pub use transport::{FrameRead, FrameWrite, MAX_FRAME, StreamReader, StreamWriter, stream};
pub use wire::{MAX_ADDRESSES, MAX_NAME, clean_name};

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("the connection failed: {0}")]
    Io(#[from] io::Error),
    #[error("the other device closed the connection")]
    Closed,
    #[error("the secure connection failed: {0}")]
    Noise(#[from] snow::Error),
    #[error("device {} is not paired with this one", .0.device_id())]
    UnknownDevice(PublicKey),
    #[error("the device answering is not the one in the QR code")]
    WrongDevice { expected: PublicKey },
    #[error("the pairing code was wrong")]
    WrongCode,
    #[error("this device is not pairing now")]
    PairingClosed,
    #[error("the other device refused to pair: check the code, or show a new one")]
    PairingRefused,
    #[error("a pairing code is eight digits")]
    BadCode,
    #[error("not a caldr pairing code: {0}")]
    BadInvitation(String),
    #[error("the two devices hold different calendars: unpair one, then pair them again")]
    DifferentCalendar,
    #[error("this device already syncs with other devices: unpair them first")]
    AlreadyPaired,
    #[error("too many devices are connecting at once")]
    Busy,
    #[error("the other device took too long to answer")]
    TimedOut,
    #[error("the other device runs a different version of caldr's sync ({0})")]
    Incompatible(u8),
    #[error("the other device sent something unreadable: {0}")]
    Protocol(String),
    #[error("the other device sent a message over the size limit")]
    TooLarge,
    #[error("the system's random source failed: {0}")]
    Random(getrandom::Error),
    #[error("a sync worker stopped unexpectedly")]
    Worker,
    /// Boxed: a store error is large, and every sync result would carry its size.
    #[error(transparent)]
    Store(Box<StoreError>),
    #[error(transparent)]
    Device(#[from] DeviceError),
}

impl From<StoreError> for SyncError {
    fn from(error: StoreError) -> Self {
        Self::Store(Box::new(error))
    }
}

impl From<automerge::AutomergeError> for SyncError {
    fn from(error: automerge::AutomergeError) -> Self {
        Self::from(StoreError::from(error))
    }
}
