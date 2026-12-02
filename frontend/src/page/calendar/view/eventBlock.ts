import { Array, Option } from 'effect'
import { Html, HtmlBuilder } from 'foldkit/html'

import { pressOnDown } from '@/components/pressOnDown'
import { cn } from '@/lib/utils'

import { type Occurrence, type TimedBlock } from '../../../backend'
import { clockTime } from '../../../domain/clockTime'
import { eventElementId } from '../command'
import { Message } from '../message'
import { type EventPart } from '../model'
import { isSameOccurrence, occurrenceName } from '../series'
import {
  minuteOf,
  minutesFrom,
  minutesPerDay,
  shortestBlockMinutes,
} from '../time'
import {
  checkBoxView,
  checkStateLabels,
  checkStateLooks,
  checkStateOf,
} from './checkOff'
import { pressOf } from './press'
import { type TimeGridInputs } from './timeGridInputs'
import { skyIconView, weatherLabel } from './weather'

export const percentOfDay = (minutes: number): string =>
  `${(minutes / minutesPerDay) * 100}%`

/** The bottom edge of a block holding its event's end, under a mouse or pen: a resize cursor, drawn
 *  by the block's `before` pseudo-element. A press there resizes (see `locate`); a finger resizes
 *  only a lifted event, by its handle; the keyboard by the panel's minutes. */
const bottomEdgeLook =
  'relative before:absolute before:inset-x-1 before:bottom-0 before:h-1.5 pointer-fine:before:cursor-ns-resize'

/** The grip a mouse or pen sees on hover over that edge's block, drawn by its `after` pseudo-element
 *  just above the bottom edge. */
const gripLook =
  'after:absolute after:inset-x-0 after:bottom-0.5 after:mx-auto after:h-0.5 after:w-6 after:rounded-full pointer-fine:hover:after:bg-foreground/40'

// NOTE: the grip shows only where the text stays clear of it: a one-line block's line ends above it
// from 30 minutes, a block's two lines (title, times under it) from 50. A shorter block keeps its
// resize edge and cursor.
const oneLineGripMinutes = 30
const twoLineGripMinutes = 50

/** Below this a block has room for one line: its title and start time side by side. */
export const oneLineBlockMinutes = 40

/** From this long, a block has room under its checkbox for the weather's icon and the temperature
 *  under that. */
const degreesUnderCheckBoxMinutes = 60

export const blockHeight = (minutes: number): string =>
  percentOfDay(Math.max(minutes, shortestBlockMinutes))

/** A block's title and times: side by side on one line in a short block, else wrapped. A week's block
 *  sharing its day with others, or narrowed by the panel beside the grid (`isStartOnly`), has no room
 *  for both times: it shows the start alone. */
