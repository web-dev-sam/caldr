# Gestures on the time grid

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21b2b-9a54-758c-a0d9-a197324658e7

## Context

The day and week views take drags (create, move, resize; mouse and finger), a long press, and sideways
swipes, while a finger must still scroll the grid. Foldkit dispatches view handlers into a queue and
starts Subscriptions after the Model changes, so a listener started by a press can miss a quick click's
release. Chrome decides at touch start whether a touch may scroll (`touch-action`, and whether a
blocking `touchmove` listener exists then); a long press only knows later that it lifted something.
Pointer moves must be turned into a day column and minute, which reads the layout.

## Options

- **Pointer capture and element handlers**: Foldkit's `OnPointerMove` gives screen coordinates only and
  no pointer id, and capture needs a Command per press; reading the layout per move would be a Command
  per move.
- **Document listeners started per gesture**: the Foldkit DragAndDrop way; a click shorter than the
  queue's turn loses its release and leaves the gesture stuck.
- **Document listeners kept while a grid is on screen** (`keepAliveEquivalence`, reading the current
  gesture through `readDependencies`): every release in the window becomes a Message the update mostly
  ignores.
- **`touch-action: none` on event blocks**: no scrolling by dragging over an event, on a phone day mostly
  covered by events.
- **A move by the delta snapped** (09:05 → 09:15) **or the start snapped** (09:05 → 09:10).

## Decision

Listeners kept while a grid is on screen. Moves carry the grid point, measured in the listener. A
non-passive `touchmove` listener, there from before the touch starts, cancels scrolling only while a
finger drags a lifted event; elsewhere `touch-action: pan-y` lets the grid scroll and leaves sideways
swipes to the page. A lifted event is drawn in one layer over all day columns and its blocks stay in the
DOM, see-through and out of the pointer's way, so the finger's touch target is never removed (a removed
target stops `touchmove` reaching the document) and a screen reader still finds the event. The long
press is a Subscription alive while a finger holds, so it stops by itself and tests send its Message.
The start (or end) snaps to the 10-minute grid, once the pointer has moved half a step, so dragging shows
the times people type. The event moves in its own zone by the minutes its block moved on the home clock,
and keeps the length Rust has; a resize changes that length by the minutes the block's end moved.

## Consequences

Gestures are pure steps on a `Gesture` union, tested without a DOM. The listeners cost one Message per
pointer release or cancel anywhere in the window while a grid shows; with no gesture under way the update
returns the same Model, so nothing is drawn again. A mouse or pen whose release never reached the page is
noticed by its next move with no button down, and leaving the window stops a gesture. Two-finger use is
left alone: a second finger is ignored, which also means no pinch. When the event's zone and the home
zone change clocks on different dates, a move between those dates lands where the event's own clock says,
which can look an hour off the drop point on the home grid; the length never changes by a move. Revisit
if events in foreign zones get dragged often.
