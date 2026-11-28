# The launcher icon has no dark-mode look

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a2217b-b4f3-765b-89c8-b95890860430

## Context

The owner chose `design/icons/variant-4` (white tile) as caldr's icon and `variant-4-dev-ink` (dark
indigo tile) as its look in dark mode, where the platform supports one. Android resolves an adaptive
icon's layers with night qualifiers (`mipmap-night-*`, `values-night`), and the APK carried both looks
correctly (`aapt2 dump resources`). On the `caldr` emulator (Android 17, Pixel Launcher), though:

- switching `cmd uimode night yes` and back changed no icon, even with the launcher restarted;
- reinstalling caldr in dark mode drew the dark icon, which then stayed in light mode, through a
  launcher restart and a cold boot of the emulator.

So the launcher caches each app's icon as drawn when the app was installed or updated and never redraws
it on a theme change. Linux desktop launchers have no light and dark app icons at all.

## Options

- **Night-qualified resources anyway**: the icon would follow the theme of the last `just install`, not
  the phone's theme now: a dark icon in light mode after an update made at night.
- **One white icon everywhere** (chosen), with a monochrome layer: Android 13+'s themed icons, which
  the same launcher redrew at once on `cmd uimode night yes` (light tiles, then dark), give a dark home
  screen a matching icon on request.

## Decision

An icon that depends on when caldr was last updated looks like a bug. The white icon is the same on
every launcher and in every theme; whoever wants icons to follow the theme turns on themed icons.

## Consequences

- `variant-4-dev-ink` stays in `design/icons/` unused; `design/icons/generate.py app` writes no night
  resources.
- Worth revisiting when a launcher redraws cached icons on a theme change.