export const blockContentView = (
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

/** The time grid's hours are sized on a line of this text: three lines an hour. */
export const hourTextClass = 'text-xs leading-tight phone:text-[0.8125rem]'

/** An event block's text, wherever one is drawn: smaller than the hours' on a phone, so a narrow
 *  week column beside a checkbox still fits a few letters of the title. */
export const eventTextClass = 'text-xs leading-tight phone:text-[0.6875rem]'

/** The room an event keeps at its left for its checkbox and the weather under it. */
export const gutterClass = 'pl-6 phone:pl-[1.375rem]'

export const blockLayout = (isOneLine: boolean): string =>
  isOneLine
    ? 'flex h-full w-full items-start overflow-hidden whitespace-nowrap px-1.5 py-0.5 phone:px-1'
    : 'flex h-full w-full flex-wrap content-start gap-x-1.5 overflow-hidden px-1.5 py-0.5 phone:px-1'

/** A press on an event, or on its bottom edge, as a gesture's start. */
export const pressEvent = (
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

// NOTE: a block that is drawn away (see `Floating`) stays, see-through and out of the pointer's way,
// so the finger that lifted it keeps its target and a screen reader still finds the event in the list.
// An event that runs over several days has its checkbox on its first piece shown.
export const timedBlockView = (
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
  const hasCheckBox = occurrence.completable && holdsFirstPiece
  const maybeWeather = inputs.weatherOf(occurrence)
  // NOTE: the weather's icon sits under the checkbox, or in its place on an event without one; a
  // one-line block has no room under a checkbox, and only the first piece shown carries it. The
  // average temperature goes under the icon where the block is tall enough for it.
  const maybeSkyShown = Option.filter(
    maybeWeather,
    weather =>
      weather.sky !== null && holdsFirstPiece && !(hasCheckBox && isOneLine),
  )
  const hasRoomForDegrees =
    minutes >= (hasCheckBox ? degreesUnderCheckBoxMinutes : oneLineBlockMinutes)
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
        `${occurrence.title}, ${times}${Option.match(maybeWeather, {
          onNone: () => '',
          onSome: weather => `, ${weatherLabel(weather)}`,
        })}`,
        cn(
          blockLayout(isOneLine),
          (occurrence.completable || Option.isSome(maybeSkyShown)) &&
            gutterClass,
          holdsEnd && bottomEdgeLook,
          holdsEnd &&
            minutes >= (isOneLine ? oneLineGripMinutes : twoLineGripMinutes) &&
            gripLook,
        ),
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
      hasCheckBox
        ? checkBoxView(
            occurrence,
            isCompleted,
            inputs.colorOf(occurrence.typeId),
            cn(
              'pt-0.5 pl-1.5 phone:pt-px phone:pl-1',
              inputs.grid.days.length > 1
                ? 'pointer-coarse:h-12 pointer-coarse:w-6'
                : 'pointer-coarse:size-12',
            ),
            'size-3.5 phone:size-4',
            h,
          )
        : h.empty,
      Option.match(maybeSkyShown, {
        onNone: () => h.empty,
        onSome: weather =>
          h.span(
            [
              h.AriaHidden(true),
              h.Class(
                cn(
                  'pointer-events-none absolute left-1.5 flex w-3.5 flex-col items-center gap-px text-foreground/70 phone:left-1 phone:w-4',
                  hasCheckBox
                    ? 'top-[1.125rem] phone:top-[1.1875rem]'
                    : 'top-0.5 phone:top-px',
                ),
              ),
            ],
            [
              skyIconView(weather, 'size-3.5 shrink-0 phone:size-4', h),
              hasRoomForDegrees
                ? h.span(
                    [
                      h.Class(
                        'text-[0.625rem] leading-none font-medium tabular-nums',
                      ),
                    ],
                    [String(weather.temperature.average)],
                  )
                : h.empty,
            ],
          ),
      }),
    ],
  )
}

/** An event as a borderless, low-saturation fill in its type's colour; pressing it opens the panel,
 *  and Backspace or Delete on it deletes it. A timed event's block (`isMovable`) also starts a drag,
 *  so it opens at the click; any other opens as a mouse's button goes down (`pressOnDown`), unless
 *  the panel holds changes. */
export const eventButtonView = (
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
          eventTextClass,
          'rounded-md text-left text-foreground outline-none hover:brightness-[0.97] focus-visible:ring-2 focus-visible:ring-ring dark:hover:brightness-110',
          checkStateLooks[state].fill,
          Option.exists(inputs.maybeOpenOccurrence, open =>
            isSameOccurrence(open, occurrence),
          ) && 'ring-2 ring-primary',
          className,
        ),
      ),
      h.Style({
        backgroundColor: `var(--type-${inputs.colorOf(occurrence.typeId)})`,
      }),
      pressEvent(occurrence, 'body', () => isMovable, h),
      h.OnClick(Message.ClickedEvent({ occurrence, elementId })),
      ...(isMovable || inputs.holdsChanges ? [] : [pressOnDown(h)]),
      h.OnKeyDownPreventDefault(key =>
        key === 'Backspace' || key === 'Delete'
          ? Option.some(Message.PressedEventDelete({ occurrence, elementId }))
          : Option.none(),
      ),
    ],
    content,
  )
}
