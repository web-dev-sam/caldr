//! The sending side of copies: what this device holds, said to the other device, and on the backup
//! device the copies the other device lacks, part by part. The folder is listed and read on tasks
//! of their own, whose answers come back to the session's writer as [`Done`]. What goes wrong is
//! told within the connection's budget ([`Teller`]).

use std::collections::{HashSet, VecDeque};

use tokio::sync::mpsc;
use tokio::time::Instant;

use super::{COPY_STALL, Teller};
use crate::SyncError;
use crate::engine::{Engine, blocking};
use crate::identity::PublicKey;
use crate::wire::{self, COPY_PART, Held, MAX_COPY_NAME, MAX_HELD, Taken};

/// The bytes of a copy sent and not yet taken by the other device: four parts.
const IN_FLIGHT: usize = 4 * COPY_PART;

/// A copy going out, part by part.
pub(super) struct Outgoing {
    pub(super) name: String,
    bytes: Vec<u8>,
    sent: usize,
    /// How much of it the other device said it took.
    taken: usize,
    /// When it last took more, or the copy began.
    heard_at: Instant,
}

/// What a task the writer started answers.
pub(crate) enum Done {
    Planned(Result<Plan, SyncError>),
    Read {
        name: String,
        read: Result<Vec<u8>, String>,
    },
}

/// Where those answers go: the session's writer.
pub(crate) type DoneSender = mpsc::UnboundedSender<Done>;

/// What a session's writer sends about copies: what this device holds, and on the backup device
/// the copies the other device lacks.
pub(crate) struct Sending {
    engine: Engine,
    teller: Teller,
    /// What this device last said it holds; until then, that it keeps none.
    said: Held,
    /// Copies sent in this session, kept or not: none goes twice.
    sent: HashSet<String>,
    queue: VecDeque<String>,
    pub(super) outgoing: Option<Outgoing>,
    /// Whether this device was the backup device when last planned: only then does what the
    /// other device holds matter.
    backing_up: bool,
    /// The backups the folder offers, as last listed (none when listing failed); listed again
    /// only once the backups changed here, never because of what the other device said.
    offered: Option<Vec<String>>,
    planning: bool,
    pub(super) reading: bool,
}

/// What a session's writer does about copies, as worked out from the calendar and the folder.
pub(crate) struct Plan {
    /// What this device holds now.
    pub(crate) say: Held,
    /// The copies the other device lacks, oldest first.
    pub(crate) offer: Vec<String>,
    pub(crate) backing_up: bool,
    /// The backups the folder offers, when listed.
    pub(crate) offered: Option<Vec<String>>,
}

impl Sending {
    pub(crate) fn new(engine: Engine, peer: PublicKey) -> Self {
        Self {
            teller: Teller::new(engine.clone(), peer),
            engine,
            said: Held::default(),
            sent: HashSet::new(),
            queue: VecDeque::new(),
            outgoing: None,
            backing_up: false,
            offered: None,
            planning: false,
            reading: false,
        }
    }

    /// Whether a plan is being worked out: the writer starts no other meanwhile.
    pub(crate) fn planning(&self) -> bool {
        self.planning
    }

    /// Whether what the other device holds calls for a new plan: on the backup device only.
    pub(crate) fn backing_up(&self) -> bool {
        self.backing_up
    }

    /// Works out on a task of its own what to say and send, now that the folder, this device's
    /// choice or what the other device holds (`theirs`) may have changed; `backups_changed`
    /// lists the folder again.
    pub(crate) fn start_plan(
        &mut self,
        theirs: Option<Vec<String>>,
        backups_changed: bool,
        done: &DoneSender,
    ) {
        if backups_changed {
            self.offered = None;
        }
        self.planning = true;
        let (engine, teller, offered, done) = (
            self.engine.clone(),
            self.teller.clone(),
            self.offered.clone(),
            done.clone(),
        );
        tokio::spawn(async move {
            let plan = plan(&engine, teller, theirs, offered).await;
            // A session that ended has nobody to tell.
            let _ = done.send(Done::Planned(plan));
        });
    }

    /// Takes `plan` in: answers what this device holds when it changed, to be said.
    pub(crate) fn follow(&mut self, plan: Plan) -> Option<Held> {
        self.planning = false;
        self.backing_up = plan.backing_up;
        self.offered = plan.offered;
        let under_way = self
            .outgoing
            .as_ref()
            .map(|outgoing| outgoing.name.as_str());
        self.queue = plan
            .offer
            .into_iter()
            .filter(|name| !self.sent.contains(name) && Some(name.as_str()) != under_way)
            .collect();
        (plan.say != self.said).then(|| {
            self.said = plan.say.clone();
            plan.say
        })
    }

    /// The other device took `taken` of a copy, or refused it.
    pub(crate) fn heard(&mut self, taken: &Taken) {
        let Some(outgoing) = &mut self.outgoing else {
            return;
        };
        if outgoing.name != taken.name {
            return;
        }
        let before = outgoing.taken;
        match taken.received {
            Some(received) => outgoing.taken = outgoing.taken.max(received.min(outgoing.sent)),
            None => outgoing.taken = outgoing.bytes.len(),
        }
        if outgoing.taken > before {
            outgoing.heard_at = Instant::now();
        }
        if outgoing.taken == outgoing.bytes.len() {
            self.outgoing = None;
        }
    }

