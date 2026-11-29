import { Option, Schema } from 'effect'
import { AsyncData } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'

import * as TimePicker from '@/components/timePicker'

import { ActiveHours, BackupStatus, MapsChoice, Settings } from '../../backend'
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
