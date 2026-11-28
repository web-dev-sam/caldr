# Devices and Import and export keep details behind one tap

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a22452-5dfe-7521-85dd-89b259cdf697

## Context

The owner's list of 2026-11-28 (item 6): the Devices and Import and export pages had a paragraph per
section and read as manuals. On a phone, Devices showed both ways to pair (show a code, join with a
code, scan) at once, and Import and export listed an Export button per calendar under Export
everything.

## Options

- **Everything visible, shorter sentences**: no tap to reach anything, but four controls compete with
  the page's one purpose and a phone scrolls past paired devices to find them.
- **A separate pairing page or sheet**: a route and Back handling of its own for three controls.
- **One tap reveals the rest in place**: "Pair a device" (a disclosure button, `aria-expanded`)
  opens show-a-code, enter-a-code and scan; Google's export path and per-calendar export sit in native
  `details`, closed.
- **Drop per-calendar export**: the zip already holds one `.ics` per calendar, but sharing one
  calendar would mean unzipping.

## Decision

One tap reveals the rest in place. Each page then shows its main action at a glance, the rest is one
tap away without leaving the page, and no behaviour or command goes. Per-calendar export stays, closed,
since handing someone one calendar is real but rare. Putting the pairing ways away (the button again,
Escape, leaving the page) stops a code shown and closes the camera, as Stop and leaving did. Google's
path follows Google's help page (support.google.com/calendar/answer/37111): one calendar from its
Settings and sharing, all of them from Settings → Import & export.

## Consequences

Steps files reaching pairing tap "Pair a device" first. A native `details` keeps no state in the
Model, so it is closed again when the page is opened again.
