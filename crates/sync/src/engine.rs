//! The engine: one per running caldr, shared by every connection. It opens sessions (calling a paired
//! device, answering one, pairing either way), hands each a [`Session`] to run, wakes every session
//! when the document or the paired devices change, and tells the app what sync did.
//!
//! Store and device work runs on tokio's blocking threads: a merge can take a while on a large
//! document, and the app's commands lock the same store. The paired devices' keys are kept here
//! too, so the async threads never wait on `device.json`'s lock; they change only through the engine.
//!
//! Until hello, a connection is bounded: at most [`MAX_CONNECTING`] answered at once, and each step
//! that waits on the other device done within [`HANDSHAKE_TIMEOUT`]. Waiting for the store (an
//! import holding it) is not counted. The app's listener still decides how many it accepts per
//! address.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use automerge::ChangeHash;
use automerge::sync::State;
use caldr_store::{Device, PairedDevice, Store};
use tokio::sync::{Semaphore, broadcast, watch};
use tokio::time::timeout;

use crate::SyncError;
use crate::channel::{Opener, Sealer};
use crate::copies::{Copies, CopyRefusal, SharedCopies};
use crate::handshakes::{
    Join, Opened, Purpose, accept_pairing, accept_session, join_pairing, open_session, read_prelude,
};
use crate::identity::{Identity, PublicKey};
use crate::joining::receive_document;
use crate::pairing::PairingWindow;
use crate::session::Session;
use crate::transport::{FrameRead, FrameWrite};
use crate::wire::{self, Hello, Incoming};

/// How long the other device may take over each step before hello: its first frame and the Noise
/// handshake, then the hellos.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Incoming connections between their first frame and hello at one time; more are refused.
pub const MAX_CONNECTING: usize = 8;

/// What sync did, for the app to follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncEvent {
    /// `peer`'s changes were merged into the document, already indexed and saved, or the document
    /// was adopted from `peer`: views refetch and reminders reschedule.
    Merged { peer: PublicKey },
    /// This device and `peer` now hold the same document.
    InSync { peer: PublicKey },
    /// A copy of the backup `name` from `peer`, the backup device, was kept.
    CopyKept { peer: PublicKey, name: String },
    /// A copy from `peer` was not kept; `name` as it came, empty when it did not read.
    CopyRefused {
        peer: PublicKey,
        name: String,
        why: CopyRefusal,
    },
    /// Saying what this device holds to `peer`, or sending it a copy, failed in the folder.
    CopyFailed { peer: PublicKey, why: String },
}

/// Sync for one device; cheap to clone, every clone the same engine.
#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

struct Inner {
    store: Arc<Mutex<Store>>,
    device: Arc<Mutex<Device>>,
    /// What `device` says of the paired devices, set while its lock is held.
    paired: Mutex<Paired>,
    identity: Identity,
    name: Mutex<String>,
    addresses: Mutex<Vec<String>>,
    /// Bumped on every change to the document, local or merged, and on unpairing: each session
    /// pushes what changed and checks it is still paired.
    changes: watch::Sender<()>,
    events: broadcast::Sender<SyncEvent>,
    connecting: Arc<Semaphore>,
    /// Runs on the store right before a pairing changes it (see [`Engine::before_pairing`]).
    before_pairing: OnceLock<PairingHook>,
    /// The backup files, once the app gives them (see [`Engine::keep_copies_in`]).
    copies: OnceLock<SharedCopies>,
    /// Bumped when what this device holds of the backups, or whether it keeps copies, may have
    /// changed: each session says it again, and on the backup device offers what is missing.
    copies_changed: watch::Sender<()>,
}

type PairingHook = Box<dyn Fn(&mut Store) + Send + Sync>;

/// The paired devices' keys, and whether `device.json` was refused (then which devices are paired
/// is not known, and none is answered).
struct Paired {
    keys: Vec<PublicKey>,
    refused: bool,
}

impl Paired {
    fn of(device: &Device) -> Self {
        Self {
            keys: device
                .paired_devices()
                .into_iter()
                .map(|paired| PublicKey(paired.key))
                .collect(),
            refused: device.refusal().is_some(),
        }
    }
}

