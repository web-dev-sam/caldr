# Store operations touch only their own path

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a2190e-473e-754b-aed4-5cc4eff504a3

## Context

`add_calendar` hydrated the whole document into a `Book`, inserted one calendar and reconciled the whole
`Book` back. The `ipc-command` skill named it as the example, and all four agents in the trial copied it;
with events nested in calendars, listing calendar names read every event of every calendar. Measured on
20,000 calendars (release build): one `add_calendar` took a median 353 ms. A second trial agent showed
that loading a damaged file "as far as it loads" and saving afterwards overwrites the unreadable rest
for good (one flipped byte, two calendars gone after the next save).

## Options

- **Whole-document hydrate and reconcile**: simplest to write; every operation costs the whole document.
- **Path-scoped `hydrate_prop` / `reconcile_prop`**: each operation reads and writes only its key;
  stored structs list only the fields that operation needs.
- **Hand-written Automerge calls everywhere**: no autosurgeon, more code per operation.

## Decision

Path-scoped. Listing reads `calendars` with a struct of the calendar's own fields, so whatever a
calendar holds later is not read; adding writes one key of the `calendars` map. Fields a build does not
know survive its changes. Same measurement after: 16.6 ms per add, now almost all of it the whole-file
save. A file that does not load whole is refused and left untouched; repairing it is a separate,
explicit act that keeps the original first.

## Consequences

Each new operation names its path; the store's tests cover that unknown fields survive and damaged
files stay untouched. Two devices that each create `calendars` before ever syncing hold two different
maps under the same key, and a merge keeps only one: devices must start from one shared document, which
the sync design has to guarantee.
