use std::io::Write;

use automerge::sync::{BloomFilter, ChunkList, Have, Message, MessageVersion, State, SyncDoc};
use automerge::transaction::Transactable;
use automerge::{AutoCommit, ChangeHash, ROOT};
use flate2::Compression;
use flate2::write::DeflateEncoder;

use super::*;

fn with_bloom(bytes: &[u8]) -> Message {
    Message {
        heads: Vec::new(),
        need: Vec::new(),
        have: vec![Have {
            last_sync: Vec::new(),
            bloom: BloomFilter::try_from(bytes).unwrap(),
        }],
        changes: ChunkList::empty(),
        flags: None,
        version: MessageVersion::V1,
    }
}

fn with_chunks(chunks: Vec<Vec<u8>>) -> Message {
    Message {
        heads: Vec::new(),
        need: Vec::new(),
        have: Vec::new(),
        changes: ChunkList::from(chunks),
        flags: None,
        version: MessageVersion::V1,
    }
}

/// A document of `count` keys, saved: its columns are long enough for Automerge to compress.
fn document(count: u32) -> Vec<u8> {
    let mut doc = AutoCommit::new();
    for number in 0..count {
        doc.put(ROOT, format!("key {number}"), u64::from(number))
            .unwrap();
    }
    doc.save()
}

/// What Automerge would divide by zero on (no bits) or loop billions of times for (probes), as
/// it arrives over the wire: refused, not crashed on.
#[test]
fn a_summary_automerge_would_crash_or_stall_on_is_refused() {
    for bloom in [&[1, 0, 7][..], &[1, 10, 0xff, 0xff, 0xff, 0xff, 0x0f, 0, 0]] {
        let encoded = crate::wire::sync(with_bloom(bloom));
        assert!(
            matches!(crate::wire::decode(&encoded), Err(SyncError::Protocol(_))),
            "{bloom:?}"
        );
    }
    let two = Message {
        have: vec![Have::default(), Have::default()],
        ..with_bloom(&[])
    };
    assert!(check(&two).is_err());
}

#[test]
fn what_automerge_itself_sends_passes() {
    let mut one = AutoCommit::new();
    let mut other = AutoCommit::new();
    for number in 0..500_u32 {
        one.put(ROOT, format!("key {number}"), u64::from(number))
            .unwrap();
        one.commit();
    }
    let (mut one_state, mut other_state) = (State::new(), State::new());
    loop {
        let to_other = one.sync().generate_sync_message(&mut one_state);
        if let Some(message) = to_other.clone() {
            check(&message).unwrap();
            other
                .sync()
                .receive_sync_message(&mut other_state, message)
                .unwrap();
        }
        let to_one = other.sync().generate_sync_message(&mut other_state);
        if let Some(message) = to_one.clone() {
            check(&message).unwrap();
            one.sync()
                .receive_sync_message(&mut one_state, message)
                .unwrap();
        }
        if to_other.is_none() && to_one.is_none() {
            break;
        }
    }
    assert_eq!(one.get_heads(), other.get_heads());
    check(&with_chunks(vec![document(2_000)])).unwrap();
}

/// A chunk of `kind` holding `data`, as it would arrive (the checksum is not checked here).
fn chunk(kind: u8, data: &[u8]) -> Vec<u8> {
    let mut chunk = MAGIC.to_vec();
    chunk.extend([0, 0, 0, 0, kind]);
    let mut length = data.len();
    loop {
        let byte = u8::try_from(length & 0x7f).unwrap();
        length >>= 7;
        chunk.push(if length == 0 { byte } else { byte | 0x80 });
        if length == 0 {
            break;
        }
    }
    chunk.extend(data);
    chunk
}

/// 2 MiB of zeros, deflated to a few kilobytes.
fn zeros_deflated() -> Vec<u8> {
    let mut deflated = DeflateEncoder::new(Vec::new(), Compression::best());
    deflated.write_all(&vec![0; 2 << 20]).unwrap();
    deflated.finish().unwrap()
}

/// Compressed data counts at the size it inflates to: a compressed change, and a document's
/// compressed columns.
#[test]
fn compressed_data_past_the_limit_is_refused() {
    let bomb = chunk(COMPRESSED_CHANGE, &zeros_deflated());
    assert!(matches!(
        check_with(&with_chunks(vec![bomb]), 1 << 20),
        Err(SyncError::TooLarge)
    ));

    let saved = document(2_000);
    assert!(matches!(
        check_with(&with_chunks(vec![saved.clone()]), 64),
        Err(SyncError::TooLarge)
    ));
    check_with(&with_chunks(vec![saved]), 1 << 20).unwrap();
}

