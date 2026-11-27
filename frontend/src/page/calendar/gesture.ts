import { Option, Schema } from 'effect'
import { type Update } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'
import { modifyFields } from 'foldkit/struct'

import { LocatePress, TickHaptic } from './command'
import * as Editor from './editor'
import { type Message, type Press } from './message'
import {
  type ClientPoint,
  type EventPart,
  Gesture,
  Grabbed,
  type GridPoint,
  PressTarget,
} from './model'
import { minutesPerDay, shortestBlockMinutes } from './time'

/** Pressing, dragging, long-pressing and swiping on the grid, as pure steps from one `Gesture` to the
 *  next. The page carries out what a step asks for beyond the gesture itself (`Follow`). */

// GESTURE

/** What a finished gesture asks of the page: a draft in the panel (`start` minutes into day column
 *  `day`, `minutes` long), the next (`1`) or previous (`-1`) place, or a dragged event saved. */
export const Follow = defineTaggedUnion({
  OpenDraft: {
    day: Schema.Number,
    start: Schema.Number,
    minutes: Schema.Number,
  },
  Swipe: { direction: Schema.Literals([-1, 1]) },
  Drop: { grabbed: Grabbed, start: Schema.Number, end: Schema.Number },
})
export type Follow = typeof Follow.Type

export type GestureStep = Readonly<{
  gesture: Gesture
  commands: Update.Commands<Message>
  maybeFollow: Option.Option<Follow>
}>

/** A step to `gesture` that asks the page for nothing more. */
const stepTo = (
  gesture: Gesture,
  commands: Update.Commands<Message> = [],
): GestureStep => ({ gesture, commands, maybeFollow: Option.none() })

/** A step to `gesture` that asks the page to `follow` up. */
const following = (
  gesture: Gesture,
  follow: Follow,
  commands: Update.Commands<Message> = [],
): GestureStep => ({ gesture, commands, maybeFollow: Option.some(follow) })

/** Pixels a mouse or pen moves before a press becomes a drag. */
const dragThreshold = 4

/** Pixels a finger may drift during a long press; further, it scrolls or swipes. */
const touchSlop = 8

/** Pixels sideways a swipe travels to change the place. */
const swipeDistance = 60

/** Drags snap to 10 minutes. */
const snapMinutes = 10

const clampMinute = (minute: number): number =>
  Math.min(Math.max(minute, 0), minutesPerDay)

const snapDown = (minute: number): number =>
  Math.floor(minute / snapMinutes) * snapMinutes

const travelled = (origin: ClientPoint, pointer: ClientPoint): number =>
  Math.hypot(pointer.x - origin.x, pointer.y - origin.y)

/** The pointer that a gesture follows, if it follows one. */
export const trackedPointer = (gesture: Gesture): Option.Option<number> =>
  Gesture.match(gesture, {
    Idle: () => Option.none(),
    Pressing: ({ pointerId }) => Option.some(pointerId),
    Holding: ({ pointerId }) => Option.some(pointerId),
    Swiping: ({ pointerId }) => Option.some(pointerId),
    Creating: ({ pointerId }) => Option.some(pointerId),
    Dragging: ({ pointerId }) => Option.some(pointerId),
    Lifted: () => Option.none(),
  })

/** Whether a finger is down in a gesture already, so another finger is left alone. */
export const isFingerDown = (gesture: Gesture): boolean =>
  Gesture.isAnyOf(['Holding', 'Swiping'])(gesture) ||
  (Gesture.isAnyOf(['Pressing', 'Dragging'])(gesture) &&
    gesture.kind === 'touch')

/** The pointer a gesture follows while it drags something, for scrolling near the edges. A finger
 *  that lifted an event counts once it has moved: resting by an edge, it must not carry the event. */
