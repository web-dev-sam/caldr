import { Array, Duration, Effect, Option, Schema } from 'effect'
import { Command } from 'foldkit'
import * as Dom from 'foldkit/dom'
import { afterCommit, afterPaint } from 'foldkit/render'

import {
  Color,
  DefaultReminderInput,
  EventPatch,
  MoveStep,
  Occurrence,
  Scope,
  addType,
  completeOccurrence,
  countTypeEvents,
  deleteType,
  editOccurrence,
  findOccurrence,
  listTypes,
  loadHiddenTypes,
  logNavTiming,
  moveType,
  nowAndZone,
  occurrences,
  occurrencesWithDraft,
  recolorType,
  renameType,
  setTypeDefaultReminder,
  setTypeHidden,
  tickHaptic,
  uncompleteOccurrence,
  updateEvent,
} from '../../backend'
import { Message } from './message'
import { DraftAsk, type GridPoint, NavTiming, Place } from './model'
import { Undo, deleteFor, occurrenceName, undoDelete } from './series'
import { minutesPerDay } from './time'

// COMMAND

/** Reads the clock; `request` comes back with the answer (`Model.clockRequest`). */
export const LoadClock = Command.define('LoadClock', {
  args: { request: Schema.Number },
  messages: [Message.SettledLoadClock],
  execute: ({ request }) =>
    nowAndZone.pipe(
      Effect.result,
      Effect.map(result => Message.SettledLoadClock({ request, result })),
    ),
})

/** Sleeps until the minute on the clock turns, `seconds` being how far into this minute it is. */
export const WaitForNextMinute = Command.define('WaitForNextMinute', {
  args: { seconds: Schema.Number },
  messages: [Message.CompletedWaitForNextMinute],
  execute: ({ seconds }) =>
    Effect.sleep(Duration.seconds(Math.max(1, 60 - seconds))).pipe(
      Effect.as(Message.CompletedWaitForNextMinute()),
    ),
})

export const LoadGrid = Command.define('LoadGrid', {
  args: { place: Place, generation: Schema.Number },
  messages: [Message.SettledLoadGrid],
  execute: ({ place, generation }) =>
    occurrences(place.view, place.date).pipe(
      Effect.result,
      Effect.map(result =>
        Message.SettledLoadGrid({ place, generation, result }),
      ),
    ),
})

/** Asks Rust what became of `occurrence`, which another device took off the days it was shown on. */
export const FindOccurrence = Command.define('FindOccurrence', {
  args: { occurrence: Occurrence },
  messages: [Message.SettledFindOccurrence],
  execute: ({ occurrence }) =>
    findOccurrence(occurrence.eventId, occurrence.key).pipe(
      Effect.result,
      Effect.map(result =>
        Message.SettledFindOccurrence({ occurrence, result }),
      ),
    ),
})

/** Asks Rust to lay the open draft out among the events of the grid on screen. */
export const LayOutDraft = Command.define('LayOutDraft', {
  args: { ask: DraftAsk, request: Schema.Number },
  messages: [Message.SettledLayOutDraft],
  execute: ({ ask, request }) =>
    occurrencesWithDraft(ask.view, ask.date, ask.when).pipe(
      Effect.result,
      Effect.map(result => Message.SettledLayOutDraft({ request, result })),
    ),
})

/** Resumes after the browser has rendered the frame in progress: a message posted from a frame's
 *  callbacks is handled once that frame has been painted. */
const afterFramePainted: Effect.Effect<void> =
  /* @__PURE__ */ Effect.callback<void>(resume => {
    const channel = new MessageChannel()
    channel.port1.onmessage = () => resume(Effect.void)
    channel.port2.postMessage(null)
    return Effect.sync(() => channel.port1.close())
  })

/** The start of the next frame, as the browser stamps it for its animation-frame callbacks. */
const nextFrameStart: Effect.Effect<number> =
  /* @__PURE__ */ Effect.callback<number>(resume => {
    const handle = requestAnimationFrame(start => resume(Effect.succeed(start)))
    return Effect.sync(() => cancelAnimationFrame(handle))
  })

/** Dev builds only: sends `nav-timing <ms> <view> <date> cache hit|miss (frame <ms>, dom <ms>)` to the
 *  app's terminal: from the key press to the first frame painted with the new place's
 *  grid, and on the way to the start of the frame that renders it and to the DOM patched. What lies
 *  between the frame's start and the paint is the page's work; before it, the wait for the frame.
 *  Marked pure (`Command.define` only builds a value) so a release build, where nothing uses it,
 *  drops it and the log with it; `just release-clean` checks. */
