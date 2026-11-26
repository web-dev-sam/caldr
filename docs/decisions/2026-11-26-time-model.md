# Time model

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a219ac-5387-7792-90e1-c1f817361afb

## Context

Events are about to be stored (milestone 1 of `docs/tasks/daily-driver.md`). The owner has one home zone
and travels rarely, but daylight-saving changes happen twice a year and a trip must not shift a 9:00
meeting at home. Dragging an event's bottom edge is the most common edit after creating it. Times cross
IPC as jiff types (record `times-and-wide-integers-across-ipc`), so jiff joins `caldr-core` now.

## Options

- **An instant (UTC timestamp) plus an end instant**: simple to compare, but a rule change in the
  zone's tzdata, or a "9:00 every Monday" across a DST change, moves the wall-clock time the owner typed.
  Resizing edits the end, and moving edits both.
- **Civil date-time plus IANA zone name, plus an end**: keeps the typed wall-clock time; a move still
  rewrites two fields, and a series' end is ambiguous across a DST change.
- **Civil date-time plus IANA zone name, plus a duration**: keeps the typed time, and a resize edits one
  number (`Minutes`). All-day events are a civil start date plus a day count, with no zone and no time.

## Decision

The last one. `When::Timed { start: civil::DateTime, zone: TimeZoneName, duration: Minutes }` or
`When::AllDay { start: civil::Date, days: u32 }`. A timed event resolves to instants only when shown,
with the zone database of the moment, so DST and the occasional trip come out right and a corrected
tzdata corrects old events too. A duration cannot be negative or end before the start, and a drag-resize
is one field written in the document, which also merges better than two coupled ones.

jiff is **0.2** (0.2.46), not 1.x: specta's `jiff` feature implements its types for jiff 0.2 only.

### Android's time-zone database

jiff reads Android's concatenated `tzdata` file by default (feature `tzdb-concatenated`), and the API 36.1
image ships one at `/system/usr/share/zoneinfo/tzdata`, so jiff's bundled database stays off. It does not
read the newer copy Android 10+ installs through the tzdata APEX
([jiff#582](https://github.com/BurntSushi/jiff/issues/582)): a phone with an old system image keeps the
older rule for a zone that changed since.

## Consequences

The clock and the zone database are read in `src-tauri` and passed into core, which stays pure (clippy
bans `Timestamp::now`, `Zoned::now`, `TimeZone::system` there). Sorting and range queries need the
resolved instants, so the store's index (M1) resolves them once on open. Revisit the bundled database if
the owner's phone shows a wrong offset in a zone whose rules changed recently, or if jiff learns the APEX
path.
