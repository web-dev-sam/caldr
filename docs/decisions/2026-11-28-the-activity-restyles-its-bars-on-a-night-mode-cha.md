# The activity restyles its bars on a night mode change instead of restarting

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a22452-5dfa-74bf-bf40-9ec2fec16b3b

## Context

Switching the phone to night mode while caldr ran left the status bar's icons dark on the dark page,
and switching back left them white on the light page. The manifest lists `uiMode` in the activity's
`configChanges` (Tauri's template), so Android keeps the activity and only calls
`onConfigurationChanged`; the page follows `prefers-color-scheme` on its own, but `enableEdgeToEdge()`
picks light or dark bar icons from the night mode at the moment it runs, which was once, in `onCreate`.

## Options

- **Drop `uiMode` from `configChanges`**: Android recreates the activity, so `onCreate` restyles the
  bars. Recreating it reloads the WebView: the page starts over, an open draft and the scroll position
  are lost, and the switch costs a cold page load. Lost.
- **Restyle the bars in `onConfigurationChanged`**: `enableEdgeToEdge()` again (and the navigation
  bar's contrast scrim off again, which it turns back on). The page keeps its state.

## Decision

Restyle in `onConfigurationChanged`: a theme switch must not cost what a person has open, and the
page already follows the theme without a restart. `scripts/android-tests/night-mode-bars.steps`
switches night mode both ways while caldr runs and reads the window's bar appearance from `dumpsys
window`.

## Consequences

Anything else the activity sets from the theme at start must also be set again on a configuration
change. Regenerating the Android project (`tauri android init`) would overwrite `MainActivity.kt`.