export const LogNavTiming = /* @__PURE__ */ Command.define('LogNavTiming', {
  args: NavTiming.fields,
  messages: [Message.CompletedLogNavTiming],
  execute: ({ pressedAt, place, isCacheHit }) =>
    Effect.gen(function* () {
      const since = (time: number) => (time - pressedAt).toFixed(1)
      const [frameStart, patched] = yield* Effect.all(
        [nextFrameStart, afterCommit.pipe(Effect.map(() => performance.now()))],
        { concurrency: 'unbounded' },
      )
      yield* afterFramePainted
      const cache = isCacheHit ? 'hit' : 'miss'
      const line = `nav-timing ${since(performance.now())} ${place.view} ${place.date} cache ${cache} (frame ${since(frameStart)}, dom ${since(patched)})`
      yield* logNavTiming(line)
      return Message.CompletedLogNavTiming()
    }),
})

export const gridScrollerId = 'time-grid-scroller'
export const gridHoursId = 'time-grid-hours'
export const monthGridId = 'month-grid'
export const monthDayId = (date: string) => `month-day-${date}`

/** The quiet hour left above the active hours' start as the grid opens, so the lighter band is seen
 *  to begin; with the default, 08:00, the grid opens at 07:00. */
const quietMinutesAbove = 60

/** Brings the hour before the active hours' start (`startMinute`, minutes since midnight) to the top
 *  of the grid, clear of the sticky day headers above it; a start before 01:00 opens at midnight. */
export const ScrollToActiveHours = Command.define('ScrollToActiveHours', {
  args: { startMinute: Schema.Number },
  messages: [Message.CompletedScrollToActiveHours],
  execute: ({ startMinute }) =>
    afterPaint.pipe(
      Effect.andThen(
        Effect.sync(() => {
          const scroller = document.getElementById(gridScrollerId)
          const hours = document.getElementById(gridHoursId)
          if (scroller !== null && hours !== null) {
            // NOTE: the browser takes a negative scroll as the top.
            scroller.scrollTop =
              (hours.offsetHeight / minutesPerDay) *
                (startMinute - quietMinutesAbove) -
              labelClearance
          }
        }),
      ),
      Effect.as(Message.CompletedScrollToActiveHours()),
    ),
})

/** Pixels kept above the top hour line: half its label, which is centred on the line, and a little
 *  air. */
const labelClearance = 10

export const slotLayerId = (date: string) => `time-grid-slots-${date}`

/** Marks a day column's slot layer with its column number, for `locateGridPoint`. */
export const slotDayAttribute = 'slot-day'

/** Where on the time grid the window point (`clientX`, `clientY`) is; `None` without a time grid. */
export const locateGridPoint = (
  clientX: number,
  clientY: number,
): Option.Option<GridPoint> =>
  Option.map(
    Option.fromNullishOr(document.getElementById(gridHoursId)),
    hours => {
      const { top, height } = hours.getBoundingClientRect()
      const columns = Array.fromIterable(
        hours.querySelectorAll(`[data-${slotDayAttribute}]`),
      )
      const day = Option.getOrElse(
        Array.findFirstIndex(
          columns,
          column => clientX < column.getBoundingClientRect().right,
        ),
        () => columns.length - 1,
      )
      return {
        day: Math.max(day, 0),
        minute: ((clientY - top) / height) * minutesPerDay,
      }
    },
  )

/** Where on the grid the press made at `pressedAt` landed. */
export const LocatePress = Command.define('LocatePress', {
  args: {
    pressedAt: Schema.Number,
    clientX: Schema.Number,
    clientY: Schema.Number,
  },
  messages: [Message.CompletedLocatePress],
  execute: ({ pressedAt, clientX, clientY }) =>
    Effect.sync(() =>
      Message.CompletedLocatePress({
        pressedAt,
        maybePoint: locateGridPoint(clientX, clientY),
      }),
    ),
})

/** A haptic tick, on a phone: a long press taking hold, or a drag snapping a step. A tick that does
 *  not come is not worth telling anyone. */
export const TickHaptic = Command.define('TickHaptic', {
  messages: [Message.CompletedTickHaptic],
  execute: tickHaptic.pipe(
    Effect.ignore,
    Effect.as(Message.CompletedTickHaptic()),
  ),
})

/** Saves an event dragged to a new time or length; of a series, for the occurrences `maybeScope`
 *  names, from the occurrence `key`. */
