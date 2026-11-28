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
use tokio::sync::{Notify, mpsc};
use tokio::time::Instant;

use crate::SyncError;
use crate::channel::{Opener, Sealer};
use crate::copies::{Done, Receiving, Sending, Theirs};
use crate::engine::{Engine, SyncEvent, blocking, lock};
use crate::handshakes::Opened;
use crate::identity::PublicKey;
use crate::transport::{FrameRead, FrameWrite};
use crate::wire::{self, Incoming, Taken};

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
    /// What the other device last said about copies of the backups.
    theirs: Arc<Mutex<Theirs>>,
    /// How much of a copy arrived, for the writer to tell the other device.
    owed: Arc<Mutex<Option<Taken>>>,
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
            theirs: Arc::new(Mutex::new(Theirs::default())),
            owed: Arc::new(Mutex::new(None)),
        };
        tokio::select! {
            read = read(context.clone(), self.opener) => read,
            written = write(context, self.sealer) => written,
        }
    }
}

/// Merges each message as it arrives, until the other side closes; takes copies of the backups
/// (see `copies`) between them.
async fn read<R: FrameRead>(context: Context, mut opener: Opener<R>) -> Result<(), SyncError> {
    let acked = {
        let (owed, answer) = (context.owed.clone(), context.answer.clone());
        Arc::new(move |taken: Taken| {
            *lock(&owed) = Some(taken);
            answer.notify_one();
        })
    };
    let mut receiving = Receiving::new(context.engine.clone(), context.peer, acked);
    while let Some(bytes) = opener.receive().await? {
        let message = match blocking(move || wire::decode(&bytes)).await?? {
            Incoming::Sync(message) => message,
            Incoming::Held(held) => {
                lock(&context.theirs).hear(held);
                context.answer.notify_one();
                continue;
            }
            Incoming::Taken(taken) => {
                lock(&context.theirs).taken = Some(taken);
                context.answer.notify_one();
                continue;
            }
            Incoming::Part(part) => {
                if let Some(taken) = receiving.part(part).await? {
                    *lock(&context.owed) = Some(taken);
                    context.answer.notify_one();
                }
                continue;
            }
            Incoming::BadCopy(why) => {
                receiving.unreadable(why);
                continue;
            }
            Incoming::Hello(_) => return Err(SyncError::Protocol("a second hello".to_owned())),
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

/// Sends how much of a copy arrived, what the sync state calls for, then what this device holds of
/// the backups and a part of a copy the other lacks, each only while no sync message waits; then
/// waits for the document or the backups to change or a message to arrive, until the other device
/// is unpaired.
async fn write<W: FrameWrite>(context: Context, mut sealer: Sealer<W>) -> Result<(), SyncError> {
    let mut wake = context.engine.changes();
    let mut copies_wake = context.engine.copies_watch();
    // At first, then whenever the backups changed: `changed` below marks the change as seen.
    let mut backups_changed = true;
    let mut sending = Sending::new(context.engine.clone(), context.peer);
    // What the tasks started for copies (listing and reading the folder) answer.
    let (done, mut answers) = mpsc::unbounded_channel();
    let mut answered: Option<Done> = None;
    loop {
        if !context.engine.is_paired(context.peer) {
            return Err(SyncError::UnknownDevice(context.peer));
        }
        let owed = lock(&context.owed).take();
        if let Some(taken) = owed {
            sealer.send(&wire::taken(&taken)).await?;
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
        if let Some(answer) = answered.take().or_else(|| answers.try_recv().ok()) {
            match answer {
                Done::Planned(plan) => {
                    if let Some(say) = sending.follow(plan?) {
                        sealer.send(&wire::held(&say)?).await?;
                    }
                }
                Done::Read { name, read } => {
                    sending.loaded(name, read);
                }
            }
            continue;
        }
        if !sending.planning() {
            // What the other device holds matters to the backup device alone.
            let theirs_changed =
                std::mem::take(&mut lock(&context.theirs).changed) && sending.backing_up();
            let copies_changed =
                std::mem::take(&mut backups_changed) || copies_wake.has_changed().unwrap_or(false);
            if copies_changed || theirs_changed {
                copies_wake.borrow_and_update();
                let theirs = lock(&context.theirs).held.clone();
                sending.start_plan(theirs, copies_changed, &done);
            }
        }
        let taken = lock(&context.theirs).taken.take();
        if let Some(taken) = taken {
            sending.heard(&taken);
        }
        if let Some(part) = sending.next_part(&done) {
            sealer.send(&part).await?;
            continue;
        }
        // A copy waiting on the other device is looked at again once it would count as stalled.
        let stalls_at = sending.stalls_at();
        tokio::select! {
            () = context.answer.notified() => {}
            () = tokio::time::sleep_until(stalls_at.unwrap_or_else(Instant::now)), if stalls_at.is_some() => {}
            answer = answers.recv() => answered = answer,
            woken = wake.changed() => {
                if woken.is_err() {
                    return Ok(());
                }
            }
            woken = copies_wake.changed() => {
                if woken.is_err() {
                    return Ok(());
                }
                backups_changed = true;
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
