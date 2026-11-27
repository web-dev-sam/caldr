//! Discovery on the LAN over mDNS: each caldr advertises `_caldr._tcp` under its device id (half its
//! public key) with its port, and `pair=<nameplate>` in TXT while a typed code is answered; each
//! browses for the others. Only paired keys get a session (Noise IK checks the whole key), so what
//! discovery says is a hint for where to dial, never trusted.
//!
//! IPv4 only, like the listener. Android receives multicast only while the app holds a
//! `MulticastLock`, which caldr's Kotlin plugin does while it is in the foreground.

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};

use caldr_sync::{MAX_ADDRESSES, PublicKey};
use mdns_sd::{IfKind, Receiver, ResolvedService, ServiceDaemon, ServiceEvent, ServiceInfo};

use crate::error::SyncFailure;

/// The service type caldr advertises and browses.
pub(crate) const SERVICE: &str = "_caldr._tcp.local.";
/// The TXT key holding the nameplate of an open pairing window.
const PAIR: &str = "pair";

/// What discovery found of one device: where it listens, and the nameplate of its open window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) addresses: Vec<SocketAddr>,
    pub(crate) nameplate: Option<String>,
}

/// This device's advertisement and its browse.
pub(crate) struct Discovery {
    daemon: ServiceDaemon,
    id: String,
    port: u16,
}

impl Discovery {
    /// Starts the daemon, advertises this device without a nameplate and browses for the others.
    pub(crate) fn start(
        key: PublicKey,
        port: u16,
    ) -> Result<(Self, Receiver<ServiceEvent>), mdns_sd::Error> {
        let daemon = ServiceDaemon::new()?;
        daemon.disable_interface(IfKind::IPv6)?;
        let discovery = Self {
            daemon,
            id: key.device_id(),
            port,
        };
        discovery.advertise(None)?;
        let events = discovery.browse()?;
        Ok((discovery, events))
    }

    /// Browses from now on into a new receiver, the old one ending: queries start again at once
    /// (mdns-sd slows them down to hourly), and what is cached is told again.
    pub(crate) fn browse(&self) -> Result<Receiver<ServiceEvent>, mdns_sd::Error> {
        self.daemon.browse(SERVICE)
    }

    /// Advertises this device again, with `nameplate` in TXT or none.
    pub(crate) fn advertise(&self, nameplate: Option<&str>) -> Result<(), mdns_sd::Error> {
        let properties: Vec<(&str, &str)> =
            nameplate.map(|code| (PAIR, code)).into_iter().collect();
        let info = ServiceInfo::new(
            SERVICE,
            &self.id,
            &format!("{}.local.", self.id),
            (),
            self.port,
            properties.as_slice(),
        )?
        .enable_addr_auto();
        self.daemon.register(info)
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        // Says goodbye on the network; the daemon thread then stops.
        let _ = self.daemon.shutdown();
    }
}

/// Devices kept from discovery at most: anyone on the network can announce made-up ones. Once full,
/// only paired devices are added.
pub(crate) const MAX_FOUND: usize = 64;

/// Follows one browse event in `found` (device id to what was found), skipping this device's own
/// `ours`; answers the device id it was about. `paired` says whether a device id is paired here.
pub(crate) fn follow(
    found: &mut BTreeMap<String, Found>,
    event: ServiceEvent,
    ours: &str,
    paired: impl Fn(&str) -> bool,
) -> Option<String> {
    let (id, seen) = match event {
        ServiceEvent::ServiceResolved(service) => {
            let (id, seen) = resolved(&service)?;
            (id, Some(seen))
        }
        ServiceEvent::ServiceRemoved(_, fullname) => (device_id(&fullname)?, None),
        _ => return None,
    };
    if id == ours {
        return None;
    }
    match seen {
        Some(_) if found.len() >= MAX_FOUND && !found.contains_key(&id) && !paired(&id) => {
            return None;
        }
        Some(seen) => found.insert(id.clone(), seen),
        None => found.remove(&id),
    };
    Some(id)
}

/// Whom a typed code with `nameplate` goes to: the one device advertising it, `None` while none
/// does. Several advertising it is refused, never tried in turn: each one dialed would test one
/// guess of the code, and anyone on the network can advertise any nameplate.
pub(crate) fn showing(
    found: &BTreeMap<String, Found>,
    nameplate: &str,
) -> Result<Option<Vec<SocketAddr>>, SyncFailure> {
    let mut showing = found
        .values()
        .filter(|found| found.nameplate.as_deref() == Some(nameplate));
    match (showing.next(), showing.next()) {
        (None, _) => Ok(None),
        (Some(one), None) => Ok(Some(one.addresses.clone())),
        (Some(_), Some(_)) => Err(SyncFailure::SeveralShowing),
    }
}

/// The device id and what was found of a resolved service, if it reads as caldr's.
fn resolved(service: &ResolvedService) -> Option<(String, Found)> {
    let id = device_id(&service.fullname)?;
    let mut addresses: Vec<SocketAddr> = service
        .addresses
        .iter()
        .map(mdns_sd::ScopedIp::to_ip_addr)
        .filter(IpAddr::is_ipv4)
        .map(|ip| SocketAddr::new(ip, service.port))
        .collect();
    addresses.sort_unstable();
    addresses.truncate(MAX_ADDRESSES);
    let nameplate = service
        .txt_properties
        .get_property_val_str(PAIR)
        .map(str::to_owned);
    Some((
        id,
        Found {
            addresses,
            nameplate,
        },
    ))
}

/// The device id an instance's full name starts with: 32 hex digits.
fn device_id(fullname: &str) -> Option<String> {
    let id = fullname.strip_suffix(SERVICE)?.strip_suffix('.')?;
    (id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| id.to_ascii_lowercase())
}

#[cfg(test)]
mod tests;
