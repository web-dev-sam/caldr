import { Option } from 'effect'

import { type ClientPoint, Gesture } from './model'

/** What a gesture asks of the pointer it follows: which one, whether a finger is down or dragging,
 *  and where it drags; read by the gesture steps and by the page's listeners. */

/** Pixels a finger may drift during a long press or a hold; further, it scrolls or swipes. */
export const touchSlop = 8

export const travelled = (origin: ClientPoint, pointer: ClientPoint): number =>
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
    Opening: ({ pointerId }) => Option.some(pointerId),
  })

/** Whether a finger is down in a gesture already, so another finger is left alone. */
export const isFingerDown = (gesture: Gesture): boolean =>
  Gesture.isAnyOf(['Holding', 'Swiping', 'Opening'])(gesture) ||
  (Gesture.isAnyOf(['Pressing', 'Creating', 'Dragging'])(gesture) &&
    gesture.kind === 'touch')

/** Whether a finger drags out a new event or carries a lifted one, so the grid must not scroll. */
export const isFingerDragging = (gesture: Gesture): boolean =>
  Gesture.isAnyOf(['Creating', 'Dragging'])(gesture) && gesture.kind === 'touch'

/** The pointer a gesture follows while it drags something, for scrolling near the edges. A mouse or
 *  pen dragging out a new event counts at once; a finger holding one counts once it has left the
 *  slop, and a finger that lifted an event once it has moved: resting by an edge, it must not carry
 *  it off. */
export const draggingPointer = (gesture: Gesture): Option.Option<ClientPoint> =>
  Gesture.matchOrElse(
    gesture,
    {
      Creating: ({ isHeld, pointer }) =>
        isHeld ? Option.none() : Option.some(pointer),
      Dragging: ({ origin, pointer }) =>
        travelled(origin, pointer) > touchSlop
          ? Option.some(pointer)
          : Option.none(),
    },
    () => Option.none(),
  )
