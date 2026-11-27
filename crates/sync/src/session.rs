//! A session with one paired device, after hello: the Automerge sync protocol until both hold the same
//! document, then a push whenever the document changes, here or through another session, until the
//! other side closes or is unpaired.
//!
//! Reading and writing run apart and never wait on each other: the reader merges each message as it
//! arrives, the writer sends what the document and the sync state call for. When both devices push
//! large messages at once, each keeps reading while it writes, so neither stalls the other. A peer
//! sending faster than this device merges is slowed by the transport, as the reader takes the next
//! message only after merging the last.
//!
//! Each step on the store first checks the other device is still paired and the document is still
//! the one agreed at hello: when this device adopts another document (pairing into another group), a
//! session with the old group ends before anything crosses between the two.

use std::sync::{Arc, Mutex};

use automerge::sync::State;
use caldr_store::{PairedDevice, Store};
use tokio::sync::Notify;

use crate::SyncError;
use crate::channel::{Opener, Sealer};
use crate::engine::{Engine, SyncEvent, blocking, lock};
use crate::handshakes::Opened;
use crate::identity::PublicKey;
use crate::transport::{FrameRead, FrameWrite};
use crate::wire::{self, Incoming};

/// A session ready to run; see [`Session::run`].
pub struct Session<R, W> {
    engine: Engine,
    opener: Opener<R>,
    sealer: Sealer<W>,
    peer: PairedDevice,
    state: State,
    /// The document both sides held at hello.
    document: String,
}

/// What the reader and the writer share, only ever used under the store's lock.
struct Progress {
    state: State,
    /// Whether both held the same document when last looked at.
    in_sync: bool,
}

/// What both halves of a running session know.
#[derive(Clone)]
struct Context {
    engine: Engine,
    peer: PublicKey,
    document: Arc<str>,
    progress: Arc<Mutex<Progress>>,
    /// Told by the reader after each message: the writer may owe an answer.
    answer: Arc<Notify>,
}

impl<R: FrameRead, W: FrameWrite> Session<R, W> {
    pub(crate) fn new(
        engine: Engine,
        opened: Opened<R, W>,
        peer: PairedDevice,
        state: State,
        document: String,
    ) -> Self {
        Self {
            engine,
            opener: opened.opener,
            sealer: opened.sealer,
            peer,
            state,
            document,
        }
    }

    /// The device at the other end, as it introduced itself.
    #[must_use]
    pub fn peer(&self) -> &PairedDevice {
        &self.peer
    }

    /// Syncs until the other side closes (`Ok`), the other device is unpaired, or something fails.
    /// Dropping the future ends the session; a merge already under way still finishes, saves and
    /// is announced.
    pub async fn run(self) -> Result<(), SyncError> {
        let context = Context {
            engine: self.engine,
            peer: PublicKey(self.peer.key),
            document: self.document.into(),
            progress: Arc::new(Mutex::new(Progress {
                state: self.state,
                in_sync: false,
            })),
            answer: Arc::new(Notify::new()),
        };
        tokio::select! {
            read = read(context.clone(), self.opener) => read,
            written = write(context, self.sealer) => written,
        }
    }
}

/// Merges each message as it arrives, until the other side closes.
async fn read<R: FrameRead>(context: Context, mut opener: Opener<R>) -> Result<(), SyncError> {
    while let Some(bytes) = opener.receive().await? {
        let Incoming::Sync(message) = blocking(move || wire::decode(&bytes)).await?? else {
            return Err(SyncError::Protocol("a second hello".to_owned()));
        };
        let now = context.clone();
        let became_in_sync = context
            .engine
            .with_store(move |store| {
                now.check(store)?;
                let mut progress = lock(&now.progress);
                let merged = store.receive_sync_message(&mut progress.state, message)?;
                if merged {
                    // Here, not after the await: a dropped session still tells.
                    now.engine.local_change();
                    now.engine.tell(SyncEvent::Merged { peer: now.peer });
                }
                let in_sync = store.is_in_sync_with(&progress.state);
                let became = in_sync && !progress.in_sync;
                progress.in_sync = in_sync;
                Ok::<_, SyncError>(became)
            })
            .await??;
        if became_in_sync {
            context
                .engine
                .tell(SyncEvent::InSync { peer: context.peer });
        }
        context.answer.notify_one();
    }
    Ok(())
}

/// Sends what the sync state calls for, then waits for the document to change or a message to
/// arrive, until the other device is unpaired.
async fn write<W: FrameWrite>(context: Context, mut sealer: Sealer<W>) -> Result<(), SyncError> {
    let mut wake = context.engine.changes();
    loop {
        if !context.engine.is_paired(context.peer) {
            return Err(SyncError::UnknownDevice(context.peer));
        }
        wake.borrow_and_update();
        let now = context.clone();
        let message = context
            .engine
            .with_store(move |store| {
                now.check(store)?;
                let mut progress = lock(&now.progress);
                let message = store.sync_message(&mut progress.state);
                if !store.is_in_sync_with(&progress.state) {
                    progress.in_sync = false;
                }
                Ok::<_, SyncError>(message)
            })
            .await??;
        if let Some(message) = message {
            sealer.send(&wire::sync(message)).await?;
            continue;
        }
        tokio::select! {
            () = context.answer.notified() => {}
            woken = wake.changed() => {
                if woken.is_err() {
                    return Ok(());
                }
            }
        }
    }
}

impl Context {
    /// Refuses work for a device no longer paired, or on a document other than the one agreed at
    /// hello.
    fn check(&self, store: &Store) -> Result<(), SyncError> {
        if !self.engine.is_paired(self.peer) {
            return Err(SyncError::UnknownDevice(self.peer));
        }
        if store.document_id()?.as_deref() == Some(&*self.document) {
            Ok(())
        } else {
            Err(SyncError::DifferentCalendar)
        }
    }
}
