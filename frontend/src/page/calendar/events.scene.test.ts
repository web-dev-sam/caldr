import { Option } from 'effect'
import {
  Command,
  Subscription,
  click,
  expect,
  expectOutMessage,
  given,
  keydown,
  label,
  pointerDown,
  pointerUp,
  role,
  scene,
  selector,
  submit,
  text,
  type,
  withViewInputs,
  within,
} from 'foldkit/scene'
import { modifyFields } from 'foldkit/struct'
import { describe, test } from 'vitest'

import * as TimePicker from '@/components/timePicker'
import { ScrollColumn } from '@/components/timePicker/command'

import {
  LayOutDraft,
  LoadGrid,
  LocatePress,
  ScrollToActiveHours,
  gridScrollerId,
} from './command'
import * as Editor from './editor'
import {
  AddEvent,
  FocusOpener,
  FocusTitle,
  UpdateEvent,
  eventPanelId,
} from './editor/command'
import {
  answer,
  day,
  dentist,
  emptyGrid,
  home,
  laidOutDraft,
  refetchedWeek,
  thursday,
  week,
  weekOf,
  weekShown,
} from './fixture'
import { Message, OutMessage } from './message'
import { GridData } from './model'
import { update } from './update'
import { view as pageView } from './view'

const view = withViewInputs(pageView, {
  settingsHref: '/settings',
  transferHref: '/import',
  devicesHref: '/devices',
  maybeSync: Option.none(),
})()

const shown = weekShown

const dentistButton = role('button', { name: 'Dentist, 09:00–09:30' })
const newEventPanel = role('form', { name: 'New event' })

const refetchCommands = refetchedWeek.map(([command]) => command)

