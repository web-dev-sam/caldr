# Calendars keep the order a person sets, synced

- Status: accepted
- Date: 2026-12-01
- Trace: omp session 01a23197-49bd-7484-b57f-cf0b9982ac11

## Context

The calendar list was sorted by name, and a new event goes into the first calendar shown. After a
Google import the owner's new events all landed in "Birthdays", the first by name, and the order
could not be changed.

## Options

Where the order lives:

- **The document, synced** (chosen): the phone and the desktop list alike and put new events in the
  same calendar. Hiding stays per device, so a device can still skip a calendar.
- **`device.json`, per device**: each device keeps its own order, so a new event goes into a
  different calendar depending on which device made it.

How it is stored:

- **A number per type, halfway between its neighbours'** (chosen): a move writes one key of one
  type, so moves of different types on two devices merge (store rule: an operation touches only its
  own path). Equal numbers fall back to name, then id. The first move in a document from before the
  order numbers every type once; so does a gap with no float left between.
- **One list of ids at the root**: concurrent moves of the same type duplicate it in an Automerge
  list, and every move rewrites shared state.
- **Renumber all types on every move**: two devices moving different types overwrite each other.

How a person moves one:

- **"Move up" / "Move down" under the calendar's colours and reminder** (chosen): the plain path,
  works the same with a keyboard, a screen reader and a finger; a few presses for a handful of
  calendars. Buttons at the end of the list are `aria-disabled` so focus stays on them.
- **Drag in the sidebar**: quicker for a mouse, but it needs a gesture on top of the grid's, a
  keyboard path beside it, and a long-press on the phone. A possible shortcut later, not the plain
  path.

## Decision

Each type holds a float `place` in the document; types without one (older files) list first by name,
as before. A new type goes last. `move_type` takes one step up or down and Rust computes the new
place; the frontend reloads the list.

## Consequences

- New calendars appear at the end, no longer by name, and a rename no longer moves one.
- Seeded scenarios list their calendars in the order they are added.
- A drag to reorder would call the same store operation with a target instead of a step.
