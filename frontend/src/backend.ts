import { Effect, Match, Option, Queue, Schema, Stream } from 'effect'

import { emit, listen } from '@tauri-apps/api/event'

import { commands } from './generated/bindings'
import {
  AppErrorSchema,
  ClockSchema,
  ColorSchema,
  DefaultReminderInputSchema,
  EndInputSchema,
  EndSchema,
  EventInputSchema,
  EventPatchSchema,
  EventSchema,
  GridViewSchema,
  ImportReportSchema,
  LatLonSchema,
  LeadUnitSchema,
  MapsChoiceSchema,
  MapsSchema,
  OccurrenceSchema,
  PlaceSchema,
  PlaceSuggestionsSchema,
  ReminderErrorSchema,
  ReminderSchema,
  ReminderSettingInputSchema,
  ReminderSettingSchema,
  RepeatSchema,
  RuleSchema,
  ScopeSchema,
  SettingsSchema,
  TimeGridSchema,
  TypeSchema,
  WhenInputSchema,
  WhenSchema,
} from './generated/schemas'

export const Type = TypeSchema
export type Type = typeof Type.Type
export const Types = Schema.Array(Type)

export const Color = ColorSchema
export type Color = typeof Color.Type

/** The closed palette, in the order Rust declares it. */
export const palette: ReadonlyArray<Color> = ColorSchema.members.map(
  member => member.literal,
)

/** The time on the home zone's clock (`YYYY-MM-DDTHH:MM:SS…`) and that zone's name. */
export const Clock = ClockSchema
export type Clock = typeof Clock.Type

export const GridView = GridViewSchema
export type GridView = typeof GridView.Type

export const When = WhenSchema
export type When = typeof When.Type
export const WhenInput = WhenInputSchema
export type WhenInput = typeof WhenInput.Type

export const Occurrence = OccurrenceSchema
export type Occurrence = typeof Occurrence.Type

/** How an event repeats: once, by a rule (every N days, weeks, months or years, on chosen weekdays),
 *  by a cycle (`[true, true, false]` is two days on, one off) or a number of days after the last
 *  check-off. */
export const Repeat = RepeatSchema
export type Repeat = typeof Repeat.Type
export const Rule = RuleSchema
export type Rule = typeof Rule.Type

/** When a rule or cycle stops: never, after a date (inclusive), or after a number of times. */
export const End = EndSchema
export type End = typeof End.Type
/** An end as sent: the last date as typed, which Rust reads and refuses as it does a start's. */
export const EndInput = EndInputSchema
export type EndInput = typeof EndInput.Type

/** Which occurrences of a series a change or a delete is for. */
export const Scope = ScopeSchema
export type Scope = typeof Scope.Type

export const TimeGrid = TimeGridSchema
export type TimeGrid = typeof TimeGrid.Type
export type TimedBlock = TimeGrid['timed'][number]
export type AllDayBar = TimeGrid['allDay'][number]
export type DraftBlock = TimeGrid['draft'][number]

export const EventInput = EventInputSchema
export type EventInput = typeof EventInput.Type

/** An edit: a field sent as `null` stays as it is. */
export const EventPatch = EventPatchSchema
export type EventPatch = typeof EventPatch.Type

/** A place: its label, and `latLon` when location search found it. Send it back as it came. */
export const Place = PlaceSchema
export type Place = typeof Place.Type

/** Where a place found by location search is. */
export const LatLon = LatLonSchema
export type LatLon = typeof LatLon.Type

/** The location field's suggestions, past places first; `offline` when search could not be reached,
 *  so only past places answered. */
export const PlaceSuggestions = PlaceSuggestionsSchema
export type PlaceSuggestions = typeof PlaceSuggestions.Type
export type PlaceSuggestion = PlaceSuggestions['suggestions'][number]

/** This device's own settings; `desktop` is false on a phone, which has no tray and no login start.
 *  `systemMaps` is what the `system` choice of `maps` opens on this platform. */
export const Settings = SettingsSchema
export type Settings = typeof Settings.Type

/** Where "Open in maps" shows a place: the system's own maps or Google Maps. */
export const MapsChoice = MapsChoiceSchema
export type MapsChoice = typeof MapsChoice.Type

/** The maps a place opens in; the settings page names the system's own (`Settings.systemMaps`). */
export const Maps = MapsSchema
export type Maps = typeof Maps.Type

/** What importing one file did: per calendar in it, the type its events are in, how many were
 *  added, updated or already the same, and notes on what was not kept as written (`event` is the
 *  event's title, none for the calendar itself); and the calendars in a zip that could not be read. */
export const ImportReport = ImportReportSchema
export type ImportReport = typeof ImportReport.Type
export type CalendarReport = ImportReport['calendars'][number]