export const SaveDrop = Command.define('SaveDrop', {
  args: {
    id: Schema.String,
    key: Schema.String,
    maybeScope: Schema.Option(Scope),
    patch: EventPatch,
    request: Schema.Number,
  },
  messages: [Message.SucceededSaveDrop, Message.FailedSaveDrop],
  execute: ({ id, key, maybeScope, patch, request }) =>
    Option.match(maybeScope, {
      onNone: () => updateEvent(id, patch),
      onSome: scope => editOccurrence(id, key, scope, patch),
    }).pipe(
      Effect.as(Message.SucceededSaveDrop({ request })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSaveDrop({ request, reason })),
      ),
    ),
})

/** Checks off the occurrence `key` of event `id` (`completed`), or unchecks it. */
export const SaveCheckOff = Command.define('SaveCheckOff', {
  args: {
    id: Schema.String,
    key: Schema.String,
    completed: Schema.Boolean,
    request: Schema.Number,
  },
  messages: [Message.SucceededSaveCheckOff, Message.FailedSaveCheckOff],
  execute: ({ id, key, completed, request }) =>
    (completed
      ? completeOccurrence(id, key)
      : uncompleteOccurrence(id, key)
    ).pipe(
      Effect.as(Message.SucceededSaveCheckOff({ request })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSaveCheckOff({ request, reason })),
      ),
    ),
})

/** Deletes an event from the grid at once (`maybeScope` is `None`), or the occurrences of its series
 *  `scope` names. */
export const DeleteOnGrid = Command.define('DeleteOnGrid', {
  args: { occurrence: Occurrence, maybeScope: Schema.Option(Scope) },
  messages: [Message.SucceededDeleteOnGrid, Message.FailedDeleteOnGrid],
  execute: ({ occurrence, maybeScope }) =>
    deleteFor(occurrence, maybeScope).pipe(
      Effect.map(deleted => Message.SucceededDeleteOnGrid({ deleted })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedDeleteOnGrid({ reason })),
      ),
    ),
})

export const UndoDelete = Command.define('UndoDelete', {
  args: { undo: Undo },
  messages: [Message.SucceededUndoDelete, Message.FailedUndoDelete],
  execute: ({ undo }) =>
    undoDelete(undo).pipe(
      Effect.as(Message.SucceededUndoDelete({ undo })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedUndoDelete({ reason })),
      ),
    ),
})

/** How long a delete can be undone from its toast. */
const undoSeconds = 6

/** Sleeps while the delete toast `toast` names offers its undo. */
export const WaitForToastTimeout = Command.define('WaitForToastTimeout', {
  args: { toast: Schema.Number },
  messages: [Message.CompletedWaitForToastTimeout],
  execute: ({ toast }) =>
    Effect.sleep(Duration.seconds(undoSeconds)).pipe(
      Effect.as(Message.CompletedWaitForToastTimeout({ toast })),
    ),
})

export const undoButtonId = 'grid-undo'
/** Starts the ids of the grid's "which occurrences?" buttons. */
export const scopeChoiceId = 'grid-scope'

/** Moves focus on the grid: into the "which occurrences?" choice as it appears, back to the event it
 *  asked about when cancelled, and to the grid once an event is deleted. */
export const FocusGridControl = Command.define('FocusGridControl', {
  args: { elementId: Schema.String },
  messages: [Message.CompletedFocusGridControl],
  execute: ({ elementId }) =>
    Dom.focus(`#${elementId}`, { makeFocusable: true }).pipe(
      Effect.ignore,
      Effect.as(Message.CompletedFocusGridControl()),
    ),
})

/** Moves focus to the grid, but only from the toast's Undo as the toast goes: focus elsewhere stays
 *  where it is. */
export const FocusGridFromUndo = Command.define('FocusGridFromUndo', {
  args: { elementId: Schema.String },
  messages: [Message.CompletedFocusGridControl],
  execute: ({ elementId }) =>
    Effect.suspend(() =>
      document.activeElement?.id === undoButtonId
        ? Dom.focus(`#${elementId}`, { makeFocusable: true })
        : Effect.void,
    ).pipe(Effect.ignore, Effect.as(Message.CompletedFocusGridControl())),
})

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

