//! A device's identity: an X25519 key pair kept in `device.json`, made from the system's random source
//! the first time sync needs it. Its public key names the device to the devices it pairs with.

use std::fmt::{self, Write};
use std::str::FromStr;

use caldr_store::{Device, DeviceKeys, KEY_LEN};

use crate::SyncError;
use crate::handshakes::SESSION;

/// A device's public key.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PublicKey(pub [u8; KEY_LEN]);

impl PublicKey {
    /// A short name for the device, the first half of its key in hex (32 characters): what discovery
    /// advertises, short enough for a DNS label. The handshake checks the whole key.
    #[must_use]
    pub fn device_id(&self) -> String {
        hex(&self.0[..KEY_LEN / 2])
    }
}

impl fmt::Display for PublicKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&hex(&self.0))
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "PublicKey({self})")
    }
}

impl FromStr for PublicKey {
    type Err = SyncError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        unhex(text)
            .map(Self)
            .ok_or_else(|| SyncError::BadInvitation(format!("{text:?} is not a key")))
    }
}

/// This device's key pair.
#[derive(Clone)]
pub struct Identity {
    keys: DeviceKeys,
}

impl fmt::Debug for Identity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Identity")
            .field("public", &self.public_key())
            .finish_non_exhaustive()
    }
}

impl Identity {
    /// The key pair in `device`, made and written there first when it has none. Refused while
    /// `device.json` is refused: a device never gets a new identity over one it cannot read.
    pub fn load_or_create(device: &mut Device) -> Result<Self, SyncError> {
        if let Some(keys) = device.keys() {
            return Ok(Self { keys });
        }
        let made = generate()?;
        Ok(Self {
            keys: device.keys_or_insert(&made)?,
        })
    }

    #[must_use]
    pub fn public_key(&self) -> PublicKey {
        PublicKey(self.keys.public)
    }

    pub(crate) fn secret(&self) -> &[u8; KEY_LEN] {
        &self.keys.secret
    }
}

fn generate() -> Result<DeviceKeys, SyncError> {
    let pair = snow::Builder::new(SESSION.parse()?).generate_keypair()?;
    let key = |bytes: Vec<u8>| {
        <[u8; KEY_LEN]>::try_from(bytes)
            .map_err(|_| SyncError::Protocol("a generated key has the wrong length".to_owned()))
    };
    Ok(DeviceKeys {
        secret: key(pair.private)?,
        public: key(pair.public)?,
    })
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

pub(crate) fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 || !text.is_ascii() {
        return None;
    }
    let mut bytes = [0; N];
    for (byte, index) in bytes.iter_mut().zip((0..text.len()).step_by(2)) {
        *byte = u8::from_str_radix(&text[index..index + 2], 16).ok()?;
    }
    Some(bytes)
}
