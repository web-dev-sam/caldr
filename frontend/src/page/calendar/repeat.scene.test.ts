import { Array, Option } from 'effect'
import {
  Command,
  change,
  click,
  expect,
  given,
  inside,
  label,
  role,
  scene,
  submit,
  text,
  type,
  withViewInputs,
} from 'foldkit/scene'
import { modifyFields } from 'foldkit/struct'
import { describe, test } from 'vitest'

import {
  type End,
  type Occurrence,
  type Repeat,
  type TimeGrid,
} from '../../backend'
import * as Editor from './editor'
import {
  AddEvent,
  EditOccurrence,
  FocusOpener,
  FocusPanelControl,
  FocusTitle,
  PreviewRepeat,
  WaitForPreviewPause,
} from './editor/command'
import {
  answer,
  emptyGrid,
  home,
  refetchedWeek,
  seriesShown,
  seriesWeek,
  standup,
  weekShown,
} from './fixture'
import { GridData } from './model'
import { addMinutes, dateOf, longDate } from './time'
import { update } from './update'
import { view as pageView } from './view'

const view = withViewInputs(pageView, {
  settingsHref: '/settings',
  transferHref: '/import',
  devicesHref: '/devices',
  maybeSync: Option.none(),
})()

/** November 2026 on screen, the panel closed; New event drafts Thursday 26 at 10:10. */
const monthShown = modifyFields(weekShown, {
  maybePlace: () => Option.some({ view: 'month' as const, date: '2026-11-26' }),
  grid: () => GridData.Success({ data: monthOf([]) }),
  cache: () => [],
})

/** Rust's month grid around 26 November with `occurrences`, each on its own day. */
function monthOf(occurrences: ReadonlyArray<Occurrence>): TimeGrid {
  const grid = emptyGrid('month', '2026-10-26', 42)
  return {
    ...grid,
    previous: '2026-10-01',
    next: '2026-12-01',
    timed: Array.map(occurrences, occurrence => ({
      occurrence,
      day: grid.days.indexOf(dateOf(occurrence.start)),
      startMinute: 610,
      endMinute: 630,
      column: 0,
      columns: 1,
    })),
  }
}

const occurrenceOn = (
  series: Readonly<{
    eventId: string
    title: string
    repeat: Repeat
    repeatEnd: End
    completable: boolean
  }>,
  date: string,
): Occurrence => {
  const start = `${date}T10:10:00`
  return {
    ...series,
    key: start,
    typeId: home.id,
    when: { kind: 'timed', start, zone: 'Europe/Amsterdam', duration: 20 },
    location: null,
    description: '',
    reminder: { kind: 'typeDefault' },
    start,
    end: addMinutes(start, 20),
    seriesStart: '2026-11-26T10:10:00',
    series: true,
    completed: false,
    missed: false,
  }
}

/** The month grids asked for again after the save: November with the new series, and the months
 *  around it. */
const refetchedMonth = (grid: TimeGrid) =>
  [
    answer({ view: 'month', date: '2026-11-26' }, grid, 1),
    answer(
      { view: 'month', date: '2026-12-01' },
      emptyGrid('month', '2026-11-30', 42),
      1,
    ),
    answer(
      { view: 'month', date: '2026-10-01' },
      emptyGrid('month', '2026-09-28', 35),
      1,
    ),
  ] as const

const openDraft = [
  click(role('button', { name: 'New event' })),
  Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
] as const

/** The preview's pause runs out and Rust answers `request` with `starts`. */
const settlePreview = (request: number, starts: ReadonlyArray<string>) =>
  [
    Command.resolve(
      WaitForPreviewPause,
      Editor.Message.CompletedWaitForPreviewPause({ request }),
    ),
    Command.resolve(
      PreviewRepeat,
      Editor.Message.SucceededPreviewRepeat({ request, starts }),
    ),
  ] as const

const at1010 = (dates: ReadonlyArray<string>) =>
  Array.map(dates, date => `${date}T10:10:00`)

const draftWhen = {
  kind: 'timed',
  date: '2026-11-26',
  time: '10:10',
  zone: 'Europe/Amsterdam',
  duration: 20,
} as const

const rule = (
  freq: 'day' | 'week',
  interval: number,
  byWeekday: Extract<Repeat, { kind: 'rule' }>['byWeekday'],
): Repeat => ({
  kind: 'rule',
  freq,
  interval,
  byWeekday,
  byMonthDay: [],
  byMonth: [],
  bySetPos: [],
  weekStart: 'monday',
})

