# On a phone the day controls sit at the bottom

- Status: superseded by 2026-11-29-on-a-phone-the-view-switch-sits-at-the-bottom-and
- Date: 2026-11-27
- Trace: omp session 01a21e4d-accc-7352-8bbc-72e31d477cc4

## Context

On a phone (`caldr` emulator, 1080x2400) the calendar had every control in its top bar: the drawer,
Today, the arrows, the view switch and New event. That is the part of the screen a thumb reaches least.
The view switch was a native `<select>`, which Android shows as a system dialog in the middle of the
screen. Tapping an event focused its title, so the keyboard came up over half the screen when you only
wanted to read the event. Save sat at the end of a long sheet, behind that keyboard. Back with the
drawer or the sheet open left the app. The owner chose the layout from three options.

## Options

- **Bottom toolbar** (chosen): Today and the arrows on the left of a bar at the bottom, New event on
  its right. The top keeps the drawer, the title, sync and a Day/Week/Month segmented switch.
- **Floating + only** (Google Calendar): less change, but Today and the arrows stay out of reach.
- **Everything at the bottom**, drawer included: the drawer button at the bottom is unusual on Android,
  and the title would be alone at the top.

## Decision

- `phone` is a Tailwind variant: a coarse pointer and narrower than `sm`. A narrow desktop window
  keeps the desktop layout. The controls are the same elements on both. On a phone, CSS fixes them to
  the bottom, so tests and keyboard users see one copy, and turning the phone sideways needs no
  state.
- In the bottom sheet the actions stay at its foot, above the keyboard. A saved event opened on a
  phone-narrow window focuses the panel, not the title. A new event still focuses the title, because
  you type its name first.
- Back puts away what is on top, the same as Escape: the drawer, the panel, or the grid's "which
  occurrences?" question. caldr listens to Back only while one of them is open. With none open, the
  WebView's default handles Back: it goes back in the history, and with no history left it sends caldr
  to the background. Leaving the app needs no command of ours. Tauri's `exit` finishes the activity
  instead, and the next start is cold.

## Consequences

- Week and day steps add history entries (a URL for every screen), so Back from the calendar first
  steps back through the places you visited. Stopping that means not adding history entries on a
  phone, or a Kotlin `moveTaskToBack` command. Revisit if it bothers in daily use.
- The bottom bar takes 3.5 rem of the grid's height on a phone.