/** A reminder `minutesBefore` an occurrence starts (0 is at the start); Rust caps how far ahead. */
export const Reminder = ReminderSchema
export type Reminder = typeof Reminder.Type

/** An event's reminder: its type's default (`typeDefault`), `none`, or its own (`at`). */
export const ReminderSetting = ReminderSettingSchema
export type ReminderSetting = typeof ReminderSetting.Type
/** The same, as sent in `EventInput.reminder` / `EventPatch.reminder`; checked by Rust. `before` is
 *  how long before as typed in the panel, in a `LeadUnit`. */
export const ReminderSettingInput = ReminderSettingInputSchema
export type ReminderSettingInput = typeof ReminderSettingInput.Type

export const LeadUnit = LeadUnitSchema
export type LeadUnit = typeof LeadUnit.Type

/** A type's default reminder as sent: `none`, or `at` some minutes before. */
export const DefaultReminderInput = DefaultReminderInputSchema
export type DefaultReminderInput = typeof DefaultReminderInput.Type

/** One sentence for a refused reminder, whether on a type or an event. */
const describeReminderError = (reason: typeof ReminderErrorSchema.Type) =>
  Match.value(reason).pipe(
    Match.discriminatorsExhaustive('kind')({
      tooEarly: ({ days }) =>
        `A reminder comes at most ${days} days before the event.`,
      notWhole: () =>
        'Type how long before the reminder comes as a whole number.',
    }),
  )

const describeFailure = (rejection: unknown): string =>
  Option.match(Schema.decodeUnknownOption(AppErrorSchema)(rejection), {
    onNone: () => `caldr could not be reached: ${String(rejection)}`,
    onSome: error =>
      Match.value(error).pipe(
        Match.discriminatorsExhaustive('kind')({
          invalidName: ({ reason }) =>
            Match.value(reason).pipe(
              Match.discriminatorsExhaustive('kind')({
                empty: () => 'Give the type a name.',
                tooLong: ({ max }) =>
                  `A type name has at most ${max} characters.`,
              }),
            ),
          invalidReminder: ({ reason }) => describeReminderError(reason),
          noSuchType: () => 'That type no longer exists.',
          invalidEvent: ({ reason }) =>
            Match.value(reason).pipe(
              Match.discriminatorsExhaustive('kind')({
                emptyTitle: () => 'Give the event a title.',
                noType: () => 'Add a type first: every event belongs to one.',
                titleTooLong: ({ max }) =>
                  `A title has at most ${max} characters.`,
                noDuration: () => 'An event lasts at least a minute.',
                noDays: () => 'An all-day event lasts at least one day.',
                tooLong: ({ days }) => `An event lasts at most ${days} days.`,
                unknownZone: ({ zone }) =>
                  `This device doesn't know the time zone ${zone}.`,
                outOfRange: () => "That date is outside caldr's calendar.",
                badDate: () => 'Write the date as YYYY-MM-DD.',
                badTime: () => 'Write the time as HH:MM, 00:00 to 23:59.',
                invalidRepeat: ({ reason }) =>
                  Match.value(reason).pipe(
                    Match.discriminatorsExhaustive('kind')({
                      noInterval: () =>
                        'Repeat every 1 or more days, weeks, months or years.',
                      noCount: () => 'End after at least 1 time.',
                      cycleLength: ({ min, max }) =>
                        `A pattern is ${min} to ${max} days long.`,
                      cycleAllOff: () => 'A pattern needs at least one day on.',
                      noDays: () =>
                        'Repeat at least 1 day after it was checked off.',
                      endAfterCompleted: () =>
                        "A repeat after checking off doesn't end.",
                      ordinalNotAllowed: () =>
                        'Only a monthly or yearly repeat can pick the first, second or last weekday.',
                      ordinalOutOfRange: ({ max }) =>
                        `A weekday counts from 1 to ${max}, or back from the end.`,
                      monthDayWithWeekly: () =>
                        "A weekly repeat can't pick days of the month.",
                      monthDayOutOfRange: () =>
                        'A day of the month is 1 to 31, or counts back from the end.',
                      monthOutOfRange: () => 'A month is 1 to 12.',
                      setPosOutOfRange: () =>
                        'A position is 1 to 366, or counts back from the end.',
                    }),
                  ),
                invalidReminder: ({ reason }) => describeReminderError(reason),
                noSuchOccurrence: () =>
                  'That occurrence is no longer part of the series.',
                notCompletable: () =>
                  "This event can't be checked off: make it completable first.",
                repeatForOne: () =>
                  'A change to the repeat, its end or checking off applies to this and following, or to all.',
                moveNeedsNewDays: () =>
                  'Moving the whole series to another day needs new repeat days.',
              }),
            ),
          noSuchEvent: () => 'That event no longer exists.',
          storage: ({ message }) => `Saving failed: ${message}`,
          workerStopped: () => 'caldr stopped working on that; try again.',
          couldNotOpenMaps: () => "Couldn't open the map.",
          notALink: () => 'caldr opens only web and email links.',
          couldNotOpenLink: () => "Couldn't open the link.",
          couldNotChangeStartAtLogin: () => "Couldn't change start at login.",
          couldNotSaveSetting: ({ message }) =>
            `Couldn't save the setting: ${message}`,
          couldNotReadFile: () => "Couldn't read that file.",
          notACalendarFile: () =>
            "Couldn't read that file: it is not a calendar file.",
          unreadableCalendarFile: ({ reason }) =>
            `Couldn't read that file: ${reason}.`,
          couldNotWriteFile: () => "Couldn't save the file.",
        }),
      ),
  })

