//! Writing a new description into the stored text so that typing on two devices at once merges,
//! however long the description and however much of it changed.

use std::ops::Range;

use automerge::transaction::Transactable;
use automerge::{AutoCommit, ObjId, ObjType, ReadDoc, TextEncoding, Value};

use crate::StoreError;
use crate::events::DESCRIPTION;

/// Most bytes inserted or deleted for a change to be diffed by Automerge character by character.
/// Its diff takes time in the size of the change times the length of the text: minutes for a
/// rewritten 100 kB note, milliseconds within this bound.
const DIFFED_EDITS: usize = 1_000;

/// Most lines inserted or deleted for a bigger change to be spliced hunk by hunk, so that a paste
/// and an edit far from it leave the lines between them, and what another device did there, alone.
/// Past it the changed middle is replaced in one splice.
const DIFFED_LINE_EDITS: usize = 500;

/// A changed stretch: these bytes of the stored text become those of the new one.
type Hunk = (Range<usize>, Range<usize>);

pub(super) fn update_description(
    doc: &mut AutoCommit,
    event: &ObjId,
    description: &str,
) -> Result<(), StoreError> {
    let text = match doc.get(event, DESCRIPTION)? {
        Some((Value::Object(ObjType::Text), text)) => text,
        _ => doc.put_object(event, DESCRIPTION, ObjType::Text)?,
    };
    let current = doc.text(&text)?;
    if current == description {
        return Ok(());
    }
    let prefix = common_prefix(&current, description);
    let suffix = common_suffix(&current[prefix..], &description[prefix..]);
    let removed = &current[prefix..current.len() - suffix];
    let inserted = &description[prefix..description.len() - suffix];
    let pure = removed.is_empty() || inserted.is_empty();
    if !pure && within_edits(removed.as_bytes(), inserted.as_bytes(), DIFFED_EDITS) {
        doc.update_text(&text, description)?;
        return Ok(());
    }
    let Some(units) = unit_counter(doc.text_encoding()) else {
        let length = doc.length(&text);
        doc.splice_text(&text, 0, signed(length), description)?;
        return Ok(());
    };
    let hunks = if pure {
        None
    } else {
        line_hunks(removed, inserted, DIFFED_LINE_EDITS)
    }
    .unwrap_or_else(|| vec![(0..removed.len(), 0..inserted.len())]);
    // Spliced in order, each where the text written so far, the new one up to the hunk, ends.
    let (mut written, mut at) = (0, 0);
    for (old, new) in hunks {
        let (old, new) = (
            prefix + old.start..prefix + old.end,
            prefix + new.start..prefix + new.end,
        );
        let same = common_prefix(&current[old.clone()], &description[new.clone()]);
        let (old, new) = (old.start + same..old.end, new.start + same..new.end);
        let same = common_suffix(&current[old.clone()], &description[new.clone()]);
        let (old, new) = (old.start..old.end - same, new.start..new.end - same);
        at += units(&description[written..new.start]);
        let deleted = units(&current[old]);
        doc.splice_text(&text, at, signed(deleted), &description[new.clone()])?;
        at += units(&description[new.clone()]);
        written = new.end;
    }
    Ok(())
}

/// Counts a text's length in the units `encoding` counts positions in.
fn unit_counter(encoding: TextEncoding) -> Option<fn(&str) -> usize> {
    match encoding {
        TextEncoding::UnicodeCodePoint => Some(|part| part.chars().count()),
        TextEncoding::Utf8CodeUnit => Some(str::len),
        TextEncoding::Utf16CodeUnit => Some(|part| part.encode_utf16().count()),
        // Only for a complete match: the store's documents count code points, and counting grapheme
        // clusters takes a segmenter this crate does without.
        TextEncoding::GraphemeCluster => None,
    }
}

/// The length in bytes of the characters `old` and `new` start with alike.
fn common_prefix(old: &str, new: &str) -> usize {
    old.chars()
        .zip(new.chars())
        .take_while(|(old, new)| old == new)
        .map(|(same, _)| same.len_utf8())
        .sum()
}

/// The length in bytes of the characters `old` and `new` end with alike.
fn common_suffix(old: &str, new: &str) -> usize {
    old.chars()
        .rev()
        .zip(new.chars().rev())
        .take_while(|(old, new)| old == new)
        .map(|(same, _)| same.len_utf8())
        .sum()
}

/// Whether `old` turns into `new` with at most `limit` bytes inserted or deleted.
pub(in crate::events) fn within_edits(old: &[u8], new: &[u8], limit: usize) -> bool {
    search(old, new, limit, None).is_some()
}

