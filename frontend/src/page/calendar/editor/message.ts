import { Schema } from 'effect'
import { defineMessageUnion } from 'foldkit/message'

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
  SubmittedEvent: {},
  PressedEscape: {},
  ClickedDiscard: {},
  SucceededSaveEvent: { request: Schema.Number },
  FailedSaveEvent: { request: Schema.Number, reason: Schema.String },
  CompletedFocusTitle: {},
  CompletedFocusOpener: {},
})
export type Message = typeof Message.Type

// OUT MESSAGE

export const OutMessage = defineMessageUnion({
  SavedEvent: {},
})
export type OutMessage = typeof OutMessage.Type
