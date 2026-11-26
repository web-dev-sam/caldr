# Dark theme and Lexend Deca, bundled

- Status: superseded by 2026-11-26-theme-follows-the-system
- Date: 2026-11-26
- Trace: omp session 01a2190e-473e-754b-aed4-5cc4eff504a3

## Context

The owner asked for a dark app set in Lexend Deca, after the foldcn registry brought shadcn's theme
tokens with a light `:root` and a `.dark` variant. caldr runs offline on desktop and Android, and the
product page asks for an app that opens instantly.

## Options

- **Follow the system theme**: two themes to check on every screen, and a light flash on start for
  dark systems unless the shell knows the theme too. The owner asked for dark.
- **Dark only (`class="dark"` on `<html>`)**: one theme to get right; the light tokens stay in
  `styles.css`, so a light theme is a switch away.
- **Font from Google Fonts**: a network request on every start, no font offline.
- **Font bundled (`@fontsource-variable/lexend-deca`)**: one variable file in the build, works offline.

## Decision

Dark only, with the font bundled. The Tauri window's `backgroundColor` matches the theme's background,
so the window is never white before the page paints.

## Consequences

Colours in views come from the theme tokens (`bg-background`, `text-muted-foreground`,
`text-destructive`), never Tailwind's palette, so a second theme needs no view changes. Adding a light
or system theme means a class toggle on `<html>`, a setting, and the window colour following it.
