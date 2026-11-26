import { Option, Result } from 'effect'
import { AsyncData } from 'foldkit'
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
  LoadClock,
  LoadGrid,
  LocateSlot,
  ScrollToMorning,
  WaitForNextMinute,
  gridScrollerId,
  newEventButtonId,
} from './command'
import * as Editor from './editor'
import {
  AddEvent,
  FocusOpener,
  FocusTitle,
  UpdateEvent,
} from './editor/command'
import { Panel, Saving, Target } from './editor/model'
import { clock, day, dentist, gridAtRest, home, week, work } from './fixture'
import { Message, OutMessage } from './message'
import {
  Adding,
  Editing,
  GridData,
  type Model,
  MorningScroll,
  Recoloring,
  Renaming,
  Screen,
  TypesData,
} from './model'
import { changedPlace, init, update } from './update'

const thursday = { view: 'week' as const, date: '2026-11-26' }

/** The week of 26 November on screen, the clock read, the panel closed. */
const shown: Model = {
  types: TypesData.Success({ data: [home, work] }),
  newName: '',
  adding: Adding.Idle(),
  editing: Editing.Nothing(),
  renaming: Renaming.Idle(),
  recoloring: Recoloring.Idle(),
  ...gridAtRest,
  maybePlace: Option.some(thursday),
  clock: AsyncData.Success({ data: clock }),
  grid: GridData.Success({ data: week }),
}

const dentistBlockId = `event-${dentist.eventId}-3`

const editorMessage = (message: Editor.Message) =>
  Message.GotEditorMessage({ message })

const openFields = (model: Model) =>
  Panel.match(model.editor.panel, {
    Closed: () => {
      throw new Error('the panel is closed')
    },
    Open: open => open,
  })

const isClosed = (model: Model) => Panel.guards.Closed(model.editor.panel)

/** A draft at 10:10 on Thursday, opened from New event, titled Lunch. */
const lunchDraft = {
  target: Target.New(),
  fields: {
    title: 'Lunch',
    maybeTypeId: Option.some(home.id),
    kind: 'timed' as const,
    date: '2026-11-26',
    time: '10:10',
    duration: '20',
    days: '1',
    zone: 'Europe/Amsterdam',
    location: '',
    description: '',
  },
  opener: newEventButtonId,
}

const withEditor = (panel: Panel, lastSaveRequest: number): Model =>
  modifyFields(shown, { editor: () => ({ panel, lastSaveRequest }) })

