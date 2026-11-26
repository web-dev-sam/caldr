# Times and wide integers across IPC

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a2190e-473e-754b-aed4-5cc4eff504a3

## Context

specta refuses `i64`, `u64`, `usize` and wider across IPC: a JavaScript number loses precision above
2^53. In the agent trial an events feature stored instants as `i64` milliseconds and silenced specta with
`#[specta(type = i32)]`. The generated schema became `Schema.Int` with no range: it works only until an
exporter adds the bound an `i32` implies, and then every event fails to decode. A calendar needs time
zones and daylight-saving rules soon (all-day events, recurrence, "9:00 wherever I am"), which a bare
integer does not carry.

## Options

- **`i64` milliseconds with a type override**: the trial's choice; the schema lies about the value.
- **A custom specta `Format` remapping wide integers to a safe-integer schema**: honest, but rewrites
  specta's pre-release data model by hand and must be kept in step with two exporters.
- **`jiff` types at the boundary**: specta's `jiff` feature exports `jiff::Timestamp`, `Zoned`,
  `civil::Date` as strings (RFC 3339 / ISO 8601), which is also how serde sends them; Effect decodes them
  into `DateTime`. jiff is pure (no I/O) and carries zone and DST rules.

## Decision

Times cross IPC as jiff types, so their wire form is a string and the generated schema says so. Other
values wider than 32 bits do not cross as numbers: use a string form, or prove they fit `u32`/`i32`.
`#[specta(type = ...)]` is banned (`just ipc-check`): a type's own `Type` must match its serde form.
`jiff` joins the `caldr-core` allowlist in `arch-check` with the first feature that needs a time; the clock
is still read outside core and passed in.

## Consequences

Instants cost a parse on each side, negligible next to IPC. The time model (instant, zoned, all-day date)
gets its own record when events are built; this one only fixes how such values cross the boundary.
