# Repeat model

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a219f7-5eb3-76d1-845d-06a4e077cc79

## Context

Milestone 2 of `docs/tasks/daily-driver.md` adds repeats: every N days/weeks/months/years, chosen
weekdays, a cycle pattern (`YYN`), "N days after last completed", an end date or a count, and skipping
or moving one occurrence. Milestone 4 imports Google's `.ics` exports, and the interview said a rule
outside the model extends the model rather than being dropped. Research on what Google writes
(`FREQ`, `INTERVAL`, `BYDAY` with ordinals, `WKST=SU`, `UNTIL`, `COUNT`; imported rules keep negative
`BYMONTHDAY` and `BYSETPOS`) sets the size of that subset. Events keep civil time plus a zone (record
`time-model`), and core is pure and built on jiff 0.2.

## Options

- **A generic RRULE crate (`rrule` 0.14)**: needs chrono and chrono-tz (a second time library and a
  compiled-in tz database next to jiff), no release since 2025-04, its validator rejects real exports
  (`UNTIL` before `DTSTART`, mismatched `UNTIL` zones), and it cannot express a cycle, "after
  completed", or overrides keyed our way, so core would keep its own expansion anyway.
- **Only what the panel offers (interval + weekdays)**: smaller, but Google's "last Friday", "2nd
  Monday", `BYMONTHDAY=-1` and `BYSETPOS=-1` would arrive lossy, which the interview ruled out.
- **Our own RFC 5545 subset in core, plus two kinds RFC 5545 lacks**: `Rule` with `freq`
  (day/week/month/year), `interval`, `by_weekday` (optional ordinal), `by_month_day` (signed),
  `by_month`, `by_set_pos` (signed), `week_start`; `Cycle { pattern }`; `AfterCompleted { days }`.

## Decision

The last one. A rule covers exactly the parts Google emits or keeps on re-export, with RFC 5545's
expand/limit table and its defaults from the start (weekday, month day, month); `BYWEEKNO`,
`BYYEARDAY` and sub-daily frequencies stay out until a real export carries one, and the importer
reports them. Ordinals are refused where RFC 5545 forbids them (daily and weekly rules), and so is a
month day on a weekly rule.

Expansion runs on civil dates and the event's wall-clock time, never on instants: "18:30 every
Monday" stays 18:30 across a DST change, and zones are applied only when an occurrence is shown
(record `ambiguous-local-times-and-unknown-zones` resolves the gap and repeated hour). An occurrence
is named by its original start (`OccurrenceKey`, a civil date-time; midnight for all-day events), the
same thing `RECURRENCE-ID` names, so overrides and completions survive a re-import and a move of one
occurrence. The start always counts as a rule's first occurrence, even on a day the rule does not
pick (RFC 5545 §3.3.10: an event made on a Wednesday with "Mon + Thu" stays on that Wednesday);
`Count` includes it and counts from there (not from the shown window), and an `Until` date is
inclusive, which is how Google's 23:59:59 local `UNTIL` reads. Dates a rule names but the calendar
lacks (Feb 30, the 31st of a short month) are skipped, not moved. "This and following" ends the old
series on the day before (a `Count` series keeps a count: the occurrences before the split), and the
new one carries the rest; a cycle is turned so it keeps its phase.

`Cycle` and `AfterCompleted` are separate kinds instead of encodings in a rule: a cycle has no RRULE
form (it exports as one daily rule per on-day), and "after completed" depends on completions, so it
has one pending occurrence and no end.

## Consequences

One expansion to test, against a naive day-by-day reference, and no chrono in the tree. A Google rule
outside the subset needs a model change and a test, not a crate upgrade. A week window on a years-old
series jumps straight to its period; a `Count` series counts from its start, which the store avoids
by turning the count into its last date (`last_start`) once when it indexes. Revisit if exports start
carrying `BYWEEKNO`/`BYYEARDAY`, or if hourly repeats become a requirement.
