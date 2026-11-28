//! A Noise handshake over frames, then messages of any size, encrypted, in both directions.
//!
//! A message is cut into Noise messages of at most [`MAX_FRAME`] bytes; each carries one flag byte
//! (more follows, or last) before its part. Each direction counts its own nonces from zero, so the
//! two halves share the keys and nothing else, and a session reads while it writes.

use std::sync::Arc;
use std::time::Duration;

use snow::{HandshakeState, StatelessTransportState};
use tokio::time::timeout;

use crate::SyncError;
use crate::identity::PublicKey;
use crate::transport::{FrameRead, FrameWrite, MAX_FRAME};

/// Noise's authentication tag on each message.
const TAG: usize = 16;
/// The bytes of a message one Noise message carries.
pub(crate) const PART: usize = MAX_FRAME - TAG - 1;
const MORE: u8 = 0;
const LAST: u8 = 1;
/// The largest message accepted: a whole 10 000-event document sent at once is a quarter of a
/// megabyte, and a peer cannot make this device hold more.
pub(crate) const MAX_MESSAGE: usize = 16 << 20;
/// How long the other side may pause within a message, between two of its frames: a message under
/// way is sent at once, so a pause this long is a stalled peer or a dead link.
pub const FRAME_TIMEOUT: Duration = Duration::from_secs(30);

/// Runs a handshake to its end. `check` sees the state after each message read, to refuse a key
/// before answering.
pub(crate) async fn handshake<R: FrameRead, W: FrameWrite>(
    mut state: HandshakeState,
    read: &mut R,
    write: &mut W,
    mut check: impl FnMut(&HandshakeState) -> Result<(), SyncError> + Send,
) -> Result<(HandshakeState, PublicKey), SyncError> {
    let mut buffer = vec![0; MAX_FRAME];
    while !state.is_handshake_finished() {
        if state.is_my_turn() {
            let length = state.write_message(&[], &mut buffer)?;
            write.write_frame(&buffer[..length]).await?;
        } else {
            let frame = read.read_frame().await?.ok_or(SyncError::Closed)?;
            state.read_message(&frame, &mut buffer)?;
            check(&state)?;
        }
    }
    let remote = remote_key(&state)?;
    Ok((state, remote))
}

/// The other side's static key, once the handshake has shown it.
pub(crate) fn remote_key(state: &HandshakeState) -> Result<PublicKey, SyncError> {
    state
        .get_remote_static()
        .and_then(|key| <[u8; 32]>::try_from(key).ok())
        .map(PublicKey)
        .ok_or_else(|| SyncError::Protocol("the handshake showed no key".to_owned()))
}

/// The two halves of an encrypted channel after a finished handshake.
pub(crate) fn split<R: FrameRead, W: FrameWrite>(
    state: HandshakeState,
    read: R,
    write: W,
) -> Result<(Opener<R>, Sealer<W>), SyncError> {
    let keys = Arc::new(state.into_stateless_transport_mode()?);
    Ok((
        Opener {
            keys: Arc::clone(&keys),
            nonce: 0,
            read,
        },
        Sealer {
            keys,
            nonce: 0,
            write,
        },
    ))
}

/// Reads and decrypts messages.
pub(crate) struct Opener<R> {
    keys: Arc<StatelessTransportState>,
    nonce: u64,
    read: R,
}

impl<R: FrameRead> Opener<R> {
    /// The next message; `None` once the other side has closed between messages. Waits for it as
    /// long as it takes, then at most [`FRAME_TIMEOUT`] for each further frame of it.
    pub(crate) async fn receive(&mut self) -> Result<Option<Vec<u8>>, SyncError> {
        self.receive_bounded(None).await
    }

    /// [`Opener::receive`], waiting at most [`FRAME_TIMEOUT`] for the message's first frame too.
    pub(crate) async fn receive_expected(&mut self) -> Result<Option<Vec<u8>>, SyncError> {
        self.receive_bounded(Some(FRAME_TIMEOUT)).await
    }

    async fn receive_bounded(
        &mut self,
        first: Option<Duration>,
    ) -> Result<Option<Vec<u8>>, SyncError> {
        let mut message = Vec::new();
        let mut part = vec![0; MAX_FRAME];
        let mut limit = first;
        loop {
            let read = self.read.read_frame();
            let frame = match limit {
                Some(limit) => timeout(limit, read)
                    .await
                    .map_err(|_| SyncError::TimedOut)??,
                None => read.await?,
            };
            limit = Some(FRAME_TIMEOUT);
            let Some(frame) = frame else {
                return if message.is_empty() {
                    Ok(None)
                } else {
                    Err(SyncError::Closed)
                };
            };
            let length = self.keys.read_message(self.nonce, &frame, &mut part)?;
            self.nonce = next(self.nonce)?;
            let Some((&flag, bytes)) = part[..length].split_first() else {
                return Err(SyncError::Protocol("an empty part".to_owned()));
            };
            if message.len() + bytes.len() > MAX_MESSAGE {
                return Err(SyncError::TooLarge);
            }
            message.extend_from_slice(bytes);
            match flag {
                LAST => return Ok(Some(message)),
                // An empty part that is not the last carries nothing: a peer looping on it would
                // never finish a message.
                MORE if bytes.is_empty() => {
                    return Err(SyncError::Protocol("an empty part".to_owned()));
                }
                MORE => {}
                _ => return Err(SyncError::Protocol(format!("part flag {flag}"))),
            }
        }
    }
}

/// Encrypts and writes messages.
pub(crate) struct Sealer<W> {
    keys: Arc<StatelessTransportState>,
    nonce: u64,
    write: W,
}

impl<W: FrameWrite> Sealer<W> {
    pub(crate) async fn send(&mut self, message: &[u8]) -> Result<(), SyncError> {
        if message.len() > MAX_MESSAGE {
            return Err(SyncError::TooLarge);
        }
        let mut plain = Vec::with_capacity(PART + 1);
        let mut sealed = vec![0; MAX_FRAME];
        let mut parts = message.chunks(PART).peekable();
        // An empty message still goes out, as one empty last part.
        let mut empty = parts.peek().is_none().then_some(&[][..]);
        while let Some(bytes) = empty.take().or_else(|| parts.next()) {
            plain.clear();
            plain.push(if parts.peek().is_some() { MORE } else { LAST });
            plain.extend_from_slice(bytes);
            let length = self.keys.write_message(self.nonce, &plain, &mut sealed)?;
            self.nonce = next(self.nonce)?;
            self.write.write_frame(&sealed[..length]).await?;
        }
        Ok(())
    }
}

/// The next nonce. A nonce is never used twice; a session that ran out (2⁶⁴ messages) ends.
fn next(nonce: u64) -> Result<u64, SyncError> {
    nonce
        .checked_add(1)
        .ok_or_else(|| SyncError::Protocol("the session ran out of nonces".to_owned()))
}

#[cfg(test)]
mod tests;