describe('the grid', () => {
  test('opening on a place loads its grid and scrolls it to the morning once', () => {
    const opened = init(Option.some(thursday))
    expect(opened.commands?.map(command => command.name)).toEqual([
      'ListTypes',
      'LoadClock',
      'MeasureScreen',
      'LoadGrid',
    ])
    story(
      update,
      given(opened.model),
      message(
        Message.SettledLoadGrid({ request: 1, result: Result.succeed(week) }),
      ),
      Command.expectExact(ScrollToMorning()),
      Command.resolve(ScrollToMorning, Message.CompletedScrollToMorning()),
      model(model => {
        expect(model.grid).toEqual(GridData.Success({ data: week }))
        expect(model.morningScroll).toEqual(MorningScroll.Done())
      }),
    )
  })

  test('a new place keeps the old grid on screen until its own arrives, and late answers are dropped', () => {
    const next = { view: 'day' as const, date: '2026-11-26' }
    const moved = changedPlace(shown, Option.some(next))
    expect(moved.commands?.map(({ name, args }) => [name, args])).toEqual([
      ['LoadGrid', { ...next, request: 2 }],
    ])
    expect(moved.model.grid).toEqual(GridData.Refreshing({ data: week }))
    story(
      update,
      given(moved.model),
      message(
        Message.SettledLoadGrid({ request: 1, result: Result.succeed(week) }),
      ),
      model(model => {
        expect(model.grid).toEqual(GridData.Refreshing({ data: week }))
      }),
      message(
        Message.SettledLoadGrid({ request: 2, result: Result.succeed(day) }),
      ),
      model(model => {
        expect(model.grid).toEqual(GridData.Success({ data: day }))
      }),
    )
  })

  test('the same place again asks for nothing', () => {
    expect(changedPlace(shown, Option.some(thursday))).toEqual({
      model: shown,
    })
  })

  test('the arrows step a week or a day from the place, which loads at once and goes to the address', () => {
    story(
      update,
      given(shown),
      message(Message.ClickedNext()),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'week', date: '2026-12-03' },
        }),
      ),
      Command.expectExact(
        LoadGrid({ view: 'week', date: '2026-12-03', request: 2 }),
      ),
      model(model => {
        expect(model.maybePlace).toEqual(
          Option.some({ view: 'week', date: '2026-12-03' }),
        )
        expect(model.grid).toEqual(GridData.Refreshing({ data: week }))
      }),
      Command.resolve(
        LoadGrid,
        Message.SettledLoadGrid({ request: 2, result: Result.succeed(week) }),
      ),
    )
    story(
      update,
      given(
        modifyFields(shown, {
          maybePlace: () => Option.some({ view: 'day', date: '2026-03-01' }),
        }),
      ),
      message(Message.ClickedPrevious()),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'day', date: '2026-02-28' },
        }),
      ),
      Command.resolve(
        LoadGrid,
        Message.SettledLoadGrid({ request: 2, result: Result.succeed(day) }),
      ),
    )
  })

  test('a press while the grid is still loading steps from the place asked for, not the grid on screen', () => {
    story(
      update,
      given(
        modifyFields(shown, {
          maybePlace: () => Option.some({ view: 'week', date: '2026-12-03' }),
          grid: () => GridData.Refreshing({ data: week }),
          gridRequest: () => 2,
        }),
      ),
      message(Message.ClickedNext()),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'week', date: '2026-12-10' },
        }),
      ),
      Command.expectExact(
        LoadGrid({ view: 'week', date: '2026-12-10', request: 3 }),
      ),
      Command.resolve(
        LoadGrid,
        Message.SettledLoadGrid({ request: 3, result: Result.succeed(week) }),
      ),
      message(Message.ClickedView({ view: 'day' })),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'day', date: '2026-12-10' },
        }),
      ),
      Command.resolve(
        LoadGrid,
        Message.SettledLoadGrid({ request: 4, result: Result.succeed(day) }),
      ),
    )
  })

  test('Today and the view switch on the place already shown ask for nothing', () => {
    story(
      update,
      given(shown),
      message(Message.ClickedToday()),
      expectNoOutMessage(),
      Command.expectNone(),
      message(Message.ClickedView({ view: 'week' })),
      expectNoOutMessage(),
      Command.expectNone(),
    )
    story(
      update,
      given(
        modifyFields(shown, {
          maybePlace: () => Option.some({ view: 'day', date: '2027-01-04' }),
        }),
      ),
      message(Message.ClickedToday()),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'day', date: '2026-11-26' },
        }),
      ),
      Command.resolve(
        LoadGrid,
        Message.SettledLoadGrid({ request: 2, result: Result.succeed(day) }),
      ),
    )
  })

  test('at / the page chooses today, in the day view on a narrow window', () => {
    story(
      update,
      given(
        modifyFields(shown, {
          maybePlace: () => Option.none(),
          screen: () => Screen.Unmeasured(),
        }),
      ),
      message(Message.CompletedMeasureScreen({ isNarrow: true })),
      expectOutMessage(
        OutMessage.ChoseHome({ place: { view: 'day', date: '2026-11-26' } }),
      ),
    )
  })

  test('the clock is read again when the minute turns', () => {
    story(
      update,
      given(shown),
      message(Message.SettledLoadClock({ result: Result.succeed(clock) })),
      Command.expectExact(WaitForNextMinute({ seconds: 30 })),
      Command.resolve(WaitForNextMinute, Message.CompletedWaitForNextMinute()),
      Command.expectExact(LoadClock()),
      Command.resolve(
        LoadClock,
        Message.SettledLoadClock({ result: Result.fail('stopped') }),
      ),
    )
  })
})

