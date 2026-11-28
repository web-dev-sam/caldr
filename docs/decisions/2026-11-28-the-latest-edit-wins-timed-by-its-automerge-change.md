# The latest edit wins, timed by its Automerge change

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a22181-7171-72fd-b6ba-422ac93b0e26

## Context

Two devices that change one field while apart both keep their value in the document; Automerge shows
the one its op ids pick, which to the user is arbitrary. The owner wants the newest edit by the
editing device's clock to show (`docs/tasks/latest-edit-wins.md`). The format must change additively
(older files open, older builds keep reading what newer ones write), an operation reads only its own
path, saves stay whole, and reading at 10 000 events must cost about what it did. The history the
next slice shows reads "when" from Automerge's change list, so changes need a time anyway.

## Options

- **The Automerge change's timestamp** (chosen): every change the store commits carries the clock's
  time (milliseconds); a conflicting value's time is its op's change's. The format does not change.
  Looking a change up per value rebuilds it (50 µs for one edit, 13 ms for a 25 000-op import), so
  the times of all changes are read once on open from their metadata (2 ms at 10 000 changes) and
  kept current on commit, merge and adoption.
- **Each field a `{value, at}` map, written whole**: value and time conflict together, but an older
  build expects `title` to be text, finds a map and cannot read the event.
- **Sibling `<field>_at` keys**: they conflict apart from the value, so pairing needs op ids anyway;
  twice the keys, and `override/<start>/title_at` would show older builds an empty changed
  occurrence. It would also repeat the time the change already carries.

## Decision

Change timestamps. Every read of a single-value key goes through one reader, not a list of fields:
when the key holds concurrent values, the newest edit shows (`caldr_core::latest_edit`); equal times,
and values with no time (older builds commit without one), go to Automerge's own order, so every
device shows the same. A map's time is the newest of its own and its fields' edits, so a `when`
replaced on two devices goes to the one edited last, a resize inside it included.

Writes compare with the value shown, so the value that lost can be put back (comparing with
Automerge's pick would write nothing). Removing an event's place or a type's default reminder now
writes a value (a blank place, null), which every build reads as none: Automerge keeps a concurrent
put over a delete whatever the times, a value loses only to a later edit.

Measured with the store's speed tests, release build, this desktop, median of three:

| 10 000 events                                   | before  | after   |
| ----------------------------------------------- | ------- | ------- |
| one change, 312 KiB: open (index)               | 264 ms (55 ms) | 233 ms (53 ms) |
| one change: week query, past places             | 0.95 ms, 58 ms | 0.87 ms, 55 ms |
| a change each, 48 conflicting titles: open      | 161 ms  | 150 ms  |
| a change each, 48 conflicting titles: week query | 0.76 ms | 0.85 ms |
| 1 000 series: open, week query                  | 31 ms, 8.4 ms | 31 ms, 8.2 ms |

Before, the 48 titles show Automerge's pick; after, the later edit. Reading the change times on
open is within the noise.

## Consequences

- A device still on an older build shows Automerge's pick until it is updated.
- A change between timed and all-day replaces the whole `when`; a move inside the old one made on
  another device is lost with it, whatever the times. Writing the whole `when` on every move would
  fix that and lose the merge of a resize on one device with a move on the other.
- Adopting a document when pairing reads both documents' change times and copies each field as
  shown.
- A value written by the operation under way has no change yet; it counts as made now, so the
  index and the value an operation returns show it.
- Automerge's patches follow its own pick, so a merge that changes a value it does not pick names no
  change; a merge indexes again, besides what its patches name, every event holding concurrent
  values.
- Revisit the cache of change times if Automerge offers an op's change time from a shared
  reference.
