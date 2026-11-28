//! One device's sync on the network, without Tauri: the listener, discovery, dialing paired devices
//! and the sessions with them, pairing windows, and the status the pages show. The app runs one;
//! the tests run two on loopback.
//!
//! Every paired device without a session is dialed at the addresses it last said in hello and
//! those discovery found for it, all at once; the first connection whose device proves its key
//! wins, and a failure waits longer before the next (see `links`). Discovery finding a paired
//! device, or the app coming back to the foreground, dials at once.

mod incoming;
mod pairing;

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use caldr_store::Device;
use caldr_sync::{Engine, PairingWindow, PublicKey, SyncError, SyncEvent, clean_name};
use jiff::Timestamp;
use tokio::sync::{broadcast, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, MissedTickBehavior, timeout};

use super::discovery::{Discovery, Found};
use super::links::{Admission, Links};
use super::net::{self, Connecting, Link};
use super::status::{DeviceStatus, LastSynced, SyncStatus};
use super::{blocking, lock};
use crate::error::{AppError, SyncFailure};

/// How often the node looks at what to do: dial devices whose wait is over, close an expired
/// pairing window.
const TICK: Duration = Duration::from_secs(1);
/// How many ticks between two looks at this device's addresses (a laptop changes networks).
const ADDRESS_TICKS: u32 = 30;
/// How long a command waits for the listener at start.
const LISTEN_TIMEOUT: Duration = Duration::from_secs(5);

/// Where a node listens and whether it advertises.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Config {
    pub(crate) host: Ipv4Addr,
    pub(crate) port: u16,
    pub(crate) discovery: bool,
}

impl Config {
    /// The app's: every network, the default port, discovery on.
    pub(crate) fn app() -> Self {
        Self {
            host: Ipv4Addr::UNSPECIFIED,
            port: net::DEFAULT_PORT,
            discovery: true,
        }
    }
}

/// One device's sync; cheap to clone.
#[derive(Clone)]
pub(crate) struct Node {
    inner: Arc<Inner>,
}

/// A paired device's key and the addresses it said last.
type Paired = Vec<(PublicKey, Vec<String>)>;

struct Inner {
    engine: Engine,
    device: Arc<Mutex<Device>>,
    config: Config,
    key: PublicKey,
    name: Mutex<String>,
    /// The port once listening, or why it could not.
    listening: watch::Sender<Option<Result<u16, String>>>,
    addresses: Mutex<Vec<String>>,
    pairing: Mutex<Option<PairingWindow>>,
    discovery: OnceLock<Discovery>,
    /// The nameplate discovery advertises now.
    advertised: Mutex<Option<String>>,
    /// What discovery found, by device id.
    found: watch::Sender<BTreeMap<String, Found>>,
    /// The paired devices as `device.json` said at the last tick, for work that must not wait
    /// on its lock (what discovery hears).
    paired: Mutex<Paired>,
    links: Mutex<Links>,
    synced: Mutex<LastSynced>,
    /// Bumped whenever what [`Node::status`] answers may have changed.
    status: watch::Sender<()>,
    connecting: Connecting,
    /// When a refused connection was last logged, by address.
    refusals_logged: Mutex<BTreeMap<IpAddr, Instant>>,
}

impl Node {
    /// `name` is what paired devices list this one as, the engine's too.
    pub(crate) fn new(
        engine: Engine,
        device: Arc<Mutex<Device>>,
        config: Config,
        name: String,
    ) -> Self {
        let key = engine.identity().public_key();
        let paired = paired_in(&lock(&device));
        Self {
            inner: Arc::new(Inner {
                engine,
                device,
                config,
                key,
                name: Mutex::new(name),
                listening: watch::Sender::new(None),
                addresses: Mutex::new(Vec::new()),
                pairing: Mutex::new(None),
                discovery: OnceLock::new(),
                advertised: Mutex::new(None),
                found: watch::Sender::new(BTreeMap::new()),
                paired: Mutex::new(paired),
                links: Mutex::new(Links::new(key)),
                synced: Mutex::new(LastSynced::default()),
                status: watch::Sender::new(()),
                connecting: Connecting::default(),
                refusals_logged: Mutex::new(BTreeMap::new()),
            }),
        }
    }

