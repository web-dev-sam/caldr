# At a larger font size the hours grow with the text

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a21f28-2a18-755a-920e-48471960f791

## Context

Android's font size setting reaches the WebView as text zoom. At 130 %, text and lengths in `lh` grow,
but lengths in `rem` and `em` do not. Measured on the emulator: `3rem` stays 48 px, while `1lh` of
`text-xs leading-tight` goes from 15 to 19.5 px. The time grid's hours were `3rem`, so the shortest
block (20 minutes, 16 px) cut its line in half: "Standup · 09:00" lost the bottom of its letters.
A 40–59 minute block in a week's narrow column also lost its second line. Rust lays out overlaps
with a 20-minute floor ("blocks shorter than this are drawn this tall").

## Options

- **A block is at least one line tall** (`max(<minutes>, calc(1lh + 1px))`): the hours keep their
  height, but a short block is drawn taller than the time Rust judged it by, so the next event in its
  column paints over the line this was meant to save. Two-line blocks stay cut.
- **The hour follows the text line**: `calc(3 * (1lh + 1px))`, with the line of the blocks' text set
  on the grid. That is 48 px at 100 %, exactly as before, and 61.5 px at 130 %. Every block keeps its
  proportion to its text, and Rust's floor stays what is drawn.

## Decision

The hour follows the text line. A larger font asks for a larger calendar, as Android's own `sp` sizes
do. Positions and gestures were already proportional: blocks are placed in percent of the day, and
the gestures and the morning scroll measure the hours element. So the change is one length, and
nothing else needs to know about the font size.

## Consequences

- At a large font size fewer hours fit on the screen. The grid scrolls, as it does already.
- The hour's height depends on the blocks' text size. Changing `text-xs` or `leading-tight` for the
  blocks changes the hours too, by design.
