//! Checks a peer's sync message before Automerge uses it. Automerge trusts what it decodes: a Bloom
//! filter with no bits divides by zero, one with billions of probes allocates and loops for minutes,
//! a hash asked for twice panics while the answer is built, and compressed data inflates without a
//! limit. Release builds abort on a panic, so any of these would end caldr, and again on every
//! reconnect. A paired device's key can be stolen: what it sends is checked here, and refused whole
//! when anything is off.
//!
//! Automerge's sync sends changes as they are stored (change chunks) or the whole document (a
//! document chunk), never bundles: a bundle is refused, as its columns would inflate unchecked.

use std::collections::HashSet;
use std::io::Read;

use automerge::ChangeHash;
use automerge::sync::Message;
use flate2::bufread::DeflateDecoder;

use crate::SyncError;
use crate::wire::MAX_HEADS;

/// What a message's compressed parts may inflate to, together: a whole 10 000-event document
/// holds a few megabytes.
pub(crate) const MAX_INFLATED: u64 = 64 << 20;
/// Automerge's own filters use 7 probes.
const MAX_PROBES: u64 = 32;
/// Automerge sends one summary of what it has.
const MAX_SUMMARIES: usize = 1;
/// Columns of one kind in a chunk; Automerge writes a few dozen. Each one read costs Automerge more
/// memory than its two bytes on the wire.
const MAX_COLUMNS: u64 = 64;
const MAGIC: [u8; 4] = [0x85, 0x6f, 0x4a, 0x83];
const DOCUMENT: u8 = 0;
const CHANGE: u8 = 1;
const COMPRESSED_CHANGE: u8 = 2;
/// A column holding compressed data, in a document chunk's column spec.
const DEFLATED: u64 = 0b1000;
const HASH_LEN: usize = 32;
/// The footer kind Automerge reads a change's extra bytes as an author by.
const AUTHOR_FOOTER: u64 = 1;

/// Refuses a message Automerge could crash or stall on.
pub(crate) fn check(message: &Message) -> Result<(), SyncError> {
    check_with(message, MAX_INFLATED)
}

pub(crate) fn check_with(message: &Message, max_inflated: u64) -> Result<(), SyncError> {
    if message.have.len() > MAX_SUMMARIES {
        return Err(bad("more than one summary of what it has"));
    }
    check_hashes(&message.heads)?;
    check_hashes(&message.need)?;
    for have in &message.have {
        check_hashes(&have.last_sync)?;
        check_bloom(&have.bloom.to_bytes())?;
    }
    let mut budget = max_inflated;
    for chunks in message.changes.iter() {
        check_chunks(chunks, &mut budget)?;
    }
    Ok(())
}

/// A list of hashes is a document's heads, or the few changes they lack: short, each hash once.
fn check_hashes(hashes: &[ChangeHash]) -> Result<(), SyncError> {
    if hashes.len() > MAX_HEADS {
        return Err(bad("too many hashes"));
    }
    let mut seen = HashSet::with_capacity(hashes.len());
    if !hashes.iter().all(|hash| seen.insert(hash)) {
        return Err(bad("a hash listed twice"));
    }
    Ok(())
}

fn bad(what: &str) -> SyncError {
    SyncError::Protocol(format!("a sync message with {what}"))
}

/// A Bloom filter as Automerge writes it: nothing for an empty one, else entries, bits per entry
/// and probes (LEB128), then the bits.
fn check_bloom(bytes: &[u8]) -> Result<(), SyncError> {
    if bytes.is_empty() {
        return Ok(());
    }
    let mut rest = bytes;
    let entries = leb128(&mut rest)?;
    let bits_per_entry = leb128(&mut rest)?;
    let probes = leb128(&mut rest)?;
    if entries > 0 && (bits_per_entry == 0 || rest.is_empty()) {
        return Err(bad("a summary without bits"));
    }
    if probes > MAX_PROBES {
        return Err(bad("a summary probed too often"));
    }
    Ok(())
}

