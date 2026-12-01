/** The calendar itself: types, events and their occurrences, places, this device's settings, and
 *  importing and exporting. */
import { Effect, Match, Schema, Stream } from 'effect'

import { emit } from '@tauri-apps/api/event'

import { commands } from '../generated/bindings'
import {
  ActiveHoursSchema,
  ClockSchema,
  ColorSchema,
  DefaultReminderInputSchema,
  EndInputSchema,
  EndSchema,
  EventInputSchema,
  EventPatchSchema,
  EventSchema,
  FoundOccurrenceSchema,
  GridViewSchema,
  ImportReportSchema,
  LatLonSchema,
  LeadUnitSchema,
  MapsChoiceSchema,
  MapsSchema,
  MoveStepSchema,
  OccurrenceSchema,
  PlaceSchema,
  PlaceSuggestionsSchema,
  ReminderSchema,
  ReminderSettingInputSchema,
  ReminderSettingSchema,
  RepeatSchema,
  RuleSchema,
  ScopeSchema,
  SettingsSchema,
  TimeGridSchema,
  TypeIdSchema,
  TypeSchema,
  WhenInputSchema,
  WhenSchema,
} from '../generated/schemas'
import { call, heard } from './call'

export const Type = TypeSchema
export type Type = typeof Type.Type
export const Types = Schema.Array(Type)

export const Color = ColorSchema
export type Color = typeof Color.Type

/** The closed palette, in the order Rust declares it. */
export const palette: ReadonlyArray<Color> = ColorSchema.members.map(
  member => member.literal,
)

/** One step up or down the calendar list. */
export const MoveStep = MoveStepSchema
export type MoveStep = typeof MoveStep.Type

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

/** What became of one occurrence: `shown` where it is now, `deleted` with its event, or `gone`
 *  (cancelled, past its series' end, or no such event). */
export const FoundOccurrence = FoundOccurrenceSchema
export type FoundOccurrence = typeof FoundOccurrence.Type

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

/** The person's active hours, minutes since midnight, synced with the calendar: the day and week
 *  grids draw them lighter and open at their start (`TimeGrid.activeHours`). */
export const ActiveHours = ActiveHoursSchema
export type ActiveHours = typeof ActiveHours.Type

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

/** Moves type `id` one step up or down the list; at that end already, it stays. The first type
 *  shown is where a new event goes. */
export const moveType = (id: string, step: MoveStep) =>
  call(Schema.Null, () => commands.moveType(id, step))

/** How many events type `id` holds: what deleting it would take along. */
export const countTypeEvents = (id: string) =>
  call(Schema.Number, () => commands.typeEventCount(id))

/** Deletes type `id` with its events; `restoreType` takes it back. Rust refuses the last type. */
export const deleteType = (id: string) =>
  call(Schema.Null, () => commands.deleteType(id))

export const restoreType = (id: string) =>
  call(Schema.Null, () => commands.restoreType(id))

export const nowAndZone = call(Clock, () => commands.nowAndZone())

/** Android: the clock on the new zone each time the phone's zone changes while caldr runs (a trip).
 *  Elsewhere a new zone shows in `nowAndZone`'s next answer. */
export const zoneChanges: Stream.Stream<Clock> = heard(
  'zone-changed',
  Schema.decodeUnknownOption(Clock),
)

/** The day, week or month around `date` (`YYYY-MM-DD`), laid out by Rust. */
export const occurrences = (view: GridView, date: string) =>
  call(TimeGrid, () => commands.occurrences(view, date, null))

/** What became of the occurrence `key` of event `id`, on any day. */
export const findOccurrence = (id: string, key: string) =>
  call(FoundOccurrence, () => commands.findOccurrence(id, key))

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

export const loadActiveHours = call(ActiveHours, () => commands.activeHours())

/** Sets the active hours from `start` and `end` as typed (`HH:MM`); answers them as Rust keeps them. */
export const setActiveHours = (start: string, end: string) =>
  call(ActiveHours, () => commands.setActiveHours(start, end))

/** The calendars this device hides from its views, by type id: Rust leaves their events out of every
 *  grid; their reminders still fire. */
export const HiddenTypes = Schema.Array(TypeIdSchema)

export const loadHiddenTypes = call(HiddenTypes, () => commands.hiddenTypes())

/** Hides type `id` from this device's views, or shows it again; answers every hidden type. */
export const setTypeHidden = (id: string, isHidden: boolean) =>
  call(HiddenTypes, () => commands.setTypeHidden(id, isHidden))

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
export const droppedImportFiles: Stream.Stream<string> = heard(
  'import-dropped',
  Schema.decodeUnknownOption(Schema.String),
)
