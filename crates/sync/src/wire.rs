//! The messages of a session, inside the encrypted channel: a first byte saying what follows.
//!
//! - `1`, a hello (JSON): each side's name, the document id and heads it holds, and the addresses it
//!   listens on. The answering side says hello first.
//! - `2`, an Automerge sync message, as Automerge encodes it, checked before use (see `guard`).
//!
//! What a hello says is kept in `device.json`, so it is bounded: a name of at most [`MAX_NAME`]
//! characters and at most [`MAX_ADDRESSES`] addresses that read as socket addresses.

use std::net::SocketAddr;

use automerge::ChangeHash;
use automerge::sync::Message;
use serde::{Deserialize, Serialize};

use crate::{SyncError, guard};

const HELLO: u8 = 1;
const SYNC: u8 = 2;
/// The longest name a paired device is kept under, in characters.
pub const MAX_NAME: usize = 64;
/// The most addresses kept for a paired device.
pub const MAX_ADDRESSES: usize = 8;
/// A document's heads are its concurrent latest changes: a handful.
pub(crate) const MAX_HEADS: usize = 256;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Hello {
    /// What the device calls itself, for the other's list of paired devices.
    pub(crate) name: String,
    /// The id the device's document is shared under; `None` before it was ever shared.
    pub(crate) document: Option<String>,
    /// The document's heads (hex), what a joining device must hold before it adopts the document.
    pub(crate) heads: Vec<String>,
    /// Socket addresses the device listens on.
    pub(crate) addresses: Vec<String>,
}

impl Hello {
    pub(crate) fn heads(&self) -> Result<Vec<ChangeHash>, SyncError> {
        self.heads
            .iter()
            .map(|head| {
                head.parse()
                    .map_err(|_| SyncError::Protocol(format!("{head:?} is not a change hash")))
            })
            .collect()
    }

    /// The hello within bounds: the name cleaned and cut short, addresses that do not read dropped.
    fn bounded(mut self) -> Result<Self, SyncError> {
        if self.heads.len() > MAX_HEADS {
            return Err(SyncError::Protocol(
                "a hello with too many heads".to_owned(),
            ));
        }
        self.name = clean_name(&self.name);
        self.addresses
            .retain(|address| address.parse::<SocketAddr>().is_ok());
        self.addresses.truncate(MAX_ADDRESSES);
        Ok(self)
    }
}

/// A device's name as it may be shown: no control characters or bidirectional overrides (which
/// would let a name pass for another), no spaces around it, at most [`MAX_NAME`] characters. Empty
/// when nothing is left; whoever shows it then names the device by its id.
#[must_use]
pub fn clean_name(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(|c| !c.is_control() && !is_bidi_control(*c))
        .collect();
    kept.trim()
        .chars()
        .take(MAX_NAME)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

pub(crate) enum Incoming {
    Hello(Hello),
    Sync(Message),
}

pub(crate) fn hello(hello: &Hello) -> Result<Vec<u8>, SyncError> {
    let mut bytes = vec![HELLO];
    serde_json::to_writer(&mut bytes, hello)
        .map_err(|error| SyncError::Protocol(error.to_string()))?;
    Ok(bytes)
}

pub(crate) fn sync(message: Message) -> Vec<u8> {
    let mut bytes = vec![SYNC];
    bytes.extend(message.encode());
    bytes
}

/// A hello is a name, an id, a few heads and addresses.
const MAX_HELLO: usize = 64 << 10;

/// Reads a message; a sync message only once [`guard::check`] found nothing Automerge could
/// crash or stall on. Large ones take a while: call it off the async threads.
pub(crate) fn decode(bytes: &[u8]) -> Result<Incoming, SyncError> {
    let unreadable = |what: &str, error: &dyn std::fmt::Display| {
        SyncError::Protocol(format!("an unreadable {what}: {error}"))
    };
    match bytes.split_first() {
        Some((&HELLO, rest)) if rest.len() <= MAX_HELLO => serde_json::from_slice::<Hello>(rest)
            .map_err(|error| unreadable("hello", &error))?
            .bounded()
            .map(Incoming::Hello),
        Some((&HELLO, _)) => Err(SyncError::Protocol("a hello too long".to_owned())),
        Some((&SYNC, rest)) => {
            let message =
                Message::decode(rest).map_err(|error| unreadable("sync message", &error))?;
            guard::check(&message)?;
            Ok(Incoming::Sync(message))
        }
        Some((kind, _)) => Err(SyncError::Protocol(format!("message kind {kind}"))),
        None => Err(SyncError::Protocol("an empty message".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_loses_control_and_direction_characters_and_its_spaces() {
        assert_eq!(clean_name("  Pixel\n8\u{7}  "), "Pixel8");
        assert_eq!(clean_name("evil\u{202E}gpj.exe"), "evilgpj.exe");
        assert_eq!(clean_name("\u{2066} \t\u{200F}"), "");
        assert_eq!(clean_name(&"x".repeat(100)).chars().count(), MAX_NAME);
        assert_eq!(
            clean_name(&format!("{} y", "x".repeat(MAX_NAME - 1))),
            "x".repeat(MAX_NAME - 1)
        );
    }
}
