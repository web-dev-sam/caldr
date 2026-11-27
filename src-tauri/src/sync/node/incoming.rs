//! What comes to a node from the network: connections on its port, and what discovery hears. Both
//! can come from anyone on the network, so neither takes a lock others wait on before it is known
//! to be about a paired device, and refusals are logged at most once a minute per address.

use std::net::IpAddr;
use std::time::Duration;

use caldr_sync::SyncError;
use mdns_sd::{Receiver, ServiceEvent};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio::time::Instant;

use super::{Node, TICK};
use crate::sync::net::{self, Counted};
use crate::sync::{discovery, lock};

/// A refused connection from one address is logged at most this often.
const LOG_EVERY: Duration = Duration::from_secs(60);
/// Addresses whose last refusal is remembered at most; past it the oldest are forgotten.
const LOGGED_ADDRESSES: usize = 256;

impl Node {
    /// Answers every incoming connection.
    pub(super) async fn accept(self, listener: TcpListener) {
        let mut answering = JoinSet::new();
        loop {
            let (stream, from) = match listener.accept().await {
                Ok(accepted) => accepted,
                Err(error) => {
                    // Out of file descriptors, most likely: wait for some to free up.
                    eprintln!("caldr sync: couldn't accept a connection: {error}");
                    tokio::time::sleep(TICK).await;
                    continue;
                }
            };
            while answering.try_join_next().is_some() {}
            if let Some(counted) = self.inner.connecting.admit(from.ip()) {
                answering.spawn(self.clone().answer(stream, from.ip(), counted));
            }
        }
    }

    /// A session from a paired device, or a device pairing through the open window.
    async fn answer(self, stream: TcpStream, from: IpAddr, counted: Counted) {
        let (read, write) = net::incoming_frames(stream);
        let window = lock(&self.inner.pairing).clone();
        let accepted = self.inner.engine.accept(read, write, window.as_ref()).await;
        drop(counted);
        match accepted {
            Ok(link) => {
                self.start_link(link, false);
            }
            Err(
                SyncError::Io(_) | SyncError::Closed | SyncError::Busy | SyncError::PairingClosed,
            ) => {}
            Err(error) => self.log_refusal(from, &error),
        }
        if window.is_some() {
            self.check_pairing();
        }
    }

    fn log_refusal(&self, from: IpAddr, error: &SyncError) {
        let now = Instant::now();
        let mut logged = lock(&self.inner.refusals_logged);
        if logged
            .get(&from)
            .is_some_and(|last| now.duration_since(*last) < LOG_EVERY)
        {
            return;
        }
        if logged.len() >= LOGGED_ADDRESSES {
            logged.retain(|_, last| now.duration_since(*last) < LOG_EVERY);
            if logged.len() >= LOGGED_ADDRESSES {
                return;
            }
        }
        logged.insert(from, now);
        eprintln!("caldr sync: refused a connection from {from}: {error}");
    }

    /// Follows discovery; a paired device found is dialed at once.
    pub(super) async fn browse(self, events: Receiver<ServiceEvent>) {
        let ours = self.inner.key.device_id();
        while let Ok(event) = events.recv_async().await {
            let paired = lock(&self.inner.paired).clone();
            let paired_with = |id: &str| paired.iter().find(|(key, _)| key.device_id() == id);
            let mut found_now = None;
            self.inner.found.send_if_modified(|found| {
                let about = discovery::follow(found, event, &ours, |id| paired_with(id).is_some());
                found_now = about.clone().filter(|id| found.contains_key(id));
                about.is_some()
            });
            let Some((peer, hints)) = found_now.as_deref().and_then(paired_with).cloned() else {
                continue;
            };
            let now = Instant::now();
            let mut links = lock(&self.inner.links);
            links.dial_soon(peer, now);
            if links.begin_dial(peer, now) {
                tokio::spawn(self.clone().dial(peer, hints));
            }
        }
    }
}
