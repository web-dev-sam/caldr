import { Option, Result } from 'effect'
import {
  Command,
  expectNoOutMessage,
  expectOutMessage,
  given,
  message,
  model,
  story,
} from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'
import { describe, expect, test } from 'vitest'

import {
  LayOutDraft,
  ListTypes,
  LoadClock,
  LoadGrid,
  LogNavTiming,
  ScrollToActiveHours,
  WaitForNextMinute,
  monthGridId,
} from './command'
import * as Editor from './editor'
import { FocusTitle } from './editor/command'
import { Panel } from './editor/model'
import {
  answer,
  clock,
  emptyGrid,
  home,
  laidOutDraft,
  month,
  refetchedWeek,
  thursday,
  week,
  weekOf,
  weekShown,
  work,
} from './fixture'
import { Message, OutMessage } from './message'
import {
  ClockData,
  GridData,
  GridScroll,
  type Model,
  type Place,
  Screen,
} from './model'
import { changedPlace, init, left, update } from './update'

const nextWeek: Place = { view: 'week', date: '2026-12-03' }
const weekAfter: Place = { view: 'week', date: '2026-12-10' }
const lastWeek: Place = { view: 'week', date: '2026-11-19' }

/** Thursday's week on screen with the weeks on either side already read. */
const weeksAround: Model = modifyFields(weekShown, {
  cache: () => [weekOf('2026-11-16'), week, weekOf('2026-11-30')],
})

const november: Place = { view: 'month', date: '2026-11-26' }
const december = emptyGrid('month', '2026-11-30', 35)
const october = emptyGrid('month', '2026-09-28', 35)

/** November on screen, the months on either side read: a week opens at the active hours again. */
const monthShown: Model = modifyFields(weekShown, {
  maybePlace: () => Option.some(november),
  grid: () => GridData.Success({ data: month }),
  gridScroll: () => GridScroll.Due(),
  cache: () => [october, month, december],
})

const openFields = (model: Model) =>
  Panel.match(model.editor.panel, {
    Closed: () => {
      throw new Error('the panel is closed')
    },
    Open: open => open,
  })

