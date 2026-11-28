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
  monthBarElementId,
  monthDayId,
  monthGridId,
} from '../command'
import { Message } from '../message'
import { isSameOccurrence, occurrenceName } from '../series'
import {
  clockTime,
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
import { pressOf } from './press'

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
}>

const daysPerWeek = 7

/** The unsaved draft's chip, beside its day's list. */
export const monthDraftId = 'month-draft'
/** Lines a day has for its events, bars included; past them a "+N more" takes the last line. Three
 *  keep six weeks on screen in a window 600 pixels tall. */
const linesPerDay = 3

/** At most this many lanes of bars, so a day always keeps a line for its own events. */
const mostBarLanes = linesPerDay - 1

/** The month view: a row per week, Monday first, each day listing its events as one-line chips (dots
 *  on a phone-narrow window) under the bars of the all-day and multi-day events. Days outside the
 *  month are dimmed. Clicking or tapping an empty part of a day creates an all-day draft there
 *  (`ClickedEmptyDay`); a day's number or its "+N more" opens it in the day view. A finger pressing it may
 *  be starting a swipe (`PressedMonth`); vertical scrolling stays the browser's. */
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
                press => Message.PressedMonth({ press }),
              )
            : Option.none(),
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
      h.div(
        [
          // NOTE: on a touch screen the day's number gets a row a fingertip tall, its reach (see
          // `dayNumberView`); a week grows by as much, so its lines for events keep their room.
          h.Class(
            'grid flex-1 [--number-row:1.5rem] pointer-coarse:[--number-row:3rem]',
          ),
          h.Style({
            gridTemplateRows: `repeat(${weeks.length}, minmax(calc(3.75rem + var(--number-row)), 1fr))`,
          }),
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
  const lanes = Math.min(
    Math.max(0, ...Array.map(bars, bar => bar.row + 1)),
    mostBarLanes,
  )
  return h.div(
    [
      // NOTE: a lane is a thin line under a narrow window's dots, a bar's height on a wide one.
      h.Class(
        'relative grid grid-cols-7 gap-y-0.5 border-t border-border pb-1 [--lane:0.375rem] sm:[--lane:1rem]',
      ),
      h.Style({
        gridTemplateRows: `var(--number-row) ${'var(--lane) '.repeat(lanes)}minmax(0, 1fr)`,
      }),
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
          h.AriaLabel(`All-day events, week of ${longDate(days[0] ?? '')}`),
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
        ],
        [String(dayOfMonth(date))],
      ),
    ],
  )
}

/** The type's colour as a low-saturation fill on a wide window and a saturated dot on a narrow one. */
const colorStyle = (color: Color) => ({
  '--fill': `var(--type-${color})`,
  '--dot': `var(--type-${color}-strong)`,
})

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
        'h-full w-full rounded-full sm:rounded-sm',
        [
          h.span(
            [h.Class(cn('hidden truncate font-medium sm:block', looks.title))],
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
  const room = linesPerDay - lanes - (Option.isSome(maybeDraft) ? 1 : 0)
  const isFull = hiddenBars === 0 && blocks.length <= room
  const shown = isFull ? blocks : Array.take(blocks, Math.max(room - 1, 0))
  const more = hiddenBars + blocks.length - shown.length
  return h.div(
    [
      h.Class(
        'pointer-events-none relative flex min-w-0 flex-col gap-0.5 overflow-hidden px-1 sm:px-0.5',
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
          h.Class(
            'flex min-w-0 flex-row flex-wrap content-start gap-0.5 sm:flex-col sm:flex-nowrap',
          ),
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
        'size-1.5 rounded-full sm:h-4 sm:w-full sm:rounded-sm',
        [
          h.span(
            [h.Class('hidden truncate sm:block')],
            [
              // NOTE: the font's colon sits tight between tabular digits at this size and the time
              // read as `0630`; it gets a little room of its own.
              h.span(
                [h.Class('tabular-nums text-foreground/70')],
                [
                  start.slice(0, 2),
                  h.span([h.Class('px-[0.12em]')], [':']),
                  start.slice(3),
                ],
              ),
              ' ',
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

/** A chip's or bar's checkbox, on a wide window only: a narrow one shows dots, too small for it; the
 *  day view has it there. */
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
    'inset-y-0 left-1 my-auto hidden size-2.5 sm:flex',
    h,
  )

/** An event as a borderless fill in its type's colour, a dot on a narrow window; pressing it opens
 *  the panel, and Backspace or Delete on it deletes it. */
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
          'pointer-events-auto min-w-0 bg-(--dot) text-left text-[0.6875rem] leading-4 text-foreground outline-none hover:brightness-[0.97] focus-visible:ring-2 focus-visible:ring-ring sm:bg-(--fill) sm:px-1 dark:hover:brightness-110',
          checkStateLooks[state].fill,
          Option.exists(inputs.maybeOpenOccurrence, open =>
            isSameOccurrence(open, occurrence),
          ) && 'ring-2 ring-primary',
          className,
          occurrence.completable && 'sm:pl-4',
        ),
      ),
      h.Style(colorStyle(inputs.colorOf(occurrence.typeId))),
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

const draftView = (draft: MonthDraft, h: HtmlBuilder<Message>): Html =>
  h.div(
    [
      h.Id(monthDraftId),
      h.AriaHidden(true),
      h.Class(
        'size-1.5 truncate rounded-full bg-primary/40 text-[0.6875rem] leading-4 font-medium sm:h-4 sm:w-full sm:rounded-sm sm:bg-primary/20 sm:px-1',
      ),
    ],
    [
      h.span(
        [h.Class('hidden sm:inline')],
        [draft.title === '' ? 'New event' : draft.title],
      ),
    ],
  )

const moreView = (date: string, count: number, h: HtmlBuilder<Message>): Html =>
  h.button(
    [
      h.Type('button'),
      h.AriaLabel(`${count} more on ${longDate(date)}`),
      h.Class(
        'pointer-events-auto rounded-sm px-0.5 text-left text-[0.625rem] leading-3 font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring phone:text-xs sm:px-1 sm:leading-4',
      ),
      h.OnClick(Message.ClickedDayNumber({ date })),
    ],
    [`+${count}`, h.span([h.Class('hidden sm:inline')], [' more'])],
  )