export const SetTypeReminder = Command.define('SetTypeReminder', {
  args: {
    id: Schema.String,
    defaultReminder: DefaultReminderInput,
    request: Schema.Number,
  },
  messages: [Message.SucceededSetTypeReminder, Message.FailedSetTypeReminder],
  execute: ({ id, defaultReminder, request }) =>
    setTypeDefaultReminder(id, defaultReminder).pipe(
      Effect.as(Message.SucceededSetTypeReminder({ id, request })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSetTypeReminder({ id, request, reason })),
      ),
    ),
})

/** Moves type `id` one `step` along the list. */
export const MoveType = Command.define('MoveType', {
  args: { id: Schema.String, step: MoveStep },
  messages: [Message.SucceededMoveType, Message.FailedMoveType],
  execute: ({ id, step }) =>
    moveType(id, step).pipe(
      Effect.as(Message.SucceededMoveType({ id, step })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedMoveType({ id, reason })),
      ),
    ),
})

/** Hides type `id` from this device's views (`isHidden`), or shows it again. */
export const SetTypeHidden = Command.define('SetTypeHidden', {
  args: { id: Schema.String, isHidden: Schema.Boolean, request: Schema.Number },
  messages: [Message.SucceededSetTypeHidden, Message.FailedSetTypeHidden],
  execute: ({ id, isHidden, request }) =>
    setTypeHidden(id, isHidden).pipe(
      Effect.map(hidden => Message.SucceededSetTypeHidden({ request, hidden })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSetTypeHidden({ id, request, reason })),
      ),
    ),
})

/** Reads which types this device hides; `request` comes back with the answer. */
export const LoadHiddenTypes = Command.define('LoadHiddenTypes', {
  args: { request: Schema.Number },
  messages: [Message.SettledLoadHiddenTypes],
  execute: ({ request }) =>
    loadHiddenTypes.pipe(
      Effect.result,
      Effect.map(result => Message.SettledLoadHiddenTypes({ request, result })),
    ),
})

export const renameInputId = (id: string) => `type-rename-${id}`
export const nameButtonId = (id: string) => `type-name-${id}`
export const colorButtonId = (id: string) => `type-color-${id}`
export const deleteTypeButtonId = (id: string) => `type-delete-${id}`
export const cancelDeleteTypeId = (id: string) => `type-delete-cancel-${id}`
export const moveTypeButtonId = (id: string, step: MoveStep) =>
  `type-move-${step}-${id}`

/** Counts the events deleting type `id` would take along, for the question asked first. */
export const CountTypeEvents = Command.define('CountTypeEvents', {
  args: { id: Schema.String },
  messages: [Message.SucceededCountTypeEvents, Message.FailedCountTypeEvents],
  execute: ({ id }) =>
    countTypeEvents(id).pipe(
      Effect.map(events => Message.SucceededCountTypeEvents({ id, events })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedCountTypeEvents({ id, reason })),
      ),
    ),
})

/** Deletes type `id`, named `name` in the Undo toast, with its events. */
export const DeleteType = Command.define('DeleteType', {
  args: { id: Schema.String, name: Schema.String },
  messages: [Message.SucceededDeleteType, Message.FailedDeleteType],
  execute: ({ id, name }) =>
    deleteType(id).pipe(
      Effect.as(Message.SucceededDeleteType({ id, name })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedDeleteType({ id, reason })),
      ),
    ),
})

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

export const drawerButtonId = 'types-drawer-button'
export const drawerCloseId = 'types-drawer-close'
export const newEventButtonId = 'new-event-button'

/** An occurrence's block in day column `maybeDay`, or its bar in the all-day lane (`None`). */
export const eventElementId = (
  occurrence: Occurrence,
  maybeDay: Option.Option<number>,
) =>
  Option.match(maybeDay, {
    onNone: () => `event-${occurrenceName(occurrence)}-all-day`,
    onSome: day => `event-${occurrenceName(occurrence)}-${day}`,
  })

/** An occurrence's bar in the month view, in the week that holds day `firstDay`: a bar that runs
 *  into the next week has a piece in each. */
export const monthBarElementId = (occurrence: Occurrence, firstDay: number) =>
  `event-${occurrenceName(occurrence)}-from-${firstDay}`

/** Moves focus into the drawer as it opens, and back to the button that opened it as it closes. */
export const FocusDrawerControl = Command.define('FocusDrawerControl', {
  args: { elementId: Schema.String },
  messages: [Message.CompletedFocusDrawerControl],
  execute: ({ elementId }) =>
    Dom.focus(`#${elementId}`).pipe(
      Effect.ignore,
      Effect.as(Message.CompletedFocusDrawerControl()),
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
