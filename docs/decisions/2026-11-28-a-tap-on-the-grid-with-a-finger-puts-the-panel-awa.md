# A tap on the grid with a finger puts an unchanged panel away

- Status: superseded by 2026-11-29-on-a-phone-a-tap-makes-an-event-and-a-hold-opens-a
- Date: 2026-11-28
- Trace: omp session 01a21f8d-a6ea-7776-af12-567a22a9d83e

## Context

The phone gestures say a tap anywhere else cancels what a long press started. For a lifted event it
did. A long-press draft opens the bottom sheet, which leaves a strip of the grid visible above it; a
finger's tap there did nothing, because a tap on an empty slot never creates on a touchscreen (a tap
that is the start of a scroll must not), so the sheet stayed until Discard or Back.

## Options

- **Leave it**: Discard and Back already put the sheet away; the grid strip stays dead.
- **Close the panel whatever it holds**: like Android's own sheets, but a stray tap on the strip
  above the sheet would throw away a typed title or edited times.
- **Close it only when it holds no changes** (chosen), whether a draft or a saved event.
- **Only a draft**: two rules for one sheet, and a saved event's sheet would stay as dead.

## Decision

A finger's tap on an empty slot puts the open panel away when it holds no changes: a draft still as it
opened, or a saved event whose save would send an empty patch. That is the "tap elsewhere cancels" a
long press promises, and nothing is lost by it. A panel with changes stays open; only Discard or Back,
which say so, put it away. The comparison is the one Save makes, so "unchanged" means what Save would
not send; a draft now keeps the fields it opened with for it. A mouse's click on a slot still makes a
draft there.

## Consequences

A stray tap never loses typing. A tap on another event still opens that event instead. A tap that
leaves a changed panel open does nothing visible but take focus out of the field.
