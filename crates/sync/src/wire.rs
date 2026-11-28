//! The messages of a session, inside the encrypted channel: a first byte saying what follows.
//!
//! - `1`, a hello (JSON): each side's name, the document id and heads it holds, and the addresses it
//!   listens on. The answering side says hello first.
//! - `2`, an Automerge sync message, as Automerge encodes it, checked before use (see `guard`).
//! - `3`, what a device holds of the backups (JSON): `{"keeping": true, "held": [names]}` from a
//!   device that keeps copies, `{"keeping": false, "held": []}` once it stops. At most
//!   [`MAX_HELD`] names of at most [`MAX_COPY_NAME`] bytes.
//! - `4`, a part of a backup's copy, from the backup device: the name's length (one byte), the name
//!   (UTF-8), the whole copy's length and this part's offset in it (four bytes each, big-endian),
//!   then at most [`COPY_PART`] bytes of it, so a part with its header fits one frame. A copy's
//!   parts go in order, one copy at a time; the receiver keeps it once the last arrived (see
//!   `copies`).
//! - `5`, how much of a copy arrived, from the device receiving it, after each part: the name as in
//!   a part, then the bytes of it received so far (four bytes, big-endian), or `FFFFFFFF` when it
//!   is refused and the rest need not come.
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
const HELD: u8 = 3;
const PART: u8 = 4;
const TAKEN: u8 = 5;
/// What a `TAKEN` message says for a copy refused.
const REFUSED: u32 = u32::MAX;
/// The longest name a paired device is kept under, in characters.
pub const MAX_NAME: usize = 64;
/// The most addresses kept for a paired device.
pub const MAX_ADDRESSES: usize = 8;
/// A document's heads are its concurrent latest changes: a handful.
pub(crate) const MAX_HEADS: usize = 256;
/// The most backup names a device says it holds: its folder rotates to 14.
pub(crate) const MAX_HELD: usize = 64;
/// The longest backup file name said or sent, in bytes: caldr's are under 100.
pub(crate) const MAX_COPY_NAME: usize = 128;
/// The bytes of a backup's copy one part carries: with its header, within one frame.
pub(crate) const COPY_PART: usize = 63 << 10;
/// A part's header after its kind: the name's length, then the copy's length and the offset.
const PART_HEADER: usize = 1 + 4 + 4;
// A part with its header and the longest name fits one Noise message.
const _: () = assert!(1 + PART_HEADER + MAX_COPY_NAME + COPY_PART <= crate::channel::PART);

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
    Held(Held),
    Part(Part),
    Taken(Taken),
    /// A message about copies that does not read: refused alone, the session goes on.
    BadCopy(String),
}

/// What a device holds of the backups.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Held {
    /// Whether it keeps copies.
    pub(crate) keeping: bool,
    /// The backups it holds, by file name.
    pub(crate) held: Vec<String>,
}

/// A part of a backup's copy.
#[derive(Debug)]
pub(crate) struct Part {
    pub(crate) name: String,
    /// The whole copy's length.
    pub(crate) total: usize,
    /// Where in the copy this part goes.
    pub(crate) offset: usize,
    pub(crate) bytes: Vec<u8>,
}

/// How much of a copy arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Taken {
    pub(crate) name: String,
    /// The bytes received so far; `None` when the copy is refused.
    pub(crate) received: Option<usize>,
}

impl Taken {
    pub(crate) fn refused(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            received: None,
        }
    }
}

pub(crate) fn held(held: &Held) -> Result<Vec<u8>, SyncError> {
    let mut bytes = vec![HELD];
    serde_json::to_writer(&mut bytes, held)
        .map_err(|error| SyncError::Protocol(error.to_string()))?;
    Ok(bytes)
}

/// A part of the copy `name`, `total` bytes long: `bytes` at `offset`. The name is at most
/// [`MAX_COPY_NAME`] bytes, `bytes` at most [`COPY_PART`], and the copy within four bytes' length.
pub(crate) fn part(name: &str, total: u32, offset: u32, bytes: &[u8]) -> Vec<u8> {
    let mut message = Vec::with_capacity(1 + PART_HEADER + name.len() + bytes.len());
    message.push(PART);
    message.push(u8::try_from(name.len()).unwrap_or(u8::MAX));
    message.extend_from_slice(name.as_bytes());
    message.extend_from_slice(&total.to_be_bytes());
    message.extend_from_slice(&offset.to_be_bytes());
    message.extend_from_slice(bytes);
    message
}

pub(crate) fn taken(taken: &Taken) -> Vec<u8> {
    let received = taken.received.map_or(REFUSED, |received| {
        u32::try_from(received).unwrap_or(REFUSED - 1)
    });
    let mut message = Vec::with_capacity(2 + taken.name.len() + 4);
    message.push(TAKEN);
    message.push(u8::try_from(taken.name.len()).unwrap_or(u8::MAX));
    message.extend_from_slice(taken.name.as_bytes());
    message.extend_from_slice(&received.to_be_bytes());
    message
}

