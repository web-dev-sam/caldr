# The panel sends a reminder lead as typed

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21c83-0ea4-76fa-a6a8-e494eeebd688

## Context

The panel's reminder reads "[10] [minutes] before the start", the amount a text field. The other number
fields (minutes, days, every N) go to Rust as numbers: the frontend turns text it cannot read into 0 and
Rust refuses 0. For a reminder 0 is valid ("at the start"), so "", "abc" or "-5" would save a reminder
at the start with no word said, and "1.5" would quietly become 1. The rule is that Rust reads what was
typed and the panel shows its refusal, without checking anything itself.

## Options

- **Send minutes, as the other number fields do**: no IPC change; unreadable text silently becomes
  "at the start". Lost on that.
- **Send something Rust refuses for unreadable text** (a huge number): the refusal would say "at most 28
  days before", which is not what went wrong, and the frontend would be deciding what is readable.
- **A `before` input kind carrying the amount as typed and its unit**: one more variant on
  `ReminderSettingInput` and one more `ReminderError`; Rust parses the whole number and multiplies.

## Decision

`ReminderSettingInput::Before { amount, unit }`, read in core: not a whole number is `NotWhole`, too
large to count or past four weeks is `TooEarly`. `At { minutesBefore }` stays for the stored shape, the
seeds and the type's default, whose picker offers fixed choices. The stored setting is still
`ReminderSetting`; the new variant only exists on the way in.

## Consequences

The panel never invents a value. Reading stored reminders through `ReminderSettingInput` also accepts
`before`, harmlessly. If the other number fields ever get the same treatment, they would follow this
shape (text plus unit, parsed in core).