const form = role('form', { name: 'New event' })

/** Saves the draft `event`, lets the page read November again with `grid`, and puts focus back. */
const saveAndRefetch = (event: AddEventArgs, grid: TimeGrid) =>
  [
    submit(form),
    Command.expectExact(AddEvent({ event, request: 1 })),
    Command.resolve(
      AddEvent,
      Editor.Message.SucceededSaveEvent({ request: 1 }),
    ),
    Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
    Command.resolveAll(...refetchedMonth(grid)),
    expect(form).toBeAbsent(),
  ] as const

type AddEventArgs = Parameters<typeof AddEvent>[0]['event']

const dayList = (date: string) =>
  role('list', { name: `Events on ${longDate(date)}` })

const expectChip = (title: string, date: string, isThere: boolean) =>
  inside(
    dayList(date),
    isThere
      ? expect(role('button', { name: `${title}, 10:10–10:30` })).toExist()
      : expect(role('button', { name: `${title}, 10:10–10:30` })).toBeAbsent(),
  )

describe('setting up a repeat in the panel', () => {
  test('an interval repeat previews its next dates and saves a series on every fifth day', () => {
    const repeat = rule('day', 5, [])
    const series = {
      eventId: '00000000-0000-4000-8000-0000000000a1',
      title: 'Run',
      repeat,
      repeatEnd: { kind: 'never' },
      completable: false,
    } as const
    const dates = ['2026-11-26', '2026-12-01', '2026-12-06']
    scene(
      { update, view },
      given(monthShown),
      ...openDraft,
      type(label('Title'), 'Run'),
      change(role('radio', { name: 'Every' }), 'every'),
      ...settlePreview(2, at1010(['2026-11-26', '2026-11-27'])),
      type(label('Every how many'), '5'),
      Command.expectExact(WaitForPreviewPause({ request: 3 })),
      Command.resolve(
        WaitForPreviewPause,
        Editor.Message.CompletedWaitForPreviewPause({ request: 3 }),
      ),
      Command.expectExact(
        PreviewRepeat({
          repeat,
          end: { kind: 'never' },
          firstDate: '2026-11-26',
          firstTime: '10:10',
          from: null,
          request: 3,
        }),
      ),
      Command.resolve(
        PreviewRepeat,
        Editor.Message.SucceededPreviewRepeat({
          request: 3,
          starts: at1010([...dates, '2026-12-11', '2026-12-16']),
        }),
      ),
      inside(
        role('region', { name: 'Next dates' }),
        expect(text('Thu 26 Nov, 10:10')).toExist(),
        expect(text('Tue 1 Dec, 10:10')).toExist(),
        expect(text('Wed 16 Dec, 10:10')).toExist(),
      ),
      ...saveAndRefetch(
        {
          typeId: home.id,
          title: 'Run',
          when: draftWhen,
          completable: false,
          location: '',
          description: '',
          repeat,
          end: { kind: 'never' },
        },
        monthOf(Array.map(dates, date => occurrenceOn(series, date))),
      ),
      expectChip('Run', '2026-11-26', true),
      expectChip('Run', '2026-11-27', false),
      expectChip('Run', '2026-12-01', true),
      expectChip('Run', '2026-12-06', true),
    )
  })

  test("Weekly starts on the draft's weekday, takes other weekdays, and saves a series on them from its start", () => {
    const repeat = rule('week', 1, [
      { ordinal: null, weekday: 'monday' },
      { ordinal: null, weekday: 'tuesday' },
    ])
    const end = { kind: 'until', date: '2027-02-28' } as const
    const series = {
      eventId: '00000000-0000-4000-8000-0000000000a2',
      title: 'Gym',
      repeat,
      repeatEnd: end,
      completable: false,
    }
    const dates = [
      '2026-11-26',
      '2026-11-30',
      '2026-12-01',
      '2026-12-07',
      '2026-12-08',
    ]
    scene(
      { update, view },
      given(monthShown),
      ...openDraft,
      type(label('Title'), 'Gym'),
      change(role('radio', { name: 'Weekly' }), 'weekly'),
      ...settlePreview(2, at1010(['2026-11-26', '2026-12-03'])),
      expect(role('checkbox', { name: 'Thursday' })).toBeChecked(),
      expect(role('checkbox', { name: 'Monday' })).not.toBeChecked(),
      expect(label('Every how many')).toBeAbsent(),
      click(role('checkbox', { name: 'Monday' })),
      ...settlePreview(3, at1010(['2026-11-26', '2026-11-30'])),
      click(role('checkbox', { name: 'Tuesday' })),
      ...settlePreview(4, at1010(['2026-11-26', '2026-11-30'])),
      click(role('checkbox', { name: 'Thursday' })),
      ...settlePreview(5, at1010(dates)),
      expect(role('checkbox', { name: 'Monday' })).toBeChecked(),
      expect(role('checkbox', { name: 'Tuesday' })).toBeChecked(),
      expect(role('checkbox', { name: 'Thursday' })).not.toBeChecked(),
      change(role('radio', { name: 'On date' }), 'until'),
      ...settlePreview(6, at1010(dates)),
      expect(label('Last date')).toHaveValue('2027-02-01'),
      type(label('Last date'), '2027-02-28'),
      ...settlePreview(7, at1010(dates)),
      inside(
        role('region', { name: 'Next dates' }),
        expect(text('Thu 26 Nov, 10:10')).toExist(),
        expect(text('Mon 30 Nov, 10:10')).toExist(),
        expect(text('Tue 1 Dec, 10:10')).toExist(),
      ),
      ...saveAndRefetch(
        {
          typeId: home.id,
          title: 'Gym',
          when: draftWhen,
          completable: false,
          location: '',
          description: '',
          repeat,
          end,
        },
        monthOf(Array.map(dates, date => occurrenceOn(series, date))),
      ),
      expectChip('Gym', '2026-11-26', true),
      expectChip('Gym', '2026-11-27', false),
      expectChip('Gym', '2026-11-30', true),
      expectChip('Gym', '2026-12-01', true),
      expectChip('Gym', '2026-12-03', false),
    )
  })

  test('Every 1 week on chosen days saves the same rule as Weekly', () => {
    const repeat = rule('week', 1, [
      { ordinal: null, weekday: 'monday' },
      { ordinal: null, weekday: 'thursday' },
    ])
    scene(
      { update, view },
      given(monthShown),
      ...openDraft,
      type(label('Title'), 'Gym'),
      change(role('radio', { name: 'Every' }), 'every'),
      ...settlePreview(2, at1010(['2026-11-26'])),
      change(label('Unit'), 'week'),
      ...settlePreview(3, at1010(['2026-11-26', '2026-12-03'])),
      click(role('checkbox', { name: 'Monday' })),
      ...settlePreview(4, at1010(['2026-11-26', '2026-11-30'])),
      ...saveAndRefetch(
        {
          typeId: home.id,
          title: 'Gym',
          when: draftWhen,
          completable: false,
          location: '',
          description: '',
          repeat,
          end: { kind: 'never' },
        },
        monthOf([]),
      ),
    )
  })

  test('Every after Weekly counts in weeks, with the days picked still on', () => {
    scene(
      { update, view },
      given(monthShown),
      ...openDraft,
      change(role('radio', { name: 'Weekly' }), 'weekly'),
      ...settlePreview(2, at1010(['2026-11-26'])),
      click(role('checkbox', { name: 'Monday' })),
      ...settlePreview(3, at1010(['2026-11-26', '2026-11-30'])),
      change(role('radio', { name: 'Every' }), 'every'),
      expect(label('Every how many')).toHaveValue('1'),
      expect(label('Unit')).toHaveValue('week'),
      expect(role('checkbox', { name: 'Monday' })).toBeChecked(),
      expect(role('checkbox', { name: 'Thursday' })).toBeChecked(),
    )
  })

  test('a pattern starts with day 1 on; a longer cycle and a day ticked save the series on its cycle', () => {
    const repeat = { kind: 'cycle', pattern: [true, true, false] } as const
    const series = {
      eventId: '00000000-0000-4000-8000-0000000000a3',
      title: 'Training',
      repeat,
      repeatEnd: { kind: 'never' },
      completable: false,
    } as const
    const dates = ['2026-11-26', '2026-11-27', '2026-11-29', '2026-11-30']
    scene(
      { update, view },
      given(monthShown),
      ...openDraft,
      type(label('Title'), 'Training'),
      change(role('radio', { name: 'Pattern' }), 'pattern'),
      ...settlePreview(2, at1010(['2026-11-26', '2026-11-28'])),
      expect(role('checkbox', { name: 'Day 1' })).toBeChecked(),
      expect(role('checkbox', { name: 'Day 2' })).not.toBeChecked(),
      click(role('button', { name: 'Longer cycle' })),
      ...settlePreview(3, at1010(['2026-11-26', '2026-11-29'])),
      click(role('checkbox', { name: 'Day 2' })),
      ...settlePreview(4, at1010([...dates, '2026-12-02'])),
      expect(role('checkbox', { name: 'Day 3' })).not.toBeChecked(),
      expect(text('Sun 29 Nov, 10:10')).toExist(),
      ...saveAndRefetch(
        {
          typeId: home.id,
          title: 'Training',
          when: draftWhen,
          completable: false,
          location: '',
          description: '',
          repeat,
          end: { kind: 'never' },
        },
        monthOf(Array.map(dates, date => occurrenceOn(series, date))),
      ),
      expectChip('Training', '2026-11-26', true),
      expectChip('Training', '2026-11-27', true),
      expectChip('Training', '2026-11-28', false),
      expectChip('Training', '2026-11-29', true),
      expectChip('Training', '2026-11-30', true),
    )
  })

  test('a repeat after checking off can always be checked off, and saves a series that waits for the check-off', () => {
    const repeat = { kind: 'afterCompleted', days: 3 } as const
    const series = {
      eventId: '00000000-0000-4000-8000-0000000000a4',
      title: 'Water plants',
      repeat,
      repeatEnd: { kind: 'never' },
      completable: true,
    } as const
    scene(
      { update, view },
      given(monthShown),
      ...openDraft,
      type(label('Title'), 'Water plants'),
      change(role('radio', { name: 'After done' }), 'afterCompleted'),
      ...settlePreview(2, at1010(['2026-11-26'])),
      expect(role('checkbox', { name: 'Can be checked off' })).toBeChecked(),
      expect(role('checkbox', { name: 'Can be checked off' })).toBeDisabled(),
      type(label('Days after checking off'), '3'),
      ...settlePreview(3, at1010(['2026-11-26'])),
      expect(text('Thu 26 Nov, 10:10')).toExist(),
      expect(text('Then 3 days after each check-off.')).toExist(),
      ...saveAndRefetch(
        {
          typeId: home.id,
          title: 'Water plants',
          when: draftWhen,
          completable: false,
          location: '',
          description: '',
          repeat,
          end: { kind: 'never' },
        },
        monthOf([occurrenceOn(series, '2026-11-26')]),
      ),
      expectChip('Water plants', '2026-11-26', true),
      expect(
        role('checkbox', { name: 'Check off Water plants, Thu 26' }),
      ).not.toBeChecked(),
    )
  })
})

