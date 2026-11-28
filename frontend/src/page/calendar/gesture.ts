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
import {
  draggingPointer,
  isFingerDown,
  touchSlop,
  trackedPointer,
  travelled,
} from './pointer'
import {
  clampMinute,
  createTo,
  dragTo,
  isOnBottomEdge,
  snapDown,
  snapMinutes,
} from './snap'
import { minutesPerDay } from './time'

/** Pressing, dragging, long-pressing and swiping on the grid, as pure steps from one `Gesture` to the
 *  next. The page carries out what a step asks for beyond the gesture itself (`Follow`). */

// GESTURE

/** What a finished gesture asks of the page: a draft in the panel (`start` minutes into day column
 *  `day`, `minutes` long), the next (`1`) or previous (`-1`) place, a dragged event saved, or the
 *  panel put away by a finger's tap on an empty slot. */
export const Follow = defineTaggedUnion({
  OpenDraft: {
    day: Schema.Number,
    start: Schema.Number,
    minutes: Schema.Number,
  },
  Swipe: { direction: Schema.Literals([-1, 1]) },
  Drop: { grabbed: Grabbed, start: Schema.Number, end: Schema.Number },
  ClosePanel: {},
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

/** Pixels sideways a swipe travels to change the place. */
const swipeDistance = 60

/** The start of the 10 minutes `minute` falls in, by 23:50. */
const slotStart = (minute: number): number =>
  Math.min(snapDown(clampMinute(minute)), minutesPerDay - snapMinutes)

/** A draft of the default length in the 10 minutes `minute` falls in, starting by 23:50. */
const draftAt = (day: number, minute: number): Follow =>
  Follow.OpenDraft({
    day,
    start: slotStart(minute),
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

/** A new event dragged out to the pointer, over `maybePoint`. A finger's long press keeps the default
 *  length until the finger first leaves the slop, then ticks on every step. */
const trackCreating = (
  creating: typeof Gesture.Creating.Type,
  pointer: ClientPoint,
  maybePoint: Option.Option<GridPoint>,
): GestureStep => {
  if (creating.isHeld && travelled(creating.origin, pointer) <= touchSlop) {
    return stepTo(creating)
  }
  const isTouch = creating.kind === 'touch'
  return Option.match(maybePoint, {
    onNone: () =>
      stepTo(
        creating.isHeld
          ? modifyFields(creating, { isHeld: () => false })
          : creating,
      ),
    onSome: point => {
      const range = createTo(creating.anchor, point.minute)
      const isTouchStep =
        isTouch &&
        (range.start !== creating.start || range.end !== creating.end)
      return stepTo(
        modifyFields(creating, {
          start: () => range.start,
          end: () => range.end,
          isHeld: () => false,
          pointer: () => pointer,
        }),
        isTouchStep ? [TickHaptic()] : [],
      )
    },
  })
}

/** A dragged event carried to the pointer, over `maybePoint`; a finger ticks on every step. */
const trackDragging = (
  dragging: typeof Gesture.Dragging.Type,
  pointer: ClientPoint,
  maybePoint: Option.Option<GridPoint>,
  days: number,
): GestureStep =>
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
  })

/** A drag tracks the pointer to `maybePoint`; other gestures stay as they are. */
const trackPointer = (
  gesture: Gesture,
  pointer: ClientPoint,
  maybePoint: Option.Option<GridPoint>,
  days: number,
): GestureStep =>
  Gesture.matchOrElse(
    gesture,
    {
      Creating: creating => trackCreating(creating, pointer, maybePoint),
      Dragging: dragging => trackDragging(dragging, pointer, maybePoint, days),
    },
    other => stepTo(other),
  )

/** A press on a slot in column `day` that became a drag: a new event from the press's 10 minutes. */
const startCreating = (
  pressing: typeof Gesture.Pressing.Type,
  day: number,
  pressPoint: GridPoint,
  pointer: ClientPoint,
): typeof Gesture.Creating.Type => {
  const anchor = slotStart(pressPoint.minute)
  return Gesture.Creating({
    pointerId: pressing.pointerId,
    kind: pressing.kind,
    day,
    anchor,
    start: anchor,
    end: anchor + snapMinutes,
    isHeld: false,
    origin: pressing.origin,
    pointer,
  })
}

/** A finger's long press on a slot in column `day`: a new event of the default length from the 10
 *  minutes `point` falls in, held until the finger drags it out or lets go. */
const holdNewEvent = (
  holding: typeof Gesture.Holding.Type,
  day: number,
  point: GridPoint,
): GestureStep => {
  const anchor = slotStart(point.minute)
  return stepTo(
    Gesture.Creating({
      pointerId: holding.pointerId,
      kind: 'touch',
      day,
      anchor,
      start: anchor,
      end: anchor + Editor.newEventMinutes,
      isHeld: true,
      origin: holding.origin,
      pointer: holding.origin,
    }),
    [TickHaptic()],
  )
}

/** A press on an event that became a drag: the event, grabbed at `pressPoint`. */
const startDragging = (
  pressing: typeof Gesture.Pressing.Type,
  grabbed: Grabbed,
  part: EventPart,
  pressPoint: GridPoint,
  pointer: ClientPoint,
): typeof Gesture.Dragging.Type =>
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
  })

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
        Slot: ({ day }) =>
          trackCreating(
            startCreating(pressing, day, pressPoint, pointer),
            pointer,
            maybePoint,
          ),
        Event: ({ grabbed, part }) =>
          trackDragging(
            startDragging(pressing, grabbed, part, pressPoint, pointer),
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
    other => trackPointer(other, pointer, maybePoint, days),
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
    onSome: pointer => trackPointer(gesture, pointer, maybePoint, days),
  })

