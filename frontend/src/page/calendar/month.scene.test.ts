import { Option } from 'effect'
import {
  Command,
  Mount,
  click,
  expect,
  expectOutMessage,
  given,
  label,
  role,
  scene,
  selector,
  text,
  type,
  withViewInputs,
} from 'foldkit/scene'
import { modifyFields } from 'foldkit/struct'
import { describe, test } from 'vitest'

import { ScrollToActiveHours, monthDayId } from './command'
import * as Editor from './editor'
import { FocusTitle } from './editor/command'
import { answer, dentist, emptyGrid, month, weekShown } from './fixture'
import { Message, OutMessage } from './message'
import { Gesture, GridData, GridScroll, Screen } from './model'
import { longDate } from './time'
import { update } from './update'
import { view as pageView } from './view'
import { MeasureMonthLines, monthDraftId } from './view/monthGrid'

const view = withViewInputs(pageView, {
  settingsHref: '/settings',
  transferHref: '/import',
  devicesHref: '/devices',
  maybeSync: Option.none(),
})()

const monthShown = modifyFields(weekShown, {
  maybePlace: () => Option.some({ view: 'month' as const, date: '2026-11-26' }),
  grid: () => GridData.Success({ data: month }),
  gridScroll: () => GridScroll.Due(),
  cache: () => [month],
})

const dayButton = (date: string) =>
  role('button', { name: `Open ${longDate(date)}` })

