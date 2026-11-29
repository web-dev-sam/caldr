import { Option } from 'effect'
import {
  Command,
  Subscription,
  click,
  expect,
  given,
  label,
  pointerDown,
  role,
  scene,
  selector,
  text,
  type,
  withViewInputs,
  within,
} from 'foldkit/scene'
import { modifyFields } from 'foldkit/struct'
import { describe, test } from 'vitest'

import {
  type DraftBlock,
  type Occurrence,
  type TimedBlock,
} from '../../backend'
import { clockTime } from '../../domain/clockTime'
import {
  LayOutDraft,
  LocatePress,
  gridHoursId,
  gridScrollerId,
} from './command'
import * as Editor from './editor'
import { FocusOpener, FocusTitle } from './editor/command'
import { dentist, laidOutDraft, week, weekShown } from './fixture'
import { Message } from './message'
import { GridData } from './model'
import { addMinutes, minuteOf } from './time'
import { update } from './update'
import { view as pageView } from './view'
import { percentOfDay } from './view/eventBlock'
import { timeGridDraftId } from './view/timeGrid'

const view = withViewInputs(pageView, {
  settingsHref: '/settings',
  transferHref: '/import',
  devicesHref: '/devices',
  maybeSync: Option.none(),
})()

/** The dentist on Thursday 26 November from 09:00, `minutes` long. */
const dentistFor = (minutes: number): Occurrence => ({
  ...dentist,
  when: {
    kind: 'timed',
    start: dentist.start,
    zone: 'Europe/Amsterdam',
    duration: minutes,
  },
  end: addMinutes(dentist.start, minutes),
})

/** `occurrence`'s block on Thursday, laid out by Rust in `column` of `columns`. */
const thursdayBlock = (
  occurrence: Occurrence,
  column = 0,
  columns = 1,
): TimedBlock => ({
  occurrence,
  day: 3,
  startMinute: minuteOf(occurrence.start),
  endMinute: minuteOf(occurrence.end),
  column,
  columns,
})

/** The week of Thursday 26 November with these timed blocks and draft pieces, as Rust lays it out. */
const weekOf = (
  timed: ReadonlyArray<TimedBlock>,
  draft: ReadonlyArray<DraftBlock> = [],
) => ({ ...week, timed: [...timed], draft: [...draft] })

/** `weekOf(timed)` on screen. */
const weekWith = (timed: ReadonlyArray<TimedBlock>) => {
  const grid = weekOf(timed)
  return modifyFields(weekShown, {
    grid: () => GridData.Success({ data: grid }),
    cache: () => [grid],
  })
}

/** The draft's piece on Thursday from `startMinute`, 20 minutes long, in `column` of `columns`. */
const draftPiece = (
  startMinute: number,
  column: number,
  columns: number,
): DraftBlock => ({
  day: 3,
  startMinute,
  endMinute: startMinute + 20,
  column,
  columns,
})

/** The request laying out a 20-minute draft on Thursday at `time` (`HH:MM`). */
const layOutAt = (time: string, request: number) =>
  LayOutDraft({
    ask: {
      view: 'week',
      date: '2026-11-23',
      generation: 0,
      when: {
        kind: 'timed',
        date: '2026-11-26',
        time,
        zone: 'Europe/Amsterdam',
        duration: 20,
      },
    },
    request,
  })

/** Clicks Thursday's slot at `minute` and lets the page place a draft there; its layout is asked
 *  for, not answered. */
const clickThursdayAt = (minute: number) =>
  [
    pointerDown(selector('#time-grid-slots-2026-11-26'), { clientY: 300 }),
    Command.expectExact(
      LocatePress({ pressedAt: 0, clientX: 0, clientY: 300 }),
    ),
    Command.resolve(
      LocatePress,
      Message.CompletedLocatePress({
        pressedAt: 0,
        maybePoint: Option.some({ day: 3, minute }),
      }),
    ),
    Subscription.emit(
      Message.ReleasedPointer({ pointerId: 0, clientX: 0, clientY: 300 }),
    ),
    Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
  ] as const

const thursdayEvents = role('list', { name: 'Events on Thu 26' })
const firstThursdayBlock = within(thursdayEvents, role('listitem'))
const draft = selector(`#${timeGridDraftId}`)

/** Rust's layout of the draft at 09:00 beside the 30-minute dentist: the dentist first, as it ends
 *  later. */
const besideDentist = weekOf(
  [thursdayBlock(dentistFor(30), 0, 2)],
  [draftPiece(9 * 60, 1, 2)],
)

