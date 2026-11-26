import { Array, Option } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'

import { cn } from '@/lib/utils'

import {
  type AllDayBar,
  type Color,
  type Occurrence,
  type TimeGrid,
  type TimedBlock,
} from '../../../backend'
import {
  eventElementId,
  gridHoursId,
  gridScrollerId,
  slotLayerId,
} from '../command'
import { Message } from '../message'
import {
  clockTime,
  dayOfMonth,
  minuteOf,
  minutesPerDay,
  weekdayName,
} from '../time'

// VIEW

/** An unsaved draft drawn where it will land: day column and minutes since that day's midnight. */
export type Draft = Readonly<{
  day: number
  startMinute: number
  endMinute: number
  title: string
}>

export type TimeGridInputs = Readonly<{
  grid: TimeGrid
  colorOf: (typeId: string) => Color
  maybeToday: Option.Option<string>
  /** Minutes since midnight on the home clock, drawn as the now-line in today's column. */
  nowMinute: number
  maybeDraft: Option.Option<Draft>
  /** The event open in the panel, marked on the grid. */
  maybeOpenEventId: Option.Option<string>
}>

const hourRem = 3

const percentOfDay = (minutes: number): string =>
  `${(minutes / minutesPerDay) * 100}%`

/** The day and week views: 24 hours of 24-hour labels down the side, a column per day, and the
 *  all-day lane above. Shared by both views; only the number of days differs. Pressing an empty slot
 *  creates a draft there (`PressedSlot`); the slot layer sits under the events, so a press on an event
 *  opens it instead. */
export const timeGridView = (
  inputs: TimeGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const columns = `3.5rem repeat(${inputs.grid.days.length}, minmax(0, 1fr))`
  return h.div(
    [
      h.Id(gridScrollerId),
      h.Class('relative min-h-0 flex-1 overflow-y-auto overscroll-contain'),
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
          h.Style({
            gridTemplateColumns: columns,
            height: `${24 * hourRem}rem`,
          }),
        ],
        [
          hourLabelsView(h),
          ...Array.map(inputs.grid.days, (date, day) =>
            dayColumnView(date, day, inputs, h),
          ),
        ],
      ),
    ],
  )
}

const dayHeaderView = (
  date: string,
  isToday: boolean,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [
      h.Class(
        'flex items-center justify-center gap-1.5 py-2 text-xs text-muted-foreground',
      ),
    ],
    [
      h.span([], [weekdayName(date)]),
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
): Html =>
  h.keyed('div')(
    bar.occurrence.eventId,
    [
      h.Role('listitem'),
      h.Class('min-w-0 px-0.5'),
      h.Style({
        gridColumn: `${bar.firstDay + 1} / span ${bar.days}`,
        gridRow: String(bar.row + 1),
      }),
    ],
    [
      eventButtonView(
        bar.occurrence,
        eventElementId(bar.occurrence.eventId, Option.none()),
        `${bar.occurrence.title}, all day`,
        'h-full w-full truncate px-1.5',
        [h.span([h.Class('truncate font-medium')], [bar.occurrence.title])],
        inputs,
        h,
      ),
    ],
  )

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
    [
      h.Class('relative border-l border-border'),
      h.Style({
        backgroundImage:
          'linear-gradient(to bottom, var(--border) 1px, transparent 1px)',
        backgroundSize: `100% ${hourRem}rem`,
      }),
    ],
    [
      h.div([
        h.Id(slotLayerId(date)),
        h.Class('absolute inset-0'),
        // NOTE: mouse and pen only: a finger touching down may be starting a scroll. Touch creates by
        // long-press, which comes with the touch gestures.
        h.OnPointerDown(
          (
            pointerType,
            button,
            _screenX,
            _screenY,
            _time,
            _clientX,
            clientY,
          ) =>
            pointerType !== 'touch' && button === 0
              ? Option.some(Message.PressedSlot({ date, clientY }))
              : Option.none(),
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

/** Blocks are drawn at least this tall, the length Rust's overlap rule gives a shorter event. */
const shortestBlockMinutes = 20

/** Below this a block has room for one line: its title and start time side by side. */
const oneLineBlockMinutes = 40

const blockHeight = (minutes: number): string =>
  percentOfDay(Math.max(minutes, shortestBlockMinutes))

const timedBlockView = (
  block: TimedBlock,
  inputs: TimeGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const { occurrence } = block
  const width = 100 / block.columns
  const start = clockTime(minuteOf(occurrence.start))
  const times = `${start}–${clockTime(minuteOf(occurrence.end))}`
  const minutes = block.endMinute - block.startMinute
  const isOneLine = minutes < oneLineBlockMinutes
  return h.keyed('div')(
    `${occurrence.eventId}-${block.day}`,
    [
      h.Role('listitem'),
      h.Class('pointer-events-auto absolute px-px pb-px'),
      h.Style({
        top: percentOfDay(block.startMinute),
        height: blockHeight(minutes),
        left: `${block.column * width}%`,
        width: `${width}%`,
      }),
    ],
    [
      eventButtonView(
        occurrence,
        eventElementId(occurrence.eventId, Option.some(block.day)),
        `${occurrence.title}, ${times}`,
        isOneLine
          ? 'flex h-full w-full items-start overflow-hidden whitespace-nowrap px-1.5 py-0.5'
          : 'flex h-full w-full flex-wrap content-start gap-x-1.5 overflow-hidden px-1.5 py-0.5',
        isOneLine
          ? [
              h.span(
                [h.Class('truncate')],
                [
                  h.span([h.Class('font-medium')], [occurrence.title]),
                  h.span(
                    [h.Class('tabular-nums text-foreground/70')],
                    [` · ${start}`],
                  ),
                ],
              ),
            ]
          : [
              h.span([h.Class('truncate font-medium')], [occurrence.title]),
              h.span([h.Class('tabular-nums text-foreground/70')], [times]),
            ],
        inputs,
        h,
      ),
    ],
  )
}

/** An event as a borderless, low-saturation fill in its type's colour; pressing it opens the panel. */
const eventButtonView = (
  occurrence: Occurrence,
  elementId: string,
  label: string,
  className: string,
  content: ReadonlyArray<Html>,
  inputs: TimeGridInputs,
  h: HtmlBuilder<Message>,
): Html =>
  h.button(
    [
      h.Id(elementId),
      h.Type('button'),
      h.AriaLabel(label),
      h.Class(
        cn(
          'rounded-md text-left text-xs leading-tight text-foreground outline-none hover:brightness-[0.97] focus-visible:ring-2 focus-visible:ring-ring dark:hover:brightness-110',
          Option.contains(inputs.maybeOpenEventId, occurrence.eventId) &&
            'ring-2 ring-primary',
          className,
        ),
      ),
      h.Style({
        backgroundColor: `var(--type-${inputs.colorOf(occurrence.typeId)})`,
      }),
      h.OnClick(Message.ClickedEvent({ occurrence, elementId })),
    ],
    content,
  )

const draftView = (draft: Draft, h: HtmlBuilder<Message>): Html =>
  h.div(
    [
      h.AriaHidden(true),
      h.Class(
        'pointer-events-none absolute inset-x-px overflow-hidden rounded-md bg-primary/20 px-1.5 py-0.5 text-xs leading-tight font-medium',
      ),
      h.Style({
        top: percentOfDay(draft.startMinute),
        height: blockHeight(draft.endMinute - draft.startMinute),
      }),
    ],
    [draft.title === '' ? 'New event' : draft.title],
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
