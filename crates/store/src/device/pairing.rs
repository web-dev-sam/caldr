//! The device's sync identity and the devices it is paired with. They live in `device.json`, never in
//! the synced document: a key there would reach every device, and a device's keys are its own.
//!
//! Keys are written as hex. A key that does not read (wrong length, not hex) makes the whole file
//! unreadable, so it is refused and left as it is like any other damage: a device must never quietly
//! get a new identity or forget a pairing.

use std::fmt::{self, Write};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{Device, DeviceError};

/// Length of an X25519 key, private or public.
pub const KEY_LEN: usize = 32;

/// This device's X25519 key pair.
#[derive(Clone, PartialEq, Eq)]
pub struct DeviceKeys {
    pub secret: [u8; KEY_LEN],
    pub public: [u8; KEY_LEN],
}

impl fmt::Debug for DeviceKeys {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DeviceKeys")
            .field("public", &hex(&self.public))
            .finish_non_exhaustive()
    }
}

/// A device this one syncs with: its public key, the name it gave and where it was last reachable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedDevice {
    pub key: [u8; KEY_LEN],
    pub name: String,
    /// Socket addresses (`192.168.1.20:47100`), tried where discovery does not find it.
    pub addresses: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct StoredKeys {
    secret: Key,
    public: Key,
}

/// Never the secret: `Device` is printed in logs and errors.
impl fmt::Debug for StoredKeys {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StoredKeys")
            .field("public", &hex(&self.public.0))
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct StoredPeer {
    key: Key,
    #[serde(default)]
    name: String,
    #[serde(default)]
    addresses: Vec<String>,
    /// When the two devices last held the same document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_synced: Option<Timestamp>,
    /// Whatever a newer build keeps about the device, written back unchanged.
    #[serde(flatten)]
    rest: Map<String, Value>,
}

impl StoredPeer {
    fn paired(&self) -> PairedDevice {
        PairedDevice {
            key: self.key.0,
            name: self.name.clone(),
            addresses: self.addresses.clone(),
        }
    }
}

/// A key as hex text in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
struct Key([u8; KEY_LEN]);

impl TryFrom<String> for Key {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        // Never the text itself: a damaged private key would land in logs and on screen.
        let bad = || format!("a key is not a {KEY_LEN}-byte key in hex");
        if text.len() != KEY_LEN * 2 {
            return Err(bad());
        }
        let mut key = [0; KEY_LEN];
        let (pairs, _) = text.as_bytes().as_chunks::<2>();
        for (byte, pair) in key.iter_mut().zip(pairs) {
            let pair = std::str::from_utf8(pair).map_err(|_| bad())?;
            *byte = u8::from_str_radix(pair, 16).map_err(|_| bad())?;
        }
        Ok(Self(key))
    }
}

impl From<Key> for String {
    fn from(key: Key) -> Self {
        hex(&key.0)
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

impl Device {
    /// This device's key pair; `None` before the first is made, and while the file is refused.
    #[must_use]
    pub fn keys(&self) -> Option<DeviceKeys> {
        if self.refused.is_some() {
            return None;
        }
        self.file.keys.as_ref().map(|keys| DeviceKeys {
            secret: keys.secret.0,
            public: keys.public.0,
        })
    }

    /// This device's key pair; `made` is written as it when the file has none yet. A refused file is
    /// read again first and, still unreadable, refuses: a device never gets a new identity over keys
    /// it cannot read.
    pub fn keys_or_insert(&mut self, made: &DeviceKeys) -> Result<DeviceKeys, DeviceError> {
        if let Some(keys) = self.keys() {
            return Ok(keys);
        }
        self.change(|file| {
            if file.keys.is_none() {
                file.keys = Some(StoredKeys {
                    secret: Key(made.secret),
                    public: Key(made.public),
                });
            }
        })?;
        self.keys().ok_or_else(|| unreachable_keys(&self.path))
    }

    /// The devices this one is paired with, in the order they were first paired; none while the
    /// file is refused.
    #[must_use]
    pub fn paired_devices(&self) -> Vec<PairedDevice> {
        if self.refused.is_some() {
            return Vec::new();
        }
        self.file.paired.iter().map(StoredPeer::paired).collect()
    }

    /// Adds `device`, or updates the name and addresses of the device paired under its key, keeping
    /// whatever else a newer build stored about it.
    pub fn remember_paired(&mut self, device: PairedDevice) -> Result<(), DeviceError> {
        self.change(
            |file| match file.paired.iter_mut().find(|peer| peer.key.0 == device.key) {
                Some(peer) => {
                    peer.name = device.name;
                    peer.addresses = device.addresses;
                }
                None => file.paired.push(StoredPeer {
                    key: Key(device.key),
                    name: device.name,
                    addresses: device.addresses,
                    last_synced: None,
                    rest: Map::new(),
                }),
            },
        )
    }

    /// Updates the name and addresses of the device paired under `device`'s key; never adds one.
    /// Returns whether it is paired: a device unpaired meanwhile stays unpaired.
    pub fn update_paired(&mut self, device: PairedDevice) -> Result<bool, DeviceError> {
        match self
            .paired_devices()
            .into_iter()
            .find(|known| known.key == device.key)
        {
            None => return Ok(false),
            Some(known) if known == device => return Ok(true),
            Some(_) => {}
        }
        let mut found = false;
        self.change(|file| {
            if let Some(peer) = file.paired.iter_mut().find(|peer| peer.key.0 == device.key) {
                peer.name = device.name;
                peer.addresses = device.addresses;
                found = true;
            }
        })?;
        Ok(found)
    }

    /// Unpairs the device with public key `key`: a new session from it is refused. Sync's engine
    /// unpairs through this and also ends a session already running.
    pub fn forget_paired(&mut self, key: &[u8; KEY_LEN]) -> Result<(), DeviceError> {
        self.change(|file| file.paired.retain(|peer| &peer.key.0 != key))
    }

    /// When this device and the paired device with key `key` last held the same document; `None`
    /// before the first time, for a device not paired, and while the file is refused.
    #[must_use]
    pub fn last_synced(&self, key: &[u8; KEY_LEN]) -> Option<Timestamp> {
        if self.refused.is_some() {
            return None;
        }
        self.file
            .paired
            .iter()
            .find(|peer| &peer.key.0 == key)
            .and_then(|peer| peer.last_synced)
    }

    /// Notes when this device and the paired device with key `key` last held the same document;
    /// a device not paired is left out.
    pub fn set_last_synced(
        &mut self,
        key: &[u8; KEY_LEN],
        at: Timestamp,
    ) -> Result<(), DeviceError> {
        if self.refused.is_none() && !self.file.paired.iter().any(|peer| &peer.key.0 == key) {
            return Ok(());
        }
        self.change(|file| {
            if let Some(peer) = file.paired.iter_mut().find(|peer| &peer.key.0 == key) {
                peer.last_synced = Some(at);
            }
        })
    }

    /// What paired devices list this one as, if the person named it.
    #[must_use]
    pub fn name(&self) -> Option<String> {
        self.file.name.clone()
    }

    pub fn set_name(&mut self, name: String) -> Result<(), DeviceError> {
        self.change(|file| file.name = Some(name))
    }
}

/// `keys_or_insert` wrote keys, so reading them back cannot fail; an error rather than a panic all
/// the same.
fn unreachable_keys(path: &std::path::Path) -> DeviceError {
    DeviceError::Write {
        path: path.to_owned(),
        source: std::io::Error::other("the keys just written are missing"),
    }
}
