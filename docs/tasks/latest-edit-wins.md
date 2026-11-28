# The latest edit wins

Written 2026-11-28 from a conversation with the owner.

## Status

Done: `c56bf75` (the latest edit wins), records
`2026-11-28-the-latest-edit-wins-timed-by-its-automerge-change` and
`2026-11-28-an-edit-dated-far-ahead-of-the-reading-clock-count`. A history view was planned as a second
slice and dropped by the owner (2026-11-28): no history view, no lost-value hint, no put back.

## Why

Two devices edit the same field of one event while apart (the phone renames "Dentist" to "Dentist 10:00",
the desktop to "Dr. Meier"). Before, Automerge kept one value, the same on every device, but which one
followed its internal counters: from the user's side it was arbitrary. The owner wants **the latest edit
to win**, the rule a person expects.

## What stays as it is

- One Automerge document, synced as before; no hand-made action log (Automerge already is one, ordered by
  what each device had seen, which a wrong clock cannot fool).
- The description keeps merging as shared text: both sides' typing stays.
- Delete against edit: the delete wins, the edits stay, Undo brings the event back edited.
- Check-offs add up; new events on both sides are both kept.

## What was built

- Fields: title, type, time and day (start, end, all-day), repeat, reminder, place, "can be checked off",
  and a type's name, colour and default reminder.
- When concurrent edits conflict, the value whose edit is newest by the editing device's clock wins; equal
  times fall back to Automerge's own winner, so every device still shows the same.
- No format change: older files open, and a field edited by an older build loses to one with a time.
- An edit dated more than 24 h after the reading device's clock counts as undated.
