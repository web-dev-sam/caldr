import { Schema } from 'effect'
import { defineMessageUnion } from 'foldkit/message'

import { Column, Dial } from './model'

// MESSAGE

export const Message = defineMessageUnion({
  /** A finger let go on a field without scrolling: `text` is what it holds. */
  TappedField: { fieldId: Schema.String, dial: Dial, text: Schema.String },
  SettledColumn: { column: Column, index: Schema.Number },
  ClickedOption: { column: Column, index: Schema.Number },
  ClickedDone: {},
  ClickedType: {},
  BlurredTypedField: {},
  CompletedScrollColumn: {},
  CompletedFocusField: {},
})
export type Message = typeof Message.Type

// OUT MESSAGE

export const OutMessage = defineMessageUnion({
  /** A column moved: the field's new text, which the page takes as if it had been typed. */
  PickedTime: { fieldId: Schema.String, text: Schema.String },
})
export type OutMessage = typeof OutMessage.Type