const call = <A>(
  schema: Schema.Codec<A, unknown>,
  run: () => Promise<unknown>,
): Effect.Effect<A, string> =>
  Effect.tryPromise({ try: run, catch: describeFailure }).pipe(
    Effect.flatMap(answer =>
      Schema.decodeUnknownEffect(schema)(answer).pipe(
        Effect.mapError(
          issue => `caldr answered in an unexpected shape: ${issue.message}`,
        ),
      ),
    ),
  )

/** A repeat as the generated commands take it: their arrays are mutable, the schemas' readonly. */
const sendableRepeat = (repeat: Repeat) =>
  Match.value(repeat).pipe(
    Match.discriminatorsExhaustive('kind')({
      none: none => none,
      rule: rule => ({
        ...rule,
        byWeekday: [...rule.byWeekday],
        byMonthDay: [...rule.byMonthDay],
        byMonth: [...rule.byMonth],
        bySetPos: [...rule.bySetPos],
      }),
      cycle: cycle => ({ ...cycle, pattern: [...cycle.pattern] }),
      afterCompleted: afterCompleted => afterCompleted,
    }),
  )

/** `fields` with their repeat, if any, made sendable. */
const withSendableRepeat = <F extends { readonly repeat?: Repeat | null }>({
  repeat,
  ...rest
}: F) =>
  repeat === undefined
    ? rest
    : { ...rest, repeat: repeat === null ? null : sendableRepeat(repeat) }

export const listTypes = call(Types, () => commands.listTypes())

export const addType = (name: string) =>
  call(Type, () => commands.addType(name))

export const renameType = (id: string, name: string) =>
  call(Type, () => commands.updateType(id, name, null, null))

export const recolorType = (id: string, color: Color) =>
  call(Type, () => commands.updateType(id, null, color, null))

/** Sets or removes (`{ kind: 'none' }`) the reminder a type's events get unless they set their own. */
export const setTypeDefaultReminder = (
  id: string,
  defaultReminder: DefaultReminderInput,
) => call(Type, () => commands.updateType(id, null, null, defaultReminder))

export const nowAndZone = call(Clock, () => commands.nowAndZone())

/** The day, week or month around `date` (`YYYY-MM-DD`), laid out by Rust. */
export const occurrences = (view: GridView, date: string) =>
  call(TimeGrid, () => commands.occurrences(view, date, null))

/** As `occurrences`, with the panel's new event laid out among the events as if it were saved, in
 *  `draft`; Rust refuses a `draft` it cannot read. */
export const occurrencesWithDraft = (
  view: GridView,
  date: string,
  draft: WhenInput,
) => call(TimeGrid, () => commands.occurrences(view, date, draft))

export const addEvent = (event: EventInput) =>
  call(EventSchema, () => commands.addEvent(withSendableRepeat(event)))

/** Changes the whole event; for a series, a new start moves its single changes and check-offs too. */
export const updateEvent = (id: string, patch: EventPatch) =>
  call(EventSchema, () => commands.updateEvent(id, withSendableRepeat(patch)))

export const deleteEvent = (id: string) =>
  call(Schema.Null, () => commands.deleteEvent(id))

export const restoreEvent = (id: string) =>
  call(Schema.Null, () => commands.restoreEvent(id))

/** Checks off one occurrence, named by its `key` as the occurrence came. */
export const completeOccurrence = (id: string, key: string) =>
  call(Schema.Null, () => commands.completeOccurrence(id, key))

export const uncompleteOccurrence = (id: string, key: string) =>
  call(Schema.Null, () => commands.uncompleteOccurrence(id, key))

/** Changes one occurrence of a series, it and the ones after it, or all of them. `patch.when` is
 *  where this occurrence goes; for `all`, the series moves as far. */
export const editOccurrence = (
  id: string,
  key: string,
  scope: Scope,
  patch: EventPatch,
) =>
  call(Schema.Null, () =>
    commands.editOccurrence(id, key, scope, withSendableRepeat(patch)),
  )

