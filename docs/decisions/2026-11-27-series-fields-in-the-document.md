# Series fields in the document

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21b4e-4d9a-76b5-8c1e-3abb15ba27cc

## Context

Milestone 2 stores a repeat, its end, a completable flag, overrides (one occurrence skipped, moved
or changed) and check-offs on each event, in the one Automerge document two devices will merge
(record `one-automerge-document`). Older files must still open, and the store's index must stay
within the cold-start budget (10 000 events indexed in about 50 ms before this change, release
build). Automerge merges a map's keys one by one, but two devices that each create the same nested
map concurrently end up with two maps under one key, and a merge keeps only one of them.

## Options

- **Repeat as an Automerge map of its parts**: concurrent edits of two parts on two devices merge
  into a rule nobody set (one device's weekdays with the other's interval); also more code for lists.
- **Repeat and end as one JSON value each**: last writer wins for the whole rule, which is what a
  person editing a rule means; `end` is separate so "this and following" (which only ends the
  series) merges with a repeat edit elsewhere.
- **Overrides as a map per occurrence, check-offs in an `overrides`/`completions` map made with the
  event**: a first override of one occurrence on two devices makes two maps, one lost; the two empty
  maps per event also cost about 35 ms of indexing on 10 000 events.
- **One key per override field and per check-off on the event itself** (`override/<start>/title`,
  `completed/<start>`): nothing nested is ever created concurrently, a move and a rename of one
  occurrence on two devices both survive, and an event without overrides costs nothing extra.
- **Override as an enum (`Cancelled | Moved | Changed`)**: a move and a rename on two devices would
  be two variants of which one wins; one struct of optional fields plus a cancelled flag merges per
  field.

## Decision

Repeat and end as JSON values; overrides as one struct of optional fields, stored with check-offs as
flat keys on the event named by the occurrence's original start. Measured after: 10 000 one-off
events index in about 58 ms and answer a week in about 0.9 ms; 1 000 series of every kind answer a
week of 1 823 occurrences in about 8 ms (release build).

Editing a series is pure in core (`edit_scope`, `delete_scope`, `edit_series`) and comes out as the
list of writes, so each store operation writes only its own keys. "All" and "this and following"
move the series as far as the edited occurrence moved (from where it showed, moved or not), with
its overrides and check-offs; a move to another day takes chosen weekdays along, and a rule whose
days a day's move cannot carry (ordinals, month days, months, positions) is refused so the person
picks new days. A repeat after completion keeps its check-offs' dates: only the time of day
changes, and a day move of its pending occurrence becomes an override. "This and following" from
the first occurrence is "all"; a repeat after completion has no "this and following" and counts a
skipped occurrence as done. A repeat and end that no device wrote together (a merge) are settled on
read rather than refused: no end for a one-off or a repeat after completion, which is completable.

## Consequences

An event with years of daily check-offs carries them as keys of its own map, read whenever the event
is; if that grows slow, check-offs before the shown window can be summarised. Nested JSON is opaque
to Automerge, so a future part of a rule must keep old builds able to parse it (serde ignores
unknown fields; an unknown kind leaves the event out of the index, untouched).
