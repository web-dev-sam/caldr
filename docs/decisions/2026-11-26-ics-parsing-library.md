# ICS parsing library

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a219d8-425d-7155-9f42-a14c30f4f17b

## Context

Milestone 4 reads Google Calendar exports (`.ics` files in a zip) and writes `.ics` files. The new
`caldr-ics` crate needs the iCalendar syntax: unfolding, `NAME;PARAM=value:value` lines, BEGIN/END
nesting, TEXT escaping, and folding on output. Dates, durations and RRULE are ours either way: we use
jiff, and no crate's RRULE type fits core's repeat model (research for M4, 2026-11-26). The import report
must name the line of a malformed file, and must list everything not kept.

## Options

- **`icalendar` 0.17 low-level parser** (`parser::unfold` + `read_calendar`): maintained, pure Rust. Pulls
  in chrono, iso8601, uuid and nom 8 for what is, for us, only the line grammar; we would still convert
  every value to jiff. Its parse error is a `String` for the whole file, with no line number we can
  report, and it takes `&str`, so a file folded inside a UTF-8 character fails before it is unfolded.
- **`calcard`**: typed RRULE and time zones that overlap core, chrono-tz required, 35k lines.
- **Own line parser** (about 200 lines in `lines.rs`, plus escaping and folding in `value.rs` and
  `write.rs`): no dependency beyond jiff, thiserror and zip; unfolds at byte level so a fold that splits
  a UTF-8 character still reads; every error carries the line it starts on.

## Decision

Own line parser. The grammar we need is small and fully covered by tests, and owning it gives the
line-numbered errors and nothing-silently-dropped notes the import report needs, without a second
date-time library in the dependency tree. RRULE text is parsed in the same crate into a typed struct;
parts we cannot represent are kept as written.

## Consequences

`caldr-ics` depends on jiff, thiserror and zip only. Anything iCalendar defines that we have not met
(VTODO, VJOURNAL, PERIOD values, absolute triggers) is reported as skipped, not parsed; supporting one
means writing it here. Worth revisiting if caldr ever needs CalDAV or iTIP, where a full library pays off.