export const draggingPointer = (gesture: Gesture): Option.Option<ClientPoint> =>
  Gesture.matchOrElse(
    gesture,
    {
      Creating: ({ pointer }) => Option.some(pointer),
      Dragging: ({ origin, pointer }) =>
        travelled(origin, pointer) > touchSlop
          ? Option.some(pointer)
          : Option.none(),
    },
    () => Option.none(),
  )

/** A draft of the default length in the 10 minutes `minute` falls in, starting by 23:50. */
const draftAt = (day: number, minute: number): Follow =>
  Follow.OpenDraft({
    day,
    start: Math.min(snapDown(clampMinute(minute)), minutesPerDay - snapMinutes),
    minutes: Editor.newEventMinutes,
  })

const locatePress = ({ pressedAt, clientX, clientY }: Press) =>
  LocatePress({ pressedAt, clientX, clientY })

/** A press on the lifted event takes it where it rests, at once. */
const pressLifted = (
  gesture: Gesture,
  pressed: Press,
  target: PressTarget,
): Option.Option<GestureStep> =>
  Gesture.guards.Lifted(gesture) &&
  PressTarget.guards.Event(target) &&
  target.grabbed.occurrence.eventId === gesture.grabbed.occurrence.eventId
    ? Option.some(
        stepTo(
          Gesture.Pressing({
            pointerId: pressed.pointerId,
            kind: pressed.kind,
            pressedAt: pressed.pressedAt,
            origin: { x: pressed.clientX, y: pressed.clientY },
            target: PressTarget.Event({
              grabbed: gesture.grabbed,
              part: target.part,
            }),
            maybePoint: Option.none(),
          }),
          [locatePress(pressed)],
        ),
      )
    : Option.none()

/** A new press: a mouse or pen waits for the drag threshold, a finger for the long press. On the month
 *  grid only a finger counts, as a swipe's start. */
const startPress = (pressed: Press, target: PressTarget): GestureStep => {
  const { pointerId, pressedAt } = pressed
  const origin = { x: pressed.clientX, y: pressed.clientY }
  const holding = Gesture.Holding({
    pointerId,
    pressedAt,
    origin,
    target,
    maybePoint: Option.none(),
  })
  if (PressTarget.guards.Month(target)) {
    return stepTo(pressed.kind === 'touch' ? holding : Gesture.Idle())
  }
  return stepTo(
    pressed.kind === 'mouse'
      ? Gesture.Pressing({
          pointerId,
          kind: 'mouse',
          pressedAt,
          origin,
          target,
          maybePoint: Option.none(),
        })
      : holding,
    [locatePress(pressed)],
  )
}

/** A press on the grid. The lifted event is taken at once; a press anywhere else puts it down and
 *  starts afresh, unless it is a second finger, which is left alone. */
export const press = (
  gesture: Gesture,
  pressed: Press,
  target: PressTarget,
): GestureStep =>
  Option.getOrElse(pressLifted(gesture, pressed, target), () =>
    pressed.kind === 'touch' && isFingerDown(gesture)
      ? stepTo(gesture)
      : startPress(pressed, target),
  )

/** Where on the grid the press made at `pressedAt` landed. A mouse or pen press on the bottom edge of
 *  an event's block takes its end, to resize it. */
export const locate = (
  gesture: Gesture,
  pressedAt: number,
  maybePoint: Option.Option<GridPoint>,
): Gesture =>
  Gesture.matchOrElse(
    gesture,
    {
      Pressing: pressing =>
        pressing.pressedAt === pressedAt
          ? modifyFields(pressing, {
              maybePoint: () => maybePoint,
              target: target =>
                pressing.kind !== 'touch' &&
                PressTarget.guards.Event(target) &&
                Option.exists(maybePoint, point =>
                  isOnBottomEdge(target.grabbed, point),
                )
                  ? PressTarget.Event({ grabbed: target.grabbed, part: 'edge' })
                  : target,
            })
          : pressing,
      Holding: holding =>
        holding.pressedAt === pressedAt
          ? modifyFields(holding, { maybePoint: () => maybePoint })
          : holding,
    },
    other => other,
  )

