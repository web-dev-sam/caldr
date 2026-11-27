# The window has three widths and the drawer is open only where the sidebar does not fit

- Status: proposed
- Date: 2026-11-27
- Trace: omp session 01a21ed8-cd81-7539-9795-ae3adb2eafd8

## Context

On a narrow window the types sidebar is a drawer over the page, and the page under it must be inert
(`inert` attribute) so Tab cannot leave it. `inert` is set by the view from the Model; CSS cannot set
it. The sidebar fits beside the grid from 640 px, but beside the grid and the open editor panel only
from 1100 px. Those two lines lived in the stylesheet (`sm:`, `min-[1100px]:`) while the Model knew
only the first (`ChangedScreen({ isNarrow })`), so a drawer left open as the window widened past 1100 px
beside the panel, or as the panel closed under it, could turn static over a page still inert.

## Options

- **Keep the lines in CSS, close the drawer only on the 640 px line**: leaves the 1100 px and
  panel-closing cases either static-over-inert or an overlay the layout no longer needs.
- **The open drawer overlays at any width**: inert and overlay always agree, but a drawer can stay
  over a page that has room for the sidebar, until the user closes it.
- **The Model knows both lines** (`Screen`: narrow, medium, wide, from two media queries merged into
  one `ChangedScreen`), and one predicate, `isSidebarBeside`, decides where the sidebar goes.

## Decision

The third. `isSidebarBeside` (wide, or medium with the panel closed) places the sidebar, hides the
Types button and shortens the title, so the stylesheet no longer carries the lines. After every
Message the update puts away a drawer the sidebar no longer needs, whatever made it fit (a resize, the
panel closing), so `Drawer.Open` means "over an inert page" in every state. Focus is not moved then:
the Types button is hidden where the sidebar fits. `/` still opens the day view only on a narrow
window.

## Consequences

The unmeasured layout never paints: subscriptions start in microtasks after the first render,
`streamFromMediaQuery` emits at once, and the redraw runs in the animation frame before the first
paint. A new layout line means a new `Screen` variant and media query, not a CSS breakpoint alone.
