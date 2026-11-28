//! Copies of the backups over a session: the backup device the calendar names sends each backup it
//! makes, and on connecting the ones the other device lacks among its newest, to every paired device
//! that keeps copies. The backup files themselves are the app's ([`Copies`]); this module carries
//! them, as `wire`'s messages `3` (what a device holds), `4` (a part of a copy) and `5` (how much
//! of it arrived). The receiving side is here, the sending side in `sending`.
//!
//! A copy is sent in parts of at most [`COPY_PART`](crate::wire::COPY_PART) bytes, and the
//! session's writer puts any sync message first, before the next part. The receiving side says how
//! much of the copy it took after each part, and at most four parts go out ahead of what it took:
//! otherwise the parts would fill the connection's buffers (megabytes on a fast link) and a
//! calendar change written after them would wait until the other device had read them all. The
//! folder is read and written on tasks of their own, so calendar sync never waits on it.
//!
//! A paired device is not trusted to be well formed: a copy is taken only from the device the
//! calendar names as backup device, only while this device keeps copies, at most [`MAX_COPIES`]
//! per session and one more each hour it runs, each no larger than [`Copies::max_size`]; the app
//! refuses names that are not a backup's, files that are not age files, and never writes over a
//! file. Each refusal is told ([`SyncEvent::CopyRefused`]), [`TOLD_REFUSALS`] per session at most,
//! and the session goes on. The receiving side has no stall timer: a copy may sit half received
//! until the session ends, holding at most [`Copies::max_size`] bytes for it, which is accepted
//! because only the backup device can begin one.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::SyncError;
use crate::engine::{Engine, SyncEvent, blocking};
use crate::identity::PublicKey;
use crate::wire::{Part, Taken};

mod sending;

pub(crate) use sending::{Done, Sending, Theirs};
#[cfg(test)]
pub(crate) use sending::{DoneSender, Plan};

/// Copies a session takes at first: twice the backups a backup device keeps, enough for a device
/// that missed all of them.
pub const MAX_COPIES: usize = 28;
/// After those, one more copy each this long a session runs: a backup device makes one a day.
pub const MORE_COPIES_EVERY: Duration = Duration::from_hours(1);
/// How long parts may wait on the other device to say it took them before the copy is dropped: a
/// device that stalls cannot hold the next copies back for the rest of the session.
pub const COPY_STALL: Duration = Duration::from_secs(30);
/// Refusals a session tells; after them one saying the rest are not, then none: a device sending
/// nothing but bad copies cannot flood the log or the events' channel.
pub const TOLD_REFUSALS: usize = 16;
/// The longest reason a refusal tells, in bytes: the rest is cut.
const MAX_REASON: usize = 200;

/// The backup files, as the app keeps them in this device's backup folder. Its answers are read
/// on blocking threads; errors are sentences for the log.
pub trait Copies: Send + Sync {
    /// Whether this device keeps copies of the backup device's backups.
    fn keeping(&self) -> bool;
    /// The backups this device holds, by file name, newest first: copies, and backups it made.
    fn held(&self) -> Result<Vec<String>, String>;
    /// The backups a device keeping copies may have, oldest first: the backup device's newest.
    fn offered(&self) -> Result<Vec<String>, String>;
    /// The bytes of the backup `name`, to send.
    fn read(&self, name: &str) -> Result<Vec<u8>, String>;
    /// The largest copy taken, in bytes.
    fn max_size(&self) -> usize;
    /// Keeps `bytes`, a copy of the backup `name`; refused unless `name` is a backup's, the bytes
    /// an age file, and no file of that name exists.
    fn keep(&self, name: &str, bytes: &[u8]) -> Result<(), String>;
}

/// Why a copy was not kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyRefusal {
    /// The device sending it is not the one the calendar names as backup device.
    NotFromBackupDevice,
    /// This device does not keep copies.
    NotKeeping,
    /// More copies than a session takes.
    TooMany,
    TooLarge,
    /// Its parts did not read, came out of order, or stopped before the last.
    Unreadable(String),
    /// The backup folder refused it, or could not write it.
    Folder(String),
    /// [`TOLD_REFUSALS`] were told in this session: further ones are not.
    Quieted,
}

impl fmt::Display for CopyRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFromBackupDevice => write!(formatter, "it is not from the backup device"),
            Self::NotKeeping => write!(formatter, "this device does not keep copies"),
            Self::TooMany => write!(formatter, "too many copies in one session"),
            Self::TooLarge => write!(formatter, "larger than a backup can be"),
            Self::Unreadable(why) | Self::Folder(why) => write!(formatter, "{why}"),
            Self::Quieted => write!(formatter, "further refusals in this session are not told"),
        }
    }
}

/// A copy arriving, part by part.
struct Arriving {
    name: String,
    total: usize,
    received: usize,
    /// `None` while the parts of a refused copy go by.
    bytes: Option<Vec<u8>>,
}

/// Tells the backup device how much of a copy arrived: the session's writer sends it.
pub(crate) type Acked = Arc<dyn Fn(Taken) + Send + Sync>;

