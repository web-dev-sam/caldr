import { Duration, Effect, Schema } from 'effect'
import { Command } from 'foldkit'
import * as Dom from 'foldkit/dom'

import {
  EndInput,
  EventInput,
  EventPatch,
  Occurrence,
  Place,
  Repeat,
  Scope,
  addEvent,
  editOccurrence,
  openLink,
  openPlace,
  previewRepeat,
  searchPlaces,
  updateEvent,
} from '../../../backend'
import { deleteFor } from '../series'
import { Message } from './message'

// COMMAND

export const eventPanelId = 'event-panel'
export const titleInputId = 'event-title'
export const saveButtonId = 'event-save'
export const deleteButtonId = 'event-delete'
export const locationInputId = 'event-location'
/** The start, the length and a reminder's amount: the mouse wheel and the flick columns set them too. */
export const timeFieldId = 'event-time'
export const durationFieldId = 'event-duration'
export const reminderAmountId = 'reminder-amount'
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

/** Moves focus to a control in the panel: into the "which occurrences?" choice as it appears, back to
 *  Save or Delete as it goes, and to the panel itself as the bottom sheet opens a saved event. */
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
  messages: [Message.SucceededDeleteEvent, Message.FailedDeleteEvent],
  execute: ({ occurrence, maybeScope, request }) =>
    deleteFor(occurrence, maybeScope).pipe(
      Effect.map(deleted => Message.SucceededDeleteEvent({ request, deleted })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedDeleteEvent({ request, reason })),
      ),
    ),
})

/** How long the repeat fields rest before the preview asks Rust for its dates. */
const previewPause = Duration.millis(150)

/** Waits for the repeat fields to rest; the update asks for the preview only if `request` is still
 *  the latest change. */
export const WaitForPreviewPause = Command.define('WaitForPreviewPause', {
  args: { request: Schema.Number },
  messages: [Message.CompletedWaitForPreviewPause],
  execute: ({ request }) =>
    Effect.sleep(previewPause).pipe(
      Effect.as(Message.CompletedWaitForPreviewPause({ request })),
    ),
})

/** The next dates, from `from` (a saved series' occurrence) or else the first on, of a series that
 *  starts on `firstDate` at `firstTime` as typed, or Rust's refusal of them, the repeat or its end. */
export const PreviewRepeat = Command.define('PreviewRepeat', {
  args: {
    repeat: Repeat,
    end: EndInput,
    firstDate: Schema.String,
    firstTime: Schema.String,
    from: Schema.NullOr(Schema.String),
    request: Schema.Number,
  },
  messages: [Message.SucceededPreviewRepeat, Message.FailedPreviewRepeat],
  execute: ({ repeat, end, firstDate, firstTime, from, request }) =>
    previewRepeat(
      repeat,
      end,
      { date: firstDate, time: firstTime },
      from,
      null,
    ).pipe(
      Effect.map(starts => Message.SucceededPreviewRepeat({ request, starts })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedPreviewRepeat({ request, reason })),
      ),
    ),
})

/** How long typing in the location field rests before Rust is asked for suggestions. */
const placePause = Duration.millis(250)

/** Waits for the location field to rest; the update asks for suggestions only if `request` is still
 *  the latest change. */
export const WaitForPlacePause = Command.define('WaitForPlacePause', {
  args: { request: Schema.Number },
  messages: [Message.CompletedWaitForPlacePause],
  execute: ({ request }) =>
    Effect.sleep(placePause).pipe(
      Effect.as(Message.CompletedWaitForPlacePause({ request })),
    ),
})

/** The location field's suggestions for `query`: past places, and search results once Rust searches. */
export const SearchPlaces = Command.define('SearchPlaces', {
  args: { query: Schema.String, request: Schema.Number },
  messages: [Message.SucceededSearchPlaces, Message.FailedSearchPlaces],
  execute: ({ query, request }) =>
    searchPlaces(query).pipe(
      Effect.map(suggestions =>
        Message.SucceededSearchPlaces({ request, suggestions }),
      ),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSearchPlaces({ request, reason })),
      ),
    ),
})

/** Back to the location field after a suggestion was clicked. */
export const FocusLocation = Command.define('FocusLocation', {
  messages: [Message.CompletedFocusLocation],
  execute: Dom.focus(`#${locationInputId}`).pipe(
    Effect.ignore,
    Effect.as(Message.CompletedFocusLocation()),
  ),
})

export const OpenPlace = Command.define('OpenPlace', {
  args: { place: Place },
  messages: [Message.SucceededOpenPlace, Message.FailedOpenPlace],
  execute: ({ place }) =>
    openPlace(place).pipe(
      Effect.as(Message.SucceededOpenPlace()),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedOpenPlace({ reason })),
      ),
    ),
})

export const OpenLink = Command.define('OpenLink', {
  args: { url: Schema.String },
  messages: [Message.SucceededOpenLink, Message.FailedOpenLink],
  execute: ({ url }) =>
    openLink(url).pipe(
      Effect.as(Message.SucceededOpenLink()),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedOpenLink({ reason })),
      ),
    ),
})