describe('loading the grid', () => {
  test('opening on a place asks for it and its neighbours, and scrolls the time grid to the active hours once', () => {
    const opened = init(Option.some(thursday))
    expect(opened.commands?.map(({ name }) => name)).toEqual([
      'ListTypes',
      'LoadHiddenTypes',
      'LoadClock',
      'LoadGrid',
      'LoadGrid',
      'LoadGrid',
    ])
    expect(opened.model.pendingGrids).toEqual([thursday, nextWeek, lastWeek])
    story(
      update,
      given(opened.model),
      message(
        Message.SettledLoadGrid({
          place: thursday,
          generation: 0,
          result: Result.succeed(week),
        }),
      ),
      Command.expectExact(ScrollToActiveHours({ startMinute: 480 })),
      Command.resolve(
        ScrollToActiveHours,
        Message.CompletedScrollToActiveHours(),
      ),
      message(
        Message.SettledLoadGrid({
          place: nextWeek,
          generation: 0,
          result: Result.succeed(weekOf('2026-11-30')),
        }),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.grid).toEqual(GridData.Success({ data: week }))
        expect(model.cache).toHaveLength(2)
        expect(model.pendingGrids).toEqual([lastWeek])
      }),
    )
  })

  test('the next week read before shows at once, and only the new neighbour is asked for', () => {
    story(
      update,
      given(weeksAround),
      message(Message.ClickedNext()),
      expectOutMessage(OutMessage.RequestedPlace({ place: nextWeek })),
      Command.expectExact(LoadGrid({ place: weekAfter, generation: 0 })),
      model(model => {
        expect(model.grid).toEqual(
          GridData.Success({ data: weekOf('2026-11-30') }),
        )
      }),
      Command.resolve(...answer(weekAfter, weekOf('2026-12-07'))),
      message(Message.ClickedPrevious()),
      expectOutMessage(OutMessage.RequestedPlace({ place: thursday })),
      Command.expectNone(),
      model(model => {
        expect(model.grid).toEqual(GridData.Success({ data: week }))
      }),
    )
  })

  test('a week not read yet keeps the old one on screen until it arrives; a neighbour arriving first waits', () => {
    story(
      update,
      given(weekShown),
      message(Message.ClickedNext()),
      Command.expectExact(
        LoadGrid({ place: nextWeek, generation: 0 }),
        LoadGrid({ place: weekAfter, generation: 0 }),
      ),
      model(model => {
        expect(model.grid).toEqual(GridData.Refreshing({ data: week }))
      }),
      Command.resolve(...answer(weekAfter, weekOf('2026-12-07'))),
      model(model => {
        expect(model.grid).toEqual(GridData.Refreshing({ data: week }))
      }),
      Command.resolve(...answer(nextWeek, weekOf('2026-11-30'))),
      model(model => {
        expect(model.grid).toEqual(
          GridData.Success({ data: weekOf('2026-11-30') }),
        )
      }),
    )
  })

  test("a neighbour that fails to load is let go; the place on screen shows Rust's refusal", () => {
    story(
      update,
      given(weekShown),
      message(Message.ClickedNext()),
      Command.resolve(
        LoadGrid({ place: weekAfter, generation: 0 }),
        Message.SettledLoadGrid({
          place: weekAfter,
          generation: 0,
          result: Result.fail('Saving failed: disk full'),
        }),
      ),
      model(model => {
        expect(model.grid).toEqual(GridData.Refreshing({ data: week }))
        expect(model.pendingGrids).toEqual([nextWeek])
      }),
      Command.resolve(
        LoadGrid({ place: nextWeek, generation: 0 }),
        Message.SettledLoadGrid({
          place: nextWeek,
          generation: 0,
          result: Result.fail('Saving failed: disk full'),
        }),
      ),
      model(model => {
        expect(model.grid).toEqual(
          GridData.Failure({ error: 'Saving failed: disk full' }),
        )
        expect(model.gridScroll).toEqual(GridScroll.Due())
      }),
      message(Message.ClickedRetryLoadGrid()),
      Command.expectExact(
        LoadGrid({ place: nextWeek, generation: 0 }),
        LoadGrid({ place: weekAfter, generation: 0 }),
      ),
      Command.resolve(...answer(nextWeek, weekOf('2026-11-30'))),
      Command.expectHas(ScrollToActiveHours({ startMinute: 480 })),
      Command.resolveAll(answer(weekAfter, weekOf('2026-12-07')), [
        ScrollToActiveHours,
        Message.CompletedScrollToActiveHours(),
      ]),
    )
  })

  test('a save empties the cache and asks again; answers asked for before it are dropped', () => {
    story(
      update,
      given(
        modifyFields(weeksAround, {
          pendingGrids: () => [weekAfter],
        }),
      ),
      message(
        Message.GotEditorMessage({
          message: Editor.Message.SucceededSaveEvent({ request: 1 }),
        }),
      ),
      Command.expectExact(...refetchedWeek.map(([command]) => command)),
      model(model => {
        expect(model.generation).toBe(1)
        expect(model.cache).toEqual([])
        expect(model.grid).toEqual(GridData.Refreshing({ data: week }))
      }),
      Command.resolveAll(...refetchedWeek),
      message(
        Message.SettledLoadGrid({
          place: weekAfter,
          generation: 0,
          result: Result.succeed(weekOf('2026-12-07')),
        }),
      ),
      model(model => {
        expect(model.grid).toEqual(GridData.Success({ data: week }))
        expect(model.cache).toHaveLength(3)
      }),
    )
  })

  test('the place already there asks for nothing', () => {
    const unchanged = changedPlace(weekShown, Option.some(thursday))
    expect(unchanged.model).toEqual(weekShown)
    expect(unchanged.commands).toEqual([])
    expect(unchanged.outMessage).toBeUndefined()
    story(
      update,
      given(weekShown),
      message(Message.SelectedView({ view: 'week' })),
      expectNoOutMessage(),
      Command.expectNone(),
    )
  })

  test('a press while the grid is loading steps from the place asked for, not the grid on screen', () => {
    story(
      update,
      given(
        modifyFields(weekShown, {
          maybePlace: () => Option.some(nextWeek),
          grid: () => GridData.Refreshing({ data: week }),
          pendingGrids: () => [nextWeek, weekAfter],
        }),
      ),
      message(Message.ClickedNext()),
      expectOutMessage(OutMessage.RequestedPlace({ place: weekAfter })),
      Command.expectExact(
        LoadGrid({
          place: { view: 'week', date: '2026-12-17' },
          generation: 0,
        }),
      ),
      Command.resolve(
        ...answer({ view: 'week', date: '2026-12-17' }, weekOf('2026-12-14')),
      ),
      message(
        Message.SettledLoadGrid({
          place: weekAfter,
          generation: 0,
          result: Result.succeed(weekOf('2026-12-07')),
        }),
      ),
      model(model => {
        expect(model.grid).toEqual(
          GridData.Success({ data: weekOf('2026-12-07') }),
        )
      }),
    )
  })
})

