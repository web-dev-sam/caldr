import { Array, Option } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'
import { modifyFields } from 'foldkit/struct'

import { cn } from '@/lib/utils'

import {
  type AllDayBar,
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
import { type Draft } from '../draft'
import { Message } from '../message'
import { isSameOccurrence, occurrenceName } from '../series'
import { dayOfMonth, weekdayAndDay, weekdayName } from '../time'
import { checkBoxView, checkStateLooks, checkStateOf } from './checkOff'
import {
  blockContentView,
  blockHeight,
  blockLayout,
  eventButtonView,
  eventTextClass,
  gutterClass,
  hourTextClass,
  oneLineBlockMinutes,
  percentOfDay,
  timedBlockView,
} from './eventBlock'
import { floatingLayerView } from './floating'
import { holdFillView } from './holdFill'
import { onFingerPress, pressOf } from './press'
import { type TimeGridInputs } from './timeGridInputs'
import { skyIconView, weatherLabel } from './weather'

// VIEW

export const timeGridDraftId = 'time-grid-draft'

/** An hour of the grid: three lines of the hours' text (`hourTextClass`, 13 px on a phone, set on
 *  the grid), each with a block's 1 px gap, so the shortest block, 20 minutes, holds one line of an
 *  event's text: 48 px at 100 %, 51.75 px on a phone. NOTE: Android's font size setting grows text
 *  and `lh` but not `rem`, so the hours grow with the text, and Rust's 20-minute floor for overlaps
 *  stays what is drawn. */
const hourHeight = 'calc(3 * (1lh + 1px))'

/** The column of hour labels down the side: two digits with 2 px either side. In `em` of the
 *  hours' text, so it grows with Android's font size as the labels do, and the day headers and the
 *  hours, set in the same text, line up. */
const labelsWidth = 'calc(1.15em + 4px)'

/** The active hours' band and the quiet hours around it, drawn under the hour lines across the day
 *  columns. Light: the band keeps the page's own background and the quiet hours take a faint tint,
 *  since the page is all but white already. Dark: the quiet hours keep the background and the band
 *  is a touch lighter. Faint either way, under events, the now line and a hold's fill. */
const activeHoursClass =
  '[--active-hours:transparent] [--quiet-hours:color-mix(in_oklab,var(--foreground)_3%,transparent)] dark:[--active-hours:color-mix(in_oklab,white_3%,transparent)] dark:[--quiet-hours:transparent]'

/** The day and week views: 24 hours of 24-hour labels down the side, a column per day, and the
 *  all-day lane above. Shared by both views; only the number of days differs. Presses on an empty slot
 *  (`PressedSlot`) and on an event (`PressedEvent`) start the gestures; the slot layer sits under the
 *  events. In the week view a finger on a day's header (`PressedDayHeader`) may hold it open. The grid
 *  scrolls vertically by touch, and leaves sideways swipes and text selection alone. */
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
          hourTextClass,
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
              ...Array.map(inputs.grid.days, (date, day) =>
                dayHeaderView(date, day, inputs, h),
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
          h.Class(cn('relative grid', activeHoursClass)),
          // NOTE: one gradient draws every hour line across the day columns, past the labels; the
          // one under it the active hours (`--active-start` to `--active-end`).
          h.Style({
            gridTemplateColumns: columns,
            height: `calc(24 * ${hourHeight})`,
            '--active-start': percentOfDay(inputs.grid.activeHours.startMinute),
            '--active-end': percentOfDay(inputs.grid.activeHours.endMinute),
            backgroundImage:
              'linear-gradient(to bottom, var(--border) 1px, transparent 1px), linear-gradient(to bottom, var(--quiet-hours) var(--active-start), var(--active-hours) var(--active-start) var(--active-end), var(--quiet-hours) var(--active-end))',
            backgroundSize: `calc(100% - ${labelsWidth}) ${hourHeight}, calc(100% - ${labelsWidth}) 100%`,
            backgroundPosition: 'right top',
            backgroundRepeat: 'repeat-y, no-repeat',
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

type HeaderClasses = Readonly<{ layout: string; weekday: string }>

/** The day view's one column: the weekday beside the number. */
const dayHeaderClasses: HeaderClasses = { layout: 'gap-1.5', weekday: '' }

/** A week's columns: on a phone the weekday sits above the number, as in Android's calendars.
 *  Elsewhere it sits beside it, and where a column gets too narrow (under 4rem) for that it is left to
 *  screen readers: below 504 px with no sidebar, and from `sm` up beside the sidebar (240 px) to
 *  768 px, or beside the open panel (320 px, the sidebar a drawer) to 824 px. */
const weekHeaderClasses = (isPanelOpen: boolean): HeaderClasses => ({
  layout: 'gap-1.5 phone:flex-col phone:gap-0.5',
  weekday: isPanelOpen
    ? 'max-[504px]:sr-only sm:max-[824px]:sr-only phone:not-sr-only'
    : 'max-[504px]:sr-only sm:max-md:sr-only phone:not-sr-only',
})

// NOTE: a column too narrow for the weekday beside the number shows the number alone; the weekday
// stays for screen readers. While a hold opens the day, its header fills up from the bottom.
const dayHeaderView = (
  date: string,
  day: number,
  inputs: TimeGridInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const isToday = Option.contains(inputs.maybeToday, date)
  const isWeek = inputs.grid.days.length > 1
  const classes = isWeek
    ? weekHeaderClasses(inputs.isPanelOpen)
    : dayHeaderClasses
  return h.div(
    [
      h.Class('relative min-w-0'),
      ...(isWeek
        ? [onFingerPress(h, press => Message.PressedDayHeader({ press, day }))]
        : []),
    ],
    [
      holdFillView(
        inputs.maybeHoldTarget,
        date,
        'inset-x-0.5 inset-y-1 origin-bottom rounded-lg scale-y-100 starting:scale-y-0',
        h,
      ),
      h.div(
        [
          h.Class(
            cn(
              'relative flex items-center justify-center py-2 text-xs text-muted-foreground phone:text-sm',
              classes.layout,
            ),
          ),
        ],
        [
          h.span([h.Class(classes.weekday)], [weekdayName(date)]),
          h.span(
            [
              h.Class(
                cn(
                  'grid size-6 place-items-center rounded-full text-sm font-medium phone:size-9 phone:text-xl',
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
}

const allDayLaneView = (
  inputs: TimeGridInputs,
  columns: string,
  h: HtmlBuilder<Message>,
): Html =>
  h.div(
    [h.Class('grid pb-1'), h.Style({ gridTemplateColumns: columns })],
    [
      h.div([]),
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
  const maybeWeather = inputs.weatherOf(occurrence)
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
        `${occurrence.title}, all day${Option.match(maybeWeather, {
          onNone: () => '',
          onSome: weather => `, ${weatherLabel(weather)}`,
        })}`,
        cn(
          'flex h-full w-full items-center gap-1 px-1.5 phone:px-1',
          occurrence.completable && gutterClass,
        ),
        [
          h.span(
            [h.Class(cn('min-w-0 flex-1 truncate font-medium', looks.title))],
            [occurrence.title],
          ),
          // NOTE: at the bar's end, the average temperature beside the icon: a bar is one line, with
          // no room under its checkbox.
          Option.match(maybeWeather, {
            onNone: () => h.empty,
            onSome: weather =>
              h.span(
                [
                  h.AriaHidden(true),
                  h.Class(
                    'flex shrink-0 items-center gap-0.5 text-foreground/70 tabular-nums',
                  ),
                ],
                [
                  skyIconView(weather, 'size-3.5 shrink-0 phone:size-4', h),
                  String(weather.temperature.average),
                ],
              ),
          }),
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
            'pt-1 pl-2 phone:pt-[3px] phone:pl-1.5 pointer-coarse:size-12',
            'size-3.5 phone:size-4',
            h,
          )
        : h.empty,
    ],
  )
}

/** The hours down the side, as two digits: `09`, `13`. */
const hourLabelsView = (h: HtmlBuilder<Message>): Html =>
  h.div(
    [h.AriaHidden(true), h.Class('relative')],
    Array.map(Array.range(1, 23), hour =>
      h.span(
        [
          h.Class(
            'absolute right-0.5 -translate-y-1/2 text-[0.625rem] tabular-nums text-muted-foreground phone:text-xs',
          ),
          h.Style({ top: percentOfDay(hour * 60) }),
        ],
        [String(hour).padStart(2, '0')],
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
  const maybeDraft = Option.filter(
    inputs.maybeDraft,
    draft => draft.day === day,
  )
  // NOTE: Rust's layout counts only where the draft is drawn: on its first day, up to midnight. On the
  // days it runs on into, the events keep their own columns.
  const { blocks, lane } = laidOutDay(
    inputs.grid.timed,
    Option.filter(inputs.maybeDraftLayout, () => Option.isSome(maybeDraft)),
    day,
  )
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
          h.AriaLabel(`Events on ${weekdayAndDay(date)}`),
          h.Class('pointer-events-none absolute inset-0'),
        ],
        Array.map(blocks, block => timedBlockView(block, inputs, h)),
      ),
      Option.match(maybeDraft, {
        onNone: () => h.empty,
        onSome: draft =>
          draftView(
            draft,
            lane,
            inputs.grid.days.length > 1 &&
              (lane.columns > 1 || inputs.isPanelOpen),
            h,
          ),
      }),
      isToday ? nowLineView(inputs.nowMinute, h) : h.empty,
      holdFillView(
        inputs.maybeHoldTarget,
        date,
        'inset-0 bg-primary/10 opacity-100 starting:opacity-0',
        h,
      ),
    ],
  )
}

/** Day `day`'s timed blocks and the draft's lane on it, with Rust's layout of the draft merged in.
 *  Beside the draft, an event takes the column that layout gave it; one the layout does not hold
 *  (read since) keeps its own until the next layout lands. Without a layout, the blocks keep their
 *  columns and the draft spans the whole day. */
const laidOutDay = (
  timed: ReadonlyArray<TimedBlock>,
  maybeLayout: Option.Option<TimeGrid>,
  day: number,
): Readonly<{ blocks: ReadonlyArray<TimedBlock>; lane: Lane }> => {
  const laidBlocks = Option.match(maybeLayout, {
    onNone: () => [],
    onSome: laid => Array.filter(laid.timed, block => block.day === day),
  })
  return {
    blocks: Array.map(
      Array.filter(timed, block => block.day === day),
      block =>
        Option.match(
          Array.findFirst(laidBlocks, laid =>
            isSameOccurrence(laid.occurrence, block.occurrence),
          ),
          {
            onNone: () => block,
            onSome: laid =>
              modifyFields(block, {
                column: () => laid.column,
                columns: () => laid.columns,
              }),
          },
        ),
    ),
    lane: Option.getOrElse(
      Option.flatMap(maybeLayout, laid =>
        Array.findFirst(laid.draft, piece => piece.day === day),
      ),
      () => wholeDay,
    ),
  }
}

type Lane = Readonly<{ column: number; columns: number }>

/** The draft's lane before Rust has laid it out: the whole day, over the events it meets. */
const wholeDay: Lane = { column: 0, columns: 1 }

/** The new event a press or a drag is making, with its times, in its column beside the events it
 *  overlaps. Like a block, it shows its start alone where it has no room for both times
 *  (`isStartOnly`). */
const draftView = (
  draft: Draft,
  lane: Lane,
  isStartOnly: boolean,
  h: HtmlBuilder<Message>,
): Html => {
  const minutes = draft.endMinute - draft.startMinute
  const isOneLine = minutes < oneLineBlockMinutes
  const width = 100 / lane.columns
  return h.div(
    [
      h.Id(timeGridDraftId),
      h.AriaHidden(true),
      h.Class('pointer-events-none absolute px-px pb-px'),
      h.Style({
        top: percentOfDay(draft.startMinute),
        height: blockHeight(minutes),
        left: `${lane.column * width}%`,
        width: `${width}%`,
      }),
    ],
    [
      h.div(
        [
          h.Class(
            cn(
              eventTextClass,
              'rounded-md bg-primary/20',
              blockLayout(isOneLine),
            ),
          ),
        ],
        blockContentView(
          draft.title === '' ? 'New event' : draft.title,
          draft.startMinute,
          draft.endMinute,
          isOneLine,
          isStartOnly,
          '',
          h,
        ),
      ),
    ],
  )
}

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
