//! The joining side of a pairing: the showing device's document, received into a fresh one before
//! this device adopts it.

use automerge::sync::{State, SyncDoc};
use automerge::{AutoCommit, ChangeHash};

use crate::SyncError;
use crate::engine::blocking;
use crate::handshakes::Opened;
use crate::transport::{FrameRead, FrameWrite};
use crate::wire::{self, Incoming};

/// A document being received from the showing device, into a fresh one.
struct Receiving {
    document: AutoCommit,
    state: State,
    /// The heads the showing device said hello with.
    target: Vec<ChangeHash>,
}

impl Receiving {
    fn complete(&mut self) -> bool {
        let Self {
            document, target, ..
        } = self;
        target
            .iter()
            .all(|head| document.get_change_by_hash(head).is_some())
    }
}

/// The showing device's document, synced into a fresh one until it holds the heads the showing
/// device said hello with; also the sync state reached, which the session goes on from. The showing
/// device answers each message at once, so each of its frames is waited for a bounded time.
pub(crate) async fn receive_document<R: FrameRead, W: FrameWrite>(
    opened: &mut Opened<R, W>,
    target: Vec<ChangeHash>,
) -> Result<(AutoCommit, State), SyncError> {
    let mut receiving = Receiving {
        document: AutoCommit::new(),
        state: State::new(),
        target,
    };
    loop {
        // `None` once complete, else the message to send, if any.
        let next;
        (receiving, next) = blocking(move || {
            let mut receiving = receiving;
            let next = (!receiving.complete()).then(|| {
                receiving
                    .document
                    .sync()
                    .generate_sync_message(&mut receiving.state)
            });
            (receiving, next)
        })
        .await?;
        let Some(message) = next else {
            return Ok((receiving.document, receiving.state));
        };
        if let Some(message) = message {
            opened.sealer.send(&wire::sync(message)).await?;
        }
        let bytes = opened
            .opener
            .receive_expected()
            .await?
            .ok_or(SyncError::Closed)?;
        receiving = blocking(move || {
            let Incoming::Sync(message) = wire::decode(&bytes)? else {
                return Err(SyncError::Protocol("a second hello".to_owned()));
            };
            let mut receiving = receiving;
            receiving
                .document
                .sync()
                .receive_sync_message(&mut receiving.state, message)?;
            Ok(receiving)
        })
        .await??;
    }
}