/** How far up from a block's bottom a press takes its end: 0.375rem (6 px) of a grid 3rem an hour. */
const edgeMinutes = 7.5

/** Whether `point` is on the bottom edge of the block holding `grabbed`'s end, drawn at least
 *  `shortestBlockMinutes` tall. */
const isOnBottomEdge = (grabbed: Grabbed, point: GridPoint): boolean => {
  const bottom = Math.max(grabbed.end, grabbed.start + shortestBlockMinutes)
  const at = point.day * minutesPerDay + point.minute
  return at >= bottom - edgeMinutes && at <= bottom
}

/** Where a dragged event lands with the pointer at `point`, the grid holding `days` day columns. The
 *  start (or, by the edge, the end) snaps to 10 minutes once the pointer has moved half a step, so an
 *  event set at 09:05 stays there until it is really moved. A move keeps the length and at least 10
 *  minutes of the event on the grid; a resize stays in the day it was grabbed and keeps 10 minutes. */
const dragTo = (
  grabbed: Grabbed,
  part: EventPart,
  grabPoint: GridPoint,
  point: GridPoint,
  days: number,
): Readonly<{ start: number; end: number }> => {
  const snapped = (from: number, by: number): number =>
    Math.abs(by) < snapMinutes / 2
      ? from
      : Math.round((from + by) / snapMinutes) * snapMinutes
  const minutes = clampMinute(point.minute) - grabPoint.minute
  if (part === 'edge') {
    return {
      start: grabbed.start,
      end: Math.min(
        Math.max(snapped(grabbed.end, minutes), grabbed.start + snapMinutes),
        days * minutesPerDay,
      ),
    }
  }
  const day = Math.min(Math.max(point.day, 0), days - 1)
  const length = grabbed.end - grabbed.start
  const start = Math.min(
    Math.max(
      snapped(grabbed.start, (day - grabPoint.day) * minutesPerDay + minutes),
      snapMinutes - length,
    ),
    days * minutesPerDay - snapMinutes,
  )
  return { start, end: start + length }
}

/** A new event dragged out from the slot `anchor` to `minute`, in either direction. */
const createTo = (
  anchor: number,
  minute: number,
): Readonly<{ start: number; end: number }> => {
  const clamped = clampMinute(minute)
  return clamped >= anchor
    ? {
        start: anchor,
        end: Math.min(
          Math.max(
            anchor + snapMinutes,
            Math.ceil(clamped / snapMinutes) * snapMinutes,
          ),
          minutesPerDay,
        ),
      }
    : { start: snapDown(clamped), end: anchor + snapMinutes }
}

/** A drag follows the pointer to `maybePoint`; a finger dragging an event ticks on every step. */
const follow = (
  gesture: Gesture,
  pointer: ClientPoint,
  maybePoint: Option.Option<GridPoint>,
  days: number,
): GestureStep =>
  Gesture.matchOrElse(
    gesture,
    {
      Creating: (creating): GestureStep =>
        Option.match(maybePoint, {
          onNone: () => stepTo(creating),
          onSome: point => {
            const range = createTo(creating.anchor, point.minute)
            return stepTo(
              modifyFields(creating, {
                start: () => range.start,
                end: () => range.end,
                pointer: () => pointer,
              }),
            )
          },
        }),
      Dragging: (dragging): GestureStep =>
        Option.match(maybePoint, {
          onNone: () => stepTo(dragging),
          onSome: point => {
            const landing = dragTo(
              dragging.grabbed,
              dragging.part,
              dragging.grabPoint,
              point,
              days,
            )
            const moved = modifyFields(dragging, {
              start: () => landing.start,
              end: () => landing.end,
              pointer: () => pointer,
            })
            const isTouchStep =
              dragging.kind === 'touch' &&
              (landing.start !== dragging.start || landing.end !== dragging.end)
            return stepTo(moved, isTouchStep ? [TickHaptic()] : [])
          },
        }),
    },
    other => stepTo(other),
  )

