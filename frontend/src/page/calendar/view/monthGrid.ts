import { Array, Effect, Option, Queue, Stream } from 'effect'
import { Mount } from 'foldkit'
import { Html, HtmlBuilder } from 'foldkit/html'

import { pressOnDown } from '@/components/pressOnDown'
import { cn } from '@/lib/utils'

import {
  type AllDayBar,
  type Color,
  type Occurrence,
  type TimeGrid,
  type TimedBlock,
} from '../../../backend'
import { clockTime } from '../../../domain/clockTime'
import {
  eventElementId,
  monthBarElementId,
  monthDayId,
  monthGridId,
} from '../command'
import { Message } from '../message'
import { isSameOccurrence, occurrenceName } from '../series'
import {
  dateOf,
  dayOfMonth,
  longDate,
  minuteOf,
  minutesFrom,
  minutesPerDay,
  monthOf,
  shownMonth,
  weekdayName,
} from '../time'
import {
  checkBoxView,
  checkStateLabels,
  checkStateLooks,
  checkStateOf,
} from './checkOff'
import { type HoldTarget, holdFillView } from './holdFill'
import { onFingerPress } from './press'

// VIEW

/** An unsaved draft in the panel, shown as a chip on its day. */
export type MonthDraft = Readonly<{ date: string; title: string }>

export type MonthGridInputs = Readonly<{
  grid: TimeGrid
  colorOf: (typeId: string) => Color
  /** Whether an occurrence shows checked off, a check-off on its way included. */
  isCompleted: (occurrence: Occurrence) => boolean
  maybeToday: Option.Option<string>
  maybeDraft: Option.Option<MonthDraft>
  /** The occurrence open in the panel, marked on the grid. */
  maybeOpenOccurrence: Option.Option<Occurrence>
  /** Whether the panel holds changes another event's opening would put at stake. */
  holdsChanges: boolean
  /** Lines a day has for its events, bars included; past them a "+N" takes the last line. Three on
   *  a wide window, which keep six weeks on screen 600 pixels tall; on a phone-narrow one as many as
   *  fit (`isMeasured`). */
  linesPerDay: number
  /** Whether the lines that fit a day are measured, on a phone-narrow window. */
  isMeasured: boolean
  /** The week a finger's hold is opening, drawn filling up. */
  maybeHoldTarget: Option.Option<HoldTarget>
}>

const daysPerWeek = 7

/** The unsaved draft's chip, beside its day's list. */
export const monthDraftId = 'month-draft'

/** How many lines of events fit a week `rowHeight` pixels tall, whose day numbers take `numberRow`
 *  and its padding `paddingBottom`, in a page whose rem is `rem` pixels: lines 1 rem tall, an
 *  eighth of one apart, under the row's 1 px top border. */
const linesThatFit = (
  rowHeight: number,
  numberRow: number,
  paddingBottom: number,
  rem: number,
): number =>
  Math.max(
    1,
    Math.floor((rowHeight - 1 - numberRow - paddingBottom) / (rem * 1.125)),
  )

/** The lines a day in the month has room for, measured on its first week whenever that week changes
 *  size: the window, the phone turned, or a month of five weeks after one of six. */
export const MeasureMonthLines = Mount.defineStream('MeasureMonthLines', {
  messages: [Message.MeasuredMonthLines],
  execute: ({ element }) =>
    Stream.callback<typeof Message.MeasuredMonthLines.Type>(queue =>
      Effect.acquireRelease(
        Effect.sync(() => {
          const observer = new ResizeObserver(() => {
            const week = element.firstElementChild
            if (week === null) {
              return
            }
            const style = getComputedStyle(week)
            Queue.offerUnsafe(
              queue,
              Message.MeasuredMonthLines({
                lines: linesThatFit(
                  week.getBoundingClientRect().height,
                  Number.parseFloat(style.gridTemplateRows),
                  Number.parseFloat(style.paddingBottom),
                  Number.parseFloat(
                    getComputedStyle(document.documentElement).fontSize,
                  ),
                ),
              }),
            )
          })
          observer.observe(element)
          if (element.firstElementChild !== null) {
            observer.observe(element.firstElementChild)
          }
          return observer
        }),
        observer => Effect.sync(() => observer.disconnect()),
      ).pipe(Effect.flatMap(() => Effect.never)),
    ),
})

/** The month view: a row per week, Monday first, each day listing its events as one-line chips
 *  (titles alone on a phone-narrow window) under the bars of the all-day and multi-day events, as
 *  many as its lines hold. Days outside the month are dimmed. Clicking or tapping an empty part of a
 *  day creates an all-day draft there (`ClickedEmptyDay`); a day's number or its "+N" opens it in the
 *  day view. A finger pressing a week (`PressedMonth`) may be starting a swipe or a hold that opens
 *  that week; vertical scrolling stays the browser's. */
