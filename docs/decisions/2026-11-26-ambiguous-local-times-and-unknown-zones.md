# Ambiguous local times and unknown zones

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a219aa-794b-754f-94af-a0bbe858089e (milestone M1, events slice)

## Context

Events store a civil date-time plus an IANA zone name (record `time-model`). Turning that into an
instant is not always one answer: on the spring-forward night 02:30 in Europe/Amsterdam does not exist,
and on the fall-back night 02:30 happens twice. A stored zone name can also be unknown on a device whose
tzdata is older than the one that wrote it (a renamed or new zone arriving by sync).

## Options

- **Refuse ambiguous times**: honest, but a repeating 02:30 event or an imported one would vanish twice
  a year, and the owner cannot fix a time they never typed on that night.
- **jiff's `compatible` disambiguation**: a time in the gap moves forward by the gap's length (02:30
  becomes 03:30); a repeated time is the earlier one (summer time). The same rule RFC 5545 and
  Temporal use, so imported events land where their source put them.
- Unknown zone, **read as UTC**: every device reads the event the same way, whatever its own zone.
- Unknown zone, **read as the home zone**: right more often for an owner with one home zone, but two
  devices with different home zones would show the same event at different instants.

## Decision

`compatible` everywhere an event's civil time becomes an instant (`When::timing`): forward over the
gap, the earlier of a repeated hour. A zone this device does not know is read as UTC, the event keeps
its zone name untouched, and a new or edited event naming an unknown zone is refused (`unknownZone`).
The home zone for the clock and the grid is resolved once (`src-tauri/src/zones.rs`): the system zone,
or UTC when the system zone has no IANA name.

## Consequences

Tests in `crates/core/src/event.rs` and `grid.rs` pin both DST nights in Europe/Amsterdam and the
unknown-zone reading. Revisit if devices ever disagree on home zones in practice, or if the owner wants
a gap time refused at entry (the editor could warn before saving).
