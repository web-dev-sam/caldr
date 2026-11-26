import { Effect, Schema } from 'effect'
import { Command } from 'foldkit'
import * as Dom from 'foldkit/dom'

import {
  Color,
  addType,
  listTypes,
  recolorType,
  renameType,
} from '../../backend'
import { Message } from './message'

// COMMAND

// NOTE: interruptible so a save that lands while a list request is out can cancel it and ask again: that
// answer may have been read before the save.
export const ListTypes = Command.define('ListTypes', {
  messages: [Message.SettledListTypes],
  interrupt: true,
  execute: listTypes.pipe(
    Effect.result,
    Effect.map(result => Message.SettledListTypes({ result })),
  ),
})

export const AddType = Command.define('AddType', {
  args: { name: Schema.String },
  messages: [Message.SucceededAddType, Message.FailedAddType],
  execute: ({ name }) =>
    addType(name).pipe(
      Effect.as(Message.SucceededAddType()),
      Effect.catch(reason => Effect.succeed(Message.FailedAddType({ reason }))),
    ),
})

export const RenameType = Command.define('RenameType', {
  args: { id: Schema.String, name: Schema.String },
  messages: [Message.SucceededRenameType, Message.FailedRenameType],
  execute: ({ id, name }) =>
    renameType(id, name).pipe(
      Effect.as(Message.SucceededRenameType({ id })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedRenameType({ id, reason })),
      ),
    ),
})

export const RecolorType = Command.define('RecolorType', {
  args: { id: Schema.String, color: Color },
  messages: [Message.SucceededRecolorType, Message.FailedRecolorType],
  execute: ({ id, color }) =>
    recolorType(id, color).pipe(
      Effect.as(Message.SucceededRecolorType()),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedRecolorType({ id, reason })),
      ),
    ),
})

export const renameInputId = (id: string) => `type-rename-${id}`
export const nameButtonId = (id: string) => `type-name-${id}`
export const colorButtonId = (id: string) => `type-color-${id}`

export const FocusRenameInput = Command.define('FocusRenameInput', {
  args: { id: Schema.String },
  messages: [Message.CompletedFocusRenameInput],
  execute: ({ id }) =>
    Dom.focus(`#${renameInputId(id)}`).pipe(
      Effect.ignore,
      Effect.as(Message.CompletedFocusRenameInput()),
    ),
})

/** Gives focus back to the control an edit started from, once the edit is put away. */
export const FocusTypeControl = Command.define('FocusTypeControl', {
  args: { elementId: Schema.String },
  messages: [Message.CompletedFocusTypeControl],
  execute: ({ elementId }) =>
    Dom.focus(`#${elementId}`).pipe(
      Effect.ignore,
      Effect.as(Message.CompletedFocusTypeControl()),
    ),
})

/** Whether caldr's window still has focus. Focus leaving the rename field because another app came to
 *  the front is not a decision to save; the field stays open for when the window comes back. */
export const CheckWindowFocus = Command.define('CheckWindowFocus', {
  messages: [Message.CompletedCheckWindowFocus],
  execute: Effect.sync(() =>
    Message.CompletedCheckWindowFocus({ hasFocus: document.hasFocus() }),
  ),
})