/** Clicks the slot at 14:10 on Friday and lets the page place a draft there. */
const pressFridayAfternoon = [
  pointerDown(selector('#time-grid-slots-2026-11-27'), { clientY: 412 }),
  Command.expectExact(LocatePress({ pressedAt: 0, clientX: 0, clientY: 412 })),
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

describe('the week and day views', () => {
  test('the week shows its days, today, and its events as fills in their type colours', () => {
    scene(
      { update, view },
      given(shown),
      expect(role('heading', { name: /^23\s–\s29 Nov 2026$/ })).toExist(),
      expect(selector('[aria-current="date"]')).toHaveText('26'),
      expect(role('button', { name: 'Week' })).toHaveAttr(
        'aria-pressed',
        'true',
      ),
      expect(role('button', { name: 'Day' })).toHaveAttr(
        'aria-pressed',
        'false',
      ),
      expect(role('list', { name: 'Events on Thu 26' })).toExist(),
      expect(dentistButton).toHaveStyle('background-color', 'var(--type-blue)'),
      expect(role('button', { name: 'Holiday, all day' })).toHaveStyle(
        'background-color',
        'var(--type-green)',
      ),
      expect(text('13:00')).toExist(),
    )
  })

  test('a short event reads on one line, its title then its start', () => {
    scene(
      { update, view },
      given(shown),
      expect(dentistButton).toHaveText('Dentist · 09:00'),
    )
  })

  test('the day view shows one day under its full date, compact on a narrow window', () => {
    scene(
      { update, view },
      given(
        modifyFields(shown, {
          maybePlace: () => Option.some({ view: 'day', date: '2026-11-26' }),
          grid: () => GridData.Success({ data: day }),
        }),
      ),
      expect(role('heading', { name: 'Thursday, 26 November 2026' })).toExist(),
      expect(text('Thu 26 Nov')).toExist(),
      expect(role('button', { name: 'Next day' })).toExist(),
      expect(dentistButton).toExist(),
    )
  })

  test('the buttons name their keyboard shortcuts', () => {
    scene(
      { update, view },
      given(shown),
      expect(role('button', { name: 'Today' })).toHaveAttr(
        'aria-keyshortcuts',
        'T',
      ),
      expect(role('button', { name: 'Today' })).toHaveAttr(
        'title',
        'Today (T)',
      ),
      expect(role('button', { name: 'Previous week' })).toHaveAttr(
        'aria-keyshortcuts',
        'ArrowLeft K',
      ),
      expect(role('button', { name: 'Next week' })).toHaveAttr(
        'aria-keyshortcuts',
        'ArrowRight J',
      ),
      expect(role('button', { name: 'Month' })).toHaveAttr(
        'aria-keyshortcuts',
        'M',
      ),
      expect(role('button', { name: 'New event' })).toHaveAttr(
        'aria-keyshortcuts',
        'N',
      ),
    )
  })

  test("a mouse moves through the calendar as its button goes down; the keyboard's click still does", () => {
    scene(
      { update, view },
      given(shown),
      ...[
        'Calendars',
        'Today',
        'Previous week',
        'Next week',
        'Day',
        'Week',
        'Month',
      ].map(name =>
        expect(role('button', { name })).toHaveAttr('data-press', 'down'),
      ),
      expect(role('link', { name: 'Settings' })).toHaveAttr(
        'data-press',
        'down',
      ),
      expect(dentistButton).not.toHaveAttr('data-press'),
      expect(role('button', { name: 'New event' })).not.toHaveAttr(
        'data-press',
      ),
      click(role('button', { name: 'Next week' })),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'week', date: '2026-12-03' },
        }),
      ),
      Command.resolveAll(
        answer({ view: 'week', date: '2026-12-03' }, weekOf('2026-11-30')),
        answer({ view: 'week', date: '2026-12-10' }, weekOf('2026-12-07')),
      ),
    )
  })

  test('the arrows, Today and the switch ask for another place, each from the one before', () => {
    scene(
      { update, view },
      given(shown),
      click(role('button', { name: 'Next week' })),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'week', date: '2026-12-03' },
        }),
      ),
      Command.resolveAll(
        answer({ view: 'week', date: '2026-12-03' }, weekOf('2026-11-30')),
        answer({ view: 'week', date: '2026-12-10' }, weekOf('2026-12-07')),
      ),
      expect(role('heading', { name: /^30\sNov\s–\s6 Dec 2026$/ })).toExist(),
      click(role('button', { name: 'Day' })),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'day', date: '2026-12-03' },
        }),
      ),
      Command.resolveAll(
        answer(
          { view: 'day', date: '2026-12-03' },
          emptyGrid('day', '2026-12-03', 1),
        ),
        answer(
          { view: 'day', date: '2026-12-04' },
          emptyGrid('day', '2026-12-04', 1),
        ),
        answer(
          { view: 'day', date: '2026-12-02' },
          emptyGrid('day', '2026-12-02', 1),
        ),
      ),
      click(role('button', { name: 'Today' })),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'day', date: '2026-11-26' },
        }),
      ),
      Command.resolveAll(
        answer({ view: 'day', date: '2026-11-26' }, day),
        answer(
          { view: 'day', date: '2026-11-27' },
          emptyGrid('day', '2026-11-27', 1),
        ),
        answer(
          { view: 'day', date: '2026-11-25' },
          emptyGrid('day', '2026-11-25', 1),
        ),
      ),
      expect(dentistButton).toExist(),
    )
  })

  test('a grid that failed to load can be asked for again', () => {
    scene(
      { update, view },
      given(
        modifyFields(shown, {
          cache: () => [],
          grid: () => GridData.Failure({ error: 'Saving failed: disk full' }),
        }),
      ),
      expect(role('alert')).toHaveText('Saving failed: disk full'),
      click(role('button', { name: 'Try again' })),
      Command.expectExact(
        LoadGrid({ place: thursday, generation: 0 }),
        LoadGrid({
          place: { view: 'week', date: '2026-12-03' },
          generation: 0,
        }),
        LoadGrid({
          place: { view: 'week', date: '2026-11-19' },
          generation: 0,
        }),
      ),
      Command.resolveAll(
        answer(thursday, week),
        answer({ view: 'week', date: '2026-12-03' }, weekOf('2026-11-30')),
        answer({ view: 'week', date: '2026-11-19' }, weekOf('2026-11-16')),
        [ScrollToActiveHours, Message.CompletedScrollToActiveHours()],
      ),
      expect(dentistButton).toExist(),
    )
  })
})

