import { Effect, Schema } from 'effect'
import { Command } from 'foldkit'
import * as Dom from 'foldkit/dom'

import {
  EventInput,
  EventPatch,
  Occurrence,
  Scope,
  addEvent,
  editOccurrence,
  updateEvent,
} from '../../../backend'
import { deleteFor } from '../series'
import { Message } from './message'

// COMMAND

export const titleInputId = 'event-title'
export const saveButtonId = 'event-save'
export const deleteButtonId = 'event-delete'
/** Starts the ids of the panel's "which occurrences?" buttons. */
export const scopeChoiceId = 'event-scope'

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

/** Moves focus to a control in the panel: into the "which occurrences?" choice as it appears, and
 *  back to Save or Delete as it goes. */
export const FocusPanelControl = Command.define('FocusPanelControl', {
  args: { elementId: Schema.String },
  messages: [Message.CompletedFocusPanelControl],
  execute: ({ elementId }) =>
    Dom.focus(`#${elementId}`).pipe(
      Effect.ignore,
      Effect.as(Message.CompletedFocusPanelControl()),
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

/** Saves the panel's changes to the occurrence `key` of a series, for the occurrences `scope` names. */
export const EditOccurrence = Command.define('EditOccurrence', {
  args: {
    id: Schema.String,
    key: Schema.String,
    scope: Scope,
    patch: EventPatch,
    request: Schema.Number,
  },
  messages: [Message.SucceededSaveEvent, Message.FailedSaveEvent],
  execute: ({ id, key, scope, patch, request }) =>
    editOccurrence(id, key, scope, patch).pipe(
      Effect.as(Message.SucceededSaveEvent({ request })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSaveEvent({ request, reason })),
      ),
    ),
})

/** Deletes the panel's event (`maybeScope` is `None`), or the occurrences of its series `scope`
 *  names. */
export const DeleteEvent = Command.define('DeleteEvent', {
  args: {
    occurrence: Occurrence,
    maybeScope: Schema.Option(Scope),
    request: Schema.Number,
  },
  messages: [Message.SucceededDeleteEvent, Message.FailedSaveEvent],
  execute: ({ occurrence, maybeScope, request }) =>
    deleteFor(occurrence, maybeScope).pipe(
      Effect.map(deleted => Message.SucceededDeleteEvent({ request, deleted })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSaveEvent({ request, reason })),
      ),
    ),
})