describe('creating an event', () => {
  test('a press on an empty slot opens a draft there, of the first type, with the title focused', () => {
    story(
      update,
      given(shown),
      message(Message.PressedSlot({ date: '2026-11-27', clientY: 412 })),
      Command.expectExact(LocateSlot({ date: '2026-11-27', clientY: 412 })),
      Command.resolve(
        LocateSlot,
        Message.CompletedLocateSlot({
          date: '2026-11-27',
          maybeMinute: Option.some(14 * 60 + 10),
        }),
      ),
      Command.expectExact(FocusTitle()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      model(model => {
        const open = openFields(model)
        expect(open.target).toEqual(Target.New())
        expect(open.opener).toBe(gridScrollerId)
        expect(open.fields).toMatchObject({
          title: '',
          maybeTypeId: Option.some(home.id),
          kind: 'timed',
          date: '2026-11-27',
          time: '14:10',
          duration: '20',
          zone: 'Europe/Amsterdam',
        })
      }),
    )
  })

  test('typing a title and pressing Enter adds the event, reloads the grid and focuses New event again', () => {
    story(
      update,
      given(shown),
      message(Message.ClickedNewEvent()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      model(model => {
        expect(openFields(model).fields.time).toBe('10:10')
      }),
      message(editorMessage(Editor.Message.UpdatedTitle({ value: 'Lunch' }))),
      message(editorMessage(Editor.Message.SubmittedEvent())),
      Command.expectExact(
        AddEvent({
          event: {
            typeId: home.id,
            title: 'Lunch',
            when: {
              kind: 'timed',
              date: '2026-11-26',
              time: '10:10',
              zone: 'Europe/Amsterdam',
              duration: 20,
            },
            location: '',
            description: '',
          },
          request: 1,
        }),
      ),
      model(model => {
        expect(openFields(model).saving).toEqual(Saving.Saving({ request: 1 }))
      }),
      Command.resolve(
        AddEvent,
        Editor.Message.SucceededSaveEvent({ request: 1 }),
      ),
      model(model => {
        expect(isClosed(model)).toBe(true)
        expect(model.grid).toEqual(GridData.Refreshing({ data: week }))
      }),
      Command.expectExact(
        LoadGrid({ ...thursday, request: 2 }),
        FocusOpener({ elementId: newEventButtonId }),
      ),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      Command.resolve(
        LoadGrid,
        Message.SettledLoadGrid({ request: 2, result: Result.succeed(week) }),
      ),
    )
  })

  test('the date and time go to Rust as typed, and its refusal shows until a field changes', () => {
    story(
      update,
      given(shown),
      message(Message.ClickedNewEvent()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      message(editorMessage(Editor.Message.UpdatedTime({ value: '9:5' }))),
      message(editorMessage(Editor.Message.UpdatedDate({ value: '' }))),
      message(editorMessage(Editor.Message.SubmittedEvent())),
      Command.expectExact(
        AddEvent({
          event: {
            typeId: home.id,
            title: '',
            when: {
              kind: 'timed',
              date: '',
              time: '9:5',
              zone: 'Europe/Amsterdam',
              duration: 20,
            },
            location: '',
            description: '',
          },
          request: 1,
        }),
      ),
      Command.resolve(
        AddEvent,
        Editor.Message.FailedSaveEvent({
          request: 1,
          reason: 'Write the date as YYYY-MM-DD.',
        }),
      ),
      model(model => {
        expect(openFields(model).saving).toEqual(
          Saving.Failed({ reason: 'Write the date as YYYY-MM-DD.' }),
        )
      }),
      message(
        editorMessage(Editor.Message.UpdatedDate({ value: '2026-11-26' })),
      ),
      model(model => {
        expect(openFields(model).saving).toEqual(Saving.Idle())
      }),
    )
  })

  test('New event late in the evening starts early enough to end by midnight', () => {
    story(
      update,
      given(
        modifyFields(shown, {
          clock: () =>
            AsyncData.Success({
              data: { now: '2026-11-26T23:55:10', zone: 'Europe/Amsterdam' },
            }),
        }),
      ),
      message(Message.ClickedNewEvent()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      model(model => {
        expect(openFields(model).fields).toMatchObject({
          date: '2026-11-26',
          time: '23:40',
          duration: '20',
        })
      }),
    )
  })

  test('Escape discards the draft without saving and focuses New event again', () => {
    story(
      update,
      given(shown),
      message(Message.ClickedNewEvent()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      message(editorMessage(Editor.Message.UpdatedTitle({ value: 'Lunch' }))),
      message(editorMessage(Editor.Message.PressedEscape())),
      Command.expectExact(FocusOpener({ elementId: newEventButtonId })),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      model(model => {
        expect(isClosed(model)).toBe(true)
      }),
    )
  })

  test('an all-day draft sends its first day and day count', () => {
    story(
      update,
      given(shown),
      message(Message.ClickedNewEvent()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      message(editorMessage(Editor.Message.UpdatedTitle({ value: 'Trip' }))),
      message(editorMessage(Editor.Message.ToggledAllDay())),
      message(editorMessage(Editor.Message.UpdatedDays({ value: '3' }))),
      message(editorMessage(Editor.Message.SubmittedEvent())),
      Command.expectExact(
        AddEvent({
          event: {
            typeId: home.id,
            title: 'Trip',
            when: { kind: 'allDay', date: '2026-11-26', days: 3 },
            location: '',
            description: '',
          },
          request: 1,
        }),
      ),
      Command.resolve(
        AddEvent,
        Editor.Message.FailedSaveEvent({ request: 1, reason: 'stopped' }),
      ),
    )
  })
})

describe('a save that outlives its panel', () => {
  test('closing the panel while it saves still reloads the grid once the save lands', () => {
    story(
      update,
      given(
        withEditor(
          Panel.Open({ ...lunchDraft, saving: Saving.Saving({ request: 1 }) }),
          1,
        ),
      ),
      message(editorMessage(Editor.Message.ClickedDiscard())),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      model(model => {
        expect(isClosed(model)).toBe(true)
      }),
      message(editorMessage(Editor.Message.SucceededSaveEvent({ request: 1 }))),
      Command.expectExact(LoadGrid({ ...thursday, request: 2 })),
      Command.resolve(
        LoadGrid,
        Message.SettledLoadGrid({ request: 2, result: Result.succeed(week) }),
      ),
      model(model => {
        expect(isClosed(model)).toBe(true)
      }),
    )
  })

  test('a late answer leaves a panel opened since alone', () => {
    const later = Panel.Open({
      ...lunchDraft,
      fields: { ...lunchDraft.fields, title: 'Tea' },
      saving: Saving.Saving({ request: 2 }),
    })
    story(
      update,
      given(withEditor(later, 2)),
      message(
        editorMessage(
          Editor.Message.FailedSaveEvent({ request: 1, reason: 'stopped' }),
        ),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.editor.panel).toEqual(later)
      }),
      message(editorMessage(Editor.Message.SucceededSaveEvent({ request: 1 }))),
      model(model => {
        expect(model.editor.panel).toEqual(later)
      }),
      Command.resolve(
        LoadGrid,
        Message.SettledLoadGrid({ request: 2, result: Result.succeed(week) }),
      ),
    )
  })
})

describe('editing an event', () => {
  test('clicking an event opens it as it is set, saving sends only what changed, and focus returns to it', () => {
    story(
      update,
      given(shown),
      message(
        Message.ClickedEvent({
          occurrence: dentist,
          elementId: dentistBlockId,
        }),
      ),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      model(model => {
        const open = openFields(model)
        expect(open.target._tag).toBe('Existing')
        expect(open.fields).toMatchObject({
          title: 'Dentist',
          maybeTypeId: Option.some(work.id),
          date: '2026-11-26',
          time: '09:00',
          duration: '30',
          location: 'Main street 1',
          description: 'Bring the card',
        })
      }),
      message(editorMessage(Editor.Message.UpdatedDuration({ value: '45' }))),
      message(
        editorMessage(Editor.Message.UpdatedLocation({ value: 'Clinic' })),
      ),
      message(editorMessage(Editor.Message.SubmittedEvent())),
      Command.expectExact(
        UpdateEvent({
          id: dentist.eventId,
          patch: {
            typeId: null,
            title: null,
            when: {
              kind: 'timed',
              date: '2026-11-26',
              time: '09:00',
              zone: 'Europe/Amsterdam',
              duration: 45,
            },
            location: 'Clinic',
            description: null,
          },
          request: 1,
        }),
      ),
      Command.resolve(
        UpdateEvent,
        Editor.Message.SucceededSaveEvent({ request: 1 }),
      ),
      Command.expectExact(
        LoadGrid({ ...thursday, request: 2 }),
        FocusOpener({ elementId: dentistBlockId }),
      ),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      Command.resolve(
        LoadGrid,
        Message.SettledLoadGrid({ request: 2, result: Result.succeed(week) }),
      ),
      model(model => {
        expect(isClosed(model)).toBe(true)
      }),
    )
  })

  test('saving an event that was not changed just closes the panel', () => {
    story(
      update,
      given(shown),
      message(
        Message.ClickedEvent({
          occurrence: dentist,
          elementId: dentistBlockId,
        }),
      ),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      message(editorMessage(Editor.Message.SubmittedEvent())),
      Command.expectExact(FocusOpener({ elementId: dentistBlockId })),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      model(model => {
        expect(isClosed(model)).toBe(true)
      }),
    )
  })
})
