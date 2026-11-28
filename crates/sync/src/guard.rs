//! Checks a peer's sync message before Automerge uses it. Automerge trusts what it decodes: a Bloom
//! filter with no bits divides by zero, one with billions of probes allocates and loops for minutes,
//! a hash asked for twice panics while the answer is built, and compressed data inflates without a
//! limit. Release builds abort on a panic, so any of these would end caldr, and again on every
//! reconnect. A paired device's key can be stolen: what it sends is checked here, and refused whole
//! when anything is off.
//!
//! The changes it carries go through the store's own checks ([`caldr_store::check_chunks`]), which
//! a backup's restore runs too: Automerge's sync sends changes as they are stored (change chunks)
//! or the whole document (a document chunk), never bundles.

use std::collections::HashSet;

use automerge::ChangeHash;
use automerge::sync::Message;
use caldr_store::{ChunkError, MAX_INFLATED, check_chunks, leb128};

use crate::SyncError;
use crate::wire::MAX_HEADS;

/// Automerge's own filters use 7 probes.
const MAX_PROBES: u64 = 32;
/// Automerge sends one summary of what it has.
const MAX_SUMMARIES: usize = 1;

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
        check_chunks(chunks, &mut budget).map_err(refused)?;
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

fn refused(error: ChunkError) -> SyncError {
    match error {
        ChunkError::Bad(what) => bad(what),
        ChunkError::TooLarge => SyncError::TooLarge,
    }
}

/// A Bloom filter as Automerge writes it: nothing for an empty one, else entries, bits per entry
/// and probes (LEB128), then the bits.
fn check_bloom(bytes: &[u8]) -> Result<(), SyncError> {
    if bytes.is_empty() {
        return Ok(());
    }
    let mut rest = bytes;
    let entries = leb128(&mut rest).map_err(refused)?;
    let bits_per_entry = leb128(&mut rest).map_err(refused)?;
    let probes = leb128(&mut rest).map_err(refused)?;
    if entries > 0 && (bits_per_entry == 0 || rest.is_empty()) {
        return Err(bad("a summary without bits"));
    }
    if probes > MAX_PROBES {
        return Err(bad("a summary probed too often"));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
