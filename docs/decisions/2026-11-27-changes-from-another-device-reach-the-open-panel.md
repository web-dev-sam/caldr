# Changes from another device reach the open panel

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21dbf-3381-7476-accd-b42dcbec754b

## Context

Sync merges another device's edits while the editor panel may be open on the same event, with
edits typed here and not saved. The panel holds its own copy of the fields; a save sends only the
fields edited since it opened (the patch), so an untouched field never overwrites the other
device's value. A grid only lists the occurrences on its days: one missing from the fresh grid was
deleted, or moved off those days. Editing a deleted event succeeds and keeps it deleted (the sync
design: delete wins, edits stay under it), and so does "this and following" on a deleted series:
the part split off is deleted too (`Store::apply`).

## Options

- **Close the panel when its event changes or goes**, as a delete on this device does: loses the
  person's typed edits for a change they did not make.
- **Leave the panel as it opened, silently**: its untouched fields show stale values that a save
  would not even send, so what the panel shows and what is saved differ.
- **Ask which version to keep**: a dialog for a rare case, against "no confirmation for something
  that can be undone"; the patch already merges per field.
- **Follow per field, say it quietly** (chosen).

## Decision

After another device's change, the saved event open in the panel is looked up in the fresh grid of
the place on screen; when it is not there, Rust is asked for that one occurrence
(`find_occurrence`: shown where it is now, deleted, or gone). Changed or moved: it becomes what the
panel opened with, a field edited here keeps the edit and every other field takes the other
device's value (a moved event's date too, as after a drag), and a quiet line says "Changed on
another device. Your edits here stay." The panel now shows exactly what Save will leave in the
calendar. A "which occurrences?" asked about the old values is put away and focus goes to Save.
Deleted: the panel stays as it is and says "Deleted on another device. Saving keeps it deleted.";
a delete undone there takes the line away again at the next change. A draft (a new event) is never
touched. Only a change from another device runs this; an import, made from its own page, keeps the
plain refetch.

## Consequences

No edit is lost and nothing asks. A deleted event cannot be brought back from the panel; Undo on
the device that deleted it, or entering it again, does. Worth an offer to restore if the note
confuses in practice.
