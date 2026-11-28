import { Option } from 'effect'
import { type HtmlBuilder } from 'foldkit/html'

import { type Message, type Press } from '../message'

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

/** A finger's press, as `toMessage` makes of it; a mouse or pen pressing there starts nothing. */
export const onFingerPress = (
  h: HtmlBuilder<Message>,
  toMessage: (press: Press) => Message,
) =>
  h.OnPointerDown(
    (
      pointerType,
      button,
      _screenX,
      _screenY,
      timeStamp,
      clientX,
      clientY,
      pointerId,
    ) =>
      pointerType === 'touch'
        ? Option.map(
            pressOf(
              pointerType,
              button,
              timeStamp,
              clientX,
              clientY,
              pointerId,
            ),
            toMessage,
          )
        : Option.none(),
  )