    /// When the copy under way counts as stalled: parts wait on the other device to say it took
    /// them, and it has said nothing for [`COPY_STALL`]. `None` while nothing waits.
    pub(crate) fn stalls_at(&self) -> Option<Instant> {
        let outgoing = self.outgoing.as_ref()?;
        let waiting =
            outgoing.sent == outgoing.bytes.len() || outgoing.sent - outgoing.taken >= IN_FLIGHT;
        waiting.then(|| outgoing.heard_at + COPY_STALL)
    }

    /// The next part to send; none while the next copy is read from the folder (on a task of its
    /// own, started here), or while [`IN_FLIGHT`] bytes of the copy are on their way, not yet
    /// taken. A copy the other device stalled on is dropped, told, and not sent again in this
    /// session; the session and the calendar's sync go on.
    pub(crate) fn next_part(&mut self, done: &DoneSender) -> Option<Vec<u8>> {
        if self.stalls_at().is_some_and(|at| Instant::now() >= at)
            && let Some(stalled) = self.outgoing.take()
        {
            self.teller.fail(format!(
                "the other device stopped taking {} for {} s, so it was dropped",
                stalled.name,
                COPY_STALL.as_secs()
            ));
        }
        let Some(outgoing) = &mut self.outgoing else {
            if !self.reading
                && let Some(name) = self.queue.pop_front()
                && let Some(copies) = self.engine.copies()
            {
                self.sent.insert(name.clone());
                self.reading = true;
                let done = done.clone();
                tokio::task::spawn_blocking(move || {
                    let read = copies.read(&name);
                    let _ = done.send(Done::Read { name, read });
                });
            }
            return None;
        };
        if outgoing.sent == outgoing.bytes.len() || outgoing.sent - outgoing.taken >= IN_FLIGHT {
            return None;
        }
        let end = outgoing.bytes.len().min(outgoing.sent + COPY_PART);
        let total = u32::try_from(outgoing.bytes.len()).unwrap_or(u32::MAX);
        let offset = u32::try_from(outgoing.sent).unwrap_or(u32::MAX);
        let part = wire::part(
            &outgoing.name,
            total,
            offset,
            &outgoing.bytes[outgoing.sent..end],
        );
        outgoing.sent = end;
        Some(part)
    }

    /// The copy `name` was read from the folder: it goes out next, or the failure is told.
    pub(crate) fn loaded(&mut self, name: String, read: Result<Vec<u8>, String>) {
        self.reading = false;
        match read {
            Ok(bytes) if !bytes.is_empty() && u32::try_from(bytes.len()).is_ok() => {
                self.outgoing = Some(Outgoing {
                    name,
                    bytes,
                    sent: 0,
                    taken: 0,
                    heard_at: Instant::now(),
                });
            }
            Ok(_) => self
                .teller
                .fail(format!("{name} is empty or too large to send")),
            Err(why) => self.teller.fail(why),
        }
    }
}

/// What to say and send: what this device holds when it keeps copies and is not the backup
/// device; on the backup device, the backups `offered` (listed when `None`) that `theirs` lacks.
/// A listing that fails counts as none offered, so it is not tried again until the backups change.
async fn plan(
    engine: &Engine,
    teller: Teller,
    theirs: Option<Vec<String>>,
    offered: Option<Vec<String>>,
) -> Result<Plan, SyncError> {
    let Some(copies) = engine.copies() else {
        return Ok(Plan {
            say: Held::default(),
            offer: Vec::new(),
            backing_up: false,
            offered: None,
        });
    };
    let me = engine.identity().public_key().to_string();
    let backing_up = engine
        .with_store(move |store| store.backup_device().map(|chosen| chosen == Some(me)))
        .await??;
    blocking(move || {
        let say = if !backing_up && copies.keeping() {
            match copies.held() {
                Ok(mut held) => {
                    held.retain(|name| name.len() <= MAX_COPY_NAME);
                    held.truncate(MAX_HELD);
                    Held {
                        keeping: true,
                        held,
                    }
                }
                Err(why) => {
                    teller.fail(why);
                    Held::default()
                }
            }
        } else {
            Held::default()
        };
        let offered = match offered {
            Some(offered) => Some(offered),
            None if backing_up && theirs.is_some() => {
                Some(copies.offered().unwrap_or_else(|why| {
                    teller.fail(why);
                    Vec::new()
                }))
            }
            None => None,
        };
        let offer = match (&theirs, &offered) {
            (Some(theirs), Some(offered)) if backing_up => offered
                .iter()
                .filter(|name| name.len() <= MAX_COPY_NAME && !theirs.contains(name))
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        Plan {
            say,
            offer,
            backing_up,
            offered,
        }
    })
    .await
}

/// What the other device last said about copies, shared by the session's reader (which hears it)
/// and writer (which acts on it).
#[derive(Default)]
pub(crate) struct Theirs {
    /// The backups it holds while it keeps copies.
    pub(crate) held: Option<Vec<String>>,
    /// Said otherwise than before since the writer last planned.
    pub(crate) changed: bool,
    /// How much of the copy under way it took, not yet heard by the writer.
    pub(crate) taken: Option<Taken>,
}

impl Theirs {
    pub(crate) fn hear(&mut self, held: Held) {
        let held = held.keeping.then_some(held.held);
        if held != self.held {
            self.held = held;
            self.changed = true;
        }
    }
}