describe('the active hours', () => {
  const early = { startMinute: 390, endMinute: 1320 }

  test('the time grid opens at the active hours Rust sends with it', () => {
    story(
      update,
      given(init(Option.some(thursday)).model),
      message(
        Message.SettledLoadGrid({
          place: thursday,
          generation: 0,
          result: Result.succeed({ ...week, activeHours: early }),
        }),
      ),
      Command.expectExact(ScrollToActiveHours({ startMinute: 390 })),
      Command.resolve(
        ScrollToActiveHours,
        Message.CompletedScrollToActiveHours(),
      ),
      model(model => {
        expect(model.gridScroll).toEqual(GridScroll.Kept())
      }),
    )
  })

  test('back from another page, the days are read again and the grid opens at the active hours again', () => {
    const back = changedPlace(left(weekShown), Option.some(thursday))
    expect(back.commands?.map(({ name, args }) => ({ name, args }))).toEqual(
      refetchedWeek.map(([{ name, args }]) => ({ name, args })),
    )
    expect(back.model.grid).toEqual(GridData.Refreshing({ data: week }))
    story(
      update,
      given(back.model),
      message(
        Message.SettledLoadGrid({
          place: thursday,
          generation: 1,
          result: Result.succeed({ ...week, activeHours: early }),
        }),
      ),
      Command.expectExact(ScrollToActiveHours({ startMinute: 390 })),
      Command.resolve(
        ScrollToActiveHours,
        Message.CompletedScrollToActiveHours(),
      ),
    )
  })

  test('a grid read while the calendar is away scrolls nothing', () => {
    const away = left(weekShown)
    story(
      update,
      given(away),
      message(Message.ChangedCalendarElsewhere()),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([home, work]) }),
      ),
      Command.resolveAll(...refetchedWeek),
      Command.expectNone(),
      model(model => {
        expect(model.gridScroll).toEqual(GridScroll.Away())
      }),
    )
  })
})

describe('Today', () => {
  test('on a week that holds today, the place becomes today without a step in the history', () => {
    story(
      update,
      given(
        modifyFields(weekShown, {
          maybePlace: () => Option.some({ view: 'week', date: '2026-11-23' }),
        }),
      ),
      message(Message.ClickedToday()),
      expectOutMessage(OutMessage.ReplacedPlace({ place: thursday })),
      Command.expectNone(),
      model(model => {
        expect(model.maybePlace).toEqual(Option.some(thursday))
      }),
      message(Message.ClickedToday()),
      expectNoOutMessage(),
      Command.expectNone(),
    )
  })

  test('elsewhere, it goes to today in the view shown', () => {
    const today: Place = { view: 'day', date: '2026-11-26' }
    story(
      update,
      given(
        modifyFields(weekShown, {
          maybePlace: () => Option.some({ view: 'day', date: '2027-01-04' }),
          grid: () =>
            GridData.Success({ data: emptyGrid('day', '2027-01-04', 1) }),
        }),
      ),
      message(Message.ClickedToday()),
      expectOutMessage(OutMessage.RequestedPlace({ place: today })),
      Command.resolveAll(
        answer(today, emptyGrid('day', '2026-11-26', 1)),
        answer(
          { view: 'day', date: '2026-11-27' },
          emptyGrid('day', '2026-11-27', 1),
        ),
        answer(
          { view: 'day', date: '2026-11-25' },
          emptyGrid('day', '2026-11-25', 1),
        ),
      ),
    )
  })
})

