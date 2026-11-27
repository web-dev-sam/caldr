//! What the pairing page and the top bar show of sync, and when a paired device last synced: kept in
//! memory as it happens and written to `device.json` now and then, so a restart still shows it.

use std::collections::BTreeMap;
use std::time::Duration;

use caldr_store::Device;
use caldr_sync::PublicKey;
use jiff::Timestamp;
use serde::Serialize;
use tokio::time::Instant;

/// How often a paired device's last sync is written while it keeps syncing; the end of a session
/// and quitting write it too. Each local change syncs again, and `device.json` is written whole.
const WRITE_EVERY: Duration = Duration::from_secs(60);

/// Sync as the pages show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SyncStatus {
    /// What paired devices list this one as.
    pub(crate) name: String,
    /// The paired devices, in the order they were paired.
    pub(crate) devices: Vec<DeviceStatus>,
    /// Whether this device shows a pairing code now.
    pub(crate) pairing: bool,
    /// Whether this device can scan a QR code: phones have a camera, the desktop never offers one.
    pub(crate) can_scan: bool,
}

/// One paired device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeviceStatus {
    /// Its public key in hex: what `unpair` takes.
    pub(crate) id: String,
    pub(crate) name: String,
    /// Whether a session with it runs now.
    pub(crate) connected: bool,
    /// Whether that session has caught up: both held the same document since it started. A
    /// connected device that has not is still syncing.
    pub(crate) in_sync: bool,
    /// When both last held the same document; `null` before the first time.
    pub(crate) last_synced_at: Option<Timestamp>,
}

/// What a pairing window shows: the code to type, and the QR code for a phone to scan.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PairingOffer {
    /// Eight digits as `1234 5678`.
    pub(crate) code: String,
    /// `caldr://pair?…`, what the QR code holds.
    pub(crate) uri: String,
    /// The QR code as an SVG document, dark modules on white.
    pub(crate) qr: String,
    /// When the window closes unless a device paired before.
    pub(crate) closes_at: Timestamp,
}

/// When each paired device last synced, as far as this run knows, and when that was last written.
#[derive(Default)]
pub(crate) struct LastSynced(BTreeMap<PublicKey, Synced>);

struct Synced {
    at: Timestamp,
    /// When `device.json` was last written for this device.
    written: Option<Instant>,
    /// Whether `at` is newer than what was written.
    unwritten: bool,
}

impl LastSynced {
    /// Notes that `peer` synced at `at`; answers whether to write it now.
    pub(crate) fn note(&mut self, peer: PublicKey, at: Timestamp, now: Instant) -> bool {
        let synced = self.0.entry(peer).or_insert(Synced {
            at,
            written: None,
            unwritten: false,
        });
        synced.at = at;
        let due = synced
            .written
            .is_none_or(|written| now.duration_since(written) >= WRITE_EVERY);
        if due {
            synced.written = Some(now);
        }
        synced.unwritten = !due;
        due
    }

    /// What is not written yet for `peer`, to write as its session ends.
    pub(crate) fn unwritten(&mut self, peer: PublicKey, now: Instant) -> Option<Timestamp> {
        let synced = self.0.get_mut(&peer).filter(|synced| synced.unwritten)?;
        synced.unwritten = false;
        synced.written = Some(now);
        Some(synced.at)
    }

    /// Everything not written yet, to write as the node stops.
    pub(crate) fn drain_unwritten(&mut self, now: Instant) -> Vec<(PublicKey, Timestamp)> {
        self.0
            .iter_mut()
            .filter(|(_, synced)| synced.unwritten)
            .map(|(peer, synced)| {
                synced.unwritten = false;
                synced.written = Some(now);
                (*peer, synced.at)
            })
            .collect()
    }

    /// When `peer` last synced: this run's note, else what `device.json` holds.
    pub(crate) fn get(&self, peer: PublicKey, device: &Device) -> Option<Timestamp> {
        self.0
            .get(&peer)
            .map(|synced| synced.at)
            .or_else(|| device.last_synced(&peer.0))
    }
}
