# Flick columns set times on a touch screen

- Status: accepted
- Date: 2026-11-29
- Trace: omp session 01a226b1-cdaf-71f3-94b5-2550bfe297f2

## Context

On the phone the wheel does not exist, and the owner found typing four digits and a colon into Start,
Minutes, a reminder or the active hours tedious. The fields stay text read by Rust (a native
`type="time"` follows the locale's clock); what changes is how a finger fills them.

## Options

- **Swipe on the field**: a vertical drag steps it, the wheel's twin, no new control; nothing shows
  it is there.
- **− / + buttons**: obvious, but four hours later is 24 taps.
- **Flick columns under the field** (chosen by the owner): hours and minutes as two snap-scrolling
  columns, Done and Type under them; two flicks or two taps for any time.

## Decision

Flick columns, a shared Submodel (`components/timePicker`) both pages embed. A finger's tap on the field,
or on its visible label, opens them instead of the keyboard (`inputmode="none"`; the Minutes field
became a text field, since Android raises its keyboard for a number field whatever `inputmode` says). A
mouse's click never opens them: they open on the pointer coming up with a non-mouse pointer type, and a
scroll that starts on the field never comes up on it. A column sets the field when it comes to rest
(`scrollend`), one Message a flick rather than one a frame, or when a row is tapped; the text goes
through the page as if typed. "Type" brings the keyboard back for minutes off the column's grain. The
minutes column follows each field's grain: 10 minutes in the panel, a quarter hour for active hours
(Rust's rule). The columns go away with their field (the all-day switch, the reminder's mode or unit)
and before the panel on Back.

## Consequences

A screen reader user taps the field and gets columns of labelled options rather than a keyboard; "Type"
is one more step for them. A length longer than 23 h 50 min cannot be flicked, only typed. A field
changed another way while its columns are open (an event dragged on the grid, a change synced in) keeps
columns that show the old time until they are moved. Another time field gets the columns with
`fieldAttributes`, a `pickerView` under it and a `columnSettles` entry.
