# On a phone a tap makes an event and a hold opens a day or week

- Status: superseded by 2026-11-29-a-hold-opens-a-day-or-week-after-a-300-ms-fill
- Date: 2026-11-29
- Trace: omp session 01a22452-5df7-75a9-a9f8-1955c192b43f
- Supersedes: 2026-11-28-a-long-press-on-a-slot-opens-the-draft-when-the-fi
- Supersedes: 2026-11-28-a-tap-on-the-grid-with-a-finger-puts-the-panel-awa

## Context

The owner's list (`docs/tasks/phone-polish.md`, items 7 and 8): a tap on free grid space makes an
event on a phone, and a finger held over a week in the month, or a day in the week, opens it, with an
animation so the hold can be found. Until now a finger's tap on a slot never created (it might start a
scroll), only putting an unchanged panel away, and a long press held a new event that the finger
could drag out, in the week view as in the day view. One gesture cannot both open a day and start a
range there.

## Options

- **Week view: the hold opens the day, the range drag stays in the day view** (chosen). The week's
  columns are about 50 px wide on a phone, too narrow to aim a range in; the day view, one tap away
  by the hold, has the room.
- **Week view: a hold opens the day only from its header, the grid keeps the range drag**: two
  meanings for one gesture in one view, and the header is a small target.
- **A hold opens the day after the finger rests longer than the range drag's hold**: the first stage
  would always show a new event the finger did not ask for.

## Decision

A finger's tap on an empty slot (released within the slop, before the 400 ms long press) makes a
20-minute draft there when no panel is open. With a panel open the tap keeps the rule it had: it puts
an unchanged panel away and leaves a changed one, so a stray tap never loses typing and never stacks
a second draft. A tap that puts a lifted event down does only that.

At the long press, in the week view, a slot or a day's header starts opening that day; on the month,
a week's row starts opening that week. The press ticks, and the day's header fills from below and its
column tints (the week fills from its left edge) over 500 ms, drawn by CSS from the moment the hold
is recognised; at its end the place opens. Moving past the slop or lifting stops it, opens nothing and
creates nothing. In the day view the long press still holds a new event that a drag stretches and the
release opens, as the superseded record had it. A long press on an event still lifts it, in both
views, so events keep moving between days.

## Consequences

- A slow tap (400 ms or more) in the week view shows the hold and opens nothing; the animation says
  why.
- A range by finger is a two-step path in the week: hold to open the day, then long-press and drag.
- The month's weekday names take no press; a swipe starts on a week.
