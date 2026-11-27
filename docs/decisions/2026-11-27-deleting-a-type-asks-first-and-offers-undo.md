# Deleting a type asks first and offers Undo

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21e4d-accc-7352-8bbc-72e31d477cc4

## Context

An imported calendar becomes a type: deleting it removes every event in it, 126 for one waste
collection feed. `docs/product.md` says no confirmation dialog for something that can be undone.
The owner asked that a calendar not be deleted by mistake, and chose between three options.

## Options

- **Undo only**, as deleting an event works: one stray click removes a whole calendar, and the six
  seconds of the toast are easy to miss.
- **Ask first, then Undo** (chosen): one more click, but the question names what goes ("Delete Work
  and its 3 events?").
- **Type the name to confirm**: safe, but slow, and a ceremony the product avoids.

## Decision

- "Delete type…" sits under the type's colours and reminder, never on the list itself. The question
  is inline, with focus on Cancel. Delete sends it, and the toast offers Undo for six seconds.
- Rust marks the type and each of its events `deleted_at` with one shared timestamp. Undo brings
  back exactly those events, not one deleted on its own earlier. Both are purged after 30 days, the
  same way deleted events are. A deleted type takes no new events or changes, and adoption never
  matches a type to a deleted one.
- Rust refuses to delete the last type, since every event needs one.
- An import ignores the events of a deleted type. Re-importing that calendar brings it back as a
  new type, while an event deleted on its own still stays deleted.

## Consequences

- An event another device adds to the type while it is deleted here stays visible, but its type is
  no longer listed. That can only happen between a delete and its sync.
- This is the one confirmation in the app. A second one needs the same reason: a delete whose undo
  is easy to miss and whose loss is large.