/// Tells what became of the copies one side of a session handles, within a budget: [`TOLD_REFUSALS`]
/// refusals or failures, then one saying the rest are not told, then none.
#[derive(Clone)]
pub(crate) struct Teller {
    engine: Engine,
    peer: PublicKey,
    told: Arc<AtomicUsize>,
}

impl Teller {
    pub(crate) fn new(engine: Engine, peer: PublicKey) -> Self {
        Self {
            engine,
            peer,
            told: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Whether the next event is within the budget (`Some(true)`), the one saying the rest are not
    /// told (`Some(false)`), or past it.
    fn next(&self) -> Option<bool> {
        match self.told.fetch_add(1, Ordering::SeqCst) {
            told if told < TOLD_REFUSALS => Some(true),
            TOLD_REFUSALS => Some(false),
            _ => None,
        }
    }

    fn refuse(&self, name: &str, why: CopyRefusal) {
        let (name, why) = match self.next() {
            Some(true) => (name.to_owned(), cut(why)),
            Some(false) => (String::new(), CopyRefusal::Quieted),
            None => return,
        };
        self.engine.tell(SyncEvent::CopyRefused {
            peer: self.peer,
            name,
            why,
        });
    }

    /// Copies with the other device went wrong on this side: the folder, or a copy dropped.
    pub(crate) fn fail(&self, why: String) {
        let why = match self.next() {
            Some(true) => shortened(why),
            Some(false) => "further failures with copies in this session are not told".to_owned(),
            None => return,
        };
        self.engine.tell(SyncEvent::CopyFailed {
            peer: self.peer,
            why,
        });
    }
}

/// `reason` cut to [`MAX_REASON`] bytes: a folder's or a decoder's error may quote what the other
/// device sent.
fn shortened(mut reason: String) -> String {
    if reason.len() > MAX_REASON {
        let end = (0..=MAX_REASON)
            .rev()
            .find(|&at| reason.is_char_boundary(at))
            .unwrap_or(0);
        reason.truncate(end);
        reason.push('…');
    }
    reason
}

/// `why` with its reason [`shortened`].
fn cut(why: CopyRefusal) -> CopyRefusal {
    match why {
        CopyRefusal::Unreadable(reason) => CopyRefusal::Unreadable(shortened(reason)),
        CopyRefusal::Folder(reason) => CopyRefusal::Folder(shortened(reason)),
        other => other,
    }
}

/// The copies a session's reader receives.
pub(crate) struct Receiving {
    engine: Engine,
    teller: Teller,
    started: Instant,
    taken: usize,
    arriving: Option<Arriving>,
    /// The copy last whole, checked and written on a task of its own while the reader goes on;
    /// stopped when the session ends.
    keeping: Option<JoinHandle<()>>,
    acked: Acked,
}

impl Drop for Receiving {
    fn drop(&mut self) {
        if let Some(keeping) = &self.keeping {
            keeping.abort();
        }
    }
}

impl Receiving {
    pub(crate) fn new(engine: Engine, peer: PublicKey, acked: Acked) -> Self {
        Self {
            teller: Teller::new(engine.clone(), peer),
            engine,
            started: Instant::now(),
            taken: 0,
            arriving: None,
            keeping: None,
            acked,
        }
    }

    /// Takes a part of a copy; once its last part is in, the copy is kept or refused on a task of
    /// its own, which then says so ([`Acked`]). Answers what to tell the backup device meanwhile:
    /// how much of the copy arrived, or that it is refused and need not come.
    pub(crate) async fn part(&mut self, part: Part) -> Result<Option<Taken>, SyncError> {
        if part.offset == 0 {
            if let Some(cut) = self
                .arriving
                .take()
                .filter(|arriving| arriving.bytes.is_some())
            {
                self.teller.refuse(
                    &cut.name,
                    CopyRefusal::Unreadable("a copy cut short".to_owned()),
                );
            }
            let bytes = match self.admit(&part).await? {
                Ok(()) => Some(Vec::with_capacity(part.total)),
                Err(why) => {
                    self.teller.refuse(&part.name, why);
                    None
                }
            };
            self.arriving = Some(Arriving {
                name: part.name.clone(),
                total: part.total,
                received: 0,
                bytes,
            });
        }
        let Some(mut arriving) = self.arriving.take() else {
            self.teller
                .refuse(&part.name, unreadable("a part of a copy never begun"));
            return Ok(None);
        };
        let fits = arriving.name == part.name
            && arriving.total == part.total
            && arriving.received == part.offset
            && part.offset.saturating_add(part.bytes.len()) <= part.total;
        if !fits {
            // The rest of it goes by unkept, and unsaid.
            if arriving.bytes.take().is_some() {
                self.teller
                    .refuse(&arriving.name, unreadable("a part of a copy out of place"));
            }
            let refused = Taken::refused(&arriving.name);
            self.arriving = Some(arriving);
            return Ok(Some(refused));
        }
        arriving.received += part.bytes.len();
        let Some(bytes) = &mut arriving.bytes else {
            let refused = Taken::refused(&arriving.name);
            if arriving.received < arriving.total {
                self.arriving = Some(arriving);
            }
            return Ok(Some(refused));
        };
        bytes.extend_from_slice(&part.bytes);
        if arriving.received < arriving.total {
            let taken = Taken {
                name: arriving.name.clone(),
                received: Some(arriving.received),
            };
            self.arriving = Some(arriving);
            return Ok(Some(taken));
        }
        let Some(bytes) = arriving.bytes else {
            return Ok(None);
        };
        Ok(self.keep(arriving.name, arriving.total, bytes))
    }

    /// A message about copies that did not read.
    pub(crate) fn unreadable(&mut self, why: String) {
        self.arriving = None;
        self.teller.refuse("", CopyRefusal::Unreadable(why));
    }

    /// Waits until the copy last whole is kept or refused.
    #[cfg(test)]
    pub(crate) async fn settled(&mut self) {
        if let Some(keeping) = self.keeping.take() {
            keeping.await.unwrap();
        }
    }

    /// Whether a copy of `part.total` bytes may begin now.
    async fn admit(&mut self, part: &Part) -> Result<Result<(), CopyRefusal>, SyncError> {
        let allowed = MAX_COPIES.saturating_add(
            usize::try_from(self.started.elapsed().as_secs() / MORE_COPIES_EVERY.as_secs())
                .unwrap_or(usize::MAX),
        );
        if self.taken >= allowed {
            return Ok(Err(CopyRefusal::TooMany));
        }
        self.taken += 1;
        if let Err(why) = trusted(&self.engine, self.teller.peer).await? {
            return Ok(Err(why));
        }
        let Some(copies) = self.engine.copies() else {
            return Ok(Err(CopyRefusal::NotKeeping));
        };
        if part.total > copies.max_size() {
            return Ok(Err(CopyRefusal::TooLarge));
        }
        Ok(Ok(()))
    }

    /// Keeps a whole copy on a task of its own, asking again whether it may: the calendar may have
    /// changed meanwhile. The backup device sends the next copy only once this one is acked, so a
    /// copy whole while the one before is still being written is refused (answered at once), never
    /// waited for: the reader goes on with calendar sync.
    fn keep(&mut self, name: String, total: usize, bytes: Vec<u8>) -> Option<Taken> {
        if self
            .keeping
            .as_ref()
            .is_some_and(|earlier| !earlier.is_finished())
        {
            self.teller.refuse(
                &name,
                unreadable("a copy sent before the one before it was written"),
            );
            return Some(Taken::refused(&name));
        }
        let (engine, teller, acked) =
            (self.engine.clone(), self.teller.clone(), self.acked.clone());
        self.keeping = Some(tokio::spawn(async move {
            let kept = match keep_whole(&engine, &teller, &name, bytes).await {
                Ok(kept) => kept,
                Err(error) => {
                    teller.refuse(&name, CopyRefusal::Folder(error.to_string()));
                    false
                }
            };
            acked(if kept {
                Taken {
                    name,
                    received: Some(total),
                }
            } else {
                Taken::refused(&name)
            });
        }));
        None
    }
}

/// Keeps `bytes`, the copy `name`, when the other device may still send it; answers whether it
/// was kept, refusals told.
async fn keep_whole(
    engine: &Engine,
    teller: &Teller,
    name: &str,
    bytes: Vec<u8>,
) -> Result<bool, SyncError> {
    if let Err(why) = trusted(engine, teller.peer).await? {
        teller.refuse(name, why);
        return Ok(false);
    }
    let Some(copies) = engine.copies() else {
        teller.refuse(name, CopyRefusal::NotKeeping);
        return Ok(false);
    };
    let kept = {
        let name = name.to_owned();
        blocking(move || copies.keep(&name, &bytes)).await?
    };
    if let Err(why) = kept {
        teller.refuse(name, CopyRefusal::Folder(why));
        return Ok(false);
    }
    engine.tell(SyncEvent::CopyKept {
        peer: teller.peer,
        name: name.to_owned(),
    });
    // Every session says again what this device holds.
    engine.copies_changed();
    Ok(true)
}

/// Whether `peer` may send copies here: the calendar names it as backup device, and this device
/// keeps copies.
async fn trusted(engine: &Engine, peer: PublicKey) -> Result<Result<(), CopyRefusal>, SyncError> {
    if !engine.is_paired(peer) {
        return Ok(Err(CopyRefusal::NotFromBackupDevice));
    }
    let peer = peer.to_string();
    let copies = engine.copies();
    engine
        .with_store(move |store| -> Result<Result<(), CopyRefusal>, SyncError> {
            if store.backup_device()?.as_deref() != Some(peer.as_str()) {
                return Ok(Err(CopyRefusal::NotFromBackupDevice));
            }
            if !copies.is_some_and(|copies| copies.keeping()) {
                return Ok(Err(CopyRefusal::NotKeeping));
            }
            Ok(Ok(()))
        })
        .await?
}

fn unreadable(why: &str) -> CopyRefusal {
    CopyRefusal::Unreadable(why.to_owned())
}

/// The app's [`Copies`], shared.
pub(crate) type SharedCopies = Arc<dyn Copies>;

#[cfg(test)]
mod tests;
