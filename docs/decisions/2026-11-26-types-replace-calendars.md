# Types replace calendars

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a219ac-5387-7792-90e1-c1f817361afb

## Context

The owner thinks of "work", "training", "birthdays" as kinds of events with a colour, and Google's
"calendars" are used the same way. A free colour per event is one of the gripes with Google (visual
noise), and dark mode needs every colour to have a matching dark shade. The scaffold already has
`calendars` (id and name) in the document, but no user data.

## Options

- **Calendars plus a per-event colour override**: flexible, and the source of the noise; every colour
  needs a light and a dark shade nobody picked.
- **Calendars and a separate tag or type field on events**: two ways to group one event.
- **A type *is* a calendar**: name plus a colour from a closed palette (slate, red, orange, amber, green,
  teal, blue, indigo, purple, pink); every event belongs to exactly one type and takes its colour from it.

## Decision

A type is a calendar, and an event's colour is only its type's (open decision 3 of the roadmap, its
recommended option). The palette is closed, so the theme maps each name to a tuned light and dark shade
and no hex value is ever stored. `Calendar` becomes `Type` everywhere, and the document's root key
`calendars` becomes `types`, with no migration: there is no data to keep.
A new type gets the palette colour fewest types use, without asking: adding stays one field and Enter,
the first ten types all look different, and recolouring is one click away for anyone who disagrees.

## Consequences

Recolouring a type recolours all its events at once, and ICS import maps each calendar to one type. An
event that wants another colour moves to another type. Adding a palette colour is a code change (core
enum, CSS tokens); removing one would need a migration.