describe('the preview', () => {
  test("Rust's refusal shows inline, and going back to None hides the preview", () => {
    scene(
      { update, view },
      given(monthShown),
      ...openDraft,
      change(role('radio', { name: 'Pattern' }), 'pattern'),
      ...settlePreview(2, at1010(['2026-11-26'])),
      click(role('button', { name: 'Shorter cycle' })),
      Command.resolve(
        WaitForPreviewPause,
        Editor.Message.CompletedWaitForPreviewPause({ request: 3 }),
      ),
      Command.resolve(
        PreviewRepeat,
        Editor.Message.FailedPreviewRepeat({
          request: 3,
          reason: 'A pattern is 2 to 60 days long.',
        }),
      ),
      inside(
        role('region', { name: 'Next dates' }),
        expect(text('A pattern is 2 to 60 days long.')).toExist(),
      ),
      change(role('radio', { name: 'None' }), 'none'),
      expect(role('region', { name: 'Next dates' })).toBeAbsent(),
    )
  })

  test("a start Rust cannot read gets its refusal in the preview's place", () => {
    scene(
      { update, view },
      given(monthShown),
      ...openDraft,
      change(role('radio', { name: 'Every' }), 'every'),
      ...settlePreview(2, at1010(['2026-11-26'])),
      type(label('Date'), '2026-11-3'),
      Command.resolve(
        WaitForPreviewPause,
        Editor.Message.CompletedWaitForPreviewPause({ request: 3 }),
      ),
      Command.expectExact(
        PreviewRepeat({
          repeat: rule('day', 1, []),
          end: { kind: 'never' },
          firstDate: '2026-11-3',
          firstTime: '10:10',
          from: null,
          request: 3,
        }),
      ),
      Command.resolve(
        PreviewRepeat,
        Editor.Message.FailedPreviewRepeat({
          request: 3,
          reason: 'A date reads YYYY-MM-DD.',
        }),
      ),
      inside(
        role('region', { name: 'Next dates' }),
        expect(text('A date reads YYYY-MM-DD.')).toExist(),
      ),
    )
  })
})

