import { Schema } from 'effect'
import { AsyncData } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'

import { BackupStatus, MapsChoice, Settings } from '../../backend'

// MODEL

export const SettingsData = AsyncData.Schema(Settings, Schema.String)

/** The backups, for the line under the way to their page. */
export const BackupStatusData = AsyncData.Schema(BackupStatus, Schema.String)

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

export const Model = Schema.Struct({
  settings: SettingsData.schema,
  closeToTray: Change,
  startAtLogin: Change,
  maps: MapsChange,
  backups: BackupStatusData.schema,
})
export type Model = typeof Model.Type
