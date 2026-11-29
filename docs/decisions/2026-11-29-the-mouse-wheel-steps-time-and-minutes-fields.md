# The mouse wheel steps time and minutes fields

- Status: accepted
- Date: 2026-11-29
- Trace: omp session 01a226b1-cdaf-71f3-94b5-2550bfe297f2

## Context

Times and lengths are text fields (`HH:MM`, minutes): a time picker follows the locale's clock and a
phone's numeric keypad lacks the `:`. On a desktop, typing a time with its colon is the slow part of
moving an event by a few minutes. The owner asked for the wheel: down later or longer by 10 minutes a
notch, an hour with Shift, up the other way, on every time or minutes field. Foldkit's `OnWheel` carries
no delta, no Shift and cannot cancel the scroll, so this is a document `wheel` listener per page.

## Options

- **Over the field (hover)**: what GTK's spin buttons do, and what the request describes. A panel
  scrolled with the pointer passing over Start changes the start; it stays unsaved until Save, and the
  panel does not scroll under the field, so the change shows where the pointer is.
- **Only the focused field**: no accidental change, but a click before every scroll, which is most of
  the typing it was meant to save.
- **Native `type="time"` / `type="number"` stepping**: the time input follows the locale's 12- or
  24-hour clock, and number fields step by 1.

## Decision

Over the field. A notch moves to the next multiple of 10 minutes that way (09:05 goes to 09:10, not
09:15), Shift an hour keeping the minutes; the stepped text goes through the same Message as typing, so
saving and Rust's refusal are unchanged. Text the wheel cannot read stays as typed, and the page still
does not scroll under the field. A time stops at either end of the day rather than wrapping onto a date
it does not change.

Active hours step a quarter hour, not 10 minutes: Rust keeps them on quarter hours, and a 10-minute step
would be refused on every other notch. A reminder steps only while it counts minutes.

## Consequences

Every wheel event is one notch, so a touchpad's stream of small deltas moves several steps per swipe;
accumulating deltas would need state per field. A new time or minutes field gets the wheel by adding its
id to its page's `wheelSteps` record.
