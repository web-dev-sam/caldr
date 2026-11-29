# Active hours are one synced string and the grid opens an hour above them

- Status: accepted
- Date: 2026-11-29
- Trace: omp session 01a22610-e923-74cd-a665-ea4f6897a5aa

## Context

The owner wants the hours a person is awake (default 08:00–21:00) drawn lighter in the day and week
grids, set once in Settings and the same on every device (`docs/tasks/active-hours.md`). Rust owns the
rule (end after start, times on the grid); the grid should open at the active start. Choices: how the
pair is stored, what "on the grid" means, how the calendar learns the hours, how the band looks in a
light theme whose background is already almost white (`#fbfbfc`), and how far down the start sits.

## Options

- **Storage, one root string `active_hours` = `HH:MM-HH:MM`** (chosen) against a map `{start, end}`:
  a map's fields conflict apart, so a start changed on one device and an end on another could merge
  into a pair nobody chose, possibly end before start. One string wins or loses whole (latest edit
  wins, like the backup key) and an older build leaves the key alone.
- **Step, quarter hours** (chosen) against the drag snap (10 minutes) or any minute: 07:45 and 22:15
  are the times people name; quarter hours read against the hour lines.
- **Delivery, the hours inside every `TimeGrid` answer** (chosen) against a separate command the
  calendar loads: the grid and its hours arrive together, so the band and the initial scroll need no
  second load to wait for, and a change from another device follows with the grids it already
  refetches. Coming back from another page (Settings) the calendar now reads its days again, which
  also fixes the grid coming back at 00:00 instead of its morning.
- **Look in light, quiet hours tinted** (chosen: foreground at 3 % outside the band, the band on the
  page background) against lightening the band: white is 4/255 above the background, invisible. In
  dark the band is lightened (white at 3 %) and the rest stays as it is, as the owner asked.
- **Scroll, one quiet hour above the start** (chosen) against the start at the top: the band's edge
  is seen, so the tint reads as "quiet hours" rather than a style; with the default the grid opens at
  07:00, as before.

## Decision

As chosen above. A field in Settings is a text field read by Rust as typed (`HH:MM`), saved on change,
like the event panel's Start: a time input follows the locale's 12-hour clock on some systems.

## Consequences

- Hours past midnight (awake until 01:00) cannot be set; end at most 23:45.
- A device joining another by pairing takes that calendar's hours, as it takes its backup key.
- Every grid answer carries four more numbers; month grids carry them unused.
- Revisit the tint if the palette's background changes, or if hours across midnight are asked for.