/// The stretches of whole lines that differ between `old` and `new`, in order, when at most
/// `limit` lines are inserted or deleted.
fn line_hunks(old: &str, new: &str, limit: usize) -> Option<Vec<Hunk>> {
    let old_lines: Vec<&str> = old.split_inclusive('\n').collect();
    let new_lines: Vec<&str> = new.split_inclusive('\n').collect();
    let mut trace = Vec::new();
    let (edits, slot) = search(&old_lines, &new_lines, limit, Some(&mut trace))?;
    let starts = |lines: &[&str]| {
        let mut start = 0;
        let mut starts = Vec::with_capacity(lines.len() + 1);
        starts.push(0);
        starts.extend(lines.iter().map(|line| {
            start += line.len();
            start
        }));
        starts
    };
    let (old_at, new_at) = (starts(&old_lines), starts(&new_lines));
    let equal = equal_runs(
        &trace,
        limit + 1,
        edits,
        slot,
        old_lines.len(),
        new_lines.len(),
    )?;
    let mut hunks = Vec::new();
    let (mut x, mut y) = (0, 0);
    for (run_x, run_y, length) in equal {
        if (run_x, run_y) != (x, y) {
            hunks.push((old_at[x]..old_at[run_x], new_at[y]..new_at[run_y]));
        }
        (x, y) = (run_x + length, run_y + length);
    }
    Some(hunks)
}

/// Myers' greedy search for the fewest elements inserted into and deleted from `old` to make `new`,
/// given up past `limit`, in time about the length of both plus `limit` squared. Returns the number
/// of edits and the slot of the diagonal the search ended on; `trace` gets the furthest points
/// after each smaller number of edits, for [`equal_runs`].
///
/// `furthest[centre + k]` holds how far into `old` the paths with this many edits reach on
/// diagonal `k`, where a position `x` into `old` and `y` into `new` lie on diagonal `x - y`; `None`
/// where they leave the texts.
fn search<T: PartialEq>(
    old: &[T],
    new: &[T],
    limit: usize,
    mut trace: Option<&mut Vec<Option<usize>>>,
) -> Option<(usize, usize)> {
    if old.len().abs_diff(new.len()) > limit {
        return None;
    }
    let centre = limit + 1;
    let mut furthest = vec![None; 2 * limit + 3];
    for edits in 0..=limit {
        let slots = centre - edits..=centre + edits;
        for slot in slots.clone().step_by(2) {
            let start = if edits == 0 {
                Some(0)
            } else {
                last_edit(edits, slot, centre, (old.len(), new.len()), |at| {
                    furthest[at]
                })
                .map(|(x, _)| x)
            };
            furthest[slot] = start.map(|mut x| {
                let mut y = x + centre - slot;
                while x < old.len() && y < new.len() && old[x] == new[y] {
                    x += 1;
                    y += 1;
                }
                x
            });
            if furthest[slot] == Some(old.len()) && old.len() + centre == new.len() + slot {
                return Some((edits, slot));
            }
        }
        if let Some(trace) = trace.as_deref_mut() {
            trace.extend_from_slice(&furthest[slots]);
        }
    }
    None
}

/// Where the furthest path with `edits` edits on `slot`'s diagonal is after its last edit, before
/// its run of equal elements, and whether that edit inserted (coming from the diagonal above) or
/// deleted, given the furthest points one edit earlier at each slot (`previous`). `None` where both
/// ways leave the texts, of lengths `ends`.
fn last_edit(
    edits: usize,
    slot: usize,
    centre: usize,
    (old_end, new_end): (usize, usize),
    previous: impl Fn(usize) -> Option<usize>,
) -> Option<(usize, bool)> {
    let inserted = (slot < centre + edits)
        .then(|| previous(slot + 1))
        .flatten()
        .filter(|&x| x + centre <= new_end + slot);
    let deleted = (slot > centre - edits)
        .then(|| previous(slot - 1))
        .flatten()
        .map(|x| x + 1)
        .filter(|&x| x <= old_end);
    match (inserted, deleted) {
        (Some(inserted), Some(deleted)) if deleted > inserted => Some((deleted, false)),
        (Some(inserted), _) => Some((inserted, true)),
        (None, deleted) => deleted.map(|x| (x, false)),
    }
}

/// The runs of equal elements on the path [`search`] found, in order, as (start in `old`, start in
/// `new`, length), ending with an empty run at the end of both.
fn equal_runs(
    trace: &[Option<usize>],
    centre: usize,
    edits: usize,
    slot: usize,
    old_end: usize,
    new_end: usize,
) -> Option<Vec<(usize, usize, usize)>> {
    let mut runs = vec![(old_end, new_end, 0)];
    let (mut x, mut slot) = (old_end, slot);
    for edits in (1..=edits).rev() {
        // The furthest points after one edit fewer: `trace` holds `2 * e + 1` slots for each `e`.
        let block = (edits - 1) * (edits - 1);
        let first = centre + 1 - edits;
        let previous = |at: usize| trace[block + at - first];
        let (start, inserted) = last_edit(edits, slot, centre, (old_end, new_end), previous)?;
        if x > start {
            runs.push((start, start + centre - slot, x - start));
        }
        if inserted {
            slot += 1;
            x = start;
        } else {
            slot -= 1;
            x = start - 1;
        }
    }
    if x > 0 {
        runs.push((0, 0, x));
    }
    runs.reverse();
    Some(runs)
}

/// A text length as the count Automerge's splice deletes, which no length in memory exceeds.
fn signed(length: usize) -> isize {
    isize::try_from(length).unwrap_or(isize::MAX)
}