describe('the panel', () => {
  test('pressing an empty slot opens a draft there, and Enter saves it', () => {
    scene(
      { update, view },
      given(shown),
      ...pressFridayAfternoon,
      expect(newEventPanel).toExist(),
      expect(label('Start')).toHaveValue('14:10'),
      expect(label('Date')).toHaveValue('2026-11-27'),
      expect(label('Minutes')).toHaveValue('20'),
      expect(role('radio', { name: 'Home' })).toBeChecked(),
      type(label('Title'), 'Lunch'),
      submit(newEventPanel),
      Command.expectExact(
        AddEvent({
          event: {
            typeId: home.id,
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
          },
          request: 1,
        }),
      ),
      Command.resolve(
        AddEvent,
        Editor.Message.SucceededSaveEvent({ request: 1 }),
      ),
      expect(newEventPanel).toBeAbsent(),
      Command.expectExact(
        ...refetchCommands,
        FocusOpener({ elementId: gridScrollerId }),
      ),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      Command.resolveAll(...refetchedWeek),
    )
  })

  test('the open panel rises above the on-screen keyboard, and back down when it goes', () => {
    scene(
      { update, view },
      given(shown),
      ...pressFridayAfternoon,
      expect(selector(`#${eventPanelId}`)).toHaveStyle('--keyboard', '0px'),
      Subscription.emit(Message.ChangedKeyboardInset({ keyboardInset: 364 })),
      expect(selector(`#${eventPanelId}`)).toHaveStyle('--keyboard', '364px'),
      Subscription.emit(Message.ChangedKeyboardInset({ keyboardInset: 0 })),
      expect(selector(`#${eventPanelId}`)).toHaveStyle('--keyboard', '0px'),
    )
  })

  test('the fields are plain text the browser does not check: Rust reads them on save', () => {
    scene(
      { update, view },
      given(shown),
      ...pressFridayAfternoon,
      expect(newEventPanel).toHaveAttr('noValidate', 'true'),
      expect(label('Start')).toHaveAttr('type', 'text'),
      expect(label('Start')).toHaveAttr('placeholder', 'HH:MM'),
      expect(label('Date')).toHaveAttr('type', 'text'),
      expect(label('Date')).toHaveAttr('placeholder', 'YYYY-MM-DD'),
      expect(label('Minutes')).not.toHaveAttr('min'),
      expect(label('Minutes')).not.toHaveAttr('step'),
      type(label('Minutes'), '30'),
      // A new length lays the draft out again; a start the grid cannot place asks nothing.
      Command.resolve(LayOutDraft, laidOutDraft(2)),
      type(label('Start'), '7:05'),
      submit(newEventPanel),
      Command.expectExact(
        AddEvent({
          event: {
            typeId: home.id,
            title: '',
            when: {
              kind: 'timed',
              date: '2026-11-27',
              time: '7:05',
              zone: 'Europe/Amsterdam',
              duration: 30,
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
          reason: 'Give the event a title.',
        }),
      ),
    )
  })

  test("Rust's refusal is shown in the panel", () => {
    scene(
      { update, view },
      given(shown),
      ...pressFridayAfternoon,
      submit(newEventPanel),
      Command.resolve(
        AddEvent,
        Editor.Message.FailedSaveEvent({
          request: 1,
          reason: 'Give the event a title.',
        }),
      ),
      expect(role('alert')).toHaveText('Give the event a title.'),
      expect(label('Title')).toHaveAttr('aria-invalid', 'true'),
      expect(newEventPanel).toExist(),
    )
  })

  test('the panel is one named form, not a second landmark of the same name', () => {
    scene(
      { update, view },
      given(shown),
      ...pressFridayAfternoon,
      expect(newEventPanel).toExist(),
      expect(role('region', { name: 'New event' })).toBeAbsent(),
    )
  })

  test('Escape discards the draft and focus returns to the grid', () => {
    scene(
      { update, view },
      given(shown),
      ...pressFridayAfternoon,
      type(label('Title'), 'Lunch'),
      keydown(newEventPanel, 'Escape'),
      expect(newEventPanel).toBeAbsent(),
      Command.expectExact(FocusOpener({ elementId: gridScrollerId })),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
    )
  })

  test('clicking an event opens it with every field, saving sends the change, and focus returns to the event', () => {
    const dentistBlockId = `event-${dentist.eventId}-3`
    scene(
      { update, view },
      given(shown),
      expect(dentistButton).toHaveAttr('id', dentistBlockId),
      click(dentistButton),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      expect(role('form', { name: 'Edit event' })).toExist(),
      expect(label('Title')).toHaveValue('Dentist'),
      expect(role('radio', { name: 'Work' })).toBeChecked(),
      expect(role('checkbox', { name: 'All day' })).toHaveAttr(
        'checked',
        'false',
      ),
      expect(label('Date')).toHaveValue('2026-11-26'),
      expect(label('Start')).toHaveValue('09:00'),
      expect(label('Minutes')).toHaveValue('30'),
      expect(label('Location')).toHaveValue('Main street 1'),
      expect(label('Description')).toHaveValue('Bring the card'),
      type(label('Title'), 'Dentist (Dr. Bos)'),
      submit(role('form', { name: 'Edit event' })),
      Command.expectExact(
        UpdateEvent({
          id: dentist.eventId,
          patch: {
            typeId: null,
            title: 'Dentist (Dr. Bos)',
            when: null,
            completable: null,
            location: null,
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
      expect(role('form', { name: 'Edit event' })).toBeAbsent(),
    )
  })

  test('Cancel closes an event unsaved and focus returns to it', () => {
    scene(
      { update, view },
      given(shown),
      click(dentistButton),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      type(label('Title'), 'Dentist (Dr. Bos)'),
      click(role('button', { name: 'Cancel' })),
      expect(role('form', { name: 'Edit event' })).toBeAbsent(),
      Command.expectExact(
        FocusOpener({ elementId: `event-${dentist.eventId}-3` }),
      ),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
    )
  })

  test("the panel's choices are made as a mouse's button goes down; its actions wait for the click", () => {
    scene(
      { update, view },
      given(shown),
      click(dentistButton),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      expect(
        within(role('form', { name: 'Edit event' }), text('All day')),
      ).toHaveAttr('data-press', 'down'),
      expect(
        within(role('group', { name: 'Repeat' }), text('None')),
      ).toHaveAttr('data-press', 'down'),
      expect(
        within(role('group', { name: 'Calendar' }), text('Work')),
      ).toHaveAttr('data-press', 'down'),
      ...['Save', 'Cancel', 'Delete'].map(name =>
        expect(role('button', { name })).not.toHaveAttr('data-press'),
      ),
    )
  })

  test('the all-day switch trades the start time and minutes for a day count', () => {
    scene(
      { update, view },
      given(shown),
      ...pressFridayAfternoon,
      click(role('checkbox', { name: 'All day' })),
      expect(label('Start')).toBeAbsent(),
      expect(label('First day')).toHaveValue('2026-11-27'),
      expect(label('Days')).toHaveValue('1'),
    )
  })

  test('a finger on the start opens its hours and minutes instead of the keyboard; a tapped hour sets it', () => {
    scene(
      { update, view },
      given(shown),
      ...pressFridayAfternoon,
      expect(label('Start')).toHaveAttr('inputmode', 'none'),
      pointerUp(label('Start'), { pointerType: 'touch' }),
      Command.resolveAll(scrolled, scrolled),
      expect(
        within(
          role('group', { name: 'Start' }),
          role('option', { name: '14', selected: true }),
        ),
      ).toExist(),
      click(role('option', { name: '16' })),
      Command.resolveAll(scrolled, [LayOutDraft, laidOutDraft(2)]),
      expect(role('textbox', { name: 'Start' })).toHaveValue('16:10'),
      expect(role('textbox', { name: 'Minutes' })).toHaveValue('20'),
    )
  })

  test('the columns go with the field they belong to', () => {
    scene(
      { update, view },
      given(shown),
      ...pressFridayAfternoon,
      pointerUp(label('Minutes'), { pointerType: 'touch' }),
      Command.resolveAll(scrolled, scrolled),
      expect(role('listbox', { name: 'Hours' })).toExist(),
      click(role('checkbox', { name: 'All day' })),
      click(role('checkbox', { name: 'All day' })),
      Command.resolve(LayOutDraft, laidOutDraft(3)),
      expect(role('textbox', { name: 'Minutes' })).toExist(),
      expect(role('listbox', { name: 'Hours' })).toBeAbsent(),
    )
  })
})

const scrolled = [
  ScrollColumn,
  TimePicker.Message.CompletedScrollColumn(),
] as const