export const monthGridView = (
  inputs: MonthGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const weeks = Array.chunksOf(inputs.grid.days, daysPerWeek)
  const month = shownMonth(inputs.grid)
  return h.div(
    [
      h.Id(monthGridId),
      h.Tabindex(-1),
      h.Class(
        'flex min-h-0 flex-1 touch-pan-y flex-col overflow-y-auto overscroll-contain outline-none',
      ),
    ],
    [
      h.div(
        [
          h.AriaHidden(true),
          h.Class(
            'grid grid-cols-7 py-1 text-center text-xs text-muted-foreground phone:text-sm',
          ),
        ],
        Array.map(Array.take(inputs.grid.days, daysPerWeek), date =>
          h.span([], [weekdayName(date)]),
        ),
      ),
      // NOTE: keyed by whether its lines are measured, so a window crossing the phone-narrow line
      // draws the weeks afresh and the measuring starts, or stops, with them.
      h.keyed('div')(
        inputs.isMeasured ? 'measured-weeks' : 'weeks',
        [
          // NOTE: on a touch screen the day's number gets a row a fingertip tall, its reach (see
          // `dayNumberView`); a week grows by as much, so its lines for events keep their room. A
          // phone, whose weeks fill its height, keeps the row to the number and leaves the rest of
          // the reach to fall over the lines, where an event's chip takes the press first.
          h.Class(
            'grid flex-1 [--number-row:1.5rem] pointer-coarse:[--number-row:3rem] phone:[--number-row:2rem]',
          ),
          h.Style({
            gridTemplateRows: `repeat(${weeks.length}, minmax(calc(3.75rem + var(--number-row)), 1fr))`,
          }),
          ...(inputs.isMeasured ? [h.OnMount(MeasureMonthLines())] : []),
        ],
        Array.map(weeks, (days, week) =>
          weekView(days, week * daysPerWeek, month, inputs, h),
        ),
      ),
    ],
  )
}

const weekView = (
  days: ReadonlyArray<string>,
  firstDay: number,
  month: string,
  inputs: MonthGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const isInWeek = (day: number) =>
    day >= firstDay && day < firstDay + daysPerWeek
  const bars = Array.filter(inputs.grid.allDay, bar => isInWeek(bar.firstDay))
  // NOTE: at most this many lanes of bars, so a day always keeps a line for its own events.
  const lanes = Math.min(
    Math.max(0, ...Array.map(bars, bar => bar.row + 1)),
    inputs.linesPerDay - 1,
  )
  const monday = days[0] ?? ''
  return h.div(
    [
      h.Class(
        'relative grid grid-cols-7 gap-y-0.5 border-t border-border pb-1 [--lane:1rem]',
      ),
      h.Style({
        gridTemplateRows: `var(--number-row) ${'var(--lane) '.repeat(lanes)}minmax(0, 1fr)`,
      }),
      onFingerPress(h, press => Message.PressedMonth({ press, week: monday })),
    ],
    [
      ...Array.map(days, (date, column) =>
        dayBackgroundView(date, column, monthOf(date) === month, h),
      ),
      ...Array.map(days, (date, column) =>
        dayNumberView(date, column, monthOf(date) === month, inputs, h),
      ),
      h.div(
        [
          h.Role('list'),
          h.AriaLabel(`All-day events, week of ${longDate(monday)}`),
          h.Class('contents'),
        ],
        Array.map(
          Array.filter(bars, bar => bar.row < lanes),
          bar => barView(bar, firstDay, inputs, h),
        ),
      ),
      ...Array.map(days, (date, column) =>
        dayEventsView(date, firstDay + column, column, lanes, bars, inputs, h),
      ),
      // NOTE: the week a hold is opening fills from its left edge to its right.
      holdFillView(
        inputs.maybeHoldTarget,
        monday,
        'inset-0 origin-left scale-x-100 starting:scale-x-0',
        h,
      ),
    ],
  )
}

/** The day's cell: the press target for a new event, under everything else in it. */
const dayBackgroundView = (
  date: string,
  column: number,
  isInMonth: boolean,
  h: HtmlBuilder<Message>,
): Html =>
  h.div([
    h.Id(monthDayId(date)),
    h.Class(
      cn(column > 0 && 'border-l border-border', !isInMonth && 'bg-muted/40'),
    ),
    h.Style({ gridColumn: String(column + 1), gridRow: '1 / -1' }),
    // NOTE: a click or a tap: the month does not scroll sideways, so a tap is not the start of a scroll.
    // A pointer shortcut, like the time grid's slots; the keyboard's way is New event (N).
    h.OnClick(Message.ClickedEmptyDay({ date })),
  ])

