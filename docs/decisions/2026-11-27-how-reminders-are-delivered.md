# How reminders are delivered

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21a2b-9a0c-72d6-bbef-3185f01499d8

## Context

One reminder per event must fire on Linux with the window closed and on Android with the app swiped away
and the screen off. tauri-plugin-notification 2.8.1, read at the source:

- Android: a non-repeating `Schedule::At` with `allow_while_idle` is an exact, idle-waking alarm only when
  the app may set exact alarms; otherwise it silently becomes inexact. About 500 alarms per app.
- Its boot receiver restores only what its store holds, and only the Kotlin `batch` command writes the
  store. Rust's `show()` never does: lost on reboot, invisible to `pending()`. `batch` has no Rust API, but
  a caldr plugin can register the same Kotlin class again and call it with `run_mobile_plugin("batch")`.
- Desktop: the plugin ignores schedules and shows at once.
- Play allows `USE_EXACT_ALARM` for "a calendar app that shows event notifications", after review.

## Options

- **Rust `show()` plus our own `BOOT_COMPLETED` receiver**: Rust is not running at boot and Android 10+
  refuses background activity starts, so Kotlin would re-arm from a file: a second scheduler.
- **Fork the plugin so `show` stores too**: one line, but a fork to rebase on every release.
- **`batch` through a second handle on the plugin's Kotlin class**: the plugin's receiver restores our
  alarms; costs a small caldr plugin and an unverified load.
- **Desktop: an OS scheduler** (systemd timer, launchd): per-OS packaging outside Tauri; a timer in the
  running app plus the tray is enough.

## Decision

Android schedules through `batch` on a second handle, with core's stable ids, a rolling 7-day window capped
at the 64 earliest (well under the shared ~500, about nine a day; the next reschedule extends it),
rescheduled on start, after every change and after a sync. What is scheduled comes from the plugin's
`pending()` (it reads the same store), not a copy in `device.json`; only ids still pending are cancelled,
since `cancel` also dismisses a shown notification. Dates go out in UTC with whole seconds: Kotlin parses
`yyyy-MM-dd'T'HH:mm:ss.SSS'Z'`, so an offset fails and nanoseconds shift the time. `run_mobile_plugin`
blocks, so rescheduling runs on a blocking worker, never in `setup` on the main thread.

The second instance is not stateless: it reads its config (icon, sound) from caldr's plugin key, while
the boot receiver rebuilds from `plugins.notification`; each notification therefore sets its icon and sound
itself, so both paths look the same. The plugin's companion `instance` is last-loaded-wins, which only
routes received-notification events to the webview; caldr does not use them. The unverified part is
whether the second instance loads and coexists with the first; if the phone test fails, the fork
replaces it.

Desktop (`#[cfg(desktop)]`): a tokio task in `src-tauri` waits for the next reminder against the wall clock
(a monotonic sleep stops during suspend) and shows it; closing the window hides it to the tray while that
setting is on; "Start at login" uses `tauri-plugin-autostart`. The instant reminders were shown up to lives
in `device.json`, so a restart neither repeats one nor drops one whose event has not started. Scheduling
state is per device, never in the synced document.

## Consequences

What fires, when and under which id is one pure function in core; the shells only deliver. A phone left
unopened for a week runs out of window until the next start or background sync; a force-stop drops alarms
until the next launch. Linux without a notification daemon shows nothing and `show()` still succeeds. A
Play release needs the exact-alarm declaration. Revisit if the plugin gains a Rust `batch` or stores `show`.

Found while building it: `batch` stores each notification's `sourceJson` field verbatim, and only the
plugin's JavaScript fills it in. A caller that leaves it out stores the text "null", which `getPending`
cannot read and the boot receiver skips. Boot restore and reading what is scheduled from `pending()`,
both premises above, therefore hold only because caldr sends `sourceJson` itself (the notification as
JSON, without that field); a plugin release that changes what the store holds breaks them silently.