    #[cfg(test)]
    pub(crate) fn engine(&self) -> &Engine {
        &self.inner.engine
    }

    /// Listens, advertises and keeps every paired device connected, until dropped: then every
    /// session ends.
    pub(crate) async fn run(self) {
        let config = self.inner.config;
        let listener = match net::listen(config.host, config.port).await {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("caldr sync: couldn't listen, so sync is off: {error}");
                self.inner
                    .listening
                    .send_replace(Some(Err(error.to_string())));
                return;
            }
        };
        let port = listener
            .local_addr()
            .map_or(config.port, |bound| bound.port());
        eprintln!("caldr sync: listening on port {port}");
        self.refresh_addresses(port);
        self.inner.listening.send_replace(Some(Ok(port)));
        let _stopping = Stopping(self.clone());
        let mut tasks = JoinSet::new();
        if config.discovery {
            match Discovery::start(self.inner.key, port) {
                Ok((discovery, events)) => {
                    let _ = self.inner.discovery.set(discovery);
                    tasks.spawn(self.clone().browse(events));
                }
                Err(error) => eprintln!("caldr sync: discovery is off: {error}"),
            }
        }
        tasks.spawn(self.clone().follow_engine());
        tasks.spawn(self.clone().accept(listener));
        let mut ticks = tokio::time::interval(TICK);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut tick: u32 = 0;
        loop {
            ticks.tick().await;
            tick = tick.wrapping_add(1);
            if tick.is_multiple_of(ADDRESS_TICKS) {
                self.refresh_addresses(port);
            }
            self.check_pairing();
            self.dial_due(&mut tasks).await;
            while tasks.try_join_next().is_some() {}
        }
    }

    /// The app came back to the foreground (a phone woken, a laptop on a network again): dial every
    /// paired device at the next tick instead of after its wait, and ask discovery afresh, as it
    /// slows its queries down to hourly.
    pub(crate) fn resumed(&self) {
        let now = Instant::now();
        let paired = lock(&self.inner.paired).clone();
        let mut links = lock(&self.inner.links);
        for (peer, _) in &paired {
            links.dial_soon(*peer, now);
        }
        drop(links);
        if let Some(discovery) = self.inner.discovery.get() {
            match discovery.browse() {
                Ok(events) => {
                    tokio::spawn(self.clone().browse(events));
                }
                Err(error) => eprintln!("caldr sync: couldn't browse again: {error}"),
            }
        }
    }

    /// Bumped whenever [`Node::status`] may answer differently.
    pub(crate) fn status_changes(&self) -> watch::Receiver<()> {
        self.inner.status.subscribe()
    }

    /// The status the pages show. Reads `device.json`'s state: call it off the async threads.
    pub(crate) fn status(&self) -> SyncStatus {
        let device = lock(&self.inner.device);
        let links = lock(&self.inner.links);
        let synced = lock(&self.inner.synced);
        let devices = device
            .paired_devices()
            .into_iter()
            .map(|paired| {
                let key = PublicKey(paired.key);
                DeviceStatus {
                    id: key.to_string(),
                    name: shown_name(&paired.name, key),
                    connected: links.is_running(key),
                    in_sync: links.is_in_sync(key),
                    last_synced_at: synced.get(key, &device),
                }
            })
            .collect();
        SyncStatus {
            name: shown_name(&lock(&self.inner.name), self.inner.key),
            devices,
            pairing: lock(&self.inner.pairing)
                .as_ref()
                .is_some_and(PairingWindow::is_open),
            can_scan: cfg!(mobile),
        }
    }

    /// Writes when each paired device last synced where that is not written yet: on quitting,
    /// as the sessions' own ends never come.
    pub(crate) fn flush_last_synced(&self) {
        let unwritten = lock(&self.inner.synced).drain_unwritten(Instant::now());
        if unwritten.is_empty() {
            return;
        }
        let mut device = lock(&self.inner.device);
        for (peer, at) in unwritten {
            if let Err(error) = device.set_last_synced(&peer.0, at) {
                eprintln!("caldr sync: couldn't note the last sync: {error}");
            }
        }
    }

    fn changed(&self) {
        self.inner.status.send_replace(());
    }

    /// The port listened on, once the listener is up; why not is in the log.
    async fn port(&self) -> Result<u16, AppError> {
        let mut listening = self.inner.listening.subscribe();
        let ready = timeout(LISTEN_TIMEOUT, listening.wait_for(Option::is_some)).await;
        match ready {
            Ok(Ok(state)) => match state.as_ref() {
                Some(Ok(port)) => Ok(*port),
                _ => Err(SyncFailure::NotListening.into()),
            },
            _ => Err(SyncFailure::NotListening.into()),
        }
    }

    /// Tells the engine and paired devices where this device listens now.
    fn refresh_addresses(&self, port: u16) {
        let host = self.inner.config.host;
        let addresses = if host.is_loopback() {
            vec![SocketAddr::from((host, port)).to_string()]
        } else {
            net::lan_addresses(port)
        };
        let mut known = lock(&self.inner.addresses);
        if *known != addresses {
            known.clone_from(&addresses);
            self.inner.engine.set_addresses(addresses);
        }
    }

    /// The addresses worth dialing among those told (see [`net::dialable`]).
    fn dialable(&self, told: impl IntoIterator<Item = SocketAddr>) -> Vec<SocketAddr> {
        net::dialable(told, self.inner.config.host.is_loopback())
    }

    /// The paired devices, read from `device.json` and kept for discovery to check against.
    async fn paired(&self) -> Result<Paired, AppError> {
        let device = Arc::clone(&self.inner.device);
        let paired = blocking(move || paired_in(&lock(&device))).await?;
        lock(&self.inner.paired).clone_from(&paired);
        Ok(paired)
    }

    /// Dials each paired device without a session whose wait is over.
    async fn dial_due(&self, tasks: &mut JoinSet<()>) {
        let Ok(paired) = self.paired().await else {
            return;
        };
        let now = Instant::now();
        let mut links = lock(&self.inner.links);
        let keys: Vec<PublicKey> = paired.iter().map(|(key, _)| *key).collect();
        links.keep_only(&keys);
        for (peer, hints) in paired {
            if links.begin_dial(peer, now) {
                tasks.spawn(self.clone().dial(peer, hints));
            }
        }
    }

    /// Dials `peer` at every address known for it at once; hello's addresses first, as discovery's
    /// may be made up.
    async fn dial(self, peer: PublicKey, hints: Vec<String>) {
        let found = self
            .inner
            .found
            .borrow()
            .get(&peer.device_id())
            .map_or_default(|found| found.addresses.clone());
        let addresses = self.dialable(net::parse_addresses(&hints).chain(found));
        let engine = self.inner.engine.clone();
        let opened = net::connect_each(&addresses, |stream| {
            let engine = engine.clone();
            async move {
                let (read, write) = net::frames(stream);
                engine.connect(read, write, peer).await
            }
        })
        .await;
        let connected = match opened {
            Ok(link) => self.start_link(link, true),
            Err(SyncError::Io(_) | SyncError::Closed) => false,
            Err(error) => {
                eprintln!(
                    "caldr sync: couldn't sync with {}: {error}",
                    peer.device_id()
                );
                false
            }
        };
        lock(&self.inner.links).dialed(peer, connected, Instant::now());
    }

    /// Runs a session unless one with the same device stays (see `links`); answers whether it runs.
    fn start_link(&self, link: Link, dialed_by_us: bool) -> bool {
        let peer = PublicKey(link.peer().key);
        let now = Instant::now();
        let mut links = lock(&self.inner.links);
        let Admission::Run(id) = links.admit(peer, dialed_by_us, now) else {
            return false;
        };
        let node = self.clone();
        // Recorded below before the lock is let go, so its end always finds it.
        let task = tokio::spawn(async move {
            let ended = link.run().await;
            node.link_ended(peer, id, ended).await;
        });
        links.started(peer, id, dialed_by_us, task.abort_handle(), now);
        drop(links);
        self.changed();
        true
    }

    async fn link_ended(&self, peer: PublicKey, id: u64, ended: Result<(), SyncError>) {
        match ended {
            Ok(()) | Err(SyncError::Io(_) | SyncError::Closed | SyncError::UnknownDevice(_)) => {}
            Err(error) => eprintln!(
                "caldr sync: the session with {} ended: {error}",
                peer.device_id()
            ),
        }
        let now = Instant::now();
        let current = lock(&self.inner.links).ended(peer, id, now);
        let unwritten = lock(&self.inner.synced).unwritten(peer, now);
        if let Some(at) = unwritten {
            self.write_last_synced(peer, at).await;
        }
        if current {
            self.changed();
        }
    }

    /// Notes when each paired device was last in sync with this one; logs what became of the
    /// copies of the backups.
    async fn follow_engine(self) {
        let mut events = self.inner.engine.subscribe();
        loop {
            let peer = match events.recv().await {
                Ok(SyncEvent::InSync { peer }) => peer,
                Ok(SyncEvent::Merged { .. }) | Err(broadcast::error::RecvError::Lagged(_)) => {
                    continue;
                }
                Ok(event) => {
                    log_copy(&event);
                    continue;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            };
            let at = Timestamp::now();
            lock(&self.inner.links).caught_up(peer);
            let write = lock(&self.inner.synced).note(peer, at, Instant::now());
            if write {
                self.write_last_synced(peer, at).await;
            }
            self.changed();
        }
    }

    async fn write_last_synced(&self, peer: PublicKey, at: Timestamp) {
        let device = Arc::clone(&self.inner.device);
        let written = blocking(move || lock(&device).set_last_synced(&peer.0, at)).await;
        match written {
            Ok(Ok(())) => {}
            Ok(Err(error)) => eprintln!("caldr sync: couldn't note the last sync: {error}"),
            Err(error) => eprintln!("caldr sync: couldn't note the last sync: {error:?}"),
        }
    }
}

