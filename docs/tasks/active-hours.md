# Active hours

Written 2026-11-29 from the owner's request. Ready.

## What the owner wants

- **Active hours** (the hours a person is awake, e.g. 08:00–21:00), set in Settings.
- In the day and week grids, the active hours' background is slightly lighter; the rest stays as it is.
- Why: someone scrolled to 00:00–10:00 who sees no events should see at a glance that those are their
  quiet hours, not a broken calendar.

## Decided by the orchestrator (owner may revisit)

- One setting for the person, synced like the backup key (an additive root key in the calendar
  document, latest edit wins), so every device shows the same hours. Older files open with the default.
- Default 08:00–21:00 until changed; Rust validates (start before end, whole quarter hours or minutes as
  the grid allows) and the frontend shows its refusal.
- The grid opens scrolled to the start of the active hours, so the first thing seen is a waking hour.

## Status

Nothing done yet.
