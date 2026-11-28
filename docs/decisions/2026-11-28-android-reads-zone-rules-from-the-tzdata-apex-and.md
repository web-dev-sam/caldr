# Android reads zone rules from the tzdata APEX and hears zone changes

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a21fc1-a9a6-7412-bf7f-1c50df69efe7

## Context

Builds on `2026-11-26-time-model` (§"Android's time-zone database"), whose choice stands: jiff's own
lookup of Android's concatenated `tzdata`, no bundled database. This adds the APEX copy ahead of
`/system` and follows zone changes while caldr runs.

- On the `caldr` AVD (Android 17, API 37) both `/system/usr/share/zoneinfo/tzdata` and
  `/apex/com.android.tzdata/etc/tz/tzdata` exist (409045 bytes each), so jiff's lookup through
  `/system` resolves every zone today: the seeded Design review shows at 14:00 in Europe/Amsterdam,
  not the 13:00 a UTC fallback would give. jiff 0.2.46 and 1.0.3 still never read the APEX
  (jiff#582); on a phone the APEX is the copy Play system updates replace, while `/system` stays as
  the image was built.
- jiff caches the system zone for five minutes, and the page re-read the clock once a minute: after
  `cmd alarm set-timezone America/New_York` with caldr in front, the week still showed Design review at
  14:00 ten seconds later (the new steps test failed at its first `expect`).

## Options

- **jiff's bundled database (`tzdb-bundle-always`)**: right on any image, but frozen at caldr's build
  and adds the whole database to the APK; the phone's own updated copy is better when it exists.
- **Read the APEX copy first, fall back to jiff's choice**: one `TimeZoneDatabase::from_concatenated_path`
  opened once; the system zone's name still comes from jiff (the `persist.sys.timezone` property,
  looked up in `/system`'s copy), its rules from the APEX.
- **Zone change: re-read on resume**: misses a change while caldr is in front (automatic zone on
  arrival), and still waits for jiff's cache.
- **Zone change: the system's `ACTION_TIMEZONE_CHANGED`**: a small Kotlin receiver (`ZonePlugin`) and
  a Tauri listener channel to Rust, which resets jiff's cache and emits `zone-changed` with the new
  clock.

## Decision

Rules come from the APEX when it opens and holds zones, jiff's database otherwise (`zones::db`, used
for event zones and the home zone alike). A zone change reaches Rust through the broadcast: jiff's
cache is reset, the reminders recompute, and the page gets the clock on the new zone and lays the grids
out on it at once, without arming a second minute timer. `now_and_zone` also resets jiff's cache on
every call, so where nothing announces a change (the desktop) it shows within a minute.

## Consequences

A zone the APEX knows but the image's `/system` copy does not still falls back to UTC for the home
zone, since jiff resolves the property's name in `/system`; that needs a zone created after the image
was built. The emulator cannot show the APEX winning (its two copies are identical); the zone-change
test (`zone-change-shifts-times.steps`) proves the broadcast path. Revisit when jiff reads the APEX
itself: then `zones::db` goes.
