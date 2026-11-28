# A waiting backup shows one line above the calendar

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a22452-5e03-747f-84e2-40d826f68e5c

## Context

A backup key changed on another device stops this device's backups, and a key nobody saved makes
every backup unreadable; until now only the Backups page said so, a page a person rarely opens. The
owner asked for a notice in the calendar with one action leading there (docs/tasks/phone-polish.md,
item 1).

## Options

- **A toast**: toasts here are for Undo and leave by themselves; a stopped backup must stay until
  acted on or dismissed.
- **A line inside the calendar's top bar**: the bar is full on a phone, and the calendar page would
  need the backup status it never reads otherwise (a page imports no other page).
- **A dot on the Settings link**: says nothing in words; the person has to guess.
- **One line above the calendar, its own small Submodel in the backups page, composed by the root**
  (chosen).

## Decision

The root holds `backupNotice` beside the calendar and draws its line above it in one column, so the
calendar is never rebuilt when the line comes or goes. It asks Rust's backup status as caldr starts,
after another device's changes and when the backups page is left; a changed key outranks an unsaved
one. Dismiss hides the kind shown for this session only: a different kind shows again, and the next
start shows it again, since nothing was fixed.

## Consequences

- The calendar page knows nothing of backups; its root element yields its height to the column.
- A status that fails to load keeps the line as it was; the Backups page explains failures.
- A dismissal is not stored: worth revisiting if people find the line nagging across starts.