describe('a draft on the time grid', () => {
  test('over an event, it takes the column Rust gives it, and the event the one beside it', () => {
    scene(
      { update, view },
      given(weekWith([thursdayBlock(dentistFor(30))])),
      ...clickThursdayAt(9 * 60 + 5),
      Command.expectExact(layOutAt('09:00', 1)),
      // Until Rust answers, the draft has the whole day and the event its own column.
      expect(draft).toHaveStyle('width', '100%'),
      expect(firstThursdayBlock).toHaveStyle('width', '100%'),
      Command.resolve(LayOutDraft, laidOutDraft(1, besideDentist)),
      expect(firstThursdayBlock).toHaveStyle('left', '0%'),
      expect(firstThursdayBlock).toHaveStyle('width', '50%'),
      expect(draft).toHaveStyle('left', '50%'),
      expect(draft).toHaveStyle('width', '50%'),
      expect(within(draft, text('New event · 09:00'))).toExist(),
    )
  })

  test('a moved draft keeps its last column until Rust lays it out again', () => {
    scene(
      { update, view },
      given(weekWith([thursdayBlock(dentistFor(30))])),
      ...clickThursdayAt(9 * 60 + 5),
      Command.resolve(LayOutDraft, laidOutDraft(1, besideDentist)),
      type(label('Start'), '14:00'),
      Command.expectExact(layOutAt('14:00', 2)),
      expect(draft).toHaveStyle('width', '50%'),
      Command.resolve(
        LayOutDraft,
        laidOutDraft(
          2,
          weekOf([thursdayBlock(dentistFor(30))], [draftPiece(14 * 60, 0, 1)]),
        ),
      ),
      expect(draft).toHaveStyle('width', '100%'),
      expect(firstThursdayBlock).toHaveStyle('width', '100%'),
    )
  })

  test('running on past midnight, it leaves the next day its own columns', () => {
    const earlyFriday: Occurrence = {
      ...dentistFor(30),
      eventId: '00000000-0000-4000-8000-0000000000ea',
      key: '2026-11-27T00:00:00',
      start: '2026-11-27T00:00:00',
      seriesStart: '2026-11-27T00:00:00',
      end: '2026-11-27T00:30:00',
    }
    const fridayBlock = (column: number, columns: number): TimedBlock => ({
      occurrence: earlyFriday,
      day: 4,
      startMinute: 0,
      endMinute: 30,
      column,
      columns,
    })
    const fridayFirst = within(
      role('list', { name: 'Events on Fri 27' }),
      role('listitem'),
    )
    scene(
      { update, view },
      given(weekWith([fridayBlock(0, 1)])),
      ...clickThursdayAt(23 * 60 + 55),
      Command.resolve(
        LayOutDraft,
        laidOutDraft(
          1,
          weekOf(
            [fridayBlock(1, 2)],
            [
              {
                day: 3,
                startMinute: 1430,
                endMinute: 1440,
                column: 0,
                columns: 1,
              },
              { day: 4, startMinute: 0, endMinute: 10, column: 0, columns: 2 },
            ],
          ),
        ),
      ),
      expect(draft).toHaveStyle('width', '100%'),
      expect(fridayFirst).toHaveStyle('width', '100%'),
    )
  })

  test('discarded, it leaves the events their own columns', () => {
    scene(
      { update, view },
      given(weekWith([thursdayBlock(dentistFor(30))])),
      ...clickThursdayAt(9 * 60 + 5),
      Command.resolve(LayOutDraft, laidOutDraft(1, besideDentist)),
      click(role('button', { name: 'Discard' })),
      Command.resolve(
        FocusOpener({ elementId: gridScrollerId }),
        Editor.Message.CompletedFocusOpener(),
      ),
      expect(draft).toBeAbsent(),
      expect(firstThursdayBlock).toHaveStyle('width', '100%'),
    )
  })

  test('dragged out over an event, it has the whole day and asks for no layout until let go', () => {
    scene(
      { update, view },
      given(weekWith([thursdayBlock(dentistFor(30))])),
      pointerDown(selector('#time-grid-slots-2026-11-26'), { clientY: 300 }),
      Command.resolve(
        LocatePress,
        Message.CompletedLocatePress({
          pressedAt: 0,
          maybePoint: Option.some({ day: 3, minute: 9 * 60 + 5 }),
        }),
      ),
      Subscription.emit(
        Message.MovedPointer({
          pointerId: 0,
          clientX: 0,
          clientY: 340,
          maybePoint: Option.some({ day: 3, minute: 9 * 60 + 25 }),
        }),
      ),
      Command.expectNone(),
      expect(draft).toHaveStyle('width', '100%'),
      expect(firstThursdayBlock).toHaveStyle('width', '100%'),
    )
  })
})

const grip = 'pointer-fine:hover:after:bg-foreground/40'
const resizeEdge = 'pointer-fine:before:cursor-ns-resize'

describe('the resize grip on a block', () => {
  test.each([
    { minutes: 15, hasGrip: false },
    { minutes: 30, hasGrip: true },
    { minutes: 40, hasGrip: false },
    { minutes: 60, hasGrip: true },
  ])(
    'a $minutes-minute block keeps its resize edge; the grip shows only clear of its text: $hasGrip',
    ({ minutes, hasGrip }) => {
      const block = role('button', {
        name: `Dentist, 09:00–${clockTime(9 * 60 + minutes)}`,
      })
      scene(
        { update, view },
        given(weekWith([thursdayBlock(dentistFor(minutes))])),
        expect(block).toHaveClass(resizeEdge),
        hasGrip
          ? expect(block).toHaveClass(grip)
          : expect(block).not.toHaveClass(grip),
      )
    },
  )
})

describe('the active hours', () => {
  const hours = selector(`#${gridHoursId}`)

  test('their band runs down the day columns from the start to the end Rust sends', () => {
    scene(
      { update, view },
      given(weekShown),
      expect(hours).toHaveStyle('--active-start', percentOfDay(8 * 60)),
      expect(hours).toHaveStyle('--active-end', percentOfDay(21 * 60)),
    )
  })

  test('changed hours move the band', () => {
    scene(
      { update, view },
      given(
        modifyFields(weekShown, {
          grid: () =>
            GridData.Success({
              data: {
                ...week,
                activeHours: { startMinute: 390, endMinute: 1335 },
              },
            }),
        }),
      ),
      expect(hours).toHaveStyle('--active-start', percentOfDay(390)),
      expect(hours).toHaveStyle('--active-end', percentOfDay(1335)),
    )
  })
})
