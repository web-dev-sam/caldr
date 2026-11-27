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
  slotDayAttribute,
  slotLayerId,
} from '../command'
import { Message } from '../message'
import { type EventPart } from '../model'
import { isSameOccurrence, occurrenceName } from '../series'
import {
  clockTime,
  dayOfMonth,
  minuteOf,
  minutesFrom,
  minutesPerDay,
  shortestBlockMinutes,
  weekdayName,
} from '../time'
import {
  checkBoxView,
  checkStateLabels,
  checkStateLooks,
  checkStateOf,
} from './checkOff'
import { pressOf } from './press'

// VIEW

/** An unsaved draft drawn where it will land: day column and minutes since that day's midnight. */
export type Draft = Readonly<{
  day: number
  startMinute: number
  endMinute: number
  title: string
}>

/** An event drawn away from its blocks, `start` to `end` minutes from the first shown day's midnight:
 *  dragged by a mouse or pen, carried by a finger, resting lifted (it takes presses and shows its
 *  resize handle), or dropped and on its way to Rust. Its blocks stay, hidden, for the press that
 *  picked it up. */
export type Floating = Readonly<{
  occurrence: Occurrence
  start: number
  end: number
  look: 'dragged' | 'carried' | 'lifted' | 'dropped'
}>

export type TimeGridInputs = Readonly<{
  grid: TimeGrid
  colorOf: (typeId: string) => Color
  /** Whether an occurrence shows checked off, a check-off on its way included. */
  isCompleted: (occurrence: Occurrence) => boolean
  maybeToday: Option.Option<string>
  /** Minutes since midnight on the home clock, drawn as the now-line in today's column. */
  nowMinute: number
  maybeDraft: Option.Option<Draft>
  /** The occurrence open in the panel, marked on the grid. */
  maybeOpenOccurrence: Option.Option<Occurrence>
  floating: ReadonlyArray<Floating>
  /** The pointer while a mouse or pen drags: moving an event, or setting a time. */
  maybeDragCursor: Option.Option<'grabbing' | 'resize'>
  /** Whether the editor panel sits beside the grid, narrowing its columns on a wide window. */
  isPanelOpen: boolean
}>

const hourRem = 3

/** The column of hour labels down the side. */
const labelsWidth = '3.5rem'

const percentOfDay = (minutes: number): string =>
  `${(minutes / minutesPerDay) * 100}%`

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

/** The bottom edge of a block holding its event's end, under a mouse or pen: a resize cursor and, on
 *  hover, a grip, drawn by the block's own pseudo-elements. A press there resizes (see `locate`); a
 *  finger resizes only a lifted event, by its handle. */
const bottomEdgeLook =
  'relative before:absolute before:inset-x-1 before:bottom-0 before:h-1.5 pointer-fine:before:cursor-ns-resize after:absolute after:inset-x-0 after:bottom-0.5 after:mx-auto after:h-0.5 after:w-6 after:rounded-full pointer-fine:hover:after:bg-foreground/40'

/** Below this a block has room for one line: its title and start time side by side. */
const oneLineBlockMinutes = 40

const blockHeight = (minutes: number): string =>
  percentOfDay(Math.max(minutes, shortestBlockMinutes))

const percentOfDays = (day: number, days: number): string =>
  `${(day / days) * 100}%`

/** A block's title and times: side by side on one line in a short block, else wrapped. A week's block
 *  sharing its day with others, or narrowed by the panel beside the grid (`isStartOnly`), has no room
 *  for both times: it shows the start alone. */
const blockContentView = (
  title: string,
  startMinute: number,
  endMinute: number,
  isOneLine: boolean,
  isStartOnly: boolean,
  titleLook: string,
  h: HtmlBuilder<Message>,
): ReadonlyArray<Html> => {
  const start = clockTime(startMinute)
  return isOneLine
    ? [
        h.span(
          [h.Class('truncate')],
          [
            h.span([h.Class(cn('font-medium', titleLook))], [title]),
            h.span(
              [h.Class('tabular-nums text-foreground/70')],
              [` · ${start}`],
            ),
          ],
        ),
      ]
    : [
        h.span(
          [h.Class(cn('max-w-full truncate font-medium', titleLook))],
          [title],
        ),
        // NOTE: the times stay one piece: where they don't fit beside the title they go under it
        // whole, never broken at the dash.
        h.span(
          [h.Class('max-w-full truncate tabular-nums text-foreground/70')],
          [isStartOnly ? start : `${start}–${clockTime(endMinute)}`],
        ),
      ]
}

const blockLayout = (isOneLine: boolean): string =>
  isOneLine
    ? 'flex h-full w-full items-start overflow-hidden whitespace-nowrap px-1.5 py-0.5'
    : 'flex h-full w-full flex-wrap content-start gap-x-1.5 overflow-hidden px-1.5 py-0.5'

