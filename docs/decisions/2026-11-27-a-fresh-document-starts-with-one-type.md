# A fresh document starts with one type

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21bd3-eee8-71cf-bfad-5b5db6b1e55b

## Context

Every event belongs to a type (*Types replace calendars*), and Rust refuses an event without one. A
fresh install had no types, so the first click on the grid opened a panel saying "No types yet: add one
in the sidebar", and saving failed: the very first thing a newcomer tries was a riddle. Pairing (M5)
adopts the other device's document and copies the joining device's own types into it by id.

## Options

- **One type when the app opens a document that has none**: the grid works on first sight; the type is
  visible in the sidebar, where it can be renamed or recoloured like any other. Costs one type that
  pairing copies if the joining device was used alone first.
- **Create it on the first save of an event without a type**: nothing is written until it is needed,
  but the panel has to show a type that does not exist yet (a stand-in in the frontend, or no type
  choice at all) until the save, and the sidebar is empty until then.
- **Ask for a first type in a welcome step**: a second screen and a question with an obvious answer.

## Decision

When the app opens a document with no types, it adds one named "Personal" in the least-used colour
(slate, as the first), and saves it. It happens in the app's setup, not in `Store::open`, so the store,
its tests and the import tool still open a missing file as an empty document. A document that has
types, whether made here or imported, is never given another.

An import into a fresh install does not leave an empty "Personal" beside the imported calendars: while
"Personal" is the only type, as it was added (name, colour, no default reminder) and the document
holds no events, the first calendar that needs a new type takes it over, renamed after the calendar.

## Consequences

Importing a Google export first thing gives exactly the exported calendars as types. Once "Personal"
was renamed, recoloured or used, an import leaves it alone. If pairing makes two devices' untouched
"Personal" types show up twice, M5 can skip copying a type that has no events and was never changed,
rather than undoing this.
