# Rust lays out the open draft on each settled change

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21c83-0ea7-743f-8a79-71dc9e111a3d

## Context

Rust lays out the day and week grid (`TimeGrid::lay_out`): events that overlap share the day's width,
each in its own column. A draft (a press on a slot, N, a drag across slots) exists only in the frontend
until it is saved, so it was drawn at full width over the events it met, and two titles printed over
each other. The draft changes on every 10-minute step of a drag and on every edit of the panel's start
and minutes. `AGENTS.md` rule 5: a rule lives once, in Rust.

## Options

- **Copy the overlap rule into the view**: the draft follows the pointer at once, with no request. But
  the rule then lives twice, and the two copies have to change together.
- **Make the draft opaque and draw it on top**, like a dragged event: no layout at all, but it hides the
  event under it, which is what the user needs to see while placing a new one.
- **Ask Rust on every pointer step**: one rule, but a request for every 10 minutes the pointer
  crosses, for a preview that has to keep up with the hand.
- **Ask Rust once per settled change**: `occurrences` takes an optional draft and lays it out among the
  events as if it were saved. The page asks when the draft appears, is let go after a drag, or the
  panel's time fields give a time the grid can place; when the grid on screen changes (the arrows, the
  view switch, back and forward); and again after a save reads the grid anew.

## Decision

The last option. The rule stays in Rust, and a request costs the same as a step to the next week. The
answer goes in its own model field and never into the grid cache, so the plain grid stays there for
Discard and the neighbouring weeks. Each request is numbered with `LatestRequest`, and the last answer
stays on screen until the next one lands. Where a moved draft and its old columns disagree, that lasts
one round trip. While a drag is still going the draft is drawn over the whole day, as before.

## Consequences

Columns that a drag changes show only once it is let go. The page sends a request each time the time
fields change and give a time the grid can place. A draft Rust refuses keeps its last layout. A draft
of a day or more takes no column, since saved it sits in the all-day lane; one running past midnight
narrows only its first day, where it is drawn. A draft tied with an event on start and end goes last,
and may swap with it on save, where the title and id decide. Revisit if the frontend ever gets Rust's
layout synchronously (WebAssembly).
