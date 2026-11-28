# Phone month lists titles and the check-off box reaches 48 px

- Status: accepted
- Date: 2026-11-29
- Trace: omp session 01a22452-5df7-75a9-a9f8-1955c192b43f
- Supersedes: 2026-11-28-on-a-phone-controls-follow-android-touch-sizes

## Context

The owner's list (`docs/tasks/phone-polish.md`, items 12 and 14): the month on a phone shows events as
one-line titles, not only coloured lines (Google Calendar's month lists titles in their colour, as
many as fit, then "+N"); the check-off box is bigger. The superseded record had made both exceptions
to Android's touch sizes: the month showed dots, the checkbox inside a block reached 24 px. Its rule
stays: every touch target is 48 px under a coarse pointer, text and icons take Android's sizes only
in the `phone` variant, nothing changes under a mouse.

## Options

- **Month: a fixed number of lines on a phone**: a phone's height varies (and the month has five or
  six weeks), so a fixed count wastes rows on a tall phone or clips on a short one.
- **Month: CSS alone, overflow hidden**: shows as many as fit but cannot count the rest for "+N".
- **Month: measure the lines a week holds and lay out that many** (chosen): a Mount on the weeks
  measures the first week (ResizeObserver, so turning the phone counts) and sends the count; the
  view takes it on a phone-narrow window and keeps three lines on a wider one, where the desktop
  layout must not change.
- **Checkbox: 48 px reach only where it fits**: a block 20 minutes tall is 17 px; the owner asked for
  48 px anyway, and a finger aiming at the box should get it.

## Decision

- On a phone-narrow window each day lists one-line titles (no time) on its type's low-saturation fill,
  12 px text on a 16 px line, bars of all-day events too, as many as the measured lines hold, the last
  line "+N" when more remain. The checkbox stays off the narrow month: its day view has it.
- The check-off box is 16 px on a phone (was 12), 14 px under a mouse (was 12), 12 px in the desktop
  month (was 10). Under a coarse pointer its hit area is 48 px tall, anchored at its block's top-left
  corner, never above or left of it: as wide as the block's 24 px gutter in the week, 48 px square in
  the day view and on all-day bars. It takes no layer of its own, so a block drawn later covers it.
- Unchanged: 48 px touch targets; on a phone 24 px icons in buttons, 14 px labels, 16 px field text,
  a 22 px title, 20 px day numbers with the weekday above in the week, 12 px hour labels, 13 px event
  text; the sheet at most 80 % of the screen; an hour 51.75 px.

## Consequences

- The hit area runs below a short block (17 px for 20 minutes) into the slot or the gutter of the
  event under it, where that event, drawn later, covers it; the middle of a block always opens its
  event. A check-off by mistake is undone by the same tap.
- The month draws once with three lines, then once more when the measure arrives.
- Exceptions left under 48 px: the month's "+N" and the lifted event's resize grip.
