import { Option } from 'effect'
import {
  Command,
  Subscription,
  change,
  click,
  expect,
  given,
  inside,
  label,
  pointerDown,
  role,
  scene,
  selector,
  submit,
  text,
  type,
  withViewInputs,
} from 'foldkit/scene'
import { modifyFields } from 'foldkit/struct'
import { describe, test } from 'vitest'

import { type Occurrence } from '../../backend'
import { LayOutDraft, LocatePress, gridScrollerId } from './command'
import * as Editor from './editor'
import {
  AddEvent,
  EditOccurrence,
  FocusOpener,
  FocusPanelControl,
  FocusTitle,
  PreviewRepeat,
  UpdateEvent,
} from './editor/command'
import {
  dentist,
  dentistBlockId,
  home,
  laidOutDraft,
  refetchedWeek,
  seriesShown,
  standup,
  standupBlockId,
  week,
  weekShown,
  work,
} from './fixture'
import { Message } from './message'
import { GridData, type Model, TypesData } from './model'
import { update } from './update'
import { view as pageView } from './view'

const view = withViewInputs(pageView, {
  settingsHref: '/settings',
  transferHref: '/import',
  devicesHref: '/devices',
  maybeSync: Option.none(),
})()

const newEventPanel = role('form', { name: 'New event' })
const editPanel = role('form', { name: 'Edit event' })
const reminder = role('group', { name: 'Reminder' })
const dentistButton = role('button', { name: 'Dentist, 09:00–09:30' })
const standupButton = role('button', { name: 'Standup, 11:00–11:20' })

/** Work's events remind 10 minutes ahead unless they say otherwise. */
const workWithDefault = { ...work, defaultReminder: { minutesBefore: 10 } }

const withDentist = (occurrence: Occurrence): Model =>
  modifyFields(weekShown, {
    types: () => TypesData.Success({ data: [home, workWithDefault] }),
    grid: () =>
      GridData.Success({
        data: {
          ...week,
          timed: week.timed.map(block =>
            block.occurrence.eventId === dentist.eventId
              ? { ...block, occurrence }
              : block,
          ),
        },
      }),
  })

/** Rust saved it: the panel closes, focus goes back to `opener` and the grids are asked for again. */
const saved = (
  command: typeof AddEvent | typeof UpdateEvent | typeof EditOccurrence,
  opener: string,
) =>
  [
    Command.resolve(command, Editor.Message.SucceededSaveEvent({ request: 1 })),
    Command.expectExact(
      ...refetchedWeek.map(([refetch]) => refetch),
      FocusOpener({ elementId: opener }),
    ),
    Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
    Command.resolveAll(...refetchedWeek),
  ] as const

/** Clicks the slot at 14:10 on Friday and lets the page place a draft there. */
const pressFridayAfternoon = [
  pointerDown(selector('#time-grid-slots-2026-11-27'), { clientY: 412 }),
  Command.resolve(
    LocatePress,
    Message.CompletedLocatePress({
      pressedAt: 0,
      maybePoint: Option.some({ day: 4, minute: 14 * 60 + 14 }),
    }),
  ),
  Subscription.emit(
    Message.ReleasedPointer({ pointerId: 0, clientX: 0, clientY: 412 }),
  ),
  Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
  Command.resolve(LayOutDraft, laidOutDraft(1)),
] as const

const fridayLunch = {
  typeId: work.id,
  title: 'Lunch',
  when: {
    kind: 'timed',
    date: '2026-11-27',
    time: '14:10',
    zone: 'Europe/Amsterdam',
    duration: 20,
  },
  completable: false,
  location: '',
  description: '',
} as const

const seriesQuestion = role('group', {
  name: 'This event repeats. Save the changes for:',
})

/** Opens Monday's Standup and lets its repeat preview arrive. */
const openStandup = [
  click(standupButton),
  Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
  Command.resolve(
    PreviewRepeat,
    Editor.Message.SucceededPreviewRepeat({
      request: 1,
      starts: ['2026-11-26T11:00:00', '2026-11-27T11:00:00'],
    }),
  ),
] as const

