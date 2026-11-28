import { Schema } from 'effect'
import { defineMessageUnion } from 'foldkit/message'

import { BackupStatus, MapsChoice, Settings } from '../../backend'

// MESSAGE

export const Message = defineMessageUnion({
  SettledLoadSettings: { result: Schema.Result(Settings, Schema.String) },
  ClickedRetryLoadSettings: {},
  SettledLoadBackupStatus: {
    result: Schema.Result(BackupStatus, Schema.String),
  },

  ToggledCloseToTray: { isOn: Schema.Boolean },
  SucceededSetCloseToTray: { settings: Settings },
  FailedSetCloseToTray: { reason: Schema.String },

  ToggledStartAtLogin: { isOn: Schema.Boolean },
  SucceededSetStartAtLogin: { settings: Settings },
  FailedSetStartAtLogin: { reason: Schema.String },

  SelectedMaps: { maps: MapsChoice },
  SucceededSetMaps: { settings: Settings },
  FailedSetMaps: { reason: Schema.String },
})
export type Message = typeof Message.Type