fn paired_in(device: &Device) -> Paired {
    device
        .paired_devices()
        .into_iter()
        .map(|paired| (PublicKey(paired.key), paired.addresses))
        .collect()
}

/// A device's name as the pages show it: cleaned (one written by an older build may not be), and
/// its id when nothing is left.
pub(crate) fn shown_name(name: &str, key: PublicKey) -> String {
    let name = clean_name(name);
    if name.is_empty() {
        key.device_id()
    } else {
        name
    }
}

/// Ends every session when [`Node::run`] stops, and writes what is not written of the last syncs.
struct Stopping(Node);

impl Drop for Stopping {
    fn drop(&mut self) {
        lock(&self.0.inner.links).close();
        self.0.flush_last_synced();
    }
}

/// What became of a copy of a backup, for the log. A name another device sent shows quoted, its
/// control characters escaped.
fn log_copy(event: &SyncEvent) {
    match event {
        SyncEvent::CopyKept { peer, name } => {
            eprintln!(
                "caldr backup: kept a copy of {name} from {}",
                peer.device_id()
            );
        }
        SyncEvent::CopyRefused { peer, name, why } => eprintln!(
            "caldr backup: refused a copy {name:?} from {}: {why}",
            peer.device_id()
        ),
        SyncEvent::CopyFailed { peer, why } => {
            eprintln!("caldr backup: copies with {}: {why}", peer.device_id());
        }
        SyncEvent::Merged { .. } | SyncEvent::InSync { .. } => {}
    }
}