/// One or more chunks back to back: magic bytes, checksum, type, length (LEB128), then the data.
fn check_chunks(bytes: &[u8], budget: &mut u64) -> Result<(), SyncError> {
    let mut rest = bytes;
    while !rest.is_empty() {
        let (header, after) = rest.split_at_checked(9).ok_or_else(|| bad("a cut chunk"))?;
        if header[..4] != MAGIC {
            return Err(bad("a chunk that is not Automerge's"));
        }
        rest = after;
        let length = leb128(&mut rest)?;
        let data = take(&mut rest, length)?;
        match header[8] {
            DOCUMENT => check_document(data, budget)?,
            CHANGE => check_change(data)?,
            COMPRESSED_CHANGE => check_change(&inflate(data, budget)?)?,
            _ => return Err(bad("a chunk that is not a document or a change")),
        }
    }
    Ok(())
}

/// A document chunk: actors, heads, the change and op column specs with their lengths, then the
/// columns in that order. A column whose spec says so is compressed.
fn check_document(data: &[u8], budget: &mut u64) -> Result<(), SyncError> {
    let mut rest = data;
    for _ in 0..leb128(&mut rest)? {
        let length = leb128(&mut rest)?;
        take(&mut rest, length)?;
    }
    let heads = leb128(&mut rest)?;
    take(
        &mut rest,
        heads
            .checked_mul(HASH_LEN as u64)
            .ok_or_else(|| bad("too many heads"))?,
    )?;
    let mut columns = column_specs(&mut rest)?;
    columns.extend(column_specs(&mut rest)?);
    for (spec, length) in columns {
        let column = take(&mut rest, length)?;
        if spec & DEFLATED != 0 {
            inflate(column, budget)?;
        }
    }
    Ok(())
}

/// A change chunk's data (a compressed change's, once inflated): its dependencies, actor, numbers,
/// message and other actors, its op column specs and columns (never compressed), then extra bytes.
/// Extra bytes Automerge reads as an author (footer kind 1) are only allowed on an actor's first
/// change: on a later one Automerge asserts and panics.
fn check_change(data: &[u8]) -> Result<(), SyncError> {
    let mut rest = data;
    let dependencies = leb128(&mut rest)?;
    take(
        &mut rest,
        dependencies
            .checked_mul(HASH_LEN as u64)
            .ok_or_else(|| bad("too many dependencies"))?,
    )?;
    let actor = leb128(&mut rest)?;
    take(&mut rest, actor)?;
    let seq = leb128(&mut rest)?;
    // Its first op and time.
    for _ in 0..2 {
        leb128(&mut rest)?;
    }
    let message = leb128(&mut rest)?;
    take(&mut rest, message)?;
    for _ in 0..leb128(&mut rest)? {
        let length = leb128(&mut rest)?;
        take(&mut rest, length)?;
    }
    for (_, length) in column_specs(&mut rest)? {
        take(&mut rest, length)?;
    }
    if seq != 1 && leb128(&mut rest).is_ok_and(|footer| footer == AUTHOR_FOOTER) {
        return Err(bad("an author on a change after an actor's first"));
    }
    Ok(())
}

/// A list of column specs and lengths, at most [`MAX_COLUMNS`].
fn column_specs(rest: &mut &[u8]) -> Result<Vec<(u64, u64)>, SyncError> {
    let count = leb128(rest)?;
    if count > MAX_COLUMNS {
        return Err(bad("too many columns"));
    }
    (0..count)
        .map(|_| Ok((leb128(rest)?, leb128(rest)?)))
        .collect()
}

/// Inflates `data`, spending what it inflates to from `budget`.
fn inflate(data: &[u8], budget: &mut u64) -> Result<Vec<u8>, SyncError> {
    let mut inflated = Vec::new();
    DeflateDecoder::new(data)
        .take(budget.saturating_add(1))
        .read_to_end(&mut inflated)
        .map_err(|_| bad("compressed data that does not inflate"))?;
    *budget = budget
        .checked_sub(inflated.len() as u64)
        .ok_or(SyncError::TooLarge)?;
    Ok(inflated)
}

fn take<'a>(rest: &mut &'a [u8], length: u64) -> Result<&'a [u8], SyncError> {
    let length = usize::try_from(length).map_err(|_| bad("a length past its end"))?;
    let (taken, after) = rest
        .split_at_checked(length)
        .ok_or_else(|| bad("a length past its end"))?;
    *rest = after;
    Ok(taken)
}

fn leb128(rest: &mut &[u8]) -> Result<u64, SyncError> {
    let mut value: u64 = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, after) = rest.split_first().ok_or_else(|| bad("a cut number"))?;
        *rest = after;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(bad("a number too long"))
}

#[cfg(test)]
mod tests;
