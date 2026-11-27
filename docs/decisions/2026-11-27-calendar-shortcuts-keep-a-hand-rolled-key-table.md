# Calendar shortcuts keep a hand-rolled key table

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21ed8-cd87-72ba-8b72-843c718ab3de

## Context

The Foldkit audit (`docs/tasks/foldkit-audit.md`, slice 3) noted that the calendar's shortcut table in
`page/calendar/subscription.ts` re-implements `Dom.streamFromKeyBindings`, to be adopted only if the
behaviour holds. Reading the helper (`repos/foldkit/packages/foldkit/src/dom/streamFromKeyBindings.ts`):
a press matches only when `event.shiftKey` equals the binding's Shift exactly, and repeats are dropped
unless each binding sets `whenRepeated: 'Allow'`. The table today allows Shift (Shift+K, or any
shortcut with Shift held, still navigates) and lets a held arrow repeat. No existing test drives these
paths through the DOM (the stories send `PressedShortcut` directly), so the tests would not have caught
the change.

## Options

- **`Dom.streamFromKeyBindings`**: one less table, but Shift+letter stops working unless every key is
  bound twice (plain and `Shift+`), and every binding needs `whenRepeated: 'Allow'` to keep repeats.
- **Keep the table**: about 30 lines of our own matching, with a NOTE pointing here.

## Decision

Keep the table. The helper's exact-Shift match changes what users get, and doubling every binding to
undo it costs more than the table it would replace; the audit approved the switch only if nothing
changed.

## Consequences

Key sequences (`g` then `t`) would need the helper; adopting it then means binding the Shift variants
and opting each binding into repeats, or Foldkit gaining a Shift-agnostic match.
