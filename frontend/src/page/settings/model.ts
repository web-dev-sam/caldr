import { Schema } from 'effect'
import { AsyncData } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'

import { Settings } from '../../backend'

// MODEL

export const SettingsData = AsyncData.Schema(Settings, Schema.String)

/** One switch's change on its way to Rust. While it is saved the switch shows the state asked for; a
 *  refusal shows under it, with the switch back at what Rust keeps. */
export const Change = defineTaggedUnion({
  Idle: {},
  Saving: { isOn: Schema.Boolean },
  Failed: { reason: Schema.String },
})
export type Change = typeof Change.Type

export const Model = Schema.Struct({
  settings: SettingsData.schema,
  closeToTray: Change,
  startAtLogin: Change,
})
export type Model = typeof Model.Type
