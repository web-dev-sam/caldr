import { Array, Option } from 'effect'
import { AsyncData, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Occurrence } from '../../../backend'
import * as Editor from '../editor'
import {
  Follow,
  type GestureStep,
  cancel,
  cancelPointer,
  locate,
  move,
  press,
  release,
  scroll,
} from '../gesture'
import { holdOpen, longPress } from '../hold'
import { type Press } from '../message'
import { type EventPart, type Model, PressTarget, ScopePrompt } from '../model'
import { minutesFrom } from '../time'
import { type Cases, type UpdateReturn } from './cases'
import { dismissDropNote } from './drop'
import { closeUnchangedEditor, openDraftAt } from './editor'
import { shownDays, shownFirstDay } from './grid'
import { request, step } from './navigation'
import { dropOrAsk } from './scope'

/** A press on the grid. It puts away a "which occurrences?" question, so a move asking it goes
 *  back. */
const pressGrid = (
  model: Model,
  pressed: Press,
  target: PressTarget,
): UpdateReturn =>
  followGesture(
    modifyFields(model, {
      dropNote: dismissDropNote,
      maybeFailure: () => Option.none(),
      scopePrompt: () => ScopePrompt.None(),
    }),
    press(model.gesture, pressed, target),
  )

/** A press on an event's block or bottom edge, picking it up where Rust has it. */
const pressEvent = (
  model: Model,
  pressed: Press,
  occurrence: Occurrence,
  part: EventPart,
): UpdateReturn =>
  Option.match(shownFirstDay(model), {
    onNone: () => ({ model }),
    onSome: firstDay =>
      pressGrid(
        model,
        pressed,
        PressTarget.Event({
          grabbed: {
            occurrence,
            start: minutesFrom(firstDay, occurrence.start),
            end: minutesFrom(firstDay, occurrence.end),
          },
          part,
        }),
      ),
  })

/** Takes a gesture's step and does what it asks for: a draft in the panel, a swipe to the next or
 *  previous place, a dragged event saved, a finger's tap on an empty slot (a draft there with
 *  nothing open, else the panel put away when it holds no changes), or a held day or week opened. A
 *  step that changes nothing keeps the model as it is, so a click anywhere in the window does not
 *  draw the page again. */
const followGesture = (
  model: Model,
  gestureStep: GestureStep,
): UpdateReturn => {
  const { gesture, commands, maybeFollow } = gestureStep
  if (
    gesture === model.gesture &&
    Array.isReadonlyArrayEmpty(commands) &&
    Option.isNone(maybeFollow)
  ) {
    return { model }
  }
  const stepped = modifyFields(model, { gesture: () => gesture })
  const followed: UpdateReturn = Option.match(maybeFollow, {
    onNone: () => ({ model: stepped }),
    onSome: follow =>
      Follow.match<UpdateReturn>(follow, {
        OpenDraft: ({ day, start, minutes }) =>
          openDraftAt(stepped, day, start, minutes),
        Swipe: ({ direction }) => step(stepped, direction),
        Drop: ({ grabbed, start, end }) =>
          dropOrAsk(stepped, grabbed, start, end),
        Tap: ({ day, start, minutes }) =>
          Editor.Panel.guards.Open(stepped.editor.panel)
            ? closeUnchangedEditor(stepped)
            : openDraftAt(stepped, day, start, minutes),
        Open: ({ place }) => request(stepped, place),
      }),
  })
  return Update.withOutMessage(
    {
      model: followed.model,
      commands: [...commands, ...(followed.commands ?? [])],
    },
    followed.outMessage,
  )
}

/** Presses, pointer moves and releases on the grid: the gestures (see `../gesture`). */
export const gestureCases = (model: Model) =>
  ({
    PressedSlot: ({ press: pressed, day }) =>
      pressGrid(model, pressed, PressTarget.Slot({ day })),

    PressedEvent: ({ press: pressed, occurrence, part }) =>
      pressEvent(model, pressed, occurrence, part),

    PressedMonth: ({ press: pressed, week }) =>
      pressGrid(model, pressed, PressTarget.Month({ week })),

    PressedDayHeader: ({ press: pressed, day }) =>
      pressGrid(model, pressed, PressTarget.Header({ day })),

    CompletedLocatePress: ({ pressedAt, maybePoint }) => ({
      model: modifyFields(model, {
        gesture: gesture => locate(gesture, pressedAt, maybePoint),
      }),
    }),

    ReachedLongPress: ({ pressedAt }) =>
      followGesture(
        model,
        longPress(
          model.gesture,
          pressedAt,
          Option.match(AsyncData.getData(model.grid), {
            onNone: () => [],
            onSome: grid => grid.days,
          }),
        ),
      ),

    ReachedHoldOpen: ({ pressedAt }) =>
      followGesture(model, holdOpen(model.gesture, pressedAt)),

    MovedPointer: ({ pointerId, clientX, clientY, maybePoint }) =>
      followGesture(
        model,
        move(
          model.gesture,
          pointerId,
          { x: clientX, y: clientY },
          maybePoint,
          shownDays(model),
        ),
      ),

    AutoScrolledGrid: ({ maybePoint }) =>
      followGesture(model, scroll(model.gesture, maybePoint, shownDays(model))),

    ReleasedPointer: ({ pointerId, clientX, clientY }) =>
      followGesture(
        model,
        release(model.gesture, pointerId, { x: clientX, y: clientY }),
      ),

    CancelledPointer: ({ pointerId }) => {
      const cancelled = cancelPointer(model.gesture, pointerId)
      return cancelled === model.gesture
        ? { model }
        : { model: modifyFields(model, { gesture: () => cancelled }) }
    },

    CancelledGesture: () => ({
      model: modifyFields(model, { gesture: cancel }),
    }),

    CompletedTickHaptic: () => ({ model }),
  }) satisfies Partial<Cases>
