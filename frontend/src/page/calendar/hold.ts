import { Array, Option } from 'effect'

import { TickHaptic } from './command'
import * as Editor from './editor'
import {
  Follow,
  type GestureStep,
  following,
  slotStart,
  stepTo,
} from './gesture'
import { Gesture, type GridPoint, type Place, PressTarget } from './model'

/** A finger resting on the grid: the long press, and the hold that opens a day or a week once it has
 *  run its time. Steps of `Gesture`, like those in `./gesture`. */

// HOLD

/** How long a hold on a day or a week runs, its animation drawn, once the long press is recognised
 *  (400 ms in), before that place opens. */
export const holdOpenMillis = 300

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

/** A finger rested long enough on the press made at `pressedAt`, on a grid showing `days`. In the
 *  day view, on a slot it holds a new event of the default length there, which the finger can drag
 *  out and opens as a draft when it lifts. In the week view, on a slot or a day's header it starts
 *  opening that day; on the month, that week. On an event it lifts it, ready to drag. */
export const longPress = (
  gesture: Gesture,
  pressedAt: number,
  days: ReadonlyArray<string>,
): GestureStep => {
  if (!Gesture.guards.Holding(gesture) || gesture.pressedAt !== pressedAt) {
    return stepTo(gesture)
  }
  const opening = (place: Place): GestureStep =>
    stepTo(
      Gesture.Opening({
        pointerId: gesture.pointerId,
        pressedAt,
        origin: gesture.origin,
        place,
      }),
      [TickHaptic()],
    )
  const openingDay = (day: number): GestureStep =>
    Option.match(Array.get(days, day), {
      onNone: () => stepTo(Gesture.Idle()),
      onSome: date => opening({ view: 'day', date }),
    })
  const atPoint = (holdAt: (point: GridPoint) => GestureStep): GestureStep =>
    Option.match(gesture.maybePoint, {
      onNone: () => stepTo(Gesture.Idle()),
      onSome: holdAt,
    })
  return PressTarget.match<GestureStep>(gesture.target, {
    Slot: ({ day }) =>
      days.length > 1
        ? openingDay(day)
        : atPoint(point => holdNewEvent(gesture, day, point)),
    Event: ({ grabbed }) =>
      atPoint(point =>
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
      ),
    Header: ({ day }) => openingDay(day),
    Month: ({ week }) => opening({ view: 'week', date: week }),
  })
}

/** The hold made at `pressedAt` ran its whole time, the finger still: its place opens. */
export const holdOpen = (gesture: Gesture, pressedAt: number): GestureStep =>
  Gesture.guards.Opening(gesture) && gesture.pressedAt === pressedAt
    ? following(Gesture.Idle(), Follow.Open({ place: gesture.place }))
    : stepTo(gesture)
