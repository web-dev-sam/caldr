import { Option, Schema } from 'effect'
import { AsyncData } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'

import * as TimePicker from '@/components/timePicker'

import {
  ActiveHours,
  BackupStatus,
  MapsChoice,
  Place,
  PlaceSuggestions,
  PrecipitationShown,
  Settings,
} from '../../backend'
import { clockTime } from '../../domain/clockTime'

// MODEL

// NOTE: a quarter hour a step, not the 10 minutes of the event panel: Rust refuses active hours off a
// quarter hour.
export const activeHoursDial: TimePicker.Dial = { kind: 'clock', grain: 15 }

export const SettingsData = AsyncData.Schema(Settings, Schema.String)

/** The backups, for the line under the way to their page. */
export const BackupStatusData = AsyncData.Schema(BackupStatus, Schema.String)

/** The active hours, kept in the calendar and synced, so read apart from this device's settings. */
export const ActiveHoursData = AsyncData.Schema(ActiveHours, Schema.String)

/** One switch's change on its way to Rust. While it is saved the switch shows the state asked for; a
 *  refusal shows under it, with the switch back at what Rust keeps. */
export const Change = defineTaggedUnion({
  Idle: {},
  Saving: { isOn: Schema.Boolean },
  Failed: { reason: Schema.String },
})
export type Change = typeof Change.Type

/** The maps choice on its way to Rust, shown as chosen while it is saved; a refusal shows under it,
 *  with the choice back at what Rust keeps. One request at a time, so the file ends on the last
 *  choice: a choice made while one is saved waits in `maybeNext` and goes when the answer comes. */
export const MapsChange = defineTaggedUnion({
  Idle: {},
  Saving: { maps: MapsChoice, maybeNext: Schema.Option(MapsChoice) },
  Failed: { reason: Schema.String },
})
export type MapsChange = typeof MapsChange.Type

/** The two active hours fields as typed. */
export const TypedHours = Schema.Struct({
  start: Schema.String,
  end: Schema.String,
})
export type TypedHours = typeof TypedHours.Type

/** The active hours on their way to Rust: `sent`, and a pair typed meanwhile waiting in `maybeNext`
 *  (one request at a time, so the calendar ends on the last pair). A refusal shows under the fields,
 *  which keep what was typed so the other one can be fixed. */
export const HoursChange = defineTaggedUnion({
  Idle: {},
  Saving: { sent: TypedHours, maybeNext: Schema.Option(TypedHours) },
  Failed: { reason: Schema.String },
})
export type HoursChange = typeof HoursChange.Type

/** The weather place's suggestions as Rust answered them for the text typed: past places first.
 *  `maybeHighlighted` is the one the arrow keys are on; `maybeNote` says quietly that search is
 *  offline (only past places answered) or why nothing could be asked. */
export const WeatherPlaces = defineTaggedUnion({
  Hidden: {},
  Shown: {
    suggestions: PlaceSuggestions.fields.suggestions,
    maybeHighlighted: Schema.Option(Schema.Number),
    maybeNote: Schema.Option(Schema.String),
  },
})
export type WeatherPlaces = typeof WeatherPlaces.Type

/** The weather place on its way to Rust, picked or cleared (`null`), shown as set while it is saved;
 *  a refusal shows under it, with the place back at what Rust keeps. One request at a time, so the
 *  file ends on the last pick: one made while a place is saved waits in `maybeNext`. */
export const WeatherPlaceChange = defineTaggedUnion({
  Idle: {},
  Saving: {
    place: Schema.NullOr(Place),
    maybeNext: Schema.Option(Schema.NullOr(Place)),
  },
  Failed: { reason: Schema.String },
})
export type WeatherPlaceChange = typeof WeatherPlaceChange.Type

/** The precipitation choice on its way to Rust, as the maps choice is: shown as chosen while it is
 *  saved, a choice made meanwhile waiting in `maybeNext`, a refusal under it. */
export const PrecipitationChange = defineTaggedUnion({
  Idle: {},
  Saving: {
    shown: PrecipitationShown,
    maybeNext: Schema.Option(PrecipitationShown),
  },
  Failed: { reason: Schema.String },
})
export type PrecipitationChange = typeof PrecipitationChange.Type

export const Model = Schema.Struct({
  settings: SettingsData.schema,
  closeToTray: Change,
  startAtLogin: Change,
  maps: MapsChange,
  activeHours: ActiveHoursData.schema,
  /** What the active hours fields show when it is not what Rust keeps: a pair typed and not yet
   *  taken, or refused. */
  maybeTypedHours: Schema.Option(TypedHours),
  hoursChange: HoursChange,
  /** The active hours fields' flick columns, on a touch screen. */
  timePicker: TimePicker.Model,
  backups: BackupStatusData.schema,
  /** The weather place field as typed, empty once a suggestion is picked. */
  weatherQuery: Schema.String,
  weatherPlaces: WeatherPlaces,
  /** Numbers the weather place searches, so an answer for text typed over since is dropped. */
  lastWeatherRequest: Schema.Number,
  weatherPlaceChange: WeatherPlaceChange,
  precipitation: PrecipitationChange,
})
export type Model = typeof Model.Type

/** The two fields as the person sees them: as typed, or the hours Rust keeps. */
export const shownHours = (model: Model): Option.Option<TypedHours> =>
  Option.orElse(model.maybeTypedHours, () =>
    Option.map(AsyncData.getData(model.activeHours), hours => ({
      start: clockTime(hours.startMinute),
      end: clockTime(hours.endMinute),
    })),
  )