const dayNumberView = (
  date: string,
  column: number,
  isInMonth: boolean,
  inputs: MonthGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const isToday = Option.contains(inputs.maybeToday, date)
  return h.div(
    [
      h.Class('pointer-events-none relative px-1 pt-1'),
      h.Style({ gridColumn: String(column + 1), gridRow: '1' }),
    ],
    [
      h.button(
        [
          h.Type('button'),
          h.AriaLabel(`Open ${longDate(date)}`),
          ...(isToday ? [h.AriaCurrent('date')] : []),
          h.Class(
            cn(
              "pointer-events-auto relative grid size-5 place-items-center rounded-full text-xs font-medium tabular-nums outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring pointer-coarse:before:absolute pointer-coarse:before:-top-1 pointer-coarse:before:-right-6 pointer-coarse:before:-bottom-6 pointer-coarse:before:-left-1 pointer-coarse:before:content-[''] phone:size-7 phone:text-sm phone:before:-right-4 phone:before:-bottom-4",
              isToday
                ? 'bg-primary text-primary-foreground hover:bg-primary'
                : isInMonth
                  ? 'text-foreground'
                  : 'text-muted-foreground opacity-60',
            ),
          ),
          h.OnClick(Message.ClickedDayNumber({ date })),
          pressOnDown(h),
        ],
        [String(dayOfMonth(date))],
      ),
    ],
  )
}

/** The type's colour, as a low-saturation fill. */
const colorStyle = (color: Color) => ({ '--fill': `var(--type-${color})` })

const barView = (
  bar: AllDayBar,
  weekFirstDay: number,
  inputs: MonthGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const { occurrence } = bar
  const isCompleted = inputs.isCompleted(occurrence)
  const looks = checkStateLooks[checkStateOf(occurrence, isCompleted)]
  const holdsFirstPiece =
    Math.max(inputs.grid.days.indexOf(dateOf(occurrence.start)), 0) ===
    bar.firstDay
  return h.keyed('div')(
    `${occurrenceName(occurrence)}-${bar.firstDay}`,
    [
      h.Role('listitem'),
      // NOTE: a flex box, so the bar fills its lane instead of sitting on a text line's baseline.
      h.Class('relative flex min-w-0 px-0.5'),
      h.Style({
        gridColumn: `${bar.firstDay - weekFirstDay + 1} / span ${bar.days}`,
        gridRow: String(bar.row + 2),
      }),
    ],
    [
      chipButtonView(
        occurrence,
        monthBarElementId(occurrence, bar.firstDay),
        `${occurrence.title}, all day`,
        'h-full w-full rounded-sm',
        [
          h.span(
            [h.Class(cn('block truncate font-medium', looks.title))],
            [occurrence.title],
          ),
        ],
        inputs,
        h,
      ),
      occurrence.completable && holdsFirstPiece
        ? chipCheckBoxView(occurrence, isCompleted, inputs, h)
        : h.empty,
    ],
  )
}

const dayEventsView = (
  date: string,
  day: number,
  column: number,
  lanes: number,
  bars: ReadonlyArray<AllDayBar>,
  inputs: MonthGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const maybeDraft = Option.filter(
    inputs.maybeDraft,
    draft => draft.date === date,
  )
  const blocks = Array.filter(inputs.grid.timed, block => block.day === day)
  const hiddenBars = Array.filter(
    bars,
    bar =>
      bar.row >= lanes && bar.firstDay <= day && day < bar.firstDay + bar.days,
  ).length
  const room = inputs.linesPerDay - lanes - (Option.isSome(maybeDraft) ? 1 : 0)
  const isFull = hiddenBars === 0 && blocks.length <= room
  const shown = isFull ? blocks : Array.take(blocks, Math.max(room - 1, 0))
  const more = hiddenBars + blocks.length - shown.length
  return h.div(
    [
      h.Class(
        'pointer-events-none relative flex min-w-0 flex-col gap-0.5 overflow-hidden px-0.5',
      ),
      h.Style({ gridColumn: String(column + 1), gridRow: String(lanes + 2) }),
    ],
    [
      ...Option.match(maybeDraft, {
        onNone: () => [],
        onSome: draft => [draftView(draft, h)],
      }),
      h.div(
        [
          h.Role('list'),
          h.AriaLabel(`Events on ${longDate(date)}`),
          h.Class('flex min-w-0 flex-col gap-0.5'),
        ],
        [
          ...Array.map(shown, block => chipView(block, inputs, h)),
          ...(more > 0
            ? [
                h.div(
                  [h.Role('listitem'), h.Class('flex')],
                  [moreView(date, more, h)],
                ),
              ]
            : []),
        ],
      ),
    ],
  )
}