/** Skips one occurrence, ends the series before it, or deletes the whole event. Undo with
 *  `restoreOccurrence`, `updateEvent` with the occurrence's `repeatEnd` as `end`, or
 *  `restoreEvent`. */
export const deleteOccurrence = (id: string, key: string, scope: Scope) =>
  call(Schema.Null, () => commands.deleteOccurrence(id, key, scope))

export const restoreOccurrence = (id: string, key: string) =>
  call(Schema.Null, () => commands.restoreOccurrence(id, key))

/** The repeat editor's preview: the next five starts (`YYYY-MM-DDTHH:MM:SS`), from `from` (a series'
 *  occurrence) or else the first on, of a series beginning on `firstDate` at `firstTime` as typed, or
 *  Rust's refusal as a sentence. `lastCompletion` (`YYYY-MM-DD`) places the one pending start of a
 *  repeat after checking off. */
export const previewRepeat = (
  repeat: Repeat,
  end: EndInput,
  first: Readonly<{ date: string; time: string }>,
  from: string | null,
  lastCompletion: string | null,
) =>
  call(Schema.Array(Schema.String), () =>
    commands.previewRepeat(
      sendableRepeat(repeat),
      end,
      first.date,
      first.time,
      from,
      lastCompletion,
    ),
  )

/** Suggestions for the location field. Ask once typing has paused for 250 ms: Rust searches online
 *  from 3 characters on, under a public service's fair-use terms, and answers shorter queries from past
 *  places alone. */
export const searchPlaces = (query: string) =>
  call(PlaceSuggestions, () => commands.searchPlaces(query))

/** Shows the place in the system's maps app (OpenStreetMap in the browser on Linux and other
 *  desktops). */
export const openPlace = (place: Place) =>
  call(Schema.Null, () => commands.openPlace(place))

/** Opens a link from a description in the browser or mail app; Rust refuses anything but `http`,
 *  `https` and `mailto`. */
export const openLink = (url: string) =>
  call(Schema.Null, () => commands.openLink(url))

/** Dev builds: a `nav-timing …` line for the terminal the app runs in (Rust prints what it hears). A
 *  line that does not arrive is no loss, so a failure is ignored. */
export const logNavTiming = (line: string): Effect.Effect<void> =>
  Effect.tryPromise(() => emit('nav-timing', line)).pipe(Effect.ignore)

export const loadSettings = call(Settings, () => commands.settings())

/** Each change answers every setting: one may have changed with it (a mended `device.json`). */
export const setCloseToTray = (isOn: boolean) =>
  call(Settings, () => commands.setCloseToTray(isOn))

/** Registers caldr with the system to start, in the tray, at login, or removes it. */
export const setStartAtLogin = (isOn: boolean) =>
  call(Settings, () => commands.setStartAtLogin(isOn))

/** Chooses where "Open in maps" shows a place. */
export const setMaps = (maps: MapsChoice) =>
  call(Settings, () => commands.setMaps(maps))

/** Asks to show notifications if nobody decided yet (Android 13+; call it the first time a reminder
 *  is set) and answers whether caldr may show them; the desktop always may. */
export const ensureNotificationPermission = call(Schema.Boolean, () =>
  commands.ensureNotificationPermission(),
)

/** Opens the system's file picker for a `.ics` file or Google's export `.zip`: its path (on Android a
 *  `content://` address to import right away), or `null` when nothing was picked. */
export const chooseImportFile = call(Schema.NullOr(Schema.String), () =>
  commands.chooseImportFile(),
)

/** Imports the calendar file at `path`, a `.ics` or a zip of them; importing it again adds nothing. */
export const importFile = (path: string) =>
  call(ImportReport, () => commands.importFile(path))

/** Saves one type (`typeId`) as a `.ics` file, or every type (`null`) as a zip of one `.ics` each,
 *  where the system's save dialog says: the file's name, or `null` when the dialog was cancelled. */
export const exportTo = (typeId: string | null) =>
  call(Schema.NullOr(Schema.String), () => commands.exportTo(typeId))

/** Desktop: the path of each `.ics` or `.zip` file dropped on the window, as Rust passes it on. */
export const droppedImportFiles: Stream.Stream<string> =
  Stream.callback<string>(queue =>
    Effect.acquireRelease(
      Effect.tryPromise(() =>
        listen<unknown>('import-dropped', ({ payload }) => {
          if (typeof payload === 'string') {
            Queue.offerUnsafe(queue, payload)
          }
        }),
      ).pipe(Effect.orElseSucceed(() => () => {})),
      unlisten => Effect.sync(unlisten),
    ).pipe(Effect.flatMap(() => Effect.never)),
  )
