//! Pairing and the paired devices: the window this device shows, joining another's, unpairing, and
//! this device's name.

use std::net::SocketAddr;
use std::time::Duration;

use caldr_sync::{
    Invitation, Join, MAX_NAME, PAIRING_LIFETIME, PairingCode, PairingWindow, PublicKey, clean_name,
};
use tokio::time::timeout;

use super::Node;
use crate::error::{AppError, SyncFailure};
use crate::sync::discovery;
use crate::sync::lock;
use crate::sync::net;

/// How long a typed code waits for discovery to find the device showing it.
const FIND_TIMEOUT: Duration = Duration::from_secs(5);

impl Node {
    /// Opens a pairing window, closing one already open: its code, and the invitation a QR code
    /// shows.
    pub(crate) async fn start_pairing(&self) -> Result<(PairingCode, Invitation), AppError> {
        self.port().await?;
        let window = PairingWindow::open(PAIRING_LIFETIME)?;
        let addresses = lock(&self.inner.addresses).clone();
        let invitation = window.invitation(self.inner.engine.identity(), addresses);
        let code = window.code();
        if let Some(old) = lock(&self.inner.pairing).replace(window) {
            old.close();
        }
        self.check_pairing();
        self.changed();
        Ok((code, invitation))
    }

    pub(crate) fn stop_pairing(&self) {
        if let Some(window) = lock(&self.inner.pairing).take() {
            window.close();
        }
        self.check_pairing();
        self.changed();
    }

    /// Pairs with the one device discovery finds showing `code`; answers its name. Several showing
    /// its first two digits are refused before any is dialed (see [`discovery::showing`]).
    pub(crate) async fn join_by_code(&self, code: PairingCode) -> Result<String, AppError> {
        let nameplate = code.nameplate();
        let mut found = self.inner.found.subscribe();
        let showing = {
            let seen = timeout(
                FIND_TIMEOUT,
                found.wait_for(|found| !matches!(discovery::showing(found, &nameplate), Ok(None))),
            )
            .await;
            match seen {
                Ok(Ok(found)) => discovery::showing(&found, &nameplate),
                _ => Ok(None),
            }
        };
        let addresses = showing?.ok_or(SyncFailure::NotFound)?;
        self.join_at(Join::Code(code), &addresses).await
    }

    /// Pairs with the device that showed `invitation`, at the addresses it holds and those
    /// discovery found for it; answers its name.
    pub(crate) async fn join_by_invitation(
        &self,
        invitation: Invitation,
    ) -> Result<String, AppError> {
        let found = self
            .inner
            .found
            .borrow()
            .get(&invitation.key.device_id())
            .map_or_default(|found| found.addresses.clone());
        let addresses: Vec<SocketAddr> = net::parse_addresses(&invitation.addresses)
            .chain(found)
            .collect();
        self.join_at(Join::Invitation(invitation), &addresses).await
    }

    /// Pairs at `addresses`; answers the other device's name. A typed code goes to the first
    /// address that answers, once: each connection to the showing device spends one of its
    /// attempts. A QR code's secret is tried on each address in turn until one is the device it
    /// names.
    pub(crate) async fn join_at(
        &self,
        join: Join,
        addresses: &[SocketAddr],
    ) -> Result<String, AppError> {
        let addresses = self.dialable(addresses.iter().copied());
        let engine = self.inner.engine.clone();
        let link = match join {
            Join::Code(_) => {
                let stream = net::connect_any(&addresses)
                    .await
                    .map_err(|_| SyncFailure::Unreachable)?;
                let (read, write) = net::frames(stream);
                engine.join(read, write, join).await?
            }
            Join::Invitation(_) => {
                let joined = net::connect_each(&addresses, |stream| {
                    let (engine, join) = (engine.clone(), join.clone());
                    async move {
                        let (read, write) = net::frames(stream);
                        engine.join(read, write, join).await
                    }
                })
                .await;
                match joined {
                    Err(caldr_sync::SyncError::Io(_)) => {
                        return Err(SyncFailure::Unreachable.into());
                    }
                    joined => joined?,
                }
            }
        };
        let name = link.peer().name.clone();
        self.start_link(link, true);
        Ok(name)
    }

    /// Unpairs the device with key `id` (hex); its session ends.
    pub(crate) async fn unpair(&self, id: &str) -> Result<(), AppError> {
        let peer: PublicKey = id.parse().map_err(|_| SyncFailure::NoSuchDevice)?;
        let paired = self.paired().await?;
        if !paired.iter().any(|(key, _)| *key == peer) {
            return Err(SyncFailure::NoSuchDevice.into());
        }
        self.inner.engine.unpair(peer).await?;
        self.paired().await?;
        self.changed();
        Ok(())
    }

    /// Names this device for its paired devices, from their next session on. Writes `device.json`:
    /// call it off the async threads.
    pub(crate) fn rename(&self, name: &str) -> Result<(), AppError> {
        if name.trim().chars().count() > MAX_NAME {
            return Err(SyncFailure::NameTooLong {
                max: u32::try_from(MAX_NAME).unwrap_or(u32::MAX),
            }
            .into());
        }
        let name = clean_name(name);
        if name.is_empty() {
            return Err(SyncFailure::NameEmpty.into());
        }
        lock(&self.inner.device).set_name(name.clone())?;
        self.set_name(&name);
        Ok(())
    }

    /// The name this device goes by unless the person named it, once the system said it.
    #[cfg(target_os = "android")]
    pub(crate) fn set_default_name(&self, name: &str) {
        let name = clean_name(name);
        if !name.is_empty() && lock(&self.inner.device).name().is_none() {
            self.set_name(&name);
        }
    }

    fn set_name(&self, name: &str) {
        name.clone_into(&mut lock(&self.inner.name));
        self.inner.engine.set_name(name);
        self.changed();
    }

    /// Closes the pairing window once a device paired through it or it expired, and advertises
    /// its nameplate exactly while it answers a typed code.
    pub(super) fn check_pairing(&self) {
        let mut pairing = lock(&self.inner.pairing);
        let ended = pairing.as_ref().is_some_and(|window| !window.is_open());
        if ended {
            *pairing = None;
        }
        let nameplate = pairing
            .as_ref()
            .filter(|window| window.accepts_code())
            .map(|window| window.code().nameplate());
        drop(pairing);
        let mut advertised = lock(&self.inner.advertised);
        if *advertised != nameplate {
            if let Some(discovery) = self.inner.discovery.get()
                && let Err(error) = discovery.advertise(nameplate.as_deref())
            {
                eprintln!("caldr sync: couldn't advertise the pairing code: {error}");
            }
            advertised.clone_from(&nameplate);
        }
        drop(advertised);
        if ended {
            self.changed();
        }
    }

    /// As if discovery had found `found` under device id `id`.
    #[cfg(test)]
    pub(crate) fn discovered(&self, id: &str, found: discovery::Found) {
        self.inner.found.send_modify(|known| {
            known.insert(id.to_owned(), found);
        });
    }
}
