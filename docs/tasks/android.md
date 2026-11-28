# Android: finish it and prove it on an emulator

Written 2026-11-27. The daily-driver run kept Android cheap ("compiles, `just android-check` in the gate,
behaviour is an owner check"). This task makes the phone a first-class target and proves every phone
behaviour `docs/product.md` and `docs/tasks/daily-driver.md` promise on an x86_64 emulator on this
machine, with checks an unattended run can repeat. The owner's real phone stays the last word for what an
emulator cannot show (listed under *Owner checks*).

## Before starting

Check these first. If any fails, change nothing and end the run with the failure under **Needs you**.

1. `docs/tasks/foldkit-audit.md` is finished: its **Status** lists all seven slices done, each with a
   commit, and `just check-head` passes. This task edits the same pages; it starts from the audited code.
2. No one else's uncommitted work is in the tree (`git status` shows nothing outside `docs/tasks/`).
3. The machine is ready (the owner prepares it once; the run only checks):
   - `/dev/kvm` exists and is writable, and `$ANDROID_HOME/emulator/emulator -accel-check` reports KVM;
   - `$JAVA_HOME/bin/java` exists (`JAVA_HOME` from `.env`);
   - the AVD `caldr` exists, made from `system-images;android-37.0;google_apis;x86_64` (Android 17, the
     SDK caldr targets; a `google_apis` image allows `adb root`, a Play image does not).

## This run

Approved here, so the run does not leave them to the owner:

- New recipes and scripts for the emulator, and extending `scripts/startup-time`,
  `scripts/phone-reminder-check` and the seeding so they run on it.
- Small Kotlin in `src-tauri/gen/android` where a plugin has a gap; it must survive `tauri android init`
  the way the backup rules do (see the sync design record).
- Debug-only hooks the emulator needs (a start route, a fed QR scan), behind `#[cfg(debug_assertions)]`
  or `import.meta.env.DEV` (rule 10).
- Use only the `caldr` AVD. Never touch the owner's other AVDs (`Medium_Phone`) or a connected phone,
  except through the owner-check recipes.

Not in this task: new sync features. Background sync (WorkManager) and anything else M5 still lists
belong to `docs/tasks/daily-driver.md`. This task proves on the emulator what is committed.

Emulator checks take minutes, so they stay out of `just check`. `just android-test` is their gate: a slice
is done when `just check` and `just android-test` pass. `just android-check` stays in `just check`.

## Status

Finished 2026-11-28. Every slice done, reviewed, with `just check`, `just check-head` and `just android-test`
(23 steps files) green:

|Slice|Commits|Proof|
|---|---|---|
|0. Emulator harness|`75483c1`|`just emulator`, `just android-shot`, `just android-test`, `scripts/android-drive`|
|1. Phone layout|`7a5b3d4`|touchscreen on the emulator, sheet clear of the keyboard, hours grow with the text; Back tests|
|2. Touch|`0fa925e`|one steps file per gesture; long-press draft opens on release; native haptic tick (`expect-tick`)|
|3. System|`e3be3ec`, `7004572`|notification question, exact alarms, `just emulator-reboot-check`, zone change while running; picker import/export, `geo:`|
|4. Sync|`619d2c5`, `0191887`|`just sync-emulator-check`: about 0.1 s emulator to desktop, 0.17 s back; local-network refusal from Rust|
|5. Start-up and smoothness|`5790f55`|`ANDROID_SERIAL=emulator-5584 just startup-time`, `just android-nav-timing`|

Proxy figures on the `caldr` AVD (x86_64 under KVM, Ryzen 9 3900X, SwiftShader software GPU, animations off),
two runs each:

|Measure|Run 1|Run 2|
|---|---|---|
|Cold start, release APK, empty calendar, median|289 ms (5 runs)|258 ms (10 runs)|
|Week switch, cached, key press to paint, median / max (n=60)|21.2 / 40.7 ms|22.2 / 43.0 ms|
|Month switch, first (not cached)|58.6 ms|74.9 ms|
|gfxinfo janky frames over the presses|70 %|62 %|

Limits: start-up ends at the activity's first frame, not the painted calendar. Switching is timed from the
dev APK's `nav-timing` log (debug Rust, development frontend), key presses only, not swipes. The janky share
measures SwiftShader more than caldr (p50 frame about 30 ms). An x86_64 emulator is not an arm64 phone.

Where the run differed from the slice text:

- The emulator boots with `-no-snapshot`, `-feature Minigbm` (screencap and uninstall crashed without it) and a
  virtio multi-touch device (headless, the WebView otherwise reports `pointer: none`).
- Slice 4 pairs by handing the desktop's QR link to a debug-only `scan` start extra, which runs the scanner's
  own path after the camera; the camera poster was not tried (fixed at boot, 5-minute secrets, ML Kit download).
- Slice 2's haptic check reads Android's `performHapticFeedback` entries: `navigator.vibrate` is blocked by
  Chrome until the first tap, so caldr no longer uses it and `VIBRATE` is gone.
- The emulator died mid-run three times: omp ends an agent's leftover processes by its `OMP_BASH_SESSION`
  variable, and QEMU's own SIGHUP handler defeats `nohup`. `scripts/emulator` now starts it without that
  variable; three full `just android-test` runs then passed 23/23 on one emulator process.

## Slices

Slices 1 to 4 each need slice 0. They share page files, so they run one after another.

### 0. Emulator harness

- `just emulator`: starts `caldr` headless (`-no-window -no-audio -no-snapshot-save`, a software GPU unless
  the host GPU proves stable), waits for `sys.boot_completed`, does nothing if it is already running, and
  sets a known state: English, 24-hour clock, `Europe/Amsterdam` (through `adb root`), animations off.
  `just emulator-stop` stops it.
- `just android-shot [--dark] <png> [scenario | data folder] [route] [steps]`: the phone's `just shot`.
  Builds the debug APK for x86_64 only, and only when a source changed. Seeds through `run-as` like
  `scripts/phone-reminder-check`, opens the route, runs the steps, saves `screencap`. `CALDR_DEV_ROUTE` is
  desktop-only (`src-tauri/src/desktop.rs:34`), so Android needs its own debug-only way in, e.g. an intent
  extra. `--dark` uses `cmd uimode night yes`.
- Steps for the phone, using `scripts/drive`'s words where they fit: `tap`, `longpress`, `swipe`,
  `drag` (long-press, then move, through `input motionevent`), `type`, `key` (`BACK`, `ENTER`), `wait`,
  `shot`, and `expect <text>` / `expect-no <text>`, read from `uiautomator dump`, which includes the
  WebView's accessibility tree. With `expect`, a steps file is a test.
- `just android-test`: `just emulator`, then every steps file in `scripts/android-tests/`, each from a
  fresh install of the seeded data. It prints one line per file, exits non-zero on any failure, and
  keeps the shots of a failing file.
- Add the commands to `AGENTS.md` (Commands) and `.omp/slice-brief.md` (*Looking at the real app*).

Done when `just android-shot` shows the seeded `week` scenario on the emulator in light and dark, and one
`expect` test passes, then fails when its text is changed.

### 1. The phone layout, page by page

Go through every state `.omp/slice-brief.md` lists for `just shot`, on the phone, and fix what is wrong.
These are known risks to check first; each is [INFERENCE] until a shot shows it:

- `MainActivity.kt` calls `enableEdgeToEdge()`, so the page may draw under the status and navigation
  bars. Respect the insets: `viewport-fit=cover` and `env(safe-area-inset-*)`, or the WebView's
  padding.
- The keyboard may cover the bottom-sheet editor's fields.
- The system Back gesture closes what is on top (the sheet, the drawer, a prompt) before it leaves the
  app; decided in `2026-11-27-on-a-phone-the-day-controls-sit-at-the-bottom`. Prove it with an
  `android-tests/` file, and check that Back from the calendar after stepping weeks is acceptable.
- Day view by default on the phone; the sidebar as a drawer (with the audit's inert-page fix); the
  pickers, selects and the place combobox at phone width; system font size at 130%.

Each fix gets an `android-tests/` file that fails without it. Done when every state has a phone shot,
light and dark, and nothing on them is clipped, covered or unreachable.

### 2. Touch

`docs/product.md` and daily-driver *Phone gestures*: swipe left or right to change the day, week or
month; long-press an empty slot to create; drag across slots to set the start and end; long-press an
event to lift it, then drag with 10-minute snapping; a tap anywhere else cancels. Also check the haptic
tick (`VIBRATE`, `navigator.vibrate`) through `dumpsys vibrator_manager`. One `android-tests/` file per
gesture, asserting the saved times through `expect`. A scroll must never be mistaken for a drag.

### 3. The system: notifications, files, places, time

- Reminders: `scripts/phone-reminder-check` passes on the emulator. It already accepts an emulator; make
  its notes say so. Check the notification permission prompt (Android 13 and later), exact alarms on
  Android 17, and that alarms come back after `adb reboot` (the daily-driver risk "alarms restored after
  reboot").
- Import and export through the system picker: push a `.ics` and a Google export zip to
  `/sdcard/Download`, pick each one in DocumentsUI through steps (`content://` URIs), and check the
  report. Export, then find the zip in Downloads.
- A place opens through `geo:`, checked with `dumpsys activity` or logcat. The image may not have a maps
  app, so check what resolves the intent, not the map itself.
- Time: events show in the emulator's zone, and stay right after the zone changes while caldr runs. jiff
  must find Android's time-zone database.

### 4. Sync on the emulator

Pair the desktop app (the debug build on this machine, under Xvfb as `just shot` runs it) with the
emulator, using what M5 has committed:

- The desktop shows the QR code. The emulator scans it with the back camera's virtual scene, with the QR
  as a poster (`-camera-back virtualscene -virtualscene-poster wall=<png>`). Whether the scene frames the
  poster well enough to read is [INFERENCE]; if not, use a debug-only hook that hands the scan result to
  the same code path, and leave the camera to the owner check.
- The emulator sits behind NAT: it can dial the desktop at the address in the QR, but the desktop cannot
  dial it, and mDNS does not cross. That is enough for pairing and syncing, because both sides dial and
  one direction is enough. Discovery by mDNS stays an owner check.
- Android 17's local-network permission (`ACCESS_LOCAL_NETWORK`, `ensure_local_network_permission`) is
  asked, and a refusal shows Rust's message.

Done when an event made on the emulator shows up on the desktop within 2 s and the reverse, as a
`just sync-emulator-check` that runs both apps and exits non-zero on failure.

### 5. Start-up and smoothness

`just startup-time` on the emulator, written in **Status** as a proxy figure. Measure switching weeks with
50 seeded events through the WebView's remote debugging, the way `just nav-timing` does on the desktop. If
that costs more than one script, use `dumpsys gfxinfo` janky frames instead. Write down what was measured
and its limits.

## Owner checks

Not part of done; one command each, listed under **Needs you** at the end:

- On the real phone (arm64, real Doze, a real camera, the home Wi-Fi): `just startup-time`,
  `just phone-reminder-check`, pairing by scanning the QR code, and finding each other by mDNS.
