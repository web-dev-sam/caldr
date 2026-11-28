# On a phone controls follow Android touch sizes

- Status: superseded by 2026-11-29-phone-month-lists-titles-and-the-check-off-box-rea
- Date: 2026-11-28
- Trace: omp session 01a221c8-9d61-72e4-b03f-30ae9b3c0473

## Context

`docs/product.md` asks for "no oversized controls". Side by side with Google Calendar on the same
phone, the owner found caldr's controls and text too small: 44 px touch targets, 16 px icons, a 16 px
title, 14 px day numbers, 10 px hour labels, and a week header with no weekday names under 504 px.
Android's own norm is a 48 dp touch target with a 24 dp icon; its calendar draws a 22 sp title, 20 sp
day numbers with the weekday above them, and 12 sp hour labels. The desktop must not change.

## Options

- **Keep the desktop's density on the phone** (44 px targets, as before): "no oversized controls" read
  literally, but a fingertip misses 28 px chips and the text is a size smaller than every other app on
  the phone.
- **Android's sizes everywhere a finger is the pointer** (`pointer-coarse`), text and icons too: a
  touch laptop's desktop layout would grow its text, which nobody asked for.
- **Touch targets follow the pointer, text and icons follow the phone** (chosen).

## Decision

"No oversized controls" is about the desktop, where a mouse is precise; on a phone, Android's touch
norms are the normal size, not an oversized one. Every touch target grows to 48 px under a coarse
pointer (the existing rule was 44 px): a finger is the same size on any width. Text and icons change
only in the `phone` variant: 24 px icons in buttons and links, 14 px button and switch labels, 16 px
field text, a 22 px title, 20 px day numbers in a 36 px circle with the weekday (14 px) above them in
the week, 12 px hour labels, 13 px event text. Under a mouse nothing changes.

## Consequences

- The bottom sheet is at most 80 % of the screen (was 85 %): the taller top bar and day header had
  left a 4 px strip of the grid above it, too thin for the tap that puts an unchanged sheet away.
- An hour on a phone is 51.75 px (it follows the blocks' text line), so fewer hours fit; the phone's
  top bar is 56 px tall for the 52 px view switch, the bottom bar stays 3.5 rem.
- Exceptions, too small to be 48 px where they sit: an event's checkbox inside its block (24 px
  reach), the month's dots on a phone and its "+N more", the lifted event's resize grip.
- On a 360 px phone with a paired device, the top bar's title has about 80 px and truncates.
- `scripts/android-tests` coordinates in the time grid follow the new hour and header heights.