/** A press that moved past the drag threshold: it creates from a slot, or drags an event. */
const startDrag = (
  pressing: typeof Gesture.Pressing.Type,
  pointer: ClientPoint,
  maybePoint: Option.Option<GridPoint>,
  days: number,
): GestureStep => {
  if (travelled(pressing.origin, pointer) <= dragThreshold) {
    return stepTo(pressing)
  }
  return Option.match(pressing.maybePoint, {
    onNone: () => stepTo(pressing),
    onSome: pressPoint =>
      PressTarget.match(pressing.target, {
        Slot: ({ day }) => {
          const anchor = Math.min(
            snapDown(clampMinute(pressPoint.minute)),
            minutesPerDay - snapMinutes,
          )
          return follow(
            Gesture.Creating({
              pointerId: pressing.pointerId,
              day,
              anchor,
              start: anchor,
              end: anchor + snapMinutes,
              pointer,
            }),
            pointer,
            maybePoint,
            days,
          )
        },
        Event: ({ grabbed, part }) =>
          follow(
            Gesture.Dragging({
              pointerId: pressing.pointerId,
              kind: pressing.kind,
              grabbed,
              part,
              grabPoint: pressPoint,
              start: grabbed.start,
              end: grabbed.end,
              origin: pressing.origin,
              pointer,
            }),
            pointer,
            maybePoint,
            days,
          ),
        Month: () => stepTo(Gesture.Idle()),
      }),
  })
}

/** A finger that drifts before the long press: sideways it swipes, otherwise the grid scrolls. */
const drift = (
  holding: typeof Gesture.Holding.Type,
  pointer: ClientPoint,
): GestureStep => {
  if (travelled(holding.origin, pointer) <= touchSlop) {
    return stepTo(holding)
  }
  return stepTo(
    Math.abs(pointer.x - holding.origin.x) >
      Math.abs(pointer.y - holding.origin.y)
      ? Gesture.Swiping({
          pointerId: holding.pointerId,
          origin: holding.origin,
        })
      : Gesture.Idle(),
  )
}

/** The followed pointer moved to `pointer`, over `maybePoint` on a grid of `days` day columns. */
export const move = (
  gesture: Gesture,
  pointerId: number,
  pointer: ClientPoint,
  maybePoint: Option.Option<GridPoint>,
  days: number,
): GestureStep => {
  if (!Option.contains(trackedPointer(gesture), pointerId)) {
    return stepTo(gesture)
  }
  return Gesture.matchOrElse(
    gesture,
    {
      Pressing: pressing => startDrag(pressing, pointer, maybePoint, days),
      Holding: holding => drift(holding, pointer),
    },
    other => follow(other, pointer, maybePoint, days),
  )
}

/** The grid scrolled under a drag: the pointer stood still over a new point. */
export const scroll = (
  gesture: Gesture,
  maybePoint: Option.Option<GridPoint>,
  days: number,
): GestureStep =>
  Option.match(draggingPointer(gesture), {
    onNone: () => stepTo(gesture),
    onSome: pointer => follow(gesture, pointer, maybePoint, days),
  })

/** A pointer let go at `pointer`. A click on a slot makes a draft there; a drag lets its new event or
 *  its event go; a far enough swipe changes the place. A finger lets a dragged event go and keeps it
 *  lifted. Any pointer let go while an event rests lifted puts it down. */
