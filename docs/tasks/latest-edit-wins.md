# The latest edit wins, and the history shows why

Written 2026-11-28 from a conversation with the owner. Ready once the owner says so; nothing here is
built yet.

## Why

Two devices edit the same field of one event while apart (the phone renames "Dentist" to "Dentist 10:00",
the desktop to "Dr. Meier"). Today Automerge keeps one value, the same on every device, but which one
follows its internal counters: from the user's side it is arbitrary. The owner wants **the latest edit to
win**, the rule a person expects.

## What stays as it is

- One Automerge document, synced as today; no hand-made action log (Automerge already is one, ordered by
  what each device had seen, which a wrong clock cannot fool).
- The description keeps merging as shared text: both sides' typing stays.
- Delete against edit: the delete wins, the edits stay, Undo brings the event back edited.
- Check-offs add up; new events on both sides are both kept.

## Slices

### 1. Latest edit wins for single-value fields

- Fields: title, type, time and day (start, end, all-day), repeat, reminder, place, "can be checked off",
  and a type's name, colour and default reminder.
- When concurrent edits conflict, the value whose edit is newest by the editing device's clock wins; equal
  times fall back to Automerge's own winner, so every device still shows the same.
- The stored format changes additively: files written before open, and a field edited by an older build
  still reads (it simply has no time, and loses to one that has). Rust owns the rule (`caldr-store` /
  `caldr-core`, no clock in core: the time is passed in).
- Clocks: a device whose clock is far ahead would win every conflict for as long as it is ahead. Decide
  whether to bound that (e.g. an edit dated later than the receiving device's now plus a margin counts as
  now) and record it.
- Tests: two documents edited apart, merged both ways, show the later edit on both; the tie case; an
  older file; a clock far ahead.

### 2. History

- Per event, a short history read from Automerge's change list: what changed, on which device (its paired
  name), when. E.g. "Moved to 10:00 on Pixel, 09:12".
- Shown in the event's panel behind a quiet control; a conflict that was decided by "latest wins" names
  the value that lost, so the user can put it back.
- Cost check: history at 1 000 and 10 000 events stays out of the grid's path (read on demand).

## Done when

`just check` passes; slice 1's merge tests and slice 2's view tests exist; `just sync-check` and
`just sync-emulator-check` still pass; a record for the rule and for the clock bound.