/** A press on an event, or on its bottom edge, as a gesture's start. */
const pressEvent = (
  occurrence: Occurrence,
  part: EventPart,
  isAllowed: (pointerType: string) => boolean,
  h: HtmlBuilder<Message>,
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
      isAllowed(pointerType)
        ? Option.map(
            pressOf(
              pointerType,
              button,
              timeStamp,
              clientX,
              clientY,
              pointerId,
            ),
            press => Message.PressedEvent({ press, occurrence, part }),
          )
        : Option.none(),
  )

const isTouch = (pointerType: string): boolean => pointerType === 'touch'

// NOTE: a block that is drawn away (see `Floating`) stays, see-through and out of the pointer's way,
// so the finger that lifted it keeps its target and a screen reader still finds the event in the list.
// An event that runs over several days has its checkbox on its first piece shown.
const timedBlockView = (
  block: TimedBlock,
  inputs: TimeGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const { occurrence } = block
  const width = 100 / block.columns
  const times = `${clockTime(minuteOf(occurrence.start))}–${clockTime(minuteOf(occurrence.end))}`
  const minutes = block.endMinute - block.startMinute
  const isOneLine = minutes < oneLineBlockMinutes
  const holdsEnd = Option.exists(
    Array.head(inputs.grid.days),
    firstDay =>
      minutesFrom(firstDay, occurrence.end) ===
      block.day * minutesPerDay + block.endMinute,
  )
  const holdsFirstPiece = Option.exists(
    Array.head(inputs.grid.days),
    firstDay =>
      Math.max(minutesFrom(firstDay, occurrence.start), 0) ===
      block.day * minutesPerDay + block.startMinute,
  )
  const isCompleted = inputs.isCompleted(occurrence)
  const looks = checkStateLooks[checkStateOf(occurrence, isCompleted)]
  return h.keyed('div')(
    `${occurrenceName(occurrence)}-${block.day}`,
    [
      h.Role('listitem'),
      h.Class(
        cn(
          'group pointer-events-auto absolute px-px pb-px',
          Array.some(inputs.floating, floating =>
            isSameOccurrence(floating.occurrence, occurrence),
          ) && 'pointer-events-none opacity-0',
        ),
      ),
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
        eventElementId(occurrence, Option.some(block.day)),
        `${occurrence.title}, ${times}`,
        cn(blockLayout(isOneLine), holdsEnd && bottomEdgeLook),
        blockContentView(
          occurrence.title,
          minuteOf(occurrence.start),
          minuteOf(occurrence.end),
          isOneLine,
          inputs.grid.days.length > 1 &&
            (block.columns > 1 || inputs.isPanelOpen),
          looks.title,
          h,
        ),
        true,
        inputs,
        h,
      ),
      occurrence.completable && holdsFirstPiece
        ? checkBoxView(
            occurrence,
            isCompleted,
            inputs.colorOf(occurrence.typeId),
            'top-1 left-1.5 size-3',
            h,
          )
        : h.empty,
    ],
  )
}

/** An event as a borderless, low-saturation fill in its type's colour; pressing it opens the panel,
 *  and Backspace or Delete on it deletes it. A timed event's block (`isMovable`) also starts a drag. */
const eventButtonView = (
  occurrence: Occurrence,
  elementId: string,
  label: string,
  className: string,
  content: ReadonlyArray<Html>,
  isMovable: boolean,
  inputs: TimeGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const state = checkStateOf(occurrence, inputs.isCompleted(occurrence))
  return h.button(
    [
      h.Id(elementId),
      h.Type('button'),
      h.AriaLabel(`${label}${checkStateLabels[state]}`),
      h.Class(
        cn(
          'rounded-md text-left text-xs leading-tight text-foreground outline-none hover:brightness-[0.97] focus-visible:ring-2 focus-visible:ring-ring dark:hover:brightness-110',
          checkStateLooks[state].fill,
          Option.exists(inputs.maybeOpenOccurrence, open =>
            isSameOccurrence(open, occurrence),
          ) && 'ring-2 ring-primary',
          className,
          occurrence.completable && 'pl-5',
        ),
      ),
      h.Style({
        backgroundColor: `var(--type-${inputs.colorOf(occurrence.typeId)})`,
      }),
      pressEvent(occurrence, 'body', () => isMovable, h),
      h.OnClick(Message.ClickedEvent({ occurrence, elementId })),
      h.OnKeyDownPreventDefault(key =>
        key === 'Backspace' || key === 'Delete'
          ? Option.some(Message.PressedEventDelete({ occurrence, elementId }))
          : Option.none(),
      ),
    ],
    content,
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
const floatingLayerView = (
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
              'rounded-md text-xs leading-tight text-foreground',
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
