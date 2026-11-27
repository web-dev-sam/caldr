# Repeat editor keeps rules it cannot show

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21ba7-2e9a-74f9-9b3e-8dbdd4d083e4

## Context

The panel's repeat editor offers the common choices: every N days, weeks (with weekdays), months (on
the start's day, its nth weekday or its last weekday) or years; a day pattern; N days after a
check-off. The `Rule` the store keeps is the RFC 5545 subset Google writes, so an imported series can
carry parts the editor has no field for (`BYMONTH`, `BYSETPOS`, several month days, a week start
other than Monday). Its occurrences open in the panel like any other.

## Options

- **Show what fits and save it back**: the panel would quietly rewrite an imported rule on any save,
  even one that only changed the title. Silent data loss; lost.
- **A raw-rule mode or a read-only "custom" state**: a fifth control, or a repeat that cannot be edited
  at all; more surface for a rare case, against "every control earns its place". Lost.
- **Show the closest fields, keep the rule until the repeat is changed**: the save sends `repeat` only
  when the repeat fields were touched and make a different rule; a one-line note says the rule has
  more to it and that a change replaces it.

## Decision

The third. Nothing changes unless the user changes the repeat, the user is told before that happens,
and the editor stays four modes. The same "send only what changed" rule keeps a moved occurrence of
"the 2nd Tuesday" from rewriting its series.

## Consequences

A rule with extra parts cannot be adjusted in part (say, its interval alone) without losing them.
Worth revisiting if imports show such rules are common: then the editor grows the field they need.
