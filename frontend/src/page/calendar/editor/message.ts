import { Schema } from 'effect'
import { defineMessageUnion } from 'foldkit/message'

import { Scope } from '../../../backend'
import { Deleted } from '../series'
import { EndMode, Freq, MonthlyOn, RepeatMode, Weekday } from './repeat'

// MESSAGE

export const Message = defineMessageUnion({
  UpdatedTitle: { value: Schema.String },
  SelectedType: { typeId: Schema.String },
  ToggledAllDay: {},
  UpdatedDate: { value: Schema.String },
  UpdatedTime: { value: Schema.String },
  UpdatedDuration: { value: Schema.String },
  UpdatedDays: { value: Schema.String },
  UpdatedLocation: { value: Schema.String },
  UpdatedDescription: { value: Schema.String },
  ToggledCompletable: {},
  SelectedRepeatMode: { mode: RepeatMode },
  UpdatedRepeatInterval: { value: Schema.String },
  SelectedRepeatFreq: { freq: Freq },
  ToggledRepeatWeekday: { weekday: Weekday },
  SelectedRepeatMonthlyOn: { monthlyOn: MonthlyOn },
  ToggledRepeatPatternDay: { index: Schema.Number },
  ClickedLongerRepeatPattern: {},
  ClickedShorterRepeatPattern: {},
  UpdatedRepeatAfterDays: { value: Schema.String },
  SelectedRepeatEnd: { endMode: EndMode },
  UpdatedRepeatUntil: { value: Schema.String },
  UpdatedRepeatCount: { value: Schema.String },
  CompletedWaitForPreviewPause: { request: Schema.Number },
  SucceededPreviewRepeat: {
    request: Schema.Number,
    starts: Schema.Array(Schema.String),
  },
  FailedPreviewRepeat: { request: Schema.Number, reason: Schema.String },
  SubmittedEvent: {},
  ClickedDelete: {},
  ChoseScope: { scope: Scope },
  ClickedCancelScope: {},
  PressedEscape: {},
  ClickedDiscard: {},
  SucceededSaveEvent: { request: Schema.Number },
  FailedSaveEvent: { request: Schema.Number, reason: Schema.String },
  SucceededDeleteEvent: { request: Schema.Number, deleted: Deleted },
  CompletedFocusTitle: {},
  CompletedFocusOpener: {},
  CompletedFocusPanelControl: {},
})
export type Message = typeof Message.Type

// OUT MESSAGE

export const OutMessage = defineMessageUnion({
  SavedEvent: {},
  /** The panel's event, or occurrences of it, deleted: the page offers to undo it. */
  DeletedEvent: { deleted: Deleted },
})
export type OutMessage = typeof OutMessage.Type
