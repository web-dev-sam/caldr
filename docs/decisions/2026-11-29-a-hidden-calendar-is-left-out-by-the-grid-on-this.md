# A hidden calendar is left out by the grid on this device only

- Status: accepted
- Date: 2026-11-29
- Trace: omp session 01a224bf-b2a9-738e-b0ef-f41ed078186e

## Context

The owner's list (`docs/tasks/calendar-visibility-backups-weekly.md`, item 1): each calendar gets a
visibility toggle in the calendar list that hides its events from the views. The owner answered that
hiding applies to this device only and that a hidden calendar's reminders still fire. A rule lives
once, in Rust (`AGENTS.md`, rule 5), and new events must not land in a hidden calendar by accident.

## Options

Where the hidden set lives:

- **`device.json`** (chosen): already this device's own, never-synced state, written additively.
- **The document**: synced, so a phone hiding Work would hide it on the desktop too; the owner said no.
- **The frontend's local storage**: a second store for one setting, and Rust's grids would not know.

Where the events are left out:

- **`TimeGrid::lay_out` in core** (chosen): every view (day, week, month, the draft's layout) is one
  `occurrences` command laid out there, so one pure, unit-tested line covers them all; the hidden
  events take no column, and the draft shows whatever its calendar.
- **The store's `occurrences` query**: the same effect, but it also feeds backups, sync checks and the
  seed, which must see every event; a filter parameter would leak into all of them.
- **The frontend, filtering the grid**: the layout (columns, all-day rows) would still count the
  hidden events, and the rule would live outside Rust.

A new event and a hidden calendar:

- **A draft takes the first calendar shown, and saving an event into a hidden calendar shows it
  again** (chosen, in `add_event`): the common case (one calendar hidden) never needs a thought, the
  rare one (every calendar hidden, or one picked in the panel) never makes an event vanish as it is
  saved. Showing again is one more click to undo.
- **Leave out hidden calendars from the panel's choice**: an edit could not move an event into a
  hidden calendar, and with all hidden there is nothing to choose.
- **Save it hidden**: the event disappears as it is saved; a person thinks it was lost.

The toggle: an eye at the end of each row, named for its action ("Hide Work", "Show Work"), acting as
a mouse's button goes down (one more press undoes it), 48 px on a touch screen. It carries no
`aria-pressed`: a toggle's name must not change with its state (WAI-ARIA's button pattern), and the
changing name is what a screen reader and `tap Show Work` need. The row stays, its name and dot
dimmed.

## Decision

`device.json` keeps `hidden_types`, the hidden type ids; the `occurrences` command passes them to
`TimeGrid::lay_out`, which leaves their occurrences out. An id no calendar has (deleted, or not synced
here yet) matches nothing, and a deleted calendar brought back by Undo is still hidden. Reminders
never read the set. A new event's calendar is shown again by `add_event`, so a draft whose calendar
was hidden while it was open (its default when the draft opened) shows that calendar again as it is
saved; the page reads the hidden set again after a save while any is hidden. Hiding the calendar of
the saved event open in the panel puts an unchanged panel away with the event; a changed one stays.

An edit that moves an existing event into a hidden calendar keeps that calendar hidden, so the event
leaves the views as it is saved. The panel's calendar picker does not yet mark hidden calendars; that
belongs to the editor and is left for later.

## Consequences

- Hiding is per device; the same calendar may show on the phone and not on the desktop.
- The ids of deleted calendars stay in `device.json`, a few bytes each.
- If the views ever list events outside `TimeGrid` (a search, an agenda), that query must take the
  hidden set too.
