use std::io::Write;

use automerge::sync::{State, SyncDoc};
use automerge::transaction::Transactable;
use automerge::{AutoCommit, ROOT};
use flate2::Compression;
use flate2::write::DeflateEncoder;

use super::*;

fn check(bytes: &[u8]) -> Result<(), ChunkError> {
    let mut budget = MAX_INFLATED;
    check_chunks(bytes, &mut budget)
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

#[test]
fn what_automerge_itself_saves_passes() {
    check(&document(2_000)).unwrap();
    let mut doc = AutoCommit::new();
    doc.put(ROOT, "a", 1_u64).unwrap();
    doc.commit();
    doc.put(ROOT, "b", 2_u64).unwrap();
    for change in doc.get_changes(&[]) {
        check(change.raw_bytes()).unwrap();
    }
}

/// Compressed data counts at the size it inflates to: a compressed change, and a document's
/// compressed columns.
#[test]
fn compressed_data_past_the_limit_is_refused() {
    let bomb = chunk(COMPRESSED_CHANGE, &zeros_deflated());
    assert_eq!(
        check_chunks(&bomb, &mut (1 << 20)),
        Err(ChunkError::TooLarge)
    );
    let saved = document(2_000);
    assert_eq!(check_chunks(&saved, &mut 64), Err(ChunkError::TooLarge));
    check_chunks(&saved, &mut (1 << 20)).unwrap();
}

/// Automerge inflates a bundle's columns without a limit, and never saves or syncs one.
#[test]
fn a_bundle_is_refused() {
    let bundle = chunk(3, &zeros_deflated());
    assert!(matches!(check(&bundle), Err(ChunkError::Bad(_))));
}

/// Each column costs Automerge more to hold than its two bytes cost to send.
#[test]
fn a_chunk_with_too_many_columns_is_refused() {
    let mut change = vec![0, 1, 7, 1, 1, 0, 0, 0];
    change.extend([0x80, 0x80, 0x04]);
    change.extend(std::iter::repeat_n(0, 2 * 65_536));
    assert!(check(&chunk(CHANGE, &change)).is_err());
}

#[test]
fn bytes_that_are_no_chunk_are_refused() {
    for bytes in [vec![1, 2, 3], vec![0; 20], {
        let mut cut = document(10);
        cut.truncate(cut.len() - 1);
        cut
    }] {
        assert!(check(&bytes).is_err());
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
    let mut both = changes[0].raw_bytes().to_vec();
    both.extend(later.raw_bytes());
    if check(&both).is_ok() {
        let mut receiver = AutoCommit::new();
        let message = automerge::sync::Message {
            heads: Vec::new(),
            need: Vec::new(),
            have: Vec::new(),
            changes: automerge::sync::ChunkList::from(vec![
                changes[0].raw_bytes().to_vec(),
                later.raw_bytes().to_vec(),
            ]),
            flags: None,
            version: automerge::sync::MessageVersion::V1,
        };
        receiver
            .sync()
            .receive_sync_message(&mut State::new(), message)
            .unwrap();
        panic!("passed the check, and Automerge took it");
    }

    // The first change may name one, as Automerge's own `set_author` writes.
    let mut first = changes[0].decode();
    first.extra_bytes = vec![1, 1, b'x'];
    let first = automerge::Change::from(first);
    assert!(check(first.raw_bytes()).is_ok());
}
