# Screenshots reach states by route and input, not frontend hooks

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21c42-3d17-779b-9edd-1be8b92a782b

## Context

Slices must look at the real app, and the states worth looking at are rarely the first screen: an open
panel, a draft, the this / following / all prompt, the undo toast, a month in the dark theme. In one
overnight run agents wrote throwaway seeders and XTEST scripts four or five times, and several pictures of
panels and prompts were never taken. Dev-only code must be absent from release builds, Rust and frontend.

## Options

- **A frontend dev hook** (`CALDR_DEV_OPEN=first`, or a generic "dispatch this message" door): reaches
  a state without coordinates, but puts test code into the calendar page's update, which needs keeping
  in step with every message change and proving absent from the release bundle.
- **Rust starts at a route, XTEST drives the rest**: one `cfg(debug_assertions)` function in the shell
  (the asset protocol answers every address with `index.html`, so navigating to `/week/…` is enough);
  everything past the address goes through the keyboard and pointer, the paths a person uses, which the
  product promises anyway (every action has a keyboard path). Costs coordinates for pointer steps.

## Decision

Route plus input. The seeded `week` scenario is laid out on this week's days, so its coordinates hold any
day, and the keyboard reaches the states that need no point: N for a draft, Escape then Delete on an
event for the series prompt, M for the month. Nothing in the frontend knows about screenshots, so the
release bundle has nothing to strip.

## Consequences

Pointer steps break when the layout moves; a plain shot shows the new coordinates in seconds. A state no
person can reach by keyboard or pointer cannot be photographed this way, which is the right pressure. If
picture recipes start breaking with every layout change, revisit a semantic `drive` step (an element by
its label) before a frontend hook.