describe('the reminder in the panel', () => {
  test("a draft follows its type, and says what the type's default is now", () => {
    scene(
      { update, view },
      given(withDentist(dentist)),
      ...pressFridayAfternoon,
      inside(
        reminder,
        expect(role('radio', { name: 'Calendar default' })).toBeChecked(),
      ),
      expect(text('Calendar default: no reminder')).toExist(),
      change(role('radio', { name: 'Work' }), work.id),
      expect(text('Calendar default: 10 min before')).toExist(),
      type(label('Title'), 'Lunch'),
      submit(newEventPanel),
      Command.expectExact(AddEvent({ event: fridayLunch, request: 1 })),
      ...saved(AddEvent, gridScrollerId),
    )
  })

  test('a reminder some hours before goes with the new event', () => {
    scene(
      { update, view },
      given(withDentist(dentist)),
      ...pressFridayAfternoon,
      change(role('radio', { name: 'Work' }), work.id),
      type(label('Title'), 'Lunch'),
      inside(reminder, change(role('radio', { name: 'Before' }), 'before')),
      expect(label('How long before')).toHaveValue('10'),
      expect(label('How long before')).toHaveAttr('type', 'text'),
      expect(label('How long before')).not.toHaveAttr('min'),
      type(label('How long before'), '2'),
      change(label('Reminder unit'), 'hours'),
      expect(text('before the start')).toExist(),
      submit(newEventPanel),
      Command.expectExact(
        AddEvent({
          event: {
            ...fridayLunch,
            reminder: { kind: 'before', amount: '2', unit: 'hours' },
          },
          request: 1,
        }),
      ),
      ...saved(AddEvent, gridScrollerId),
    )
  })

  test("Rust's refusal of a reminder too far ahead is shown in plain words", () => {
    scene(
      { update, view },
      given(withDentist(dentist)),
      ...pressFridayAfternoon,
      change(role('radio', { name: 'Work' }), work.id),
      type(label('Title'), 'Lunch'),
      inside(reminder, change(role('radio', { name: 'Before' }), 'before')),
      type(label('How long before'), '30'),
      change(label('Reminder unit'), 'days'),
      submit(newEventPanel),
      Command.expectExact(
        AddEvent({
          event: {
            ...fridayLunch,
            reminder: { kind: 'before', amount: '30', unit: 'days' },
          },
          request: 1,
        }),
      ),
      Command.resolve(
        AddEvent,
        Editor.Message.FailedSaveEvent({
          request: 1,
          reason: 'A reminder comes at most 28 days before the event.',
        }),
      ),
      expect(role('alert')).toHaveText(
        'A reminder comes at most 28 days before the event.',
      ),
      expect(newEventPanel).toExist(),
    )
  })

  test('an amount that is not a whole number goes as typed, and Rust says so', () => {
    scene(
      { update, view },
      given(withDentist(dentist)),
      ...pressFridayAfternoon,
      change(role('radio', { name: 'Work' }), work.id),
      type(label('Title'), 'Lunch'),
      inside(reminder, change(role('radio', { name: 'Before' }), 'before')),
      type(label('How long before'), ''),
      submit(newEventPanel),
      Command.expectExact(
        AddEvent({
          event: {
            ...fridayLunch,
            reminder: { kind: 'before', amount: '', unit: 'minutes' },
          },
          request: 1,
        }),
      ),
      Command.resolve(
        AddEvent,
        Editor.Message.FailedSaveEvent({
          request: 1,
          reason: 'Type how long before the reminder comes as a whole number.',
        }),
      ),
      expect(role('alert')).toHaveText(
        'Type how long before the reminder comes as a whole number.',
      ),
    )
  })

  test('a saved reminder shows when the event is opened again, and turning it off sends only that', () => {
    scene(
      { update, view },
      given(
        withDentist({
          ...dentist,
          reminder: { kind: 'at', minutesBefore: 60 },
        }),
      ),
      click(dentistButton),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      inside(reminder, expect(role('radio', { name: 'Before' })).toBeChecked()),
      expect(label('How long before')).toHaveValue('1'),
      expect(label('Reminder unit')).toHaveValue('hours'),
      inside(reminder, change(role('radio', { name: 'None' }), 'none')),
      expect(label('How long before')).toBeAbsent(),
      submit(editPanel),
      Command.expectExact(
        UpdateEvent({
          id: dentist.eventId,
          patch: {
            typeId: null,
            title: null,
            when: null,
            completable: null,
            location: null,
            description: null,
            reminder: { kind: 'none' },
          },
          request: 1,
        }),
      ),
      ...saved(UpdateEvent, dentistBlockId),
    )
  })

  test('an untouched reminder is not sent, and an edit that changed nothing just closes', () => {
    scene(
      { update, view },
      given(
        withDentist({
          ...dentist,
          reminder: { kind: 'at', minutesBefore: 90 },
        }),
      ),
      click(dentistButton),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      expect(label('How long before')).toHaveValue('90'),
      expect(label('Reminder unit')).toHaveValue('minutes'),
      submit(editPanel),
      expect(editPanel).toBeAbsent(),
      Command.expectExact(FocusOpener({ elementId: dentistBlockId })),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
    )
  })

  test('a series has one reminder: changing only it saves for the whole series without asking', () => {
    scene(
      { update, view },
      given(seriesShown),
      ...openStandup,
      inside(reminder, change(role('radio', { name: 'Before' }), 'before')),
      type(label('How long before'), '5'),
      submit(editPanel),
      expect(seriesQuestion).toBeAbsent(),
      Command.expectExact(
        EditOccurrence({
          id: standup.eventId,
          key: '2026-11-26T11:00:00',
          scope: 'all',
          patch: {
            typeId: null,
            title: null,
            when: null,
            completable: null,
            location: null,
            description: null,
            reminder: { kind: 'before', amount: '5', unit: 'minutes' },
          },
          request: 1,
        }),
      ),
      ...saved(EditOccurrence, standupBlockId),
    )
  })

  test('a reminder changed with another field asks which occurrences as before, Only this included', () => {
    scene(
      { update, view },
      given(seriesShown),
      ...openStandup,
      type(label('Title'), 'Sync'),
      inside(reminder, change(role('radio', { name: 'None' }), 'none')),
      submit(editPanel),
      Command.resolve(
        FocusPanelControl,
        Editor.Message.CompletedFocusPanelControl(),
      ),
      inside(
        seriesQuestion,
        expect(role('button', { name: 'Only this' })).toExist(),
        expect(role('button', { name: 'This and following' })).toExist(),
        expect(role('button', { name: 'All' })).toExist(),
      ),
      click(role('button', { name: 'Only this' })),
      Command.expectExact(
        EditOccurrence({
          id: standup.eventId,
          key: '2026-11-26T11:00:00',
          scope: 'this',
          patch: {
            typeId: null,
            title: 'Sync',
            when: null,
            completable: null,
            location: null,
            description: null,
            reminder: { kind: 'none' },
          },
          request: 1,
        }),
      ),
      ...saved(EditOccurrence, standupBlockId),
    )
  })
})
