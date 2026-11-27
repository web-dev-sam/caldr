import { Array, Option } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'

import { cn } from '@/lib/utils'

import { type AllDayBar } from '../../../backend'
import {
  eventElementId,
  gridHoursId,
  gridScrollerId,
  slotDayAttribute,
  slotLayerId,
} from '../command'
import { Message } from '../message'
import { occurrenceName } from '../series'
import { clockTime, dayOfMonth, weekdayName } from '../time'
import { checkBoxView, checkStateLooks, checkStateOf } from './checkOff'
import {
  blockHeight,
  eventButtonView,
  percentOfDay,
  timedBlockView,
} from './eventBlock'
import { floatingLayerView } from './floating'
import { pressOf } from './press'
import { type Draft, type TimeGridInputs } from './timeGridInputs'

// VIEW

const hourRem = 3

/** The column of hour labels down the side. */
const labelsWidth = '3.5rem'

/** The day and week views: 24 hours of 24-hour labels down the side, a column per day, and the
 *  all-day lane above. Shared by both views; only the number of days differs. Presses on an empty slot
 *  (`PressedSlot`) and on an event (`PressedEvent`) start the gestures; the slot layer sits under the
 *  events. The grid scrolls vertically by touch, and leaves sideways swipes and text selection alone. */
export const timeGridView = (
  inputs: TimeGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const columns = `${labelsWidth} repeat(${inputs.grid.days.length}, minmax(0, 1fr))`
  return h.div(
    [
      h.Id(gridScrollerId),
      h.Class(
        cn(
          'relative min-h-0 flex-1 touch-pan-y overflow-y-auto overscroll-contain select-none',
          Option.match(inputs.maybeDragCursor, {
            onNone: () => '',
            onSome: cursor =>
              cursor === 'grabbing' ? 'cursor-grabbing' : 'cursor-ns-resize',
          }),
        ),
      ),
    ],
    [
      h.div(
        [
          h.Class(
            'sticky top-0 z-20 bg-background shadow-[0_1px_0_var(--border)]',
          ),
        ],
        [
          h.div(
            [h.Class('grid'), h.Style({ gridTemplateColumns: columns })],
            [
              h.div([]),
              ...Array.map(inputs.grid.days, date =>
                dayHeaderView(
                  date,
                  Option.contains(inputs.maybeToday, date),
                  inputs.grid.days.length > 1
                    ? narrowWeekdayClass(inputs.isPanelOpen)
                    : '',
                  h,
                ),
              ),
            ],
          ),
          inputs.grid.allDayRows > 0
            ? allDayLaneView(inputs, columns, h)
            : h.empty,
        ],
      ),
      h.div(
        [
          h.Id(gridHoursId),
          h.Class('relative grid'),
          // NOTE: one gradient draws every hour line across the day columns, past the labels.
          h.Style({
            gridTemplateColumns: columns,
            height: `${24 * hourRem}rem`,
            backgroundImage:
              'linear-gradient(to bottom, var(--border) 1px, transparent 1px)',
            backgroundSize: `calc(100% - ${labelsWidth}) ${hourRem}rem`,
            backgroundPosition: 'right top',
            backgroundRepeat: 'repeat-y',
          }),
        ],
        [
          hourLabelsView(h),
          ...Array.map(inputs.grid.days, (date, day) =>
            dayColumnView(date, day, inputs, h),
          ),
          floatingLayerView(inputs, h),
        ],
      ),
    ],
  )
}

/** Where a week's columns get too narrow (under 4rem) for the weekday beside the number: below 504 px
 *  with no sidebar, and from `sm` up beside the sidebar (240 px) to 768 px, or beside the open panel
 *  (320 px, the sidebar a drawer) to 824 px. */
const narrowWeekdayClass = (isPanelOpen: boolean): string =>
  isPanelOpen
    ? 'max-[504px]:sr-only sm:max-[824px]:sr-only'
    : 'max-[504px]:sr-only sm:max-md:sr-only'

// NOTE: a column too narrow for the weekday beside the number shows the number alone; the weekday
// stays for screen readers.
const dayHeaderView = (
  date: string,
  isToday: boolean,
  weekdayClass: string,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [h.Class('min-w-0')],
    [
      h.div(
        [
          h.Class(
            'flex items-center justify-center gap-1.5 py-2 text-xs text-muted-foreground',
          ),
        ],
        [
          h.span([h.Class(weekdayClass)], [weekdayName(date)]),
          h.span(
            [
              h.Class(
                cn(
                  'grid size-6 place-items-center rounded-full text-sm font-medium',
                  isToday
                    ? 'bg-primary text-primary-foreground'
                    : 'text-foreground',
                ),
              ),
              ...(isToday ? [h.AriaCurrent('date')] : []),
            ],
            [String(dayOfMonth(date))],
          ),
        ],
      ),
    ],
  )

