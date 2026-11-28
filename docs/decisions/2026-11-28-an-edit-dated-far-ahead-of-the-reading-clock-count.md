# An edit dated far ahead of the reading clock counts as undated

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a22181-7171-72fd-b6ba-422ac93b0e26

## Context

The latest edit wins by the editing device's clock (record
`2026-11-28-the-latest-edit-wins-timed-by-its-automerge-change`). A device whose clock runs ahead
dates its edits ahead and wins every conflict for as long as it is ahead: a phone a year off would
win for a year. A change's time is part of its hash, so it cannot be corrected after it is made.

## Options

- **No bound**: the far-ahead device wins every conflict until real time passes its stamps.
- **Later than the reader's now plus a margin counts as now**: an edit counted as now still beats
  every edit made before now, which a rival edit always was. It only orders two far-ahead edits.
- **Bounded by the changes made after it**: deterministic from the change graph, but a later change
  only proves the edit came before it, not before the rival it is concurrent with.
- **Later than the reader's now plus a margin counts as undated** (chosen): it loses to any dated
  edit, and among undated ones Automerge's order decides, as for edits from older builds.

## Decision

The last, with a margin of 24 hours (`caldr_core::EDIT_CLOCK_MARGIN`). Skews of minutes or hours (a
clock set by hand, a zone mistaken for UTC) stay inside it and count with their time, so their
result does not change later; only a clock wrong by more than a day loses its lead. The rule is in
`caldr-core` with `now` passed in; the store passes its clock.

## Consequences

- The device whose clock is ahead judges by its own clock, so it shows its own edit until its clock
  is right; the others show the dated rival.
- When the real time reaches the far-ahead stamp, the edit counts again: a conflict nobody touched
  since then turns to it. The index takes that up the next time the event changes or caldr opens.
- A clock far behind is not bounded: its edits lose every conflict with an edit made apart, even one
  made before them, for as long as it is behind. Nothing tells a clock behind from an edit made long
  ago on a device that was away; edits it makes after seeing the others' are no conflict, so they
  show.
- Each time is bounded before a map takes its newest, so one field dated far ahead leaves the rest
  of a `when` or place dated.
