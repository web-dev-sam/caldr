# A hold opens a day or week after a 300 ms fill

- Status: accepted
- Date: 2026-11-29
- Trace: omp session 01a224bf-b2a9-738e-b0ef-f41ed078186e
- Supersedes: 2026-11-29-on-a-phone-a-tap-makes-an-event-and-a-hold-opens-a

## Context

The owner found the hold that opens a day in the week, or a week in the month, a bit slow
(`docs/tasks/calendar-visibility-backups-weekly.md`, item 4). It was the 400 ms long press, then a
500 ms fill, so the place opened 900 ms after the finger came down.

## Options

- **Shorten the fill to 300 ms, keep the 400 ms recognition** (chosen): the place opens at 700 ms;
  a tap and the start of a scroll are still told apart from a hold as before, and the fill is still
  long enough to be seen and let go of.
- **Shorten the recognition**: the long press also lifts events and holds new ones in the day view;
  a shorter one would turn slow taps and scrolls into those.
- **Drop the fill, open at the long press**: nothing would show that a hold is opening a place, and a
  hold meant to scroll could not be taken back.

## Decision

Everything the superseded record decided stands (a tap makes an event, a hold in the week opens the
day, in the month the week; ticks; slop and lifting cancel), with one change: the fill, drawn by CSS
from the moment the hold is recognised, runs 300 ms instead of 500 ms, and the place opens at its end.

## Consequences

- The place opens 700 ms after the finger came down.
- A slow tap (400 ms or more) in the week view still shows the hold and opens nothing.
