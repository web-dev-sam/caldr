# ICS mapping

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21b77-e261-7132-bc48-1c4efb5c671c

## Context

M4 imports Google Calendar exports and exports types as `.ics`. `caldr-ics` already reads the syntax
into plain structures and notes everything it skips (record `ics-parsing-library`); what remained is
the mapping to core's `Event` (`When`, `Repeat`, `End`, overrides keyed by `OccurrenceKey`) and back.
Core has things iCalendar lacks (`Cycle`, `AfterCompleted`, one reminder a fixed time before), and
iCalendar has things core lacks (`RDATE`, sub-daily rules, `BYWEEKNO`, absolute alarms, Windows zone
names). Google writes single events in UTC, puts changed instances before their series, and writes
no `VALARM` for events following the calendar's default (research for M4, 2026-11-26). The rule from
the interview: nothing is dropped silently, and a re-import must not duplicate.

## Options

- **Lossless only**: refuse whatever does not map. Honest, but one odd event would block a whole
  calendar the owner wants in.
- **Best effort, reported**: keep everything that maps exactly, bring the rest in as close as
  possible without inventing dates, and say so line by line in the import report.

## Decision

Best effort, reported. The report is a list of lines (uid, title, file line, what, why); every
`Skipped` note from the syntax layer becomes one, so nothing disappears unseen.

Kept: `SUMMARY` (blank: "Untitled"; past 200 characters: shortened, both reported), `DTSTART`,
`DTEND` or `DURATION` (timed: whole minutes between the two instants; all-day: days, `DTEND`
exclusive), `VALUE=DATE` as all-day, `TZID`, `LOCATION`, `DESCRIPTION`, `RRULE`, `EXDATE`, `RDATE`,
`RECURRENCE-ID` instances, the first `VALARM`, `UID`, `X-WR-CALNAME` (the type's name),
`X-WR-TIMEZONE`, `STATUS`, and caldr's own `X-CALDR-*`. Everything else is reported as not
imported. A cancelled event (`STATUS:CANCELLED` on the series or single event) is left out with its
changed occurrences, reported; a tentative one imports as confirmed, reported, since caldr has no
tentative events.

Times. A `TZID` this device's zone database knows is kept as the event's zone. A floating time is read
in the calendar's zone: `X-WR-TIMEZONE` when known, else the home zone. A single event in UTC moves to
that zone at the same instant, so it gets a real zone and shows the time Google showed; so does a
series in UTC whose rule caldr cannot repeat, since it then happens once. A series in UTC stays in
`UTC`, since RFC 5545 repeats it at the same UTC time and moving it would shift it across
a daylight-saving change. A `TZID` that is not an IANA name ("W. Europe Standard Time") keeps its
wall-clock time in the calendar's zone, reported; resolving its `VTIMEZONE` offsets to an IANA zone
would be guessing. `UNTIL` becomes the last date on the event's clock (a day earlier when it falls
before the event's time of day), which is exact for Google's 23:59:59.

Repeats. `FREQ`, `INTERVAL`, `BYDAY` with ordinals, `BYMONTHDAY`, `BYMONTH`, `BYSETPOS`, `WKST`,
`COUNT`, `UNTIL` map one to one onto `Rule`. `BYHOUR`/`BYMINUTE`/`BYSECOND` naming the start's own
time change nothing and are dropped. Anything else (`FREQ=HOURLY` and finer, `BYYEARDAY`,
`BYWEEKNO`, other time parts, a rule core refuses) imports the first date only, reported: an event
missing later dates is visible and fixable, one on wrong dates is misleading.

Changes. Instances (`RECURRENCE-ID`) are grouped by `UID` before mapping, so their order in the file
does not matter; each becomes an override holding only what differs from the series (time, title,
place, description: Google writes whole instances, so an empty `DESCRIPTION` clears it). `EXDATE`
and an instance with `STATUS:CANCELLED` become a cancelled override. An instance whose series is
missing becomes an event of its own (uid `<UID>/<RECURRENCE-ID>`); a cancelled one imports nothing;
both reported. An instance's own alarm is reported: caldr has one reminder per event.

`RDATE`: each extra date becomes a single event of its own, a copy of the series at that date, uid
`<UID>/<start>`, reported. Overrides cannot carry it: they change occurrences the series has, and
the store indexes a series by its rule. Adding extra dates to the model for a property Google's UI
never writes was not worth it; separate events keep every date visible and re-import stably. An
`RDATE` the rule already has adds nothing; `EXDATE` and instances apply to extra dates too.

Reminders. A `TRIGGER` before the start (or before the end, counted back to the start) becomes the
event's own `Reminder`, rounded up to the minute. After the start, more than 28 days before, or
absolute (`VALUE=DATE-TIME`): reported, and the type's default applies, as it does with no
`VALARM`. caldr's own export also writes `X-CALDR-REMINDER:DEFAULT` or `NONE` when the event
follows its type or has no reminder, so a re-import restores the setting rather than freezing the
type's default into the event; files from other apps keep the rule above.

Identity. Imports are keyed by `UID`; one missing gets a hash of title and start, so a re-import
finds it again. Core's `Event` has no `ics_uid` yet: the store slice adds it and upserts on it.
Events made in caldr export as `<event id>@caldr`, and `caldr_event_id` reads that back so a
re-import of caldr's own file updates instead of duplicating.

Export. One calendar per type: `X-WR-CALNAME`, `X-WR-TIMEZONE` (home zone), a `VEVENT` per event with
`UID`, `DTSTAMP` (passed in), `DTSTART;TZID=<IANA name>` and `DTEND` in the same zone (times in
`UTC` written with `Z`), or `VALUE=DATE` for all-day. No `VTIMEZONE` blocks: Google, Apple and
Thunderbird resolve IANA names by themselves, and emitting correct historical rules would need a tz
compiler. A rule gives `RRULE` (`UNTIL` as 23:59:59 on the event's clock in UTC, a date for
all-day), plus an `RDATE` for the start when the rule alone would not pick it: caldr and RFC 5545
count the start as the first occurrence, other apps may not, and caldr's import ignores an `RDATE`
equal to the start. Cancelled overrides give `EXDATE`, other overrides a `RECURRENCE-ID` instance;
the reminder that applies (the event's own or its type's default) one `VALARM`. A single event's
override is written into the event itself. `Cycle` becomes one `VEVENT` per day of the pattern that
is on, each `FREQ=DAILY;INTERVAL=<pattern length>` from its day, uid `<uid>/cycle-<n>`, with
`X-CALDR-SERIES:<uid>` and `X-CALDR-CYCLE:<n>/<pattern as Y and N>`; a count becomes the date of the
last occurrence, and caldr's import joins the parts back into one cycle when all are there and
unchanged (else they stay separate series, reported, with the same dates). `AfterCompleted` becomes
its pending occurrence as a single event with `X-CALDR-AFTER-COMPLETED:<days>`, which caldr's import
turns back into the same repeat starting there.

## Consequences

Any Google calendar imports, and the report says exactly what changed on the way. Export then import
gives the same occurrences (tested over 2027 for every repeat kind). Not exported: completions, the
completable flag, an override's type, a place's coordinates; other apps see a cycle as several series
and an after-completion series as one event. Revisit when a real export carries `RDATE` series in
numbers (then extra dates in the model), or when a client refuses `TZID`s without `VTIMEZONE`.
