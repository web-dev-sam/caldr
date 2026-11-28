//! Checks Automerge data from outside before Automerge reads it. Automerge trusts what it decodes:
//! compressed data inflates without a limit, a change naming an author after its actor's first
//! asserts, and a bundle's columns inflate unchecked. Release builds abort on a panic, so any of
//! these would end caldr. Sync runs these checks on what a peer sends, a backup's restore on the
//! file the person picked: anyone holding the calendar's public backup key can make one.

use std::io::Read;

use flate2::bufread::DeflateDecoder;

/// What Automerge data's compressed parts may inflate to, together: a whole 10 000-event document
/// holds a few megabytes.
pub const MAX_INFLATED: u64 = 64 << 20;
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

/// Why Automerge data was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ChunkError {
    /// Something Automerge could crash on, as a phrase: "a cut chunk".
    #[error("{0}")]
    Bad(&'static str),
    /// Its compressed parts inflate past the budget.
    #[error("compressed data past the size limit")]
    TooLarge,
}

/// Checks `bytes`, one or more Automerge chunks back to back (a saved document, changes), spending
/// what their compressed parts inflate to from `budget`. Only documents and changes pass: Automerge
/// never saves or syncs a bundle.
pub fn check_chunks(bytes: &[u8], budget: &mut u64) -> Result<(), ChunkError> {
    let mut rest = bytes;
    while !rest.is_empty() {
        let (header, after) = rest
            .split_at_checked(9)
            .ok_or(ChunkError::Bad("a cut chunk"))?;
        if header[..4] != MAGIC {
            return Err(ChunkError::Bad("a chunk that is not Automerge's"));
        }
        rest = after;
        let length = leb128(&mut rest)?;
        let data = take(&mut rest, length)?;
        match header[8] {
            DOCUMENT => check_document(data, budget)?,
            CHANGE => check_change(data)?,
            COMPRESSED_CHANGE => check_change(&inflate(data, budget)?)?,
            _ => {
                return Err(ChunkError::Bad(
                    "a chunk that is not a document or a change",
                ));
            }
        }
    }
    Ok(())
}

/// A document chunk: actors, heads, the change and op column specs with their lengths, then the
/// columns in that order. A column whose spec says so is compressed.
fn check_document(data: &[u8], budget: &mut u64) -> Result<(), ChunkError> {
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
            .ok_or(ChunkError::Bad("too many heads"))?,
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
fn check_change(data: &[u8]) -> Result<(), ChunkError> {
    let mut rest = data;
    let dependencies = leb128(&mut rest)?;
    take(
        &mut rest,
        dependencies
            .checked_mul(HASH_LEN as u64)
            .ok_or(ChunkError::Bad("too many dependencies"))?,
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
        return Err(ChunkError::Bad(
            "an author on a change after an actor's first",
        ));
    }
    Ok(())
}

/// A list of column specs and lengths, at most [`MAX_COLUMNS`].
fn column_specs(rest: &mut &[u8]) -> Result<Vec<(u64, u64)>, ChunkError> {
    let count = leb128(rest)?;
    if count > MAX_COLUMNS {
        return Err(ChunkError::Bad("too many columns"));
    }
    (0..count)
        .map(|_| Ok((leb128(rest)?, leb128(rest)?)))
        .collect()
}

/// Inflates `data`, spending what it inflates to from `budget`.
fn inflate(data: &[u8], budget: &mut u64) -> Result<Vec<u8>, ChunkError> {
    let mut inflated = Vec::new();
    DeflateDecoder::new(data)
        .take(budget.saturating_add(1))
        .read_to_end(&mut inflated)
        .map_err(|_| ChunkError::Bad("compressed data that does not inflate"))?;
    *budget = budget
        .checked_sub(inflated.len() as u64)
        .ok_or(ChunkError::TooLarge)?;
    Ok(inflated)
}

fn take<'a>(rest: &mut &'a [u8], length: u64) -> Result<&'a [u8], ChunkError> {
    let past = ChunkError::Bad("a length past its end");
    let length = usize::try_from(length).map_err(|_| past)?;
    let (taken, after) = rest.split_at_checked(length).ok_or(past)?;
    *rest = after;
    Ok(taken)
}

/// Reads an unsigned LEB128 number, as Automerge writes its lengths and counts, off the front of
/// `rest`.
pub fn leb128(rest: &mut &[u8]) -> Result<u64, ChunkError> {
    let mut value: u64 = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, after) = rest.split_first().ok_or(ChunkError::Bad("a cut number"))?;
        *rest = after;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(ChunkError::Bad("a number too long"))
}

#[cfg(test)]
mod tests;
