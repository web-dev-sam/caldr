# Dev builds run under their own app id

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21e4d-accc-7352-8bbc-72e31d477cc4

## Context

The owner wants caldr installed for daily use on this computer and the phone, syncing with each other,
while development goes on. With one app id the installed caldr and `just dev` share one calendar
and one single instance. A dev build started while the installed one runs hands over to it and
quits, so the change being worked on never shows. Its code also works on the real calendar. A
start-at-login entry written by a dev build launched `target/debug/caldr` at every login.

## Options

- **One id** (before): no setup, but the clashes above.
- **A separate data folder only** (an environment variable): the single instance and the phone's
  package would still be shared.
- **Own app id for dev builds** (chosen): Tauri does both platforms with configuration alone.

## Decision

- Desktop: `just dev` merges `src-tauri/tauri.dev.conf.json`, identifier `com.webry.caldr.dev`. It
  gets its own data folder, its own single instance and its own pairing. Builds for screenshots and
  the sync checks keep the release id, since they run on private data folders and buses anyway.
- Android: `bundle.android.debugApplicationIdSuffix` `.dev` makes every debug APK
  `com.webry.caldr.dev`. The Kotlin package and the JNI names stay `com.webry.caldr`, so nothing
  generated changes. The release APK keeps `com.webry.caldr`.
- `just install` builds the release for both. The project has no release key, so the APK is signed
  with the debug keystore, the key the older debug installs have: it installs over them and keeps
  their data.
- A debug build names its start-at-login entry "caldr dev", so it never replaces the installed one's.

## Consequences

- The dev apps start with an empty calendar and pair as devices of their own.
- The phone checks (`phone-reminder-check`, `phone-sync-check`) now work on the phone's dev app, and
  no longer touch the installed caldr's calendar there.
- A real release key would replace the debug keystore in `scripts/release-apk`. Moving to it means
  reinstalling caldr on the phone once, since Android refuses an update signed with another key.