export const release = (
  gesture: Gesture,
  pointerId: number,
  pointer: ClientPoint,
): GestureStep => {
  if (Gesture.guards.Lifted(gesture)) {
    return stepTo(Gesture.Idle())
  }
  if (!Option.contains(trackedPointer(gesture), pointerId)) {
    return stepTo(gesture)
  }
  return Gesture.match<GestureStep>(gesture, {
    Idle: idle => stepTo(idle),
    Lifted: lifted => stepTo(lifted),
    Pressing: ({ kind, target, maybePoint }) =>
      PressTarget.match<GestureStep>(target, {
        Slot: ({ day }) =>
          Option.match(maybePoint, {
            onNone: () => stepTo(Gesture.Idle()),
            onSome: point =>
              following(Gesture.Idle(), draftAt(day, point.minute)),
          }),
        Event: ({ grabbed }) =>
          stepTo(
            kind === 'touch' ? Gesture.Lifted({ grabbed }) : Gesture.Idle(),
          ),
        Month: () => stepTo(Gesture.Idle()),
      }),
    Holding: () => stepTo(Gesture.Idle()),
    Swiping: ({ origin }) => {
      const sideways = pointer.x - origin.x
      const isSwipe =
        Math.abs(sideways) > swipeDistance &&
        Math.abs(sideways) > Math.abs(pointer.y - origin.y)
      return isSwipe
        ? following(
            Gesture.Idle(),
            Follow.Swipe({ direction: sideways < 0 ? 1 : -1 }),
          )
        : stepTo(Gesture.Idle())
    },
    Creating: ({ day, start, end }) =>
      following(
        Gesture.Idle(),
        Follow.OpenDraft({ day, start, minutes: end - start }),
      ),
    Dragging: ({ kind, grabbed, start, end }) => {
      const next =
        kind === 'touch'
          ? Gesture.Lifted({
              grabbed: modifyFields(grabbed, {
                start: () => start,
                end: () => end,
              }),
            })
          : Gesture.Idle()
      return start === grabbed.start && end === grabbed.end
        ? stepTo(next)
        : following(next, Follow.Drop({ grabbed, start, end }))
    },
  })
}

/** The browser took the pointer over to scroll, or Escape was pressed: whatever was under way stops
 *  and nothing is saved; an event a finger holds stays lifted where it was. */
export const cancel = (gesture: Gesture): Gesture =>
  Gesture.matchOrElse(
    gesture,
    {
      Dragging: (dragging): Gesture =>
        dragging.kind === 'touch'
          ? Gesture.Lifted({ grabbed: dragging.grabbed })
          : Gesture.Idle(),
      Pressing: (pressing): Gesture =>
        pressing.kind === 'touch' && PressTarget.guards.Event(pressing.target)
          ? Gesture.Lifted({ grabbed: pressing.target.grabbed })
          : Gesture.Idle(),
    },
    (): Gesture => Gesture.Idle(),
  )

/** The followed pointer was taken over by the browser. */
export const cancelPointer = (gesture: Gesture, pointerId: number): Gesture =>
  Option.contains(trackedPointer(gesture), pointerId)
    ? cancel(gesture)
    : gesture

/** A finger rested long enough on the press made at `pressedAt`: on a slot it makes a draft there, on
 *  an event it lifts it, ready to drag. */
export const longPress = (gesture: Gesture, pressedAt: number): GestureStep => {
  if (!Gesture.guards.Holding(gesture) || gesture.pressedAt !== pressedAt) {
    return stepTo(gesture)
  }
  return Option.match(gesture.maybePoint, {
    onNone: () => stepTo(Gesture.Idle()),
    onSome: point =>
      PressTarget.match<GestureStep>(gesture.target, {
        Slot: ({ day }) =>
          following(Gesture.Idle(), draftAt(day, point.minute), [TickHaptic()]),
        Event: ({ grabbed }) =>
          stepTo(
            Gesture.Dragging({
              pointerId: gesture.pointerId,
              kind: 'touch',
              grabbed,
              part: 'body',
              grabPoint: point,
              start: grabbed.start,
              end: grabbed.end,
              origin: gesture.origin,
              pointer: gesture.origin,
            }),
            [TickHaptic()],
          ),
        Month: () => stepTo(Gesture.Idle()),
      }),
  })
}