impl Engine {
    /// `name` is what paired devices list this one as. Pairing and unpairing go through the engine
    /// from now on, never `device` directly.
    pub fn new(
        store: Arc<Mutex<Store>>,
        device: Arc<Mutex<Device>>,
        identity: Identity,
        name: impl Into<String>,
    ) -> Self {
        let paired = Paired::of(&lock(&device));
        Self {
            inner: Arc::new(Inner {
                store,
                device,
                paired: Mutex::new(paired),
                identity,
                name: Mutex::new(name.into()),
                addresses: Mutex::new(Vec::new()),
                changes: watch::Sender::new(()),
                events: broadcast::Sender::new(64),
                connecting: Arc::new(Semaphore::new(MAX_CONNECTING)),
                before_pairing: OnceLock::new(),
                copies: OnceLock::new(),
                copies_changed: watch::Sender::new(()),
            }),
        }
    }

    #[must_use]
    pub fn identity(&self) -> &Identity {
        &self.inner.identity
    }

    /// Runs `hook` on the store right before a pairing changes this device's document: as this
    /// device adopts the document of the device it joins, and as it answers a device whose code
    /// was right. Set once: the backup device's snapshot before pairing.
    pub fn before_pairing(&self, hook: impl Fn(&mut Store) + Send + Sync + 'static) {
        let _ = self.inner.before_pairing.set(Box::new(hook));
    }

    fn run_before_pairing(&self, store: &mut Store) {
        if let Some(hook) = self.inner.before_pairing.get() {
            hook(store);
        }
    }

    /// Carries copies of the backups through `copies`, this device's backup files: sent from the
    /// backup device, kept on a device that keeps copies (see `copies`). Set once; without it no
    /// copy goes either way.
    pub fn keep_copies_in(&self, copies: Arc<dyn Copies>) {
        let _ = self.inner.copies.set(copies);
    }

    /// Call when this device made a backup, received a copy, or started or stopped keeping copies:
    /// each session says what it holds and sends what the other lacks.
    pub fn copies_changed(&self) {
        self.inner.copies_changed.send_replace(());
    }

    pub(crate) fn copies(&self) -> Option<SharedCopies> {
        self.inner.copies.get().cloned()
    }

    pub(crate) fn copies_watch(&self) -> watch::Receiver<()> {
        self.inner.copies_changed.subscribe()
    }

    /// The socket addresses this device listens on, told to each device it meets so it can be reached
    /// where discovery is blocked.
    pub fn set_addresses(&self, addresses: Vec<String>) {
        *lock(&self.inner.addresses) = addresses;
    }

    /// What paired devices list this device as from the next hello on; running sessions keep the
    /// name they said hello with.
    pub fn set_name(&self, name: impl Into<String>) {
        *lock(&self.inner.name) = name.into();
    }

    /// Call after every change the app makes to the document: each session pushes it.
    pub fn local_change(&self) {
        self.inner.changes.send_replace(());
    }

