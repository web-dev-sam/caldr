# Phone week switching is timed from the dev APK log

- Status: accepted
- Date: 2026-11-28
- Trace: omp session PhonePerf (android task, slice 5)

## Context

The product wants a number behind any claim about speed. On the desktop, `just nav-timing` reads the
page's own `nav-timing` line (key press to the first frame painted with the new grid). That line
exists only when the frontend is built in development mode (`import.meta.env.DEV`), and
`scripts/android-apk` built the production frontend. The phone needed the same figure on the `caldr`
emulator, in one script.

## Options

- **The page's log from a debug APK with a dev frontend**: `scripts/android-apk dev` passes the same
  `beforeBuildCommand` override as `scripts/app-build dev`. Debug builds already print the line to
  stdout, which Tauri sends to logcat (`RustStdoutStderr`). Key presses go in through `input keyevent`,
  so the figure is the same measure as the desktop's.
- **WebView remote debugging** (`adb forward` to `webview_devtools_remote_<pid>` and the DevTools
  protocol): it could read timings without a dev build. But it needs a websocket client, which
  Python's standard library lacks, so more than one script and a dependency.
- **`dumpsys gfxinfo` alone**: janky frames and percentiles for the app's window. It cannot say which
  frame showed the new week, and under SwiftShader every frame is slow, so it does not separate the
  page's work from the software GPU.

## Decision

The dev APK's log, with `dumpsys gfxinfo` printed beside it over the same presses. This is the same
measure as the desktop's, from code that already exists, in one script. Each variant of the debug APK
is copied to a file of its own with its own stamp. Without that, switching between `just
android-nav-timing` and `just android-test` would rebuild the APK every time.

## Consequences

Swipes are not timed, only key presses: the figure is the redraw, not the gesture. The dev bundle is
larger and slower than a release one, so the figure overstates the phone's cost from that side. The
x86_64 emulator with SwiftShader stands in for an arm64 phone with a real GPU. If touch gestures start
to feel slow on the phone, the CDP route (or a trace through Perfetto) is the next step.