describe('the month view', () => {
  test('the switch opens the month of the day shown; the arrows step a month to its 1st', () => {
    story(
      update,
      given(weekShown),
      message(Message.SelectedView({ view: 'month' })),
      expectOutMessage(OutMessage.RequestedPlace({ place: november })),
      Command.expectExact(
        LoadGrid({ place: november, generation: 0 }),
        LoadGrid({
          place: { view: 'month', date: '2026-12-01' },
          generation: 0,
        }),
        LoadGrid({
          place: { view: 'month', date: '2026-10-01' },
          generation: 0,
        }),
      ),
      Command.resolveAll(
        answer(november, month),
        answer({ view: 'month', date: '2026-12-01' }, december),
        answer({ view: 'month', date: '2026-10-01' }, october),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.grid).toEqual(GridData.Success({ data: month }))
      }),
    )
    story(
      update,
      given(monthShown),
      message(Message.ClickedNext()),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'month', date: '2026-12-01' },
        }),
      ),
      model(model => {
        expect(model.grid).toEqual(GridData.Success({ data: december }))
      }),
      Command.resolve(
        ...answer(
          { view: 'month', date: '2027-01-01' },
          emptyGrid('month', '2026-12-28', 42),
        ),
      ),
    )
  })

  test("the month's address names no day, so it keeps the day it was opened from", () => {
    const unchanged = changedPlace(
      monthShown,
      Option.some({ view: 'month', date: '2026-11-01' }),
    )
    expect(unchanged.model).toEqual(monthShown)
    expect(unchanged.commands).toEqual([])
    expect(unchanged.outMessage).toBeUndefined()
  })

  test('back to the week, the time grid opens scrolled to the active hours', () => {
    story(
      update,
      given(monthShown),
      message(Message.SelectedView({ view: 'week' })),
      expectOutMessage(OutMessage.RequestedPlace({ place: thursday })),
      Command.resolveAll(
        answer({ view: 'week', date: '2026-11-26' }, week),
        answer(nextWeek, weekOf('2026-11-30')),
        answer(lastWeek, weekOf('2026-11-16')),
      ),
      Command.expectExact(ScrollToActiveHours({ startMinute: 480 })),
      Command.resolve(
        ScrollToActiveHours,
        Message.CompletedScrollToActiveHours(),
      ),
    )
  })

  test('pressing an empty part of a day opens an all-day draft on it; its number opens the day', () => {
    story(
      update,
      given(monthShown),
      message(Message.ClickedEmptyDay({ date: '2026-11-10' })),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      model(model => {
        const open = openFields(model)
        expect(open.opener).toBe(monthGridId)
        expect(open.fields).toMatchObject({
          kind: 'allDay',
          date: '2026-11-10',
          days: '1',
          time: '09:00',
        })
      }),
    )
    story(
      update,
      given(monthShown),
      message(Message.ClickedDayNumber({ date: '2026-11-10' })),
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
})

describe('keyboard shortcuts', () => {
  test('→ goes to the next week and, in dev builds, times it until it has painted (from the cache)', () => {
    story(
      update,
      given(weeksAround),
      message(Message.PressedShortcut({ shortcut: 'next', pressedAt: 100 })),
      expectOutMessage(OutMessage.RequestedPlace({ place: nextWeek })),
      Command.expectExact(
        LoadGrid({ place: weekAfter, generation: 0 }),
        LogNavTiming({ pressedAt: 100, place: nextWeek, isCacheHit: true }),
      ),
      Command.resolve(LogNavTiming, Message.CompletedLogNavTiming()),
      Command.resolve(...answer(weekAfter, weekOf('2026-12-07'))),
      model(model => {
        expect(model.maybeNavTiming).toEqual(Option.none())
      }),
    )
  })

  test('a week not read yet is timed once its answer is on screen', () => {
    story(
      update,
      given(weekShown),
      message(
        Message.PressedShortcut({ shortcut: 'previous', pressedAt: 100 }),
      ),
      Command.expectExact(
        LoadGrid({ place: lastWeek, generation: 0 }),
        LoadGrid({
          place: { view: 'week', date: '2026-11-12' },
          generation: 0,
        }),
      ),
      Command.resolve(...answer(lastWeek, weekOf('2026-11-16'))),
      Command.expectExact(
        LoadGrid({
          place: { view: 'week', date: '2026-11-12' },
          generation: 0,
        }),
        LogNavTiming({ pressedAt: 100, place: lastWeek, isCacheHit: false }),
      ),
      Command.resolve(LogNavTiming, Message.CompletedLogNavTiming()),
      Command.resolve(
        ...answer({ view: 'week', date: '2026-11-12' }, weekOf('2026-11-09')),
      ),
    )
  })

  test('T, D, W and M do what their buttons do; a key that moves nothing is not timed', () => {
    story(
      update,
      given(monthShown),
      message(Message.PressedShortcut({ shortcut: 'month', pressedAt: 1 })),
      expectNoOutMessage(),
      Command.expectNone(),
      message(Message.PressedShortcut({ shortcut: 'day', pressedAt: 2 })),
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
        [LogNavTiming, Message.CompletedLogNavTiming()],
        [ScrollToActiveHours, Message.CompletedScrollToActiveHours()],
      ),
      message(Message.PressedShortcut({ shortcut: 'today', pressedAt: 3 })),
      expectNoOutMessage(),
      Command.expectNone(),
    )
  })

  test('N opens a new event, as the button does', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedShortcut({ shortcut: 'newEvent', pressedAt: 1 })),
      Command.expectExact(
        FocusTitle(),
        LayOutDraft({
          ask: {
            view: 'week',
            date: '2026-11-23',
            generation: 0,
            when: {
              kind: 'timed',
              date: '2026-11-26',
              time: '10:10',
              zone: 'Europe/Amsterdam',
              duration: 20,
            },
          },
          request: 1,
        }),
      ),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(LayOutDraft, laidOutDraft(1)),
      model(model => {
        expect(openFields(model).fields).toMatchObject({
          kind: 'timed',
          date: '2026-11-26',
          time: '10:10',
        })
      }),
    )
  })
})