const allDayLaneView = (
  inputs: TimeGridInputs,
  columns: string,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [h.Class('grid pb-1'), h.Style({ gridTemplateColumns: columns })],
    [
      h.div(
        [
          h.Class(
            'pr-2 pt-0.5 text-right text-[0.625rem] text-muted-foreground',
          ),
        ],
        ['all day'],
      ),
      h.div(
        [
          h.Role('list'),
          h.AriaLabel('All-day events'),
          h.Class('grid gap-y-0.5'),
          h.Style({
            gridColumn: `2 / span ${inputs.grid.days.length}`,
            gridTemplateColumns: `repeat(${inputs.grid.days.length}, minmax(0, 1fr))`,
            gridTemplateRows: `repeat(${inputs.grid.allDayRows}, 1.375rem)`,
          }),
        ],
        Array.map(inputs.grid.allDay, bar => allDayBarView(bar, inputs, h)),
      ),
    ],
  )

const allDayBarView = (
  bar: AllDayBar,
  inputs: TimeGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const { occurrence } = bar
  const isCompleted = inputs.isCompleted(occurrence)
  const looks = checkStateLooks[checkStateOf(occurrence, isCompleted)]
  return h.keyed('div')(
    occurrenceName(occurrence),
    [
      h.Role('listitem'),
      h.Class('relative flex min-w-0 px-0.5'),
      h.Style({
        gridColumn: `${bar.firstDay + 1} / span ${bar.days}`,
        gridRow: String(bar.row + 1),
      }),
    ],
    [
      eventButtonView(
        occurrence,
        eventElementId(occurrence, Option.none()),
        `${occurrence.title}, all day`,
        'h-full w-full truncate px-1.5',
        [
          h.span(
            [h.Class(cn('truncate font-medium', looks.title))],
            [occurrence.title],
          ),
        ],
        false,
        inputs,
        h,
      ),
      occurrence.completable
        ? checkBoxView(
            occurrence,
            isCompleted,
            inputs.colorOf(occurrence.typeId),
            'inset-y-0 left-2 my-auto size-3',
            h,
          )
        : h.empty,
    ],
  )
}

const hourLabelsView = (h: HtmlBuilder<Message>): Html =>
  h.div(
    [h.AriaHidden(true), h.Class('relative')],
    Array.map(Array.range(1, 23), hour =>
      h.span(
        [
          h.Class(
            'absolute right-2 -translate-y-1/2 text-[0.625rem] tabular-nums text-muted-foreground',
          ),
          h.Style({ top: percentOfDay(hour * 60) }),
        ],
        [clockTime(hour * 60)],
      ),
    ),
  )

const dayColumnView = (
  date: string,
  day: number,
  inputs: TimeGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const isToday = Option.contains(inputs.maybeToday, date)
  const blocks = Array.filter(inputs.grid.timed, block => block.day === day)
  return h.div(
    [h.Class('relative border-l border-border')],
    [
      h.div([
        h.Id(slotLayerId(date)),
        h.DataAttribute(slotDayAttribute, String(day)),
        h.Class('absolute inset-0'),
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
            Option.map(
              pressOf(
                pointerType,
                button,
                timeStamp,
                clientX,
                clientY,
                pointerId,
              ),
              press => Message.PressedSlot({ press, day }),
            ),
        ),
      ]),
      // NOTE: the list lets presses through to the slot layer under it; only its events take them.
      h.div(
        [
          h.Role('list'),
          h.AriaLabel(`Events on ${weekdayName(date)} ${dayOfMonth(date)}`),
          h.Class('pointer-events-none absolute inset-0'),
        ],
        Array.map(blocks, block => timedBlockView(block, inputs, h)),
      ),
      Option.match(
        Option.filter(inputs.maybeDraft, draft => draft.day === day),
        {
          onNone: () => h.empty,
          onSome: draft => draftView(draft, h),
        },
      ),
      isToday ? nowLineView(inputs.nowMinute, h) : h.empty,
    ],
  )
}

/** The new event a press or a drag is making, with its times. */
const draftView = (draft: Draft, h: HtmlBuilder<Message>): Html =>
  h.div(
    [
      h.AriaHidden(true),
      h.Class(
        'pointer-events-none absolute inset-x-px flex flex-wrap content-start gap-x-1.5 overflow-hidden rounded-md bg-primary/20 px-1.5 py-0.5 text-xs leading-tight',
      ),
      h.Style({
        top: percentOfDay(draft.startMinute),
        height: blockHeight(draft.endMinute - draft.startMinute),
      }),
    ],
    [
      h.span(
        [h.Class('truncate font-medium')],
        [draft.title === '' ? 'New event' : draft.title],
      ),
      h.span(
        [h.Class('tabular-nums text-foreground/70')],
        [`${clockTime(draft.startMinute)}–${clockTime(draft.endMinute)}`],
      ),
    ],
  )

const nowLineView = (minute: number, h: HtmlBuilder<Message>): Html =>
  h.div(
    [
      h.AriaHidden(true),
      h.Class('pointer-events-none absolute inset-x-0 z-10 h-0.5 bg-primary'),
      h.Style({ top: percentOfDay(minute) }),
    ],
    [
      h.span([
        h.Class('absolute -top-[3px] -left-1 size-2 rounded-full bg-primary'),
      ]),
    ],
  )