const chipView = (
  block: TimedBlock,
  inputs: MonthGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const { occurrence } = block
  const start = clockTime(minuteOf(occurrence.start))
  const end = clockTime(minuteOf(occurrence.end))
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
    [h.Role('listitem'), h.Class('relative flex min-w-0')],
    [
      chipButtonView(
        occurrence,
        eventElementId(occurrence, Option.some(block.day)),
        `${occurrence.title}, ${start}–${end}`,
        'h-4 w-full rounded-sm',
        [
          h.span(
            [h.Class('block truncate')],
            [
              // NOTE: the font's colon sits tight between tabular digits at this size and the time
              // read as `0630`; it gets a little room of its own. A phone-narrow window has room for
              // the title alone.
              h.span(
                [h.Class('hidden tabular-nums text-foreground/70 sm:inline')],
                [
                  start.slice(0, 2),
                  h.span([h.Class('px-[0.12em]')], [':']),
                  start.slice(3),
                  ' ',
                ],
              ),
              h.span([h.Class(looks.title)], [occurrence.title]),
            ],
          ),
        ],
        inputs,
        h,
      ),
      occurrence.completable && holdsFirstPiece
        ? chipCheckBoxView(occurrence, isCompleted, inputs, h)
        : h.empty,
    ],
  )
}

/** A chip's or bar's checkbox, on a wide window only: a narrow one has no room for it beside the
 *  title; the day view has it there. */
const chipCheckBoxView = (
  occurrence: Occurrence,
  isCompleted: boolean,
  inputs: MonthGridInputs,
  h: HtmlBuilder<Message>,
): Html =>
  checkBoxView(
    occurrence,
    isCompleted,
    inputs.colorOf(occurrence.typeId),
    'hidden pt-0.5 pl-1 sm:flex pointer-coarse:h-12 pointer-coarse:w-[1.125rem]',
    'size-3',
    h,
  )

/** An event as a borderless fill in its type's colour; pressing it opens the panel, and Backspace or
 *  Delete on it deletes it. */
const chipButtonView = (
  occurrence: Occurrence,
  elementId: string,
  label: string,
  className: string,
  content: ReadonlyArray<Html>,
  inputs: MonthGridInputs,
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
          'pointer-events-auto min-w-0 bg-(--fill) px-0.5 text-left text-[0.6875rem] leading-4 text-foreground outline-none hover:brightness-[0.97] focus-visible:ring-2 focus-visible:ring-ring phone:text-xs sm:px-1 dark:hover:brightness-110',
          checkStateLooks[state].fill,
          Option.exists(inputs.maybeOpenOccurrence, open =>
            isSameOccurrence(open, occurrence),
          ) && 'ring-2 ring-primary',
          className,
          occurrence.completable && 'sm:pl-[1.125rem]',
        ),
      ),
      h.Style(colorStyle(inputs.colorOf(occurrence.typeId))),
      h.OnClick(Message.ClickedEvent({ occurrence, elementId })),
      // NOTE: opens as a mouse's button goes down, unless the panel holds changes: then the click.
      ...(inputs.holdsChanges ? [] : [pressOnDown(h)]),
      h.OnKeyDownPreventDefault(key =>
        key === 'Backspace' || key === 'Delete'
          ? Option.some(Message.PressedEventDelete({ occurrence, elementId }))
          : Option.none(),
      ),
    ],
    content,
  )
}

const draftView = (draft: MonthDraft, h: HtmlBuilder<Message>): Html =>
  h.div(
    [
      h.Id(monthDraftId),
      h.AriaHidden(true),
      h.Class(
        'h-4 w-full truncate rounded-sm bg-primary/20 px-0.5 text-[0.6875rem] leading-4 font-medium phone:text-xs sm:px-1',
      ),
    ],
    [draft.title === '' ? 'New event' : draft.title],
  )

const moreView = (date: string, count: number, h: HtmlBuilder<Message>): Html =>
  h.button(
    [
      h.Type('button'),
      h.AriaLabel(`${count} more on ${longDate(date)}`),
      h.Class(
        'pointer-events-auto rounded-sm px-0.5 text-left text-[0.625rem] leading-4 font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring phone:text-xs sm:px-1',
      ),
      h.OnClick(Message.ClickedDayNumber({ date })),
      pressOnDown(h),
    ],
    [`+${count}`, h.span([h.Class('hidden sm:inline')], [' more'])],
  )