/// Automerge inflates a bundle's columns without a limit, and its sync never sends one.
#[test]
fn a_bundle_is_refused() {
    let bundle = chunk(3, &zeros_deflated());
    assert!(matches!(
        check(&with_chunks(vec![bundle])),
        Err(SyncError::Protocol(_))
    ));
}

/// Asked for one change twice, Automerge panics building its answer; caldr refuses the question.
/// Long lists are refused too: each hash asked for is a change built.
#[test]
fn a_hash_listed_twice_or_lists_too_long_are_refused() {
    // Enough changes that one asked for is not a third of the document, which Automerge would
    // answer with the whole document instead.
    let mut doc = AutoCommit::new();
    for number in 0..10_u32 {
        doc.put(ROOT, format!("key {number}"), u64::from(number))
            .unwrap();
        doc.commit();
    }
    doc.put(ROOT, "b", 2).unwrap();
    let hash = doc.commit().unwrap();
    let asking = |need: Vec<ChangeHash>| Message {
        heads: Vec::new(),
        need,
        have: Vec::new(),
        changes: ChunkList::empty(),
        flags: None,
        version: MessageVersion::V1,
    };
    check(&asking(vec![hash])).unwrap();
    assert!(check(&asking(vec![hash, hash])).is_err());

    // What the guard spares caldr from: release builds abort on this panic.
    let mut state = State::new();
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        doc.sync()
            .receive_sync_message(&mut state, asking(vec![hash, hash]))
            .unwrap();
        doc.sync().generate_sync_message(&mut state)
    }));
    assert!(
        crashed.is_err(),
        "Automerge now answers it: the check may go"
    );

    let many: Vec<ChangeHash> = (0..=MAX_HEADS)
        .map(|number| ChangeHash([u8::try_from(number % 256).unwrap(); 32]))
        .collect();
    for (heads, need, last_sync) in [
        (many.clone(), Vec::new(), Vec::new()),
        (Vec::new(), many.clone(), Vec::new()),
        (Vec::new(), Vec::new(), many),
    ] {
        let message = Message {
            heads,
            need,
            have: vec![Have {
                last_sync,
                bloom: BloomFilter::default(),
            }],
            ..asking(Vec::new())
        };
        assert!(check(&message).is_err());
    }
}

/// Each column costs Automerge more to hold than its two bytes cost to send.
#[test]
fn a_chunk_with_too_many_columns_is_refused() {
    let mut change = vec![0, 1, 7, 1, 1, 0, 0, 0];
    change.extend([0x80, 0x80, 0x04]);
    change.extend(std::iter::repeat_n(0, 2 * 65_536));
    assert!(check(&with_chunks(vec![chunk(CHANGE, &change)])).is_err());
}

#[test]
fn bytes_that_are_no_chunk_are_refused() {
    for bytes in [vec![1, 2, 3], vec![0; 20], {
        let mut cut = document(10);
        cut.truncate(cut.len() - 1);
        cut
    }] {
        assert!(check(&with_chunks(vec![bytes])).is_err());
    }
}

/// Automerge asserts that only an actor's first change names an author: a later change carrying
/// author bytes would panic the receiver, so it is refused before Automerge sees it.
#[test]
fn an_author_on_a_later_change_is_refused() {
    let mut sender = AutoCommit::new();
    sender.put(ROOT, "first", 1_u64).unwrap();
    sender.commit();
    sender.put(ROOT, "second", 2_u64).unwrap();
    let changes = sender.get_changes(&[]);
    let mut later = changes[1].decode();
    assert_eq!(later.seq, 2);
    // Footer kind 1 (author), one byte long, the byte itself.
    later.extra_bytes = vec![1, 1, b'x'];
    let later = automerge::Change::from(later);
    let message = with_chunks(vec![
        changes[0].raw_bytes().to_vec(),
        later.raw_bytes().to_vec(),
    ]);
    if check(&message).is_ok() {
        let mut receiver = AutoCommit::new();
        receiver
            .sync()
            .receive_sync_message(&mut State::new(), message)
            .unwrap();
        panic!("passed the guard, and Automerge took it");
    }

    // The first change may name one, as Automerge's own `set_author` writes.
    let mut first = changes[0].decode();
    first.extra_bytes = vec![1, 1, b'x'];
    let first = automerge::Change::from(first);
    assert!(check(&with_chunks(vec![first.raw_bytes().to_vec()])).is_ok());
}
