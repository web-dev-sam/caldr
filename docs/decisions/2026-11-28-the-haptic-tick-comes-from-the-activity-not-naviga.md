# The haptic tick comes from the activity, not navigator.vibrate

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a21f8d-a6ea-7776-af12-567a22a9d83e

## Context

A long press that takes hold on the grid, and each 10-minute step of a finger's drag, give a haptic
tick. It was `navigator.vibrate(5)` in the page. On the `caldr` emulator the first long press after a
start gave none: logcat showed Chrome's "Blocked call to navigator.vibrate because user hasn't tapped
on the frame yet", and `dumpsys vibrator_manager` listed only the WebView's own long-press feedback.
Chrome lets a page vibrate only after a tap (sticky user activation), and a touch's press does not
count, only its release. The first thing done after opening caldr is often exactly that long press.
`navigator.vibrate` also ignores the phone's touch feedback setting and needed the `VIBRATE`
permission.

## Options

- **Keep `navigator.vibrate`**: no native code, but the first gesture after every start is mute.
- **`tauri-plugin-haptics`**: a new dependency (Rust, JS, capability) for one call; it drives the
  vibrator directly, so it also needs `VIBRATE` and ignores the touch feedback setting.
- **A `tick_haptic` command into a small Kotlin plugin calling `performHapticFeedback`** (chosen).

## Decision

The tick is the activity's haptic feedback (`CLOCK_TICK`), reached through a `tick_haptic` command and
caldr's own `HapticPlugin.kt`, the way sync reaches its Kotlin. It is Android's API for UI ticks: it
needs no tap on the page first and no permission, and it follows the phone's touch feedback setting.
The desktop's command does nothing, as `navigator.vibrate` did there.

## Consequences

- `VIBRATE` is gone from the manifest. Every tick is a command round trip, a few milliseconds.
- `HapticPlugin.kt` is written by hand in `src-tauri/gen/android`; restore it if `tauri android init`
  regenerates that folder.
- `scripts/android-drive`'s `expect-tick` finds the tick in `dumpsys vibrator_manager` by its
  feedback constant, so tests show it came.