/** A press let go before it dragged: on a slot it makes a draft there; a finger lifts an event. */
const releasePressing = ({
  kind,
  target,
  maybePoint,
}: typeof Gesture.Pressing.Type): GestureStep =>
  PressTarget.match<GestureStep>(target, {
    Slot: ({ day }) =>
      Option.match(maybePoint, {
        onNone: () => stepTo(Gesture.Idle()),
        onSome: point => following(Gesture.Idle(), draftAt(day, point.minute)),
      }),
    Event: ({ grabbed }) =>
      stepTo(kind === 'touch' ? Gesture.Lifted({ grabbed }) : Gesture.Idle()),
    Month: () => stepTo(Gesture.Idle()),
  })

/** A swipe let go at `pointer`: far enough sideways, it changes the place. */
const releaseSwiping = (
  { origin }: typeof Gesture.Swiping.Type,
  pointer: ClientPoint,
): GestureStep => {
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
}

/** A dragged event let go: dropped if it moved; a finger keeps it lifted where it is. */
const releaseDragging = ({
  kind,
  grabbed,
  start,
  end,
}: typeof Gesture.Dragging.Type): GestureStep => {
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
}

/** A pointer let go at `pointer`. A click on a slot makes a draft there, a finger's tap there puts the
 *  panel away; a drag lets its new event or its event go; a far enough swipe changes the place. A
 *  finger lets a dragged event go and keeps it lifted. Any pointer let go while an event rests lifted
 *  puts it down. */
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
    Pressing: releasePressing,
    Holding: ({ target }) =>
      PressTarget.guards.Slot(target)
        ? following(Gesture.Idle(), Follow.ClosePanel())
        : stepTo(Gesture.Idle()),
    Swiping: swiping => releaseSwiping(swiping, pointer),
    Creating: ({ day, start, end }) =>
      following(
        Gesture.Idle(),
        Follow.OpenDraft({ day, start, minutes: end - start }),
      ),
    Dragging: releaseDragging,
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

/** A finger rested long enough on the press made at `pressedAt`: on a slot it holds a new event of the
 *  default length there, which the finger can drag out and opens as a draft when it lifts; on an event
 *  it lifts it, ready to drag. */
export const longPress = (gesture: Gesture, pressedAt: number): GestureStep => {
  if (!Gesture.guards.Holding(gesture) || gesture.pressedAt !== pressedAt) {
    return stepTo(gesture)
  }
  return Option.match(gesture.maybePoint, {
    onNone: () => stepTo(Gesture.Idle()),
    onSome: point =>
      PressTarget.match<GestureStep>(gesture.target, {
        Slot: ({ day }) => holdNewEvent(gesture, day, point),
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
