# Phone polish and the owner's list of 2026-11-28

Written 2026-11-28 from the owner's answers and list. Ready: every item is the owner's.

## Items

1. **Backup notice in the calendar:** a changed or unsaved backup key shows a notice in the calendar
   (not only on the Backups page), with one action that leads there.
2. **"Make a new key" asks first** when a key exists: it replaces the key on every device, and the saved
   words stop opening new backups.
3. **Status bar in night mode:** switching the phone to night mode while caldr runs leaves the status
   bar's icons dark on dark. They follow the theme.
4. **Scanning crashes on the phone:** the release APK crashes as the camera opens:
   `NullPointerException ... getClass()` in `app.tauri.barcodescanner.BarcodeScannerPlugin` (R8-minified;
   `adb logcat -b crash` on the Pixel 9 Pro, 2026-11-27 21:50 and 2026-11-28 21:10). Prove the fix with
   the release build.
5. **Week is the default view on a phone.**
6. **Devices and Import and export pages minimal:** less to read, obvious at a glance. Google's export
   lives at Settings → Calendar settings → Export calendar.
7. **A tap on free space in the grid creates an event** on a phone.
8. **Holding a finger** over a week in the month view opens that week; over a day in the week view opens
   that day. The hold shows an animation so the action is discoverable. (A new event comes from a tap,
   item 7.)
9. **Desktop presses act on mouse-down** for a faster feel; never on a phone; never for Discard, Delete,
   Cancel, Save or any control whose accidental press can't be undone with one more click.
10. **"New event" button** about 25 % bigger and icon only.
11. **Types are called "calendars"** in what a person reads. On a phone, tapping the X of a calendar
    being renamed reopens the keyboard instead (tapping further right works).
12. **Month view on a phone** shows events as one-line titles, not only coloured lines.
13. **On a phone the Day/Week/Month switch and the previous/Today/next buttons swap places**: the switch
    in thumb reach, since swiping navigates.
14. **The check-off box is bigger.**

Owner's answers kept as they are: Android Back during a restore leaves the page; pairing may time out
if the backup folder hangs.
## Status

Finished 2026-11-29; every item reviewed, blockers fixed, `just check-head` green after each commit, full
`just android-test` 31/31 (run while the item-9 review fixes were landing; they touch only mouse marks).

|Item|Commit|
|---|---|
|1, 2 backup notice, new key asks first|`e1d2cc8`|
|3 status bar follows night mode|`7784044`|
|4 scanning crash (R8 kept ML Kit's registrar constructors; proven on the Pixel 9 Pro)|`2ad9fac`|
|6 Devices and Import and export minimal|`518437d`|
|11 "calendars"; the rename's X on a phone|`c028c5e`, `c2b5b60`, `d1e4fbb`|
|5, 7, 8, 10, 12, 13, 14 phone calendar|`72e5998`|
|9 mouse-down on the desktop|`76b552f`|

Left open: a tap that stops a fling on free grid space still makes a draft (telling it apart needs the
grid's scroll in the model); the scanner fix has no automated test (the phone driver can't drive a release
build); on a 360 px phone with a paired device the week title truncates.
Nothing done yet.