    /// What sync does from now on. A receiver too slow to keep up gets `RecvError::Lagged`: it
    /// missed events, so it refreshes everything as for a merge.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<SyncEvent> {
        self.inner.events.subscribe()
    }

    /// Unpairs `peer`: forgotten in `device.json`, refused from now on, and a session with it that
    /// is running ends. Unpairing every device is how this one leaves its group before joining
    /// another.
    pub async fn unpair(&self, peer: PublicKey) -> Result<(), SyncError> {
        self.with_device(move |device| device.forget_paired(&peer.0))
            .await?;
        self.inner.changes.send_replace(());
        Ok(())
    }

    /// Calls the paired device `peer` over `read`/`write`; refused unless it is paired here.
    pub async fn connect<R: FrameRead, W: FrameWrite>(
        &self,
        read: R,
        write: W,
        peer: PublicKey,
    ) -> Result<Session<R, W>, SyncError> {
        if !self.is_paired(peer) {
            return Err(SyncError::UnknownDevice(peer));
        }
        let opened = within(open_session(&self.inner.identity, peer, read, write)).await?;
        self.start_session(opened, false).await
    }

    /// Answers an incoming connection: a session from a paired device, or, while `pairing` is open,
    /// a device pairing with this one; this device's document is then the one the other adopts, sent
    /// by the session, so run it at once: the joining side's [`Engine::join`] returns only after.
    /// Refused at once while [`MAX_CONNECTING`] others are still connecting.
    pub async fn accept<R: FrameRead, W: FrameWrite>(
        &self,
        mut read: R,
        write: W,
        pairing: Option<&PairingWindow>,
    ) -> Result<Session<R, W>, SyncError> {
        let _connecting = Arc::clone(&self.inner.connecting)
            .try_acquire_owned()
            .map_err(|_| SyncError::Busy)?;
        let (purpose, rest) = within(read_prelude(&mut read)).await?;
        if purpose == Purpose::Session {
            let paired = self.paired_keys();
            let opened = within(accept_session(&self.inner.identity, &paired, read, write)).await?;
            return self.start_session(opened, true).await;
        }
        let window = pairing.ok_or(SyncError::PairingClosed)?;
        let mut opened = within(accept_pairing(
            &self.inner.identity,
            window,
            purpose,
            &rest,
            read,
            write,
        ))
        .await?;
        let engine = self.clone();
        let (document, heads) = self
            .with_store(move |store| {
                engine.run_before_pairing(store);
                let document = store.prepare_to_share()?;
                Ok::<_, SyncError>((document, store.heads()))
            })
            .await??;
        let ours = self.hello(Some(document.clone()), &heads);
        let theirs = within(say_hello(&mut opened, &ours, true)).await?;
        let peer = paired_device(opened.peer, theirs);
        self.remember(peer.clone()).await?;
        Ok(Session::new(
            self.clone(),
            opened,
            peer,
            State::new(),
            document,
        ))
    }

    /// Pairs with the device that showed `join`, adopts its document (this device's own types and
    /// events copied in), and remembers it; tells [`SyncEvent::Merged`], as the whole document
    /// changed. The session then goes on as any other. Refused while this device is paired with
    /// others (it would take them along into a document they do not hold), or while `device.json`
    /// is refused, as whether it is cannot be known.
    pub async fn join<R: FrameRead, W: FrameWrite>(
        &self,
        read: R,
        write: W,
        join: Join,
    ) -> Result<Session<R, W>, SyncError> {
        self.check_alone()?;
        let (mut opened, theirs) = within(async {
            let mut opened = join_pairing(&self.inner.identity, &join, read, write).await?;
            // The showing device closes without a hello when the code was wrong.
            match receive_hello(&mut opened.opener).await {
                Err(SyncError::Closed) => Err(SyncError::PairingRefused),
                Ok(theirs) => Ok((opened, theirs)),
                Err(error) => Err(error),
            }
        })
        .await?;
        let (document, heads) = self.document_state().await?;
        let ours = self.hello(document, &heads);
        within(opened.sealer.send(&wire::hello(&ours)?)).await?;
        let target = theirs.heads()?;
        let (adopted, state) = receive_document(&mut opened, target).await?;
        let engine = self.clone();
        let document = self
            .with_store(move |store| {
                // Paired meanwhile through another connection: adopting would switch it too.
                engine.check_alone()?;
                engine.run_before_pairing(store);
                store.adopt(adopted)?;
                store.document_id()?.ok_or(SyncError::DifferentCalendar)
            })
            .await??;
        let peer = paired_device(opened.peer, theirs);
        self.remember(peer.clone()).await?;
        self.local_change();
        self.tell(SyncEvent::Merged {
            peer: PublicKey(peer.key),
        });
        Ok(Session::new(self.clone(), opened, peer, state, document))
    }

    /// Refuses to join a group while this device may be in one.
    fn check_alone(&self) -> Result<(), SyncError> {
        let paired = lock(&self.inner.paired);
        if paired.refused || !paired.keys.is_empty() {
            return Err(SyncError::AlreadyPaired);
        }
        Ok(())
    }

    /// The id the document is shared under, and its heads.
    async fn document_state(&self) -> Result<(Option<String>, Vec<ChangeHash>), SyncError> {
        self.with_store(|store| Ok::<_, SyncError>((store.document_id()?, store.heads())))
            .await?
    }

    /// Says hello (the answering side first), and goes on only when both hold the same document
    /// and the other device is still paired; its name and addresses are updated, never added.
    async fn start_session<R: FrameRead, W: FrameWrite>(
        &self,
        mut opened: Opened<R, W>,
        answering: bool,
    ) -> Result<Session<R, W>, SyncError> {
        let (document, heads) = self.document_state().await?;
        let ours = self.hello(document.clone(), &heads);
        let theirs = within(say_hello(&mut opened, &ours, answering)).await?;
        let Some(document) = document.filter(|ours| theirs.document.as_ref() == Some(ours)) else {
            return Err(SyncError::DifferentCalendar);
        };
        let peer = paired_device(opened.peer, theirs);
        let update = peer.clone();
        if !self
            .with_device(move |device| device.update_paired(update))
            .await?
        {
            return Err(SyncError::UnknownDevice(opened.peer));
        }
        Ok(Session::new(
            self.clone(),
            opened,
            peer,
            State::new(),
            document,
        ))
    }

    fn hello(&self, document: Option<String>, heads: &[ChangeHash]) -> Hello {
        Hello {
            name: lock(&self.inner.name).clone(),
            document,
            heads: heads.iter().map(ToString::to_string).collect(),
            addresses: lock(&self.inner.addresses).clone(),
        }
    }

    fn paired_keys(&self) -> Vec<PublicKey> {
        lock(&self.inner.paired).keys.clone()
    }

    pub(crate) fn is_paired(&self, peer: PublicKey) -> bool {
        lock(&self.inner.paired).keys.contains(&peer)
    }

    async fn remember(&self, peer: PairedDevice) -> Result<(), SyncError> {
        self.with_device(move |device| device.remember_paired(peer))
            .await
    }

    /// Runs `work` on `device.json` on a blocking thread, then notes which devices are paired
    /// before letting go of it.
    async fn with_device<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Device) -> Result<T, caldr_store::DeviceError> + Send + 'static,
    ) -> Result<T, SyncError> {
        let engine = self.clone();
        blocking(move || {
            let mut device = lock(&engine.inner.device);
            let done = work(&mut device);
            *lock(&engine.inner.paired) = Paired::of(&device);
            done
        })
        .await?
        .map_err(SyncError::from)
    }

    /// Runs `work` on the store on a blocking thread.
    pub(crate) async fn with_store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Store) -> T + Send + 'static,
    ) -> Result<T, SyncError> {
        let store = Arc::clone(&self.inner.store);
        blocking(move || work(&mut lock(&store))).await
    }

    pub(crate) fn changes(&self) -> watch::Receiver<()> {
        self.inner.changes.subscribe()
    }

    pub(crate) fn tell(&self, event: SyncEvent) {
        // Nobody listening is fine.
        let _ = self.inner.events.send(event);
    }
}