fn decode_held(bytes: &[u8]) -> Result<Held, String> {
    if bytes.len() > MAX_HELLO {
        return Err("a list of backups too long".to_owned());
    }
    let held: Held = serde_json::from_slice(bytes)
        .map_err(|error| format!("an unreadable list of backups: {error}"))?;
    if held.held.len() > MAX_HELD || held.held.iter().any(|name| name.len() > MAX_COPY_NAME) {
        return Err("a list of backups too long".to_owned());
    }
    Ok(held)
}

/// A copy's name as parts and `TAKEN` messages start: its length, then the name.
fn split_name(bytes: &[u8]) -> Result<(String, &[u8]), String> {
    let (&length, rest) = bytes.split_first().ok_or_else(cut)?;
    let length = usize::from(length);
    if length == 0 || length > MAX_COPY_NAME {
        return Err("a copy without a name, or with one too long".to_owned());
    }
    let (name, rest) = rest.split_at_checked(length).ok_or_else(cut)?;
    let name = std::str::from_utf8(name)
        .map_err(|_| "a copy's name that is not text".to_owned())?
        .to_owned();
    Ok((name, rest))
}

fn cut() -> String {
    "a message about a copy cut short".to_owned()
}

fn as_usize(four: [u8; 4]) -> usize {
    usize::try_from(u32::from_be_bytes(four)).unwrap_or(usize::MAX)
}

fn decode_part(bytes: &[u8]) -> Result<Part, String> {
    let (name, rest) = split_name(bytes)?;
    let (total, rest) = rest.split_first_chunk::<4>().ok_or_else(cut)?;
    let (offset, rest) = rest.split_first_chunk::<4>().ok_or_else(cut)?;
    if rest.is_empty() || rest.len() > COPY_PART {
        return Err("a part of a copy empty or too long".to_owned());
    }
    Ok(Part {
        name,
        total: as_usize(*total),
        offset: as_usize(*offset),
        bytes: rest.to_vec(),
    })
}

fn decode_taken(bytes: &[u8]) -> Result<Taken, String> {
    let (name, rest) = split_name(bytes)?;
    let received: [u8; 4] = rest.try_into().map_err(|_| cut())?;
    Ok(Taken {
        name,
        received: (u32::from_be_bytes(received) != REFUSED).then(|| as_usize(received)),
    })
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
        Some((&HELD, rest)) => Ok(decode_held(rest).map_or_else(Incoming::BadCopy, Incoming::Held)),
        Some((&PART, rest)) => Ok(decode_part(rest).map_or_else(Incoming::BadCopy, Incoming::Part)),
        Some((&TAKEN, rest)) => {
            Ok(decode_taken(rest).map_or_else(Incoming::BadCopy, Incoming::Taken))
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

    #[test]
    fn a_part_of_a_copy_reads_back_as_written() {
        let bytes = vec![7; COPY_PART];
        let message = part("caldr-2026-11-28-0915Z-desk.age", 100_000, 63 << 10, &bytes);
        assert!(message.len() <= crate::channel::PART, "one frame");
        let Ok(Incoming::Part(read)) = decode(&message) else {
            panic!("not a part");
        };
        assert_eq!(read.name, "caldr-2026-11-28-0915Z-desk.age");
        assert_eq!((read.total, read.offset), (100_000, 63 << 10));
        assert_eq!(read.bytes, bytes);
    }

    /// A message about copies that does not read is refused alone: the session goes on.
    #[test]
    fn copy_messages_that_do_not_read_are_refused_alone() {
        let bad = |message: &[u8]| matches!(decode(message), Ok(Incoming::BadCopy(_)));
        let name = "caldr-2026-11-28-0915Z-desk.age";
        assert!(bad(&part(name, 10, 0, &[])), "an empty part");
        assert!(
            bad(&part(name, 10, 0, &vec![0; COPY_PART + 1])),
            "a part too long"
        );
        assert!(bad(&part("", 10, 0, b"x")), "no name");
        assert!(bad(&[PART, 200, b'x']), "a name too long");
        assert!(
            bad(&[PART, 3, 0xff, 0xfe, 0xfd, 0, 0, 0, 1, 0, 0, 0, 0, 1]),
            "a name not text"
        );
        assert!(bad(&[PART, 1, b'x', 0, 0]), "cut short");
        assert!(bad(b"\x03{\"keeping\":true}"), "a list without its names");
        let many = Held {
            keeping: true,
            held: vec![name.to_owned(); MAX_HELD + 1],
        };
        assert!(bad(&held(&many).unwrap()), "too many names");
        let long = Held {
            keeping: true,
            held: vec!["x".repeat(MAX_COPY_NAME + 1)],
        };
        assert!(bad(&held(&long).unwrap()), "a name too long");
        assert!(matches!(
            decode(&held(&Held::default()).unwrap()),
            Ok(Incoming::Held(held)) if held == Held::default()
        ));
    }
}
