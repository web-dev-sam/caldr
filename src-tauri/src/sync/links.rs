//! One session per paired device. Two devices that find each other at once both dial, so each may
//! hold two sessions with the other for a moment; both keep the same one by the same rule, with no
//! message between them:
//!
//! - a new session dialed the same way as the running one replaces it: whoever dialed again had
//!   lost the old link, which this side has not noticed yet;
//! - otherwise the one dialed by the device with the lower key stays, unless the running one has
//!   run longer than [`SETTLED`]: a race between two dials ends within seconds, so a device dialing
//!   a settled session has lost it.
//!
//! Each device also waits before dialing again: [`RETRY_FIRST`], doubling to [`RETRY_MAX`] while
//! sessions keep failing, back to the first once one has run a while.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use caldr_sync::PublicKey;
use tokio::task::AbortHandle;
use tokio::time::Instant;

/// A session older than this is no longer racing another dial.
const SETTLED: Duration = Duration::from_secs(10);
/// The first wait before dialing a device again.
pub(crate) const RETRY_FIRST: Duration = Duration::from_secs(1);
/// The longest wait before dialing a device again: a device that came back is found by discovery
/// sooner, which dials at once.
const RETRY_MAX: Duration = Duration::from_secs(60);
/// A session that ran this long counts as a success: the next retry waits [`RETRY_FIRST`] again.
const RAN_WELL: Duration = Duration::from_secs(30);

/// The running sessions, the dials under way and when each device is dialed next.
pub(crate) struct Links {
    /// This device's key, which the rule above compares.
    ours: PublicKey,
    running: BTreeMap<PublicKey, Running>,
    dialing: BTreeSet<PublicKey>,
    retries: BTreeMap<PublicKey, Retry>,
    next_id: u64,
    /// Set once the node stopped: no session runs any more.
    closed: bool,
}

struct Running {
    id: u64,
    dialed_by_us: bool,
    started: Instant,
    task: AbortHandle,
    /// Both sides held the same document at least once in this session.
    in_sync: bool,
}

#[derive(Clone, Copy)]
struct Retry {
    at: Instant,
    wait: Duration,
}

/// Whether a new session with a device may run.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Admission {
    /// Run it under this id; any session it replaces was stopped.
    Run(u64),
    /// The running session stays; drop the new one.
    Refused,
}

impl Links {
    pub(crate) fn new(ours: PublicKey) -> Self {
        Self {
            ours,
            running: BTreeMap::new(),
            dialing: BTreeSet::new(),
            retries: BTreeMap::new(),
            next_id: 0,
            closed: false,
        }
    }

    /// Decides on a new session with `peer`, before it runs; [`Links::started`] then records it.
    pub(crate) fn admit(&mut self, peer: PublicKey, dialed_by_us: bool, now: Instant) -> Admission {
        if self.closed {
            return Admission::Refused;
        }
        if let Some(running) = self.running.get(&peer) {
            let replaces = running.dialed_by_us == dialed_by_us
                || dialed_by_us == (self.ours < peer)
                || now.duration_since(running.started) >= SETTLED;
            if !replaces {
                return Admission::Refused;
            }
            running.task.abort();
            self.running.remove(&peer);
        }
        self.next_id += 1;
        Admission::Run(self.next_id)
    }

    /// Stops every session, and refuses new ones from now on.
    pub(crate) fn close(&mut self) {
        self.closed = true;
        for running in std::mem::take(&mut self.running).into_values() {
            running.task.abort();
        }
    }

    /// Records the session admitted under `id`, running as `task`.
    pub(crate) fn started(
        &mut self,
        peer: PublicKey,
        id: u64,
        dialed_by_us: bool,
        task: AbortHandle,
        now: Instant,
    ) {
        self.running.insert(
            peer,
            Running {
                id,
                dialed_by_us,
                started: now,
                task,
                in_sync: false,
            },
        );
    }

    /// Forgets the session `id` with `peer` once it ended, and sets when to dial again. False when
    /// another session had replaced it.
    pub(crate) fn ended(&mut self, peer: PublicKey, id: u64, now: Instant) -> bool {
        let Some(running) = self.running.get(&peer).filter(|running| running.id == id) else {
            return false;
        };
        let ran_well = now.duration_since(running.started) >= RAN_WELL;
        self.running.remove(&peer);
        if ran_well {
            self.retries.remove(&peer);
        }
        self.failed(peer, now);
        true
    }

    #[must_use]
    pub(crate) fn is_running(&self, peer: PublicKey) -> bool {
        self.running.contains_key(&peer)
    }

    /// Notes that the session with `peer` reached the same document as this device.
    pub(crate) fn caught_up(&mut self, peer: PublicKey) {
        if let Some(running) = self.running.get_mut(&peer) {
            running.in_sync = true;
        }
    }

    /// Whether a session with `peer` runs and has caught up: until then it is still syncing.
    #[must_use]
    pub(crate) fn is_in_sync(&self, peer: PublicKey) -> bool {
        self.running
            .get(&peer)
            .is_some_and(|running| running.in_sync)
    }

    /// Whether to dial `peer` now: no session, no dial under way, and its wait over. Marks it as
    /// being dialed; [`Links::dialed`] ends that.
    pub(crate) fn begin_dial(&mut self, peer: PublicKey, now: Instant) -> bool {
        let waiting = self.retries.get(&peer).is_some_and(|retry| now < retry.at);
        if waiting || self.running.contains_key(&peer) || self.dialing.contains(&peer) {
            return false;
        }
        self.dialing.insert(peer)
    }

    /// Ends a dial; one that brought no session waits longer before the next.
    pub(crate) fn dialed(&mut self, peer: PublicKey, connected: bool, now: Instant) {
        self.dialing.remove(&peer);
        if !connected {
            self.failed(peer, now);
        }
    }

    /// Dials `peer` at the next chance, as discovery just found it.
    pub(crate) fn dial_soon(&mut self, peer: PublicKey, now: Instant) {
        if let Some(retry) = self.retries.get_mut(&peer) {
            retry.at = retry.at.min(now);
        }
    }

    /// Forgets the waits of devices no longer paired.
    pub(crate) fn keep_only(&mut self, paired: &[PublicKey]) {
        self.retries.retain(|peer, _| paired.contains(peer));
    }

    fn failed(&mut self, peer: PublicKey, now: Instant) {
        let wait = self
            .retries
            .get(&peer)
            .map_or(RETRY_FIRST, |retry| (retry.wait * 2).min(RETRY_MAX));
        self.retries.insert(
            peer,
            Retry {
                at: now + wait,
                wait,
            },
        );
    }
}

#[cfg(test)]
mod tests;