/** The minute clock never stops: every read, answered or failed, arms the next wait. A story about it
 *  ends with that wait pending, which `story` refuses; the refusal naming that wait alone is the end
 *  such a story expects. */
const expectClockRunning = (seconds: number, clockStory: () => void) =>
  expect(clockStory).toThrow(
    new RegExp(
      `without resolvers:\\s+WaitForNextMinute \\{"seconds":${seconds}\\}\\s+Every Command`,
    ),
  )

describe('the clock and the window', () => {
  test("at / the page chooses today's week once the clock is read, on a narrow window too", () => {
    expectClockRunning(30, () =>
      story(
        update,
        given(
          modifyFields(weekShown, {
            maybePlace: () => Option.none(),
            clock: () => ClockData.Loading(),
            screen: () => Screen.Narrow(),
          }),
        ),
        message(
          Message.SettledLoadClock({
            request: 0,
            result: Result.succeed(clock),
          }),
        ),
        expectOutMessage(
          OutMessage.ChoseHome({
            place: { view: 'week', date: '2026-11-26' },
          }),
        ),
      ),
    )
  })

  test('a resize across a line changes the window kept, and nothing moves', () => {
    story(
      update,
      given(weekShown),
      message(Message.ChangedScreen({ screen: Screen.Narrow() })),
      expectNoOutMessage(),
      Command.expectNone(),
      model(model => {
        expect(model.screen).toEqual(Screen.Narrow())
      }),
      message(Message.ChangedScreen({ screen: Screen.Medium() })),
      model(model => {
        expect(model.screen).toEqual(Screen.Medium())
      }),
      message(Message.ChangedScreen({ screen: Screen.Wide() })),
      model(model => {
        expect(model.screen).toEqual(Screen.Wide())
      }),
    )
  })

  test('the clock is read again when the minute turns', () => {
    expectClockRunning(30, () =>
      story(
        update,
        given(weekShown),
        message(
          Message.SettledLoadClock({
            request: 0,
            result: Result.succeed(clock),
          }),
        ),
        Command.expectExact(WaitForNextMinute({ seconds: 30 })),
        Command.resolve(
          WaitForNextMinute,
          Message.CompletedWaitForNextMinute(),
        ),
        Command.expectExact(LoadClock({ request: 1 })),
        Command.resolve(
          LoadClock,
          Message.SettledLoadClock({
            request: 1,
            result: Result.succeed(clock),
          }),
        ),
        Command.expectExact(WaitForNextMinute({ seconds: 30 })),
      ),
    )
  })

  test('a failed read is tried again a minute later, so the clock keeps going', () => {
    expectClockRunning(30, () =>
      story(
        update,
        given(weekShown),
        message(
          Message.SettledLoadClock({
            request: 0,
            result: Result.fail('stopped'),
          }),
        ),
        Command.expectExact(WaitForNextMinute({ seconds: 0 })),
        Command.resolve(
          WaitForNextMinute,
          Message.CompletedWaitForNextMinute(),
        ),
        Command.expectExact(LoadClock({ request: 1 })),
        Command.resolve(
          LoadClock,
          Message.SettledLoadClock({
            request: 1,
            result: Result.succeed(clock),
          }),
        ),
        model(model => {
          expect(model.clock).toEqual(ClockData.Success({ data: clock }))
        }),
        Command.expectExact(WaitForNextMinute({ seconds: 30 })),
      ),
    )
  })

  test('a new home zone asks for the grids again', () => {
    expectClockRunning(30, () =>
      story(
        update,
        given(weekShown),
        message(
          Message.SettledLoadClock({
            request: 0,
            result: Result.succeed({ ...clock, zone: 'America/New_York' }),
          }),
        ),
        Command.expectExact(
          WaitForNextMinute({ seconds: 30 }),
          ...refetchedWeek.map(([command]) => command),
        ),
        Command.resolveAll(...refetchedWeek),
      ),
    )
  })

  test('a zone change heard from the phone asks for the grids again, with no second minute wait', () => {
    story(
      update,
      given(weekShown),
      message(
        Message.ChangedZone({ clock: { ...clock, zone: 'America/New_York' } }),
      ),
      model(model => {
        expect(model.clock).toEqual(
          ClockData.Success({ data: { ...clock, zone: 'America/New_York' } }),
        )
      }),
      Command.expectExact(...refetchedWeek.map(([command]) => command)),
      Command.resolveAll(...refetchedWeek),
    )
    story(
      update,
      given(weekShown),
      message(Message.ChangedZone({ clock })),
      Command.expectNone(),
    )
  })

  test('a clock read made before a zone change is stale: the new zone stays, the minute goes on', () => {
    const newYork = { ...clock, zone: 'America/New_York' }
    expectClockRunning(30, () =>
      story(
        update,
        given(weekShown),
        message(Message.ChangedZone({ clock: newYork })),
        Command.resolveAll(...refetchedWeek),
        message(
          Message.SettledLoadClock({
            request: 0,
            result: Result.succeed(clock),
          }),
        ),
        model(model => {
          expect(model.clock).toEqual(ClockData.Success({ data: newYork }))
        }),
        Command.expectExact(WaitForNextMinute({ seconds: 30 })),
      ),
    )
  })
})

describe('a new event from the month view', () => {
  test('lands on today when the month shown holds today, else on its 1st', () => {
    story(
      update,
      given(
        modifyFields(monthShown, {
          maybePlace: () => Option.some({ view: 'month', date: '2026-11-01' }),
        }),
      ),
      message(Message.ClickedNewEvent()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      model(model => {
        expect(openFields(model).fields).toMatchObject({
          kind: 'timed',
          date: '2026-11-26',
          time: '10:10',
        })
      }),
    )
    story(
      update,
      given(
        modifyFields(monthShown, {
          maybePlace: () => Option.some({ view: 'month', date: '2026-12-01' }),
          grid: () => GridData.Success({ data: december }),
        }),
      ),
      message(Message.PressedShortcut({ shortcut: 'newEvent', pressedAt: 1 })),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      model(model => {
        expect(openFields(model).fields).toMatchObject({
          date: '2026-12-01',
          time: '09:00',
        })
      }),
    )
  })
})
