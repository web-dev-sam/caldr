import { Effect, Match, Option, Schema } from 'effect'

import { emit } from '@tauri-apps/api/event'

import { commands } from './generated/bindings'
import {
  AppErrorSchema,
  ClockSchema,
  ColorSchema,
  EventInputSchema,
  EventPatchSchema,
  EventSchema,
  GridViewSchema,
  OccurrenceSchema,
  PlaceSchema,
  PlaceSuggestionsSchema,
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

export const TimeGrid = TimeGridSchema
export type TimeGrid = typeof TimeGrid.Type
export type TimedBlock = TimeGrid['timed'][number]
export type AllDayBar = TimeGrid['allDay'][number]

export const EventInput = EventInputSchema
export type EventInput = typeof EventInput.Type

/** An edit: a field sent as `null` stays as it is. */
export const EventPatch = EventPatchSchema
export type EventPatch = typeof EventPatch.Type

/** A place: its label, and `latLon` when location search found it. Send it back as it came. */
export const Place = PlaceSchema
export type Place = typeof Place.Type

/** The location field's suggestions, past places first; `offline` when search could not be reached,
 *  so only past places answered. */
export const PlaceSuggestions = PlaceSuggestionsSchema
export type PlaceSuggestions = typeof PlaceSuggestions.Type
export type PlaceSuggestion = PlaceSuggestions['suggestions'][number]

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
              }),
            ),
          noSuchEvent: () => 'That event no longer exists.',
          storage: ({ message }) => `Saving failed: ${message}`,
          workerStopped: () => 'caldr stopped working on that; try again.',
          couldNotOpenMaps: () => "Couldn't open the map.",
          notALink: () => 'caldr opens only web and email links.',
          couldNotOpenLink: () => "Couldn't open the link.",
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

export const listTypes = call(Types, () => commands.listTypes())

export const addType = (name: string) =>
  call(Type, () => commands.addType(name))

export const renameType = (id: string, name: string) =>
  call(Type, () => commands.updateType(id, name, null))

export const recolorType = (id: string, color: Color) =>
  call(Type, () => commands.updateType(id, null, color))

export const nowAndZone = call(Clock, () => commands.nowAndZone())

/** The day, week or month around `date` (`YYYY-MM-DD`), laid out by Rust. */
export const occurrences = (view: GridView, date: string) =>
  call(TimeGrid, () => commands.occurrences(view, date))

export const addEvent = (event: EventInput) =>
  call(EventSchema, () => commands.addEvent(event))

export const updateEvent = (id: string, patch: EventPatch) =>
  call(EventSchema, () => commands.updateEvent(id, patch))

export const deleteEvent = (id: string) =>
  call(Schema.Null, () => commands.deleteEvent(id))

export const restoreEvent = (id: string) =>
  call(Schema.Null, () => commands.restoreEvent(id))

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