describe('changing the repeat of a series', () => {
  test('a series opens with its repeat, and a change to it is never for one occurrence', () => {
    const everyOther = rule('day', 2, [])
    scene(
      { update, view },
      given(seriesShown),
      click(role('button', { name: 'Standup, 11:00–11:20' })),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(
        PreviewRepeat,
        Editor.Message.SucceededPreviewRepeat({
          request: 1,
          starts: ['2026-11-26T11:00:00'],
        }),
      ),
      expect(role('radio', { name: 'Every' })).toBeChecked(),
      expect(label('Every how many')).toHaveValue('1'),
      expect(role('radio', { name: 'On date' })).toBeChecked(),
      type(label('Every how many'), '2'),
      ...settlePreview(2, ['2026-11-26T11:00:00', '2026-11-28T11:00:00']),
      submit(role('form', { name: 'Edit event' })),
      Command.resolve(
        FocusPanelControl,
        Editor.Message.CompletedFocusPanelControl(),
      ),
      inside(
        role('group', { name: 'This event repeats. Save the changes for:' }),
        expect(role('button', { name: 'Only this' })).toBeAbsent(),
        click(role('button', { name: 'All' })),
      ),
      Command.expectExact(
        EditOccurrence({
          id: standup.eventId,
          key: standup.key,
          scope: 'all',
          patch: {
            typeId: null,
            title: null,
            when: null,
            completable: null,
            location: null,
            description: null,
            repeat: everyOther,
          },
          request: 1,
        }),
      ),
      Command.resolve(
        EditOccurrence,
        Editor.Message.SucceededSaveEvent({ request: 1 }),
      ),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      Command.resolveAll(...refetchedWeek),
    )
  })

  test('a series every week on Monday and Tuesday, started on a Sunday, opens as Weekly with its days', () => {
    const days = (
      ...weekdays: ReadonlyArray<'monday' | 'tuesday' | 'wednesday'>
    ) =>
      rule(
        'week',
        1,
        Array.map(weekdays, weekday => ({ ordinal: null, weekday })),
      )
    const tuesday = '2026-11-24T11:00:00'
    // NOTE: the standup's series starts on Sunday 1 November.
    const weeklyStandup: Occurrence = {
      ...standup,
      key: tuesday,
      start: tuesday,
      end: addMinutes(tuesday, 20),
      when: {
        kind: 'timed',
        start: tuesday,
        zone: 'Europe/Amsterdam',
        duration: 20,
      },
      repeat: days('monday', 'tuesday'),
    }
    const grid: TimeGrid = {
      ...seriesWeek,
      timed: Array.map(seriesWeek.timed, block =>
        block.occurrence === standup
          ? { ...block, occurrence: weeklyStandup, day: 1 }
          : block,
      ),
    }
    scene(
      { update, view },
      given(
        modifyFields(seriesShown, {
          grid: () => GridData.Success({ data: grid }),
          cache: () => [grid],
        }),
      ),
      click(role('button', { name: 'Standup, 11:00–11:20' })),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(
        PreviewRepeat,
        Editor.Message.SucceededPreviewRepeat({
          request: 1,
          starts: [tuesday, '2026-11-30T11:00:00'],
        }),
      ),
      expect(role('radio', { name: 'Weekly' })).toBeChecked(),
      expect(role('checkbox', { name: 'Monday' })).toBeChecked(),
      expect(role('checkbox', { name: 'Tuesday' })).toBeChecked(),
      expect(role('checkbox', { name: 'Sunday' })).not.toBeChecked(),
      click(role('checkbox', { name: 'Wednesday' })),
      ...settlePreview(2, [tuesday, '2026-11-25T11:00:00']),
      submit(role('form', { name: 'Edit event' })),
      Command.resolve(
        FocusPanelControl,
        Editor.Message.CompletedFocusPanelControl(),
      ),
      inside(
        role('group', { name: 'This event repeats. Save the changes for:' }),
        click(role('button', { name: 'All' })),
      ),
      Command.expectExact(
        EditOccurrence({
          id: standup.eventId,
          key: tuesday,
          scope: 'all',
          patch: {
            typeId: null,
            title: null,
            when: null,
            completable: null,
            location: null,
            description: null,
            repeat: days('monday', 'tuesday', 'wednesday'),
          },
          request: 1,
        }),
      ),
      Command.resolve(
        EditOccurrence,
        Editor.Message.SucceededSaveEvent({ request: 1 }),
      ),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      Command.resolveAll(...refetchedWeek),
    )
  })
})
