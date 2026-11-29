# Weekly is a repeat mode of its own

- Status: accepted
- Date: 2026-11-29
- Trace: omp session 01a224bf-b2ad-71d5-a549-d226332551a6

## Context

"Every week on Mo and Tu" took Every → 1 → week and then the day chips, three steps behind a
generic control; the Pattern mode looks like an alternative but counts days from the start, so it is
hard to read when the series does not start on a Monday. The owner asked for an obvious choice. The
store's `Rule` already says it (`FREQ=WEEKLY;BYDAY=MO,TU`).

## Options

- **A new rule kind for weekly days**: a second way to store what `Rule` stores, a migration for
  sync and `.ics`; lost.
- **Make Every default to week with the chips shown**: still hides weekly behind a number and a
  unit, and every-N-days users pay for it; lost.
- **A Weekly segment in the repeat modes**: the chips show at once, the start's weekday on; it writes
  exactly Every 1 week with those days, and a saved rule every 1 week opens as Weekly. Every stays for
  other intervals and units.

## Decision

The third: one more segment, no new data. The two modes share the weekday field, and Every chosen
after Weekly counts in weeks, so the days picked stay in sight and switching loses nothing. Both
write the same rule, so the choice is only in the editor; a save and the preview keep a saved rule
(with parts the fields cannot show) while the fields still make it, whichever of the two shows it.

Five segments must fit one row in a 360 dp phone's sheet (328 px) and the desktop panel's 288 px:
"After completed" became "After done" (its fields still read "N days after I check it off"), the
shared segmented control takes 7 px side padding instead of 10 everywhere (phone segments stretch
to fill the row, so their tap targets do not shrink), and it wraps onto a second row rather than
clip when choices are wider than their space (the monthly "On the last Thursday" row could clip
before).

## Consequences

A weekly series is two taps to set up and reads as what it is. A rule every 1 week with parts the
fields cannot show opens as Weekly with the existing "more rules than shown" note. A sixth mode, or
longer labels, would wrap the row; revisit the labels then rather than the padding.
