import { Option, Stream } from 'effect'
import { Dom } from 'foldkit'

import { clockTime } from './clockTime'
import { clockMinuteOf, minuteCountOf } from './timeText'

/** One notch of the mouse wheel over a time or minutes field: down is later or longer (`1`), up
 *  earlier or shorter (`-1`); with Shift held, an hour instead of a few minutes. */
export type WheelStep = Readonly<{ direction: 1 | -1; isHour: boolean }>

/** The minutes a plain notch moves a field that takes any minute. */
export const notchMinutes = 10

const lastMinute = 24 * 60 - 1

/** `minute` a step on or back: to the next multiple of `grain` minutes that way, or an hour, keeping
 *  the minutes ("09:05" goes to "09:10" in tens, or with Shift to "10:05"). */
const stepped = (
  minute: number,
  { direction, isHour }: WheelStep,
  grain: number,
): number =>
  isHour
    ? minute + direction * 60
    : direction === 1
      ? (Math.floor(minute / grain) + 1) * grain
      : (Math.ceil(minute / grain) - 1) * grain

/** A time as typed one step on or back, a plain notch to the next multiple of `grain` minutes, as
 *  `HH:MM`; none past either end of the day, or for text that is no time (Rust says what is wrong
 *  with it on save). */
export const stepClockTime = (
  text: string,
  step: WheelStep,
  grain: number,
): Option.Option<string> =>
  clockMinuteOf(text).pipe(
    Option.map(minute => stepped(minute, step, grain)),
    Option.filter(minute => minute >= 0 && minute <= lastMinute),
    Option.map(clockTime),
  )

/** A number of minutes as typed one step on or back, a plain notch to the next multiple of
 *  `notchMinutes`; none below `least`, or for text that is no whole number. */
export const stepMinuteCount = (
  text: string,
  step: WheelStep,
  least: number,
): Option.Option<string> =>
  minuteCountOf(text).pipe(
    Option.map(minutes => stepped(minutes, step, notchMinutes)),
    Option.filter(minutes => minutes >= least),
    Option.map(String),
  )

/** A notch of a plain or Shift-held wheel, vertical or (Shift turns some wheels sideways) horizontal.
 *  Ctrl, Alt and Meta belong to the system, which zooms with Ctrl. */
const wheelStepOf = (event: WheelEvent): Option.Option<WheelStep> => {
  const delta = event.deltaY !== 0 ? event.deltaY : event.deltaX
  return event.ctrlKey || event.altKey || event.metaKey || delta === 0
    ? Option.none()
    : Option.some({ direction: delta > 0 ? 1 : -1, isHour: event.shiftKey })
}

/** The wheel turned over one of the fields `fields` names by id: what that field makes of its text
 *  and the step. The page never scrolls under those fields, even when their text has no step. */
export const wheelSteps = <M>(
  fields: Readonly<{
    [id: string]: (text: string, step: WheelStep) => Option.Option<M>
  }>,
): Stream.Stream<M> =>
  Dom.streamFromEventFilterMapPreventDefault({
    target: document,
    type: 'wheel',
    filterMapEvent: event => {
      const target = event.target
      return target instanceof HTMLInputElement
        ? Option.flatMap(Option.fromNullishOr(fields[target.id]), toMessage =>
            Option.map(wheelStepOf(event), step =>
              toMessage(target.value, step),
            ),
          )
        : Option.none()
    },
  }).pipe(
    Stream.filter(Option.isSome),
    Stream.map(({ value }) => value),
  )
