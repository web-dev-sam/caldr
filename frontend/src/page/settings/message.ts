import { Schema } from 'effect'
import { defineMessageUnion } from 'foldkit/message'

import * as TimePicker from '@/components/timePicker'

import {
  ActiveHours,
  BackupStatus,
  MapsChoice,
  PlaceSuggestions,
  PrecipitationShown,
  Settings,
} from '../../backend'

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

  SettledLoadActiveHours: {
    result: Schema.Result(ActiveHours, Schema.String),
  },
  ClickedRetryLoadActiveHours: {},
  ChangedActiveStart: { value: Schema.String },
  ChangedActiveEnd: { value: Schema.String },
  SucceededSetActiveHours: { hours: ActiveHours },
  FailedSetActiveHours: { reason: Schema.String },
  GotTimePickerMessage: { message: TimePicker.Message },

  UpdatedWeatherQuery: { value: Schema.String },
  CompletedWaitForWeatherPause: { request: Schema.Number },
  SucceededSearchWeatherPlaces: {
    request: Schema.Number,
    suggestions: PlaceSuggestions,
  },
  FailedSearchWeatherPlaces: { request: Schema.Number, reason: Schema.String },
  PressedWeatherArrow: { direction: Schema.Literals(['down', 'up']) },
  PressedWeatherEscape: {},
  LeftWeatherPlace: {},
  SelectedWeatherPlace: { index: Schema.Number },
  CompletedFocusWeatherPlace: {},
  ClickedClearWeatherPlace: {},
  SucceededSetWeatherPlace: { settings: Settings },
  FailedSetWeatherPlace: { reason: Schema.String },

  SelectedPrecipitation: { shown: PrecipitationShown },
  SucceededSetPrecipitation: { settings: Settings },
  FailedSetPrecipitation: { reason: Schema.String },
})
export type Message = typeof Message.Type
