import { Option } from 'effect'
import { AsyncData } from 'foldkit'
import { Command, given, message, model, story } from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'
import { describe, expect, test } from 'vitest'

import * as TimePicker from '@/components/timePicker'

import {
  LayOutDraft,
  LocatePress,
  gridScrollerId,
  newEventButtonId,
} from './command'
import * as Editor from './editor'
import {
  AddEvent,
  FocusOpener,
  FocusPanelControl,
  FocusTitle,
  SearchPlaces,
  UpdateEvent,
  WaitForPlacePause,
  eventPanelId,
} from './editor/command'
import { Panel, PlaceList, Saving, Target } from './editor/model'
import { followType } from './editor/reminder'
import { noRepeat } from './editor/repeat'
import {
  dentist,
  home,
  laidOutDraft,
  refetchedWeek,
  week,
  weekShown,
  withDraftAsked,
  work,
} from './fixture'
import { Message } from './message'
import { GridData, type Model, Screen } from './model'
import { update } from './update'

const shown = weekShown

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

/** The grids a save asks for again: Thursday's week and the weeks on either side, after the save. */
const refetchCommands = refetchedWeek.map(([command]) => command)

const lunchFields = {
  title: 'Lunch',
  maybeTypeId: Option.some(home.id),
  kind: 'timed' as const,
  date: '2026-11-26',
  time: '10:10',
  duration: '20',
  days: '1',
  zone: 'Europe/Amsterdam',
  location: '',
  maybeLatLon: Option.none(),
  completable: false,
  description: '',
  repeat: noRepeat,
  reminder: followType,
  maybeSeriesStart: Option.none(),
}

/** A draft at 10:10 on Thursday, opened from New event, titled Lunch. */
const lunchDraft = {
  target: Target.New({ original: { ...lunchFields, title: '' } }),
  fields: lunchFields,
  preview: AsyncData.Idle(),
  places: PlaceList.Hidden(),
  maybeOpenRefusal: Option.none(),
  elsewhere: 'unchanged' as const,
  opener: newEventButtonId,
  timePicker: TimePicker.idle,
}

const withEditor = (panel: Panel, lastSaveRequest: number): Model =>
  withDraftAsked(
    modifyFields(shown, {
      editor: () => ({
        panel,
        lastSaveRequest,
        lastPreviewRequest: 0,
        lastPlaceRequest: 0,
      }),
    }),
  )

describe('creating an event', () => {
  test('a click on an empty slot opens a draft there, of the first type, with the title focused', () => {
    story(
      update,
      given(shown),
      message(
        Message.PressedSlot({
          press: {
            pointerId: 1,
            kind: 'mouse',
            pressedAt: 5,
            clientX: 600,
            clientY: 412,
          },
          day: 4,
        }),
      ),
      Command.expectExact(
        LocatePress({ pressedAt: 5, clientX: 600, clientY: 412 }),
      ),
      Command.resolve(
        LocatePress,
        Message.CompletedLocatePress({
          pressedAt: 5,
          maybePoint: Option.some({ day: 4, minute: 14 * 60 + 14 }),
        }),
      ),
      message(
        Message.ReleasedPointer({ pointerId: 1, clientX: 600, clientY: 412 }),
      ),
      Command.expectExact(
        FocusTitle(),
        LayOutDraft({
          ask: {
            view: 'week',
            date: '2026-11-23',
            generation: 0,
            when: {
              kind: 'timed',
              date: '2026-11-27',
              time: '14:10',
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
        const open = openFields(model)
        expect(open.target).toEqual(Target.New({ original: open.fields }))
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

  test('typing a title and pressing Enter adds the event, reloads the grids and focuses New event again', () => {
    story(
      update,
      given(shown),
      message(Message.ClickedNewEvent()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(LayOutDraft, laidOutDraft(1)),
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
            completable: false,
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
        ...refetchCommands,
        FocusOpener({ elementId: newEventButtonId }),
      ),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      Command.resolveAll(...refetchedWeek),
      model(model => {
        expect(model.grid).toEqual(GridData.Success({ data: week }))
      }),
    )
  })

  test('the date and time go to Rust as typed, and its refusal shows until a field changes', () => {
    story(
      update,
      given(shown),
      message(Message.ClickedNewEvent()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(LayOutDraft, laidOutDraft(1)),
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
            completable: false,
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
      Command.resolve(LayOutDraft, laidOutDraft(1)),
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
      Command.resolve(LayOutDraft, laidOutDraft(1)),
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
      Command.resolve(LayOutDraft, laidOutDraft(1)),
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
            completable: false,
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
  test('closing the panel while it saves still reloads the grids once the save lands', () => {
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
      Command.expectExact(...refetchCommands),
      Command.resolveAll(...refetchedWeek),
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
      Command.resolveAll(...refetchedWeek),
      // The save may have moved the events beside the draft: it is laid out again.
      Command.resolve(LayOutDraft, laidOutDraft(2)),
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
      Command.expectExact(WaitForPlacePause({ request: 2 })),
      Command.resolve(
        WaitForPlacePause,
        Editor.Message.CompletedWaitForPlacePause({ request: 2 }),
      ),
      Command.expectExact(SearchPlaces({ query: 'Clinic', request: 2 })),
      Command.resolve(
        SearchPlaces,
        Editor.Message.SucceededSearchPlaces({
          request: 2,
          suggestions: { suggestions: [], offline: false },
        }),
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
            completable: null,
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
        ...refetchCommands,
        FocusOpener({ elementId: dentistBlockId }),
      ),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      Command.resolveAll(...refetchedWeek),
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

describe('the bottom sheet on a phone-narrow window', () => {
  const narrow: Model = { ...shown, screen: Screen.Narrow() }

  test("a saved event opens to be read, focus on the form, not the title; Android's Back closes it", () => {
    story(
      update,
      given(narrow),
      message(
        Message.ClickedEvent({
          occurrence: dentist,
          elementId: dentistBlockId,
        }),
      ),
      Command.expectExact(FocusPanelControl({ elementId: eventPanelId })),
      Command.resolve(
        FocusPanelControl,
        Editor.Message.CompletedFocusPanelControl(),
      ),
      model(model => {
        expect(openFields(model).fields.title).toBe('Dentist')
      }),
      message(Message.PressedBack()),
      Command.expectExact(FocusOpener({ elementId: dentistBlockId })),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      model(model => {
        expect(isClosed(model)).toBe(true)
      }),
    )
  })
})

describe('the reminder', () => {
  test("each part is kept as typed, and a change puts away Rust's refusal of the old one", () => {
    story(
      update,
      given(
        withEditor(
          Panel.Open({
            ...lunchDraft,
            saving: Saving.Failed({
              reason: 'A reminder comes at most 28 days before the event.',
            }),
          }),
          1,
        ),
      ),
      message(
        editorMessage(Editor.Message.SelectedReminderMode({ mode: 'before' })),
      ),
      message(
        editorMessage(Editor.Message.UpdatedReminderAmount({ value: '3' })),
      ),
      message(
        editorMessage(Editor.Message.SelectedReminderUnit({ unit: 'days' })),
      ),
      Command.expectNone(),
      model(model => {
        const open = openFields(model)
        expect(open.fields.reminder).toEqual({
          mode: 'before',
          amount: '3',
          unit: 'days',
        })
        expect(open.saving).toEqual(Saving.Idle())
      }),
    )
  })
})
