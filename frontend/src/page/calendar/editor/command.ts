import { Effect, Schema } from 'effect'
import { Command } from 'foldkit'
import * as Dom from 'foldkit/dom'

import { EventInput, EventPatch, addEvent, updateEvent } from '../../../backend'
import { Message } from './message'

// COMMAND

export const titleInputId = 'event-title'

export const FocusTitle = Command.define('FocusTitle', {
  messages: [Message.CompletedFocusTitle],
  execute: Dom.focus(`#${titleInputId}`).pipe(
    Effect.ignore,
    Effect.as(Message.CompletedFocusTitle()),
  ),
})

/** Gives focus back to the control that opened the panel, once the panel is put away. */
export const FocusOpener = Command.define('FocusOpener', {
  args: { elementId: Schema.String },
  messages: [Message.CompletedFocusOpener],
  execute: ({ elementId }) =>
    Dom.focus(`#${elementId}`, { makeFocusable: true }).pipe(
      Effect.ignore,
      Effect.as(Message.CompletedFocusOpener()),
    ),
})

export const AddEvent = Command.define('AddEvent', {
  args: { event: EventInput, request: Schema.Number },
  messages: [Message.SucceededSaveEvent, Message.FailedSaveEvent],
  execute: ({ event, request }) =>
    addEvent(event).pipe(
      Effect.as(Message.SucceededSaveEvent({ request })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSaveEvent({ request, reason })),
      ),
    ),
})

export const UpdateEvent = Command.define('UpdateEvent', {
  args: { id: Schema.String, patch: EventPatch, request: Schema.Number },
  messages: [Message.SucceededSaveEvent, Message.FailedSaveEvent],
  execute: ({ id, patch, request }) =>
    updateEvent(id, patch).pipe(
      Effect.as(Message.SucceededSaveEvent({ request })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSaveEvent({ request, reason })),
      ),
    ),
})
