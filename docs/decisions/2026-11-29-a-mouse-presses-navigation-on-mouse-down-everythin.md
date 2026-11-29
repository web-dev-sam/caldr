# A mouse presses navigation on mouse-down, everything else on the click

- Status: accepted
- Date: 2026-11-29
- Trace: omp session 01a2248e-4be6-77d6-8bd8-2e47cb8d7806

## Context

The owner's list (`docs/tasks/phone-polish.md`, item 9): on the desktop, presses act as the mouse
button goes down, for a quicker feel; never on a phone; never for Discard, Delete, Cancel, Save or any
control whose accidental press one more click can't undo. A click is also the way back from a press
begun by mistake: move away before letting go and nothing happens. Acting on the press gives that up,
so only controls where a mistake costs one more click may do it.

Foldkit's `OnClick` dispatches a fixed Message and never sees the event; `OnPointerDown` gets the
pointer type and button but no modifier keys. Neither can tell the click that ends a press (to be
ignored) from the click of Enter, Space or a screen reader (to be kept).

## Options

- **`OnPointerDown` plus `OnClick` on each control, the repeat dropped in the Model**: every page
  would carry a "pressed, ignore the next click" flag and a wrapper Message per control; a press
  dragged off its control never gets its click and leaves the flag set, eating the keyboard's next
  activation. Gesture state spread through every Model, for an input detail.
- **Replace the click with pointerdown, pointerup and Enter/Space handlers**: screen readers
  (TalkBack, Orca) activate with a bare click, which nothing would hear; Space acts on keyup, Enter on
  keydown, links and labels have their own activation: all of it rebuilt by hand.
- **One listener on the window, a `data-press="down"` mark on the control** (chosen): on a plain
  press of a mouse's main button (no modifier key) on a marked control it clicks the control, a task
  later (after the press has moved focus, as a click's press would); the pointer click that press
  ends in (`detail` above 0) is swallowed in the capture phase, before the control's handler and
  Foldkit's link routing, wherever the button came up. Keyboard and screen-reader clicks have a
  `detail` of 0 and are never swallowed; a finger's or a pen's press is not acted on, so a touch that
  starts a scroll never acts.

## Decision

The window listener (`components/pressOnDown.ts`, installed in `entry.ts`) and its one mark,
`pressOnDown(h)`. Controls keep their `OnClick`/`OnChange` unchanged, so every other path (keyboard,
screen reader, finger, pen, tests) is the one it was. `segmentedView` and `switchView` mark themselves;
a link or button is marked at its call site.

Marked: navigation (previous, next, Today, Day/Week/Month, links to pages, back links, "Open
backups", a month's day number and "+N more"), the drawer (open, close, its backdrop), disclosures
("Pair a device", a calendar's colour and reminder, `details` summaries), opening an event that
cannot be dragged (month chips, all-day events), choices (segmented options, the event's calendar,
All day, Can be checked off) and switches. Left on the click: anything that saves, deletes, sends,
cancels, creates, copies, opens another app or the system's file picker, retries, undoes, the check-off
box, renaming, and a timed event in the week or day, whose press starts a drag.

A mark comes off while acting would drop something: the Backups back link while new words are shown
or a backup key is typed or previewed; the Devices back link while a code is shown, typed or joined,
or a rename or unpair is under way; "Pair a device" once open (closing stops a code shown); events
while the open panel holds changes.

## Consequences

A control is opted in by adding the mark; reviewers check it against the rule above. Scene tests run
handlers one by one and cannot see the browser's press-then-click sequence: the listener is tested on
real elements (`pressOnDown.test.ts`), and scene tests check which controls carry the mark. Revisit if
Foldkit's click handler comes to receive the event (`detail`), which would let the mark live in the
view alone.
