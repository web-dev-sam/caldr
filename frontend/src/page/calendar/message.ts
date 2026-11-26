import { Schema } from 'effect'
import { Command } from 'foldkit'
import { defineMessageUnion } from 'foldkit/message'

import { Color, Types } from '../../backend'

// MESSAGE

export const Message = defineMessageUnion({
  ClickedRetryListTypes: {},
  SettledListTypes: { result: Schema.Result(Types, Schema.String) },
  CompletedCancelListTypes: { outcome: Command.Interruptible.Outcome },

  UpdatedNewName: { value: Schema.String },
  SubmittedNewType: {},
  SucceededAddType: {},
  FailedAddType: { reason: Schema.String },

  ClickedTypeName: { id: Schema.String, name: Schema.String },
  CompletedFocusRenameInput: {},
  UpdatedRename: { value: Schema.String },
  SubmittedRename: {},
  LeftRenameField: {},
  CompletedCheckWindowFocus: { hasFocus: Schema.Boolean },
  PressedRenameEscape: {},
  ClickedCancelRename: {},
  SucceededRenameType: { id: Schema.String },
  FailedRenameType: { id: Schema.String, reason: Schema.String },

  ClickedTypeColor: { id: Schema.String },
  ClickedSwatch: { id: Schema.String, color: Color },
  PressedPaletteEscape: {},
  CompletedFocusTypeControl: {},
  SucceededRecolorType: {},
  FailedRecolorType: { id: Schema.String, reason: Schema.String },
})
export type Message = typeof Message.Type
