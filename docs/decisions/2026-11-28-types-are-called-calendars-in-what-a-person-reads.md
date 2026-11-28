# Types are called calendars in what a person reads

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a22452-5df3-72ce-98fa-4e7a42f2d3f8

## Context

The owner's list of 2026-11-28 (item 11): what the code calls a type (a name, a colour, a default
reminder; every event belongs to one) should read "calendar" to a person, as Google and Apple call the
same thing. The code, the stored document, the IPC bindings and the tests all say `type`.

## Options

- **Rename everywhere** (`Type` → `Calendar` in Rust, the document, bindings, Model, Messages): one
  word throughout, but it touches the stored shape (older files must still open), every IPC command
  and hundreds of names, and "calendar" already names the whole document, the page and the app's
  calendar view in the code, so the code would get an ambiguous word.
- **Rename only what a person reads**: labels, headings, placeholders, aria labels, refusals. Cheap,
  nothing stored changes; the cost is a UI word differing from the code word.

## Decision

Only what a person reads says "calendar(s)". Code names stay `type`, where they are unambiguous. The
verb "Type …" ("Type how long before the reminder comes") stays: it is not the noun.

## Consequences

Anyone reading the code next to the UI translates type ↔ calendar; `docs/product.md` and new strings
must use "calendar". Worth revisiting if the stored document ever gets a breaking migration anyway.
