# A long press on a slot opens the draft when the finger lifts

- Status: superseded by 2026-11-29-on-a-phone-a-tap-makes-an-event-and-a-hold-opens-a
- Date: 2026-11-28
- Trace: omp session 01a21f8d-a6ea-7776-af12-567a22a9d83e

## Context

A finger's long press on an empty slot opened a 20-minute draft at once, the finger still down. On the
`caldr` emulator two things went wrong. The draft's title took focus, but the keyboard did not come
up: Chrome shows it for a focus only during a user activation, and a touch grants one on release, not
on press. Typing went nowhere until the title was tapped. And dragging on from the long press did
nothing, so a finger could not drag across slots to set the start and the end, as the product promises
and a mouse already can.

## Options

- **Open at the press, focus the title again on release**: fixes the keyboard, leaves no drag.
- **Hold a new event under the finger, open the draft on release** (chosen).

## Decision

The long press ticks and holds a new event of the default length (20 minutes) in the slot, drawn as a
mouse's drag draws it. Moving the finger past the slop drags its end (or its start, upwards) in
10-minute steps, a tick a step, as a mouse does; the grid does not scroll meanwhile. Letting go opens
the draft with those times, and its focus on the title now falls in the release's activation, so the
keyboard comes up. One gesture serves both, as it does for lifting an event.

## Consequences

The draft shows only once the finger lifts; until then the held block and the tick say the press took.
A finger resting at the grid's edge does not scroll it until it has moved, as with a lifted event.
