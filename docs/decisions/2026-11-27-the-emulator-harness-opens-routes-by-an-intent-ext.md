# The emulator harness opens routes by an intent extra and runs on minigbm graphics

- Status: superseded by 2026-11-28-the-emulator-runs-memory-capped-on-ranchu-buffers
- Date: 2026-11-27
- Trace: omp session 01a21efa-b95a-7525-8dc3-f06a4f312103

## Context

`just android-shot` and `just android-test` need caldr on the `caldr` AVD (Android 17, google_apis,
x86_64) at any page, repeatably and headless. Two things had no given answer.

- The desktop's start route is `CALDR_DEV_ROUTE`, an environment variable; an Android app gets none.
  The page's WebView has no address until its first page has loaded, so asking it for one when it is
  created fails ("relative URL without a base"), and asking it on the UI thread would block that thread.
- On this image with its default graphics buffers (`ro.hardware.gralloc=ranchu`), every CPU read of a
  buffer aborts on `!rcEnc->featureInfo()->hasReadColorBufferDma`, whatever `-gpu` mode (swiftshader,
  swangle, lavapipe, host): `screencap` dies, SurfaceFlinger dies sampling under the gesture bar, and
  system_server dies writing a task snapshot when an app goes away. Each death restarts the framework
  mid-run. Turning off `GLAsyncSwap`, `GLDMA`, `GLDMA2` or `GLDirectMem` changed nothing.

## Options

- **Route: an intent extra** (`am start … --es route /week/2026-11-23`), read by a Kotlin plugin in the
  debug source set and opened from Rust after the first page load. One small Kotlin file, absent from
  the release APK by Gradle's own source sets; the same join and same-origin check as the desktop.
- **Route: a file in the data folder**, pushed through `run-as` beside the calendar and deleted once
  read. No Kotlin, but state left in the data folder when the app dies before reading it, and a second
  way to steer the app that the debug build reads from disk on every start.
- **Graphics: `-feature Minigbm`**, the emulator's other gralloc, which the image ships
  (`mapper.minigbm.so`). Reads back fine: `screencap` works and nothing restarts.
- **Graphics: the emulator console's screenshot** (`adb emu screenrecord screenshot`) and three-button
  navigation, to dodge the reads. Shots work, but task snapshots still kill system_server on every
  uninstall or app switch, so it only hides part of the failure.

## Decision

The intent extra: it is how Android hands an app its start, it needs nothing written into the app's data,
and it keeps the release APK free of the hook without a runtime check. Minigbm, because it removes the
cause instead of avoiding some of its triggers, and keeps the AVD's gesture navigation, as on a real
phone. Each `android-shot` and each test file installs the APK fresh (about 2 s for 380 MB): a known start
is worth more than the seconds a `pm clear` would save.

## Consequences

- A debug APK opens any page from `adb shell am start`, the emulator's or a phone's.
- `scripts/emulator` always starts with `-feature Minigbm`; an emulator started by hand without it
  restarts its framework at random. If a later system image fixes ranchu's read-back, the flag can go.
- The debug APK's Rust library keeps its debug info (380 MB), so the emulator gets a 6 GB data
  partition; a stripped debug library would make installs faster, at the cost of native backtraces.
