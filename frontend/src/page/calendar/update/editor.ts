import { Array, Option } from 'effect'
import { AsyncData, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Clock, type Occurrence } from '../../../backend'
import { clockTime } from '../../../domain/clockTime'
import { gridScrollerId, monthGridId, newEventButtonId } from '../command'
import * as Editor from '../editor'
import { Message } from '../message'
import { Gesture, type Model, Screen, isTypeHidden } from '../model'
import { isSameOccurrence } from '../series'
import {
  defaultStartTime,
  minuteOf,
  minutesPerDay,
  monthOf,
  today,
} from '../time'
import { type Cases, type UpdateReturn } from './cases'
import { refetch } from './grid'
import { rereadHiddenTypesAfterSave } from './hiddenTypes'
import { showDeleted } from './toast'

const openEvent = (
  model: Model,
  occurrence: Occurrence,
  elementId: string,
): UpdateReturn =>
  Option.match(AsyncData.getData(model.clock), {
    onNone: () => ({ model }),
    onSome: clock =>
      Update.foldChildInit(
        Editor.openExisting(
          model.editor,
          occurrence,
          clock.zone,
          elementId,
          Screen.guards.Narrow(model.screen),
        ),
        {
          toParentModel: nextEditor =>
            modifyFields(model, { editor: () => nextEditor }),
          toParentMessage: message => Message.GotEditorMessage({ message }),
        },
      ),
  })

/** A draft on `date` in the home zone, `minutes` long, of the first type this device shows (the first
 *  type when it hides them all: saved, the event shows it again). `opener` is the id of the control
 *  that asked for it. */
const openDraft = (
  model: Model,
  clock: Clock,
  draft: Readonly<{
    kind: Editor.Kind
    date: string
    time: string
    minutes: number
    opener: string
  }>,
): UpdateReturn =>
  Update.foldChildInit(
    Editor.openNew(model.editor, {
      ...draft,
      maybeTypeId: Option.map(
        Option.flatMap(AsyncData.getData(model.types), types =>
          Option.orElse(
            Array.findFirst(types, type => !isTypeHidden(model, type.id)),
            () => Array.head(types),
          ),
        ),
        type => type.id,
      ),
      zone: clock.zone,
    }),
    {
      toParentModel: nextEditor =>
        modifyFields(model, { editor: () => nextEditor }),
      toParentMessage: message => Message.GotEditorMessage({ message }),
    },
  )

/** Puts the panel away unless it holds changes, as a finger's tap on an empty slot does. */
export const closeUnchangedEditor = Update.foldChildStep({
  update: Editor.closeUnchanged,
  read: (model: Model) => Option.some(model.editor),
  write: (model, nextEditor) =>
    modifyFields(model, { editor: () => nextEditor }),
  toParentMessage: message => Message.GotEditorMessage({ message }),
})

/** A timed draft `start` minutes into day column `day`, `minutes` long. */
export const openDraftAt = (
  model: Model,
  day: number,
  start: number,
  minutes: number,
): UpdateReturn =>
  Option.match(
    Option.product(
      AsyncData.getData(model.clock),
      Option.flatMap(AsyncData.getData(model.grid), grid =>
        Array.get(grid.days, day),
      ),
    ),
    {
      onNone: () => ({ model }),
      onSome: ([clock, date]) =>
        openDraft(model, clock, {
          kind: 'timed',
          date,
          time: clockTime(start),
          minutes,
          opener: gridScrollerId,
        }),
    },
  )

// NOTE: on the day shown, or today when today is shown: from the next ten minutes on the clock, but
// early enough that the draft ends by midnight. In the month view: today when it is in the month shown,
// else the month's 1st.
export const newEvent = (model: Model): UpdateReturn =>
  Option.match(AsyncData.getData(model.clock), {
    onNone: () => ({ model }),
    onSome: clock => {
      const date = Option.match(model.maybePlace, {
        onNone: () => today(clock),
        onSome: place =>
          place.view !== 'month'
            ? place.date
            : monthOf(place.date) === monthOf(today(clock))
              ? today(clock)
              : `${monthOf(place.date)}-01`,
      })
      const time =
        date === today(clock)
          ? clockTime(
              Math.min(
                Math.ceil(minuteOf(clock.now) / 10) * 10,
                minutesPerDay - Editor.newEventMinutes,
              ),
            )
          : defaultStartTime
      return openDraft(model, clock, {
        kind: 'timed',
        date,
        time,
        minutes: Editor.newEventMinutes,
        opener: newEventButtonId,
      })
    },
  })

const foldEditor = Update.foldChild({
  update: Editor.update,
  read: (model: Model) => Option.some(model.editor),
  write: (model, nextEditor) =>
    modifyFields(model, { editor: () => nextEditor }),
  toParentMessage: message => Message.GotEditorMessage({ message }),
  foldOutMessage: Editor.OutMessage.match<Update.Step<Model, Message>>({
    SavedEvent: () => model =>
      Update.combine(model, [refetch, rereadHiddenTypesAfterSave]),
    DeletedEvent: ({ deleted }) => showDeleted(deleted),
  }),
})

/** The editor panel: what opens it, and its own Messages. */
export const editorCases = (model: Model) =>
  ({
    ClickedNewEvent: () => newEvent(model),

    // NOTE: a day in the month names no time, so the draft is all-day, as noting something for a day
    // is; the panel's all-day switch makes it timed, at 09:00.
    ClickedEmptyDay: ({ date }) =>
      Option.match(AsyncData.getData(model.clock), {
        onNone: () => ({ model }),
        onSome: clock =>
          openDraft(model, clock, {
            kind: 'allDay',
            date,
            time: defaultStartTime,
            minutes: Editor.newEventMinutes,
            opener: monthGridId,
          }),
      }),

    // NOTE: a lifted event is put down by a tap elsewhere; a click on it is the end of its long press.
    ClickedEvent: ({ occurrence, elementId }) =>
      Gesture.guards.Lifted(model.gesture) &&
      isSameOccurrence(model.gesture.grabbed.occurrence, occurrence)
        ? { model }
        : openEvent(model, occurrence, elementId),

    GotEditorMessage: ({ message }) => foldEditor(model, message),

    ChangedKeyboardInset: ({ keyboardInset }) => ({
      model: modifyFields(model, { keyboardInset: () => keyboardInset }),
    }),
  }) satisfies Partial<Cases>
