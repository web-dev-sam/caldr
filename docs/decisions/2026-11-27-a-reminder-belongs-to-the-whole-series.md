# A reminder belongs to the whole series

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21b7f-e0d5-772e-b3ec-7243e3a8189d

## Context

An event has one reminder setting (its own, none, or its type's default). The editor changes an
occurrence of a series with a scope: this one, this and following, or all. Every other field edited for
"this one" becomes an override of that occurrence; a changed repeat, end or completable flag is refused
for "this one" (`RepeatForOne`).

## Options

- **Per-occurrence override**: a reminder field in `Override`, stored as `override/<start>/reminder`
  and resolved per occurrence. Most flexible; costs a stored field, merge rules and an override that
  nobody can see in the grid, for a need the requirements do not name ("one reminder per event").
- **Refuse it for "this one"**, like the repeat: correct, but the reminder picker would then ask
  "this and following, or all?" for a setting the person thinks of as the event's.
- **The series' setting, whatever the scope**: "this one" writes the other fields as an override and the
  reminder on the event; "this and following" gives the new series the reminder.

## Decision

The reminder is the series' setting. It matches "one reminder per event, a fixed time before it", needs
no new stored shape, and never asks a scope question for it.

## Consequences

Setting a reminder on one occurrence of a weekly series changes every occurrence's reminder. If people
want a one-off reminder (say, earlier for one occurrence), add the override then; the stored event
shape leaves room for `override/<start>/reminder`.
