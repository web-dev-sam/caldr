# On a phone the view switch sits at the bottom and New event floats

- Status: accepted
- Date: 2026-11-29
- Trace: omp session 01a22452-5df7-75a9-a9f8-1955c192b43f
- Supersedes: 2026-11-27-on-a-phone-the-day-controls-sit-at-the-bottom

## Context

The owner's list (`docs/tasks/phone-polish.md`, items 5, 10 and 13): on a phone the week is the view
to open on; Day/Week/Month and previous/Today/next swap places, the switch going into thumb reach,
since swiping already steps the days; New event about 25 % bigger and icon only, everywhere. The bar
at the bottom held Today, the arrows and a labelled New event; the top held the switch.

## Options

- **Switch alone in the bottom bar, New event a floating button above its right end** (chosen):
  Android's place for a screen's main action, and the switch gets the bar's middle, where either
  thumb reaches.
- **Switch and New event side by side in the bar**: a 60 px button does not fit the 3.5 rem bar;
  growing the bar takes grid height on every screen.
- **Previous/Today/next stay at the bottom beside the switch**: no room for both at 360 px.

## Decision

- `/` opens today's week on any window, so the home no longer waits for the window's width.
- On a phone the switch sits centred in the bottom bar (3.5 rem, as before), Today between the arrows
  at the right of the top bar after the title, and New event floats 1 rem above the bar's right end,
  a 60 px square (48 px × 1.25) with a 30 px plus. On a desktop the switch and the arrows stay where
  they were; New event is a 36 px square (28 px × 1.25) with an 18 px plus. Its name is "New event"
  for screen readers and tests, its tooltip "New event (N)".
- Unchanged from the superseded record: `phone` is a coarse pointer narrower than `sm`; the controls
  are the same elements on both, moved by CSS, so tests and keyboards see one copy; the sheet keeps
  its actions at its foot above the keyboard; a saved event opened on a phone focuses the panel; Back
  puts away the drawer, the panel or the grid's question, and leaves the history to the WebView
  otherwise.

## Consequences

- The floating button covers a 60 px corner of the grid's last day: the time grid scrolls it free;
  in the month it lies over the last Saturday and Sunday, whose events stay a tap away in the day.
- Week and day steps still add history entries, so Back steps back through the places visited.