describe('the month view', () => {
  test('six weeks from Monday, today marked, days outside the month dimmed', () => {
    scene(
      { update, view },
      given(monthShown),
      expect(role('heading', { name: 'November 2026' })).toExist(),
      expect(text('Nov 2026')).toExist(),
      expect(role('button', { name: 'Month' })).toHaveAttr(
        'aria-pressed',
        'true',
      ),
      expect(role('button', { name: 'Next month' })).toExist(),
      expect(dayButton('2026-11-26')).toHaveAttr('aria-current', 'date'),
      expect(dayButton('2026-10-26')).toHaveClass('text-muted-foreground'),
      expect(dayButton('2026-12-06')).toHaveClass('text-muted-foreground'),
      expect(dayButton('2026-11-01')).toHaveClass('text-foreground'),
      expect(selector(`#${monthDayId('2026-10-26')}`)).toHaveClass(
        'bg-muted/40',
      ),
    )
  })

  test('each day lists its events as chips with their start, under the bars of all-day events', () => {
    scene(
      { update, view },
      given(monthShown),
      expect(
        role('list', { name: `Events on ${longDate('2026-11-26')}` }),
      ).toExist(),
      expect(role('button', { name: 'Dentist, 09:00–09:30' })).toHaveText(
        '09:00 Dentist',
      ),
      expect(role('button', { name: 'Dentist, 09:00–09:30' })).toHaveStyle(
        '--fill',
        'var(--type-blue)',
      ),
      expect(role('button', { name: 'Holiday, all day' })).toHaveStyle(
        '--fill',
        'var(--type-green)',
      ),
    )
  })

  test('a day with more events than lines shows "+N more", which opens that day', () => {
    scene(
      { update, view },
      given(monthShown),
      expect(role('button', { name: 'Meeting 2, 10:00–10:30' })).toExist(),
      expect(role('button', { name: 'Meeting 3, 11:00–11:30' })).toBeAbsent(),
      click(role('button', { name: `3 more on ${longDate('2026-11-10')}` })),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'day', date: '2026-11-10' },
        }),
      ),
      Command.resolveAll(
        answer(
          { view: 'day', date: '2026-11-10' },
          emptyGrid('day', '2026-11-10', 1),
        ),
        answer(
          { view: 'day', date: '2026-11-11' },
          emptyGrid('day', '2026-11-11', 1),
        ),
        answer(
          { view: 'day', date: '2026-11-09' },
          emptyGrid('day', '2026-11-09', 1),
        ),
        [ScrollToActiveHours, Message.CompletedScrollToActiveHours()],
      ),
    )
  })

  test('clicking or tapping an empty part of a day opens an all-day draft on it, shown on that day', () => {
    scene(
      { update, view },
      given(monthShown),
      click(selector(`#${monthDayId('2026-11-12')}`)),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      expect(role('form', { name: 'New event' })).toExist(),
      expect(role('checkbox', { name: 'All day' })).toHaveAttr(
        'checked',
        'true',
      ),
      expect(label('First day')).toHaveValue('2026-11-12'),
      expect(selector(`#${monthDraftId}`)).toHaveText('New event'),
    )
  })

  test('clicking a chip opens its event', () => {
    scene(
      { update, view },
      given(monthShown),
      click(role('button', { name: 'Dentist, 09:00–09:30' })),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      expect(role('form', { name: 'Edit event' })).toExist(),
      expect(label('Title')).toHaveValue(dentist.title),
    )
  })

  test('a day number opens that day', () => {
    scene(
      { update, view },
      given(monthShown),
      click(dayButton('2026-11-26')),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'day', date: '2026-11-26' },
        }),
      ),
      Command.resolveAll(
        answer(
          { view: 'day', date: '2026-11-26' },
          emptyGrid('day', '2026-11-26', 1),
        ),
        answer(
          { view: 'day', date: '2026-11-27' },
          emptyGrid('day', '2026-11-27', 1),
        ),
        answer(
          { view: 'day', date: '2026-11-25' },
          emptyGrid('day', '2026-11-25', 1),
        ),
        [ScrollToActiveHours, Message.CompletedScrollToActiveHours()],
      ),
    )
  })

  test('a chip, a day number and "+N more" act as a mouse\'s button goes down; an empty day at the click', () => {
    scene(
      { update, view },
      given(monthShown),
      expect(role('button', { name: 'Dentist, 09:00–09:30' })).toHaveAttr(
        'data-press',
        'down',
      ),
      expect(dayButton('2026-11-26')).toHaveAttr('data-press', 'down'),
      expect(
        role('button', { name: `3 more on ${longDate('2026-11-10')}` }),
      ).toHaveAttr('data-press', 'down'),
      expect(selector(`#${monthDayId('2026-11-12')}`)).not.toHaveAttr(
        'data-press',
      ),
    )
  })

  test('while the panel holds changes, a chip opens only at the click', () => {
    scene(
      { update, view },
      given(monthShown),
      click(role('button', { name: 'Dentist, 09:00–09:30' })),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      expect(role('button', { name: 'Meeting 2, 10:00–10:30' })).toHaveAttr(
        'data-press',
        'down',
      ),
      type(label('Title'), 'Dentist (Dr. Bos)'),
      expect(role('button', { name: 'Meeting 2, 10:00–10:30' })).not.toHaveAttr(
        'data-press',
      ),
    )
  })

  test('on a phone-narrow window a day holds as many lines as measured, then "+N"', () => {
    scene(
      { update, view },
      given(modifyFields(monthShown, { screen: () => Screen.Narrow() })),
      // Before the first measure, three lines, as on a wide window.
      expect(role('button', { name: 'Meeting 2, 10:00–10:30' })).toExist(),
      expect(role('button', { name: 'Meeting 3, 11:00–11:30' })).toBeAbsent(),
      Mount.resolve(
        MeasureMonthLines,
        Message.MeasuredMonthLines({ lines: 4 }),
      ),
      expect(role('button', { name: 'Meeting 3, 11:00–11:30' })).toExist(),
      expect(role('button', { name: 'Meeting 4, 12:00–12:30' })).toBeAbsent(),
      expect(
        role('button', { name: `2 more on ${longDate('2026-11-10')}` }),
      ).toHaveText('+2 more'),
      expect(role('button', { name: 'Dentist, 09:00–09:30' })).toHaveStyle(
        '--fill',
        'var(--type-blue)',
      ),
    )
  })

  test("a finger's hold on a week fills that week from its left edge in 300 ms while it opens", () => {
    scene(
      { update, view },
      given(
        modifyFields(monthShown, {
          gesture: () =>
            Gesture.Opening({
              pointerId: 7,
              pressedAt: 5,
              origin: { x: 300, y: 300 },
              place: { view: 'week', date: '2026-11-16' },
            }),
        }),
      ),
      expect(selector('.origin-left')).toHaveStyle(
        'transition-duration',
        '300ms',
      ),
    )
  })
})
