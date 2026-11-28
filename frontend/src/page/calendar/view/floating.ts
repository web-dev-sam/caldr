import { Array } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'

import { cn } from '@/lib/utils'

import { type Occurrence } from '../../../backend'
import { Message } from '../message'
import { occurrenceName } from '../series'
import { minutesPerDay } from '../time'
import { checkStateLooks, checkStateOf } from './checkOff'
import {
  blockContentView,
  blockHeight,
  blockLayout,
  eventTextClass,
  oneLineBlockMinutes,
  percentOfDay,
  pressEvent,
} from './eventBlock'
import { type Floating, type TimeGridInputs } from './timeGridInputs'

type Segment = Readonly<{ day: number; startMinute: number; endMinute: number }>

/** A floating event's pieces, one per shown day it covers, in minutes of that day. */
const segmentsOf = (floating: Floating, days: number): ReadonlyArray<Segment> =>
  Array.filter(
    Array.map(Array.range(0, days - 1), day => {
      const midnight = day * minutesPerDay
      return {
        day,
        startMinute: Math.max(floating.start, midnight) - midnight,
        endMinute: Math.min(floating.end, midnight + minutesPerDay) - midnight,
      }
    }),
    segment => segment.endMinute > segment.startMinute,
  )

/** Events drawn away from their blocks, over the day columns. One layer for all days, so a piece
 *  carried to another day moves rather than being drawn anew under the finger holding it. */
export const floatingLayerView = (
  inputs: TimeGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const days = inputs.grid.days.length
  return h.div(
    [
      h.AriaHidden(true),
      h.Class('pointer-events-none absolute inset-y-0 right-0 left-14'),
    ],
    Array.flatMap(inputs.floating, floating =>
      Array.map(segmentsOf(floating, days), (segment, index) =>
        floatingBlockView(floating, segment, index, inputs, h),
      ),
    ),
  )
}

const raisedLook =
  'scale-[1.03] shadow-lg transition-[scale,box-shadow] duration-150 starting:scale-100 starting:shadow-none'

const floatingLooks: Readonly<Record<Floating['look'], string>> = {
  dragged: 'shadow-md opacity-90',
  carried: raisedLook,
  lifted: raisedLook,
  dropped: '',
}

/** Minutes since midnight of the day a minute from the first shown day's midnight falls in. */
const minuteOfDay = (minutes: number): number =>
  ((minutes % minutesPerDay) + minutesPerDay) % minutesPerDay

const percentOfDays = (day: number, days: number): string =>
  `${(day / days) * 100}%`

const floatingBlockView = (
  floating: Floating,
  segment: Segment,
  index: number,
  inputs: TimeGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const { occurrence, look } = floating
  const days = inputs.grid.days.length
  const minutes = segment.endMinute - segment.startMinute
  const isOneLine = minutes < oneLineBlockMinutes
  const isLifted = look === 'lifted'
  const holdsEnd =
    segment.day * minutesPerDay + segment.endMinute === floating.end
  const looks =
    checkStateLooks[checkStateOf(occurrence, inputs.isCompleted(occurrence))]
  return h.keyed('div')(
    `${occurrenceName(occurrence)}-floating-${index}`,
    [
      h.Class(
        cn(
          'absolute z-10 px-px pb-px',
          isLifted && 'pointer-events-auto touch-none',
        ),
      ),
      h.Style({
        top: percentOfDay(segment.startMinute),
        height: blockHeight(minutes),
        left: percentOfDays(segment.day, days),
        width: percentOfDays(1, days),
      }),
      pressEvent(occurrence, 'body', () => isLifted, h),
    ],
    [
      h.div(
        [
          h.Class(
            cn(
              eventTextClass,
              'rounded-md text-foreground',
              blockLayout(isOneLine),
              floatingLooks[look],
              looks.fill,
              occurrence.completable && 'pl-5',
            ),
          ),
          h.Style({
            backgroundColor: `var(--type-${inputs.colorOf(occurrence.typeId)})`,
          }),
        ],
        blockContentView(
          occurrence.title,
          minuteOfDay(floating.start),
          minuteOfDay(floating.end),
          isOneLine,
          false,
          looks.title,
          h,
        ),
      ),
      isLifted && holdsEnd ? liftedHandleView(occurrence, h) : h.empty,
    ],
  )
}

const isTouch = (pointerType: string): boolean => pointerType === 'touch'

/** The resize handle of a lifted event: a grip under its bottom edge, big enough for a finger. */
const liftedHandleView = (
  occurrence: Occurrence,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [
      h.Class(
        'absolute -bottom-3 left-1/2 flex h-6 w-12 -translate-x-1/2 touch-none items-center justify-center',
      ),
      pressEvent(occurrence, 'edge', isTouch, h),
    ],
    [h.span([h.Class('h-1.5 w-8 rounded-full bg-foreground/60 shadow-sm')])],
  )
