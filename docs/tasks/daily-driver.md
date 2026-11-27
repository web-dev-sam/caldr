# caldr plan: from scaffold to daily driver

Written 2026-11-26 from an interview with the owner. Decisions taken here still get their own records
(`just decision`) when the milestone that implements them starts; this file is the roadmap, not the record.

## This run

The overnight run builds **M0 to M4**. M5 (sync) is a later run: it needs two devices and pairing by
camera.

Approved here, so the run does not leave them to the owner:

- renaming `calendars` to `types` with no migration: there is no data to keep;
- `reqwest` and the public Photon instance; the dependencies the milestones name (`jiff`, Tauri's
  notification, dialog, fs and autostart plugins, the tray, an iCalendar parser);
- the recommendation of every open decision below; each still gets its record.

Android is not urgent (owner, 2026-11-27): keep it cheap to finish later, spend no effort proving it now.

- `just android-check` stays in the gate, so shared code never grows desktop-only parts.
- No APK builds or emulator work per milestone. Android behaviour no test covers is an owner check.

Owner checks are not part of done for this run. The run turns each into one `just` recipe and lists it
under **Needs you**, so the owner's part is running them:

- the phone: install the APK, `just startup-time`, a reminder with the app swiped away and the screen off;
- the Mac: build and launch (`just check` cannot cover macOS from Linux);
- the owner's Google export: one import from the sidebar, then compare a week with Google's.

## Status

M0 to M5 are done on Linux (2026-11-27). Sync has not run on a phone or a Mac yet; `git log` holds the
detail.

Done:

- M0: theme `4cb7d45`, `just startup-time` `c607dd5`, types `dad035d`.
- M1: events, week and day views, editor panel `5002808`; month view, prefetch, keyboard `8e39458`;
  gestures `05962b1`; delete with Undo `cea2b7c`; places `77e9263` + `618ab9f` (with M1 polish).
- M2: repeat engine `2b3e34b`; series rules `895ff6f`; check-offs and the series prompt `cea2b7c`;
  repeat editor `5acbe21`.
- M3: reminder rules `699d6b0`; tray, start at login, settings `cd686c3`; delivery on desktop and
  Android `e3400d5`; the reminder field in the panel and the type's default `5efb24d`.
- M4: `caldr-ics` `cea9545`; mapping `cd564b5`; import and export `229cb3e`.
- Tooling: `just mac-check` `686d023`; files split, `just max-lines` `cb08e59`..`df35730`;
  `just check-head`, retries `d096964`; `just seed` and `just shot` `2d9b098`; review findings as
  checks (`record-ids`, `release-clean`, core clippy bans, two oxlint rules) `7330c2e`;
  `just phone-reminder-check` `d54a7c7`; `just sync-check` and `just phone-sync-check` `d1d15a2`.
- M5: engine, pairing and adoption `57c450b` (+ `2a0b8c9`); long descriptions save fast `03938fa`;
  sync over the network `db161a5`; Devices page, sync indicator, changes reaching the open panel
  `8a59c91`.
- Fixes: Rust lays out the open draft beside the events; no grip over short blocks `ef2aeee`; links and
  maps open from dev builds `35be7b6`. Owner request: open places in Google Maps `085bf93`.
- Gates, all on Linux: M1 by `just nav-timing` (a prefetched week: at most 7 ms of caldr's own work
  over 60 switches with 50 events); M2, M3 and M4 by `just shot` and `just reminder-check`, done-when
  by done-when. M5 by `just sync-check` (two apps here, twice: pairing 1.5 s, an event on the other
  screen in 106-158 ms, edits made with one side offline merged 270 ms after reconnecting).