/// `work`, refused as [`SyncError::TimedOut`] when the other device takes longer than
/// [`HANDSHAKE_TIMEOUT`].
async fn within<T, E: Into<SyncError>>(
    work: impl Future<Output = Result<T, E>>,
) -> Result<T, SyncError> {
    timeout(HANDSHAKE_TIMEOUT, work)
        .await
        .map_err(|_| SyncError::TimedOut)?
        .map_err(Into::into)
}

/// Sends `ours` and receives the other device's hello, the answering side first.
async fn say_hello<R: FrameRead, W: FrameWrite>(
    opened: &mut Opened<R, W>,
    ours: &Hello,
    answering: bool,
) -> Result<Hello, SyncError> {
    let Opened { opener, sealer, .. } = opened;
    if answering {
        send_hello(sealer, ours).await?;
        receive_hello(opener).await
    } else {
        let theirs = receive_hello(opener).await?;
        send_hello(sealer, ours).await?;
        Ok(theirs)
    }
}

async fn send_hello<W: FrameWrite>(sealer: &mut Sealer<W>, hello: &Hello) -> Result<(), SyncError> {
    sealer.send(&wire::hello(hello)?).await
}

async fn receive_hello<R: FrameRead>(opener: &mut Opener<R>) -> Result<Hello, SyncError> {
    let bytes = opener.receive().await?.ok_or(SyncError::Closed)?;
    match wire::decode(&bytes)? {
        Incoming::Hello(hello) => Ok(hello),
        _ => Err(SyncError::Protocol("a message before hello".to_owned())),
    }
}

fn paired_device(key: PublicKey, hello: Hello) -> PairedDevice {
    PairedDevice {
        key: key.0,
        name: hello.name,
        addresses: hello.addresses,
    }
}

pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, SyncError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| SyncError::Worker)
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
