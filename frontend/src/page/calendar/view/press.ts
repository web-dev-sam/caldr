import { Option } from 'effect'

import { type Press } from '../message'

/** A pointer-down as the grid's gestures read it: a finger, or the main button of a mouse or pen. The
 *  arguments are `OnPointerDown`'s. */
export const pressOf = (
  pointerType: string,
  button: number,
  timeStamp: number,
  clientX: number,
  clientY: number,
  pointerId: number,
): Option.Option<Press> =>
  pointerType === 'touch' || button === 0
    ? Option.some({
        pointerId,
        kind: pointerType === 'touch' ? 'touch' : 'mouse',
        pressedAt: timeStamp,
        clientX,
        clientY,
      })
    : Option.none()