Owner checks (not part of done; one command each): `just startup-time`, `just phone-reminder-check`
and `just phone-sync-check` (a phone on USB, Android 11+), `just mac-check` (on the Mac, also for the
local-network prompt sync needs), `just import-check <zip>` (the owner's Google export).

Left for the owner: the panel's "All day" and "Can be checked off" are native checkboxes with a `NOTE`
(Foldkit's `Checkbox` would change disabled focus behaviour).

## Aim

A calendar that takes no thought to use. Noting something you want to remember should be as effortless as
riding a bicycle. Google Calendar's layout is fine: sidebar with calendars on the left, date navigation and
view switch on top, the grid in the middle. Its details are what go wrong:

- switching weeks and views is slow and janky;
- setting anything takes two steps: a quick popover, then "More options", then a full page;
- custom repeats are buried in a dropdown and a modal, and "every 5 days" is hard to set;
- visual noise: too many colours, borders and icons;
- on mobile, gestures are awkward and dragging is hard;
- importing is hard to find.

Google's location autocomplete is worth keeping. caldr keeps the layout and fixes the details, with
Raycast-like polish built from foldcn components.

## Requirements (from the interview)

|Area|Decided|
|---|---|
|User|Only the owner, on their own devices: Linux desktop, macOS, Android phone.|
|Entry|Click or tap an empty slot and type a title. Drag across slots to set start and end. A full form in one panel (side panel on desktop, bottom sheet on phone). No natural-language parsing. No "more options" step.|
|Event fields|Title, type (type = colour), start, duration, repeat, location, description, one reminder, "completable" toggle.|
|Types|A type *is* a calendar: name and colour; every event belongs to one. The existing "calendars" become types.|
|Kinds|Timed events, and all-day or multi-day events. No separate tasks: any event can be made completable. Never use the word "task" in the UI or any user-facing text.|
|Repeats|Every N days, weeks, months or years; on chosen weekdays; a cycle pattern (`YYN` = two days on, one off, repeating every 3 days); "N days after last completed"; end on a date or after N times; skip or move a single occurrence. It also covers whatever Google's `.ics` repeat rules need (the model is extended rather than lossy).|
|Completable|A missed occurrence stays on its day, flagged, and can still be checked. An "after completed" series waits: the next occurrence appears only once the current one is checked.|
|Editing a series|Ask: this one / this and following / all.|
|Views|Day, week, month. Default view: week on desktop, day on phone.|
|Defaults|Week starts Monday. 24-hour clock. New events last 20 minutes. Dragging snaps to 10 minutes.|
|Delete|Happens at once, with an "Undo" toast.|
|Theme|Follows the system's light or dark setting.|
|Location|Autocomplete from OpenStreetMap (Photon), merged with past locations offline. Tapping a location opens the system maps app.|
|Time zones|One home zone, travel is rare. Events still store their zone, so daylight-saving changes and the occasional trip come out right.|
|Reminders|One per event, a fixed time before it; each type sets a default. OS notifications on desktop and Android. On desktop, caldr keeps running in the tray, and starting at login is an optional setting.|
|Sync|LAN, no server. Pair by QR (phone scans the code); desktop-to-desktop by a short code. Live sync while both devices run, plus background sync on Android.|
|Interop|Import and export `.ics` files, including Google's export zip. Import must be easy to find.|
|Performance|Cold start under 1 s. Switching weeks and views is smooth: no visible stutter with 50 events in a week.|
|Build order|Events and views → repeats and completable → reminders → `.ics` → sync.|

## Domain model (caldr-core)

All of it is pure: the clock and the time-zone database are read in `src-tauri` and passed in. `jiff` joins
the core allowlist (already foreseen by the times-across-IPC record). `crates/core/clippy.toml` already bans
`jiff::Timestamp::now`, `jiff::Zoned::now` and `jiff::tz::TimeZone::system`; the ban applies once `jiff` is
a dependency.

```
Type       { id: TypeId, name: TypeName, color: Color, default_reminder: Option<Reminder> }
Color      a closed palette of ~10 names (theme maps each to a light and a dark shade): no free hex,
           against visual noise and for dark mode
Event      { id: EventId, type_id: TypeId, title: Title, when: When, repeat: Repeat,
             location: Option<Place>, description: String, reminder: ReminderSetting,
             completable: bool, overrides: Map<OccurrenceKey, Override>,
             completions: Map<OccurrenceKey, jiff::Timestamp>, deleted_at: Option<jiff::Timestamp>,
             ics_uid: Option<String> }
When       Timed { start: civil::DateTime, zone: TimeZoneName, duration: Minutes }
         | AllDay { start: civil::Date, days: u32 }
Repeat     None
         | Rule { freq: Day|Week|Month|Year, interval, by_weekday: [(Option<i8 ordinal>, Weekday)],
                  by_month_day, by_month, by_set_pos, week_start }   -- the RFC 5545 subset Google emits
         | Cycle { pattern: Vec<bool> }        -- YYN: on day k of the cycle when pattern[k]
         | AfterCompleted { days: u32 }        -- forces completable
           + End: Never | Until(civil::Date) | Count(u32)  (not for AfterCompleted)
Override   Cancelled | Moved { when } | Changed { fields }   -- keyed by the occurrence's original start
Place      { label: String, lat_lon: Option<(f64, f64)> }   -- lat/lon cross IPC as strings or f64 (fits)
Occurrence { event_id, key: OccurrenceKey, when, title, type_id, location, completed, missed, series: bool }
```

Rules that live in core, once:

- `expand(event, range, now) -> Vec<Occurrence>`: every repeat kind, its end, overrides, and the "missed"
  flag. An `AfterCompleted` series yields exactly one pending occurrence: last completion plus N days, at
  the same time of day.
- Splitting a series ("this and following"): the old series gets `Until` just before the occurrence, and a
  new event starts there with the edited fields.
- Moving a whole series to another time of day moves its overrides and completions to the new keys (same
  date, new time). One that no longer lands on an occurrence is dropped.
- Validation: title length, `duration > 0`, cycle length 2..=60 with at least one Y, interval ≥ 1,
  `Count ≥ 1`. The frontend shows Rust's refusals.
- Multi-day timed events (22:00 + 10 h) are split into one segment per day for the grid.
- Week math with Monday as the first day; the setting is passed in.

## Storage (caldr-store)

Same document, same rules: path-scoped reads and writes, and a file that does not load whole is refused.
Root keys:

- `types`: map of id → type fields. This replaces `calendars`. There is no user data yet, so this is a clean
  rename with no migration.
- `events`: a flat map of id → event, not nested under types. Changing an event's type then rewrites one
  field.
- `description` is Automerge `Text`, so concurrent edits merge character by character. Every other field
  is a scalar or a map (last writer wins per field).
- Delete is soft (`deleted_at` is set). Undo clears it, and a delete merges cleanly with a concurrent edit
  from another device. An event deleted more than 30 days ago is purged.

When the store opens it builds an in-memory index from each event's timing fields only (`when`, `repeat`,
overrides, completions). `occurrences(range)` expands from the index, then hydrates display fields only
for the events it hit. Target: 10 k events, opened and indexed within the 1 s cold-start budget on the
phone, and a week query under 5 ms. Saving the whole file stays until a measurement says otherwise; sync
(milestone 5) is the likely moment to switch to incremental saves.

Device-local state (sync peers and keys, the autostart setting, which reminders are already scheduled) is
**not** part of the synced document. It lives in `device.json` beside it.

## Crates

|Crate|Change|
|---|---|
|`caldr-core`|+ `jiff`. Types, events, repeat expansion, ICS-independent rules.|
|`caldr-store`|Types and events, index, soft delete, document adoption for pairing.|
|`caldr-ics` (new, M4)|`.ics` parse and serialise ↔ core types. New dependencies (an iCalendar parser), so a crate of its own under rule 7.|
|`caldr-sync` (new, M5)|tokio, mdns-sd, snow, Automerge sync protocol. New dependencies.|
|`src-tauri`|Commands, tray, reminder timer, place search (HTTP client: `reqwest` with rustls; it compiles for Android), opening maps, Android plugins.|

## Frontend

Pages (each a folder plus a route, per `frontend/AGENTS.md`):

- `calendar`: route `/:view/:date` (`/week/2026-11-23`, `/day/…`, `/month/2026-11`). It holds the top
  bar, the sidebar of types, the grid (`view/timeGrid.ts` shared by day and week, `view/monthGrid.ts`)
  and the editor panel as a child submodel. On a phone the sidebar becomes a drawer.
- `settings`: home zone, default type, tray and autostart (desktop only), theme override (later).
- `pairing` (M5): show QR or code, scan, list of paired devices.
- Import is a visible sidebar entry. On desktop, dropping a `.ics` file onto the window also imports it.

Interaction details that answer the gripes:

- **Speed**: the frontend asks for `occurrences(range)` for the visible range plus one range on each side,
  so going to the next or previous week renders from memory and fetches the next one behind it. No
  animation longer than 150 ms; view changes do not animate at all.
- **One-step editing**: clicking a slot creates a draft event and opens the panel with the title focused.
  Enter saves and Esc discards. Every field is in the panel, and the panel never navigates.
- **Repeat inline**: in the panel, a segmented control (None / Every / Pattern / After completed), with
  that mode's fields directly below it. The Pattern mode is a row of day toggles with +/− for the cycle
  length. Next to it, a live preview of the next 5 dates.
- **Visual quiet**: no borders on event blocks, the type colour only as a fill at low saturation, one
  accent colour, Lexend Deca, generous spacing. foldcn components restyled toward Raycast: dense lists,
  soft radii, a command-like feel.
- **Phone gestures**: swipe left or right to change day, week or month. Long-press an empty slot to create;
  long-press an event to lift it, then drag it with 10-minute snapping and a haptic tick on each step.
  Resize by a handle that appears only on a lifted event. No pinch.
- **Delete**: Backspace on desktop or the panel button deletes at once; a toast offers "Undo" for 6 s.

## Milestones

Each milestone ends with `just check` green, the change looked at in the real desktop app, and its
decision records written.

### M0: Foundations

1. Record: *Time model* (civil time plus zone, duration rather than end, all-day as a date span).
   Record: *Types replace calendars*. Record: *Theme follows the system*, superseding
   `2026-11-26-dark-theme-and-lexend-deca-bundled` (Lexend Deca stays bundled; the window background
   follows the theme too).
2. Core: rename `Calendar` → `Type` (`TypeId`, `TypeName`) and add `Color`; add `jiff` to the
   `arch-check` allowlist. Check that jiff finds Android's time-zone database (on the emulator, or from
   jiff's documentation for the installed version); if it does not, enable jiff's bundled database.
3. Store: `types` key, `add_type`, `update_type`, `list_types`; the existing tests move along.
4. Commands and bindings; the frontend's `calendars` page becomes the sidebar inside a new `calendar` page.
5. Theme: palette tokens for type colours (light and dark), a Raycast-leaning restyle of the foldcn
   components we use, system light/dark.
6. `just startup-time`: installs the release APK on the connected device or emulator and prints the time to
   the first frame (`adb shell am start -W`). Measured on the emulator in this run, as a proxy; the owner
   runs it on the phone.

**Done when**: types can be created, renamed and recoloured on desktop and on Android (see *This run*),
the theme follows the system, and the cold-start figure (or its recipe, without an emulator) is written
down.

### M1: Events and views

1. Core: `Event` with `When`, `Title`, `Place` (text only for now), description, `deleted_at`; segmenting
   events per day; week and month math.
2. Store: the `events` map, the timing index, `occurrences(range)`, `add_event`, `update_event`,
   `delete_event`, `restore_event`.
3. Commands: those, plus `now_and_zone()` (the clock and home zone read in Tauri).
4. Frontend: the week view (default on desktop) and the day view (default on phone); the month view;
   date navigation and a "Today" button; click or long-press to create; drag to create, move and resize
   with 10-minute snapping; the editor panel or bottom sheet; delete with Undo; prefetching the
   neighbouring ranges.
5. Location: `search_places(query)`. Photon is queried with a 250 ms debounce and at least 3 characters,
   and the results are merged with past locations ranked by use. Opening a place: `geo:` on Android,
   Apple Maps on macOS, OpenStreetMap in the browser on Linux. The HTTP client sits behind a trait with a
   fake in tests: tests and `just check` never call Photon, only the running app does.
6. Tests: core expansion and segmentation (including a timed event across midnight, and the DST
   changeover days in the home zone); store index and path-scope tests; page story and scene tests.

**Done when**: a week's events can be created, dragged, edited and deleted on desktop without opening a
second screen (Android: an owner check), and switching weeks is smooth with 50 seeded events: caldr's
own work per navigation (`dom` minus `frame` in `just nav-timing`) stays within half a frame, 8 ms. The
full key-to-paint time is the owner's to judge on a real desktop; a virtual display with software
rendering is not a fair measure of it (owner, 2026-11-27: "I just need a smooth experience").

### M2: Repeats and completable

1. Record: *Repeat model* (RFC 5545 subset plus Cycle and AfterCompleted, overrides keyed by original
   start).
2. Core: `Repeat`, `End`, `Override`, completions, the missed flag, splitting a series. Tests on property
   style tables: each kind against a naive day-by-day reference over two years, including DST.
3. Store and commands: `complete_occurrence`, `uncomplete_occurrence`, `edit_occurrence(scope)` and
   `delete_occurrence(scope)` with scope ∈ {this, following, all}.
4. Frontend: the inline repeat editor with its preview; a checkbox on the occurrences of completable
   events (completed ones are dimmed and struck through, missed ones get a quiet warning tint); the
   this / following / all prompt when an occurrence of a series is changed or dragged.

**Done when**: "every 5 days", "Mon + Thu until March", a `YYN` training cycle and "3 days after I last
watered the plants" each take one panel interaction to set up and show correctly in all three views.

### M3: Reminders

1. Record: *How reminders are delivered*.
2. Core: `next_reminders(events, from, until)`: one per occurrence, the event's own setting or else its
   type's default.
3. Android: `tauri-plugin-notification` with `Schedule::At` and `allowWhileIdle`. caldr keeps a rolling
   window of the next 7 days (capped well under Android's alarm limit) and reschedules it on start, after
   every change, after a sync and after a reboot (verify that the plugin restores its schedule after a
   reboot; if not, add a `BOOT_COMPLETED` receiver). Permissions: `POST_NOTIFICATIONS` and
   `USE_EXACT_ALARM` (allowed for calendar apps; verify against current Play policy, which matters only
   if caldr is ever published there).
4. Desktop: the plugin's desktop side cannot schedule (`desktop.rs` only shows notifications), so a tokio
   timer task in `src-tauri` sleeps until the next reminder and shows it. Closing the window hides it to
   the tray (`tray-icon`). An optional "Start at login" uses `tauri-plugin-autostart`. All of this sits
   behind `#[cfg(desktop)]`.
5. Frontend: the reminder field in the panel (none / minutes / hours / days before), the type's default in
   the type editor, and the tray and autostart toggles in settings.

**Done when**: a reminder fires on Linux with the window closed, and on Android with the app swiped away
and the screen off (see *This run*); macOS is an owner check.

### M4: `.ics` import and export

1. Record: *ICS mapping* (which properties are kept, and how Cycle and AfterCompleted are exported).
2. `caldr-ics`: parse VCALENDAR and VEVENT (SUMMARY, DTSTART, DTEND or DURATION, all-day, TZID, LOCATION,
   DESCRIPTION, RRULE, EXDATE, RDATE, RECURRENCE-ID overrides, the first VALARM, UID, X-WR-CALNAME).
   A rule outside the model extends the model (per the interview), so M2's `Rule` is built as the subset
   Google emits from the start. The import report lists anything still unrepresentable, and nothing is
   dropped silently.
3. Import: a `.ics` file or Google's export `.zip`. Each calendar becomes a type named after
   X-WR-CALNAME. Re-importing matches events by UID, so nothing is duplicated. Android: the file picker
   returns `content://` URIs (verify that `tauri-plugin-dialog` plus `tauri-plugin-fs` read them; otherwise
   add a small Kotlin bridge).
4. Export: per type or everything. A Cycle exports as one VEVENT per Y position with
   `FREQ=DAILY;INTERVAL=<cycle length>`. An AfterCompleted series exports as its next pending occurrence.
5. Tests: a synthetic export built to Google's format (X-WR-CALNAME, VTIMEZONE blocks, RRULE, EXDATE,
   RECURRENCE-ID overrides, VALARM, a `.zip` of several calendars), since the owner's export is not in the
   repository; and the round trip export → import → identical occurrences over a year.

**Done when**: the synthetic export imports in one action from the sidebar, with a report, and its weeks
show the expected occurrences. Importing the owner's own export is an owner check.

### M5: LAN sync

1. Record: *Sync design*, which supersedes the proposed `lan-sync-stack` record.
2. `caldr-sync`:
   - Identity: each device has an X25519 static key in `device.json`.
   - Pairing: device A shows a QR code holding its device id, public key, a one-time secret and its
     address hints; B scans it (`tauri-plugin-barcode-scanner`, mobile) or types a short code
     (desktop ↔ desktop). A Noise handshake keyed by the secret; both sides save the other's key.
   - Adopting the document: the joining device takes the existing document. Any types and events it already
     had are copied into the adopted document by id first, so two independently created `events` maps
     never have to merge (the problem named in the store record).
   - Discovery: mDNS `_caldr._tcp`, advertising the device id. Only paired keys are accepted (Noise IK).
     The address hints from pairing are the fallback where multicast is blocked.
   - Session: the Automerge sync protocol until both sides are in sync, then a push on every local change.
     After a merge, the store rebuilds its index and the frontend refetches the visible range (an event
     from Rust to the frontend).
   - Incremental saves if the measurement now calls for them (a follow-up to the one-document record).
3. Desktop: syncs while caldr runs (window open or in the tray).
4. Android: syncs while the app is open; in the background, see open decision 1. mDNS needs a
   `WifiManager.MulticastLock` held from Kotlin while discovery runs.
5. macOS: `NSLocalNetworkUsageDescription` and the Bonjour service type in `Info.plist`, or discovery
   fails silently.
6. Frontend: the pairing page, the list of paired devices with their last sync time, and a quiet sync
   indicator in the top bar.
7. Tests: two stores syncing over an in-memory transport (concurrent edit of the same event, delete
   against edit, adoption with existing data); the handshake refuses an unknown key.

**Done when**: an event made on the phone shows up on the desktop within 2 s while both apps are open, and
after a day offline with edits on both sides, both devices show the same calendar after reconnecting.

## Open decisions (recommendation first; the run takes the recommendation and records it)

1. **Background sync on Android.** A permanent foreground service with the `dataSync` type is capped at
   6 hours a day from Android 15 on, and it shows a permanent notification. *Recommended*: sync whenever
   the app is open, plus a WorkManager job every 15 minutes (the minimum) that wakes the app, syncs if a
   peer is reachable and exits. Alternative: a `connectedDevice` foreground service: always on, a
   permanent notification, and permission requirements to check.
2. **Description formatting.** Plain text with links made clickable (recommended), or Markdown.
3. **Event colour.** Only the type's colour (recommended, since "type = colour"), or a per-event override.
4. **Photon instance.** The public `photon.komoot.io` (fair use, no key; recommended for one user), or
   self-hosting later.

## Risks

|Risk|Mitigation|
|---|---|
|Android kills background work; mDNS blocked by some routers|Decision 1; address hints from pairing as a fallback; sync on open always works.|
|Whole-file save cost grows with events and sync traffic|The start-up and save measurements from M0 on; incremental saves in M5.|
|macOS is not covered by `just check`|A manual macOS build at the end of every milestone.|
|Plugin gaps (Android `content://` URIs, alarms restored after reboot)|Verified at the start of M3 and M4; small Kotlin bridges if needed.|
|A repeat model extended for ICS grows complex|Extend only when a real export has the rule; each kind is tested against a naive reference.|
|Two documents created separately cannot merge|Joining a device adopts the existing document (M5 step 2).|
