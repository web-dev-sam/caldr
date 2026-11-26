# Month view address, its new events and the grid cache

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21a04-6c78-7351-80d4-aab836a609d1

## Context

M1 adds the month view next to day and week, and asks that the next range paints at once. Three
choices were open: what the month's address names, what a new event in the month starts as, and how
the page keeps grids it has read.

## Options

- **Address `/month/2026-11-26`** (a day, like the other views): one route shape, but two addresses for
  one screen, and a bookmark that silently means a day. Lost.
- **Address `/month/2026-11`**: names what is on screen. The page keeps the day it came from in memory,
  so switching back to week lands on it; a reload opens the month on its 1st. Chosen.
- **Empty day clicked: timed at 09:00**, like New event on a day not today: a time the person did not
  pick, on a view without hours. Lost to **all-day**, which is what a day cell names (Google does the
  same); the panel's all-day switch makes it timed. New event (button or N) stays timed, as in every
  view, on today when the month holds it, else the month's 1st.
- **Cache keyed by request number, latest wins** (what M1.1 had): cannot keep neighbours. **A cache of
  grids per range, emptied by a save counter**: an answer carries the counter it was asked under and
  is dropped if a save came since. Chosen, kept to 12 grids (the place shown, its neighbours, and a
  switch of view and back).

## Decision

Month address names the month; an empty day starts an all-day draft; the page asks for the range shown
and one on each side, keeps up to 12 grids, and a save (or a new home zone) bumps the counter, empties
the cache and asks again. Simple to reason about: no per-entry invalidation, no stale grid after a save.

## Consequences

Arrows render from memory and fetch one neighbour behind. A save refetches three grids, which is cheap
(a week query is a few ms). Sync (M5) should bump the same counter when a merge lands. Revisit if
saves become frequent enough that refetching three ranges shows, or if the month should remember its
day across a reload.
