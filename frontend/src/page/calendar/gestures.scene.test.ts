import { Option, Result } from 'effect'
import {
  Command,
  Subscription,
  click,
  expect,
  expectOutMessage,
  given,
  inside,
  label,
  pointerDown,
  role,
  scene,
  selector,
  text,
  withViewInputs,
  within,
} from 'foldkit/scene'
import { modifyFields } from 'foldkit/struct'
import { describe, test } from 'vitest'

import {
  LayOutDraft,
  LoadGrid,
  LocatePress,
  SaveDrop,
  ScrollToActiveHours,
  TickHaptic,
  monthDayId,
} from './command'
import * as Editor from './editor'
import { FocusTitle, PreviewRepeat } from './editor/command'
import {
  answer,
  dentist,
  emptyGrid,
  laidOutDraft,
  month,
  refetchedWeek,
  seriesShown,
  weekShown,
} from './fixture'
import { Message, OutMessage } from './message'
import { Gesture, GridData } from './model'
import { update } from './update'
import { view as pageView } from './view'

const view = withViewInputs(pageView, {
  settingsHref: '/settings',
  transferHref: '/import',
  devicesHref: '/devices',
  maybeSync: Option.none(),
})()

const dentistButton = role('button', { name: 'Dentist, 09:00–09:30' })
const dentistBlock = within(
  role('list', { name: 'Events on Thu 26' }),
  role('listitem'),
)

const located = (day: number, minute: number) =>
  Command.resolve(
    LocatePress,
    Message.CompletedLocatePress({
      pressedAt: 0,
      maybePoint: Option.some({ day, minute }),
    }),
  )

const moveTo = (clientY: number, day: number, minute: number) =>
  Subscription.emit(
    Message.MovedPointer({
      pointerId: 0,
      clientX: 0,
      clientY,
      maybePoint: Option.some({ day, minute }),
    }),
  )

const releaseAt = (clientY: number) =>
  Subscription.emit(
    Message.ReleasedPointer({ pointerId: 0, clientX: 0, clientY }),
  )

const dentistToFriday = SaveDrop({
  id: dentist.eventId,
  key: dentist.key,
  maybeScope: Option.none(),
  patch: {
    typeId: null,
    title: null,
    when: {
      kind: 'timed',
      date: '2026-11-27',
      time: '10:00',
      zone: 'Europe/Amsterdam',
      duration: 30,
    },
    location: null,
    description: null,
  },
  request: 1,
})

/** Drags the dentist from Thursday 09:05 to Friday 10:07 with a mouse and lets go. */
const dragDentistToFriday = [
  pointerDown(dentistButton, { clientY: 300 }),
  located(3, 9 * 60 + 5),
  moveTo(350, 4, 10 * 60 + 7),
  expect(text('Dentist · 10:00')).toExist(),
  releaseAt(350),
  Command.expectExact(dentistToFriday),
] as const

describe('gestures on the time grid', () => {
  test('dragging across empty slots draws the new event with its times; letting go opens the panel with them', () => {
    scene(
      { update, view },
      given(weekShown),
      pointerDown(selector('#time-grid-slots-2026-11-27'), { clientY: 400 }),
      located(4, 14 * 60 + 14),
      moveTo(450, 4, 15 * 60 + 2),
      expect(text('14:10–15:10')).toExist(),
      releaseAt(450),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(LayOutDraft, laidOutDraft(1)),
      expect(role('form', { name: 'New event' })).toExist(),
      expect(label('Start')).toHaveValue('14:10'),
      expect(label('Minutes')).toHaveValue('60'),
    )
  })

  test('a dragged event lands where it was let go, and its new time is said once the grid has it', () => {
    scene(
      { update, view },
      given(weekShown),
      ...dragDentistToFriday,
      expect(text('Dentist · 10:00')).toExist(),
      Command.resolve(
        dentistToFriday,
        Message.SucceededSaveDrop({ request: 1 }),
      ),
      Command.resolveAll(...refetchedWeek),
      expect(role('status')).toHaveText('Dentist, Fri 27, 10:00–10:30'),
    )
  })

  test('a move Rust refuses goes back, and the refusal shows until the next press', () => {
    scene(
      { update, view },
      given(weekShown),
      ...dragDentistToFriday,
      Command.resolve(
        dentistToFriday,
        Message.FailedSaveDrop({ request: 1, reason: 'The store is busy.' }),
      ),
      expect(role('alert')).toHaveText(
        "Couldn't save the event: The store is busy.",
      ),
      expect(text('Dentist · 10:00')).toBeAbsent(),
      pointerDown(selector('#time-grid-slots-2026-11-23'), { clientY: 100 }),
      located(0, 2 * 60),
      expect(role('alert')).toBeAbsent(),
      Subscription.emit(Message.CancelledGesture()),
    )
  })

  // NOTE: CSS selectors for the raised copy, as the floating layer is hidden from assistive tech: it
  // repeats an event that the list still names.
  test('a lifted event is drawn raised where it rests, its block see-through but still listed, and is announced', () => {
    scene(
      { update, view },
      given(modifyFields(weekShown, { gesture: () => dentistLifted })),
      expect(selector('.touch-none.pointer-events-auto')).toExist(),
      expect(dentistBlock).toHaveClass('opacity-0'),
      expect(dentistButton).toExist(),
      expect(role('status')).toHaveText('Dentist lifted, 09:00–09:30'),
    )
  })

  test('a finger pressing the lifted event again keeps it raised', () => {
    scene(
      { update, view },
      given(modifyFields(weekShown, { gesture: () => dentistLifted })),
      pointerDown(selector('.touch-none.pointer-events-auto'), {
        pointerType: 'touch',
        clientY: 300,
      }),
      Command.resolve(
        LocatePress,
        Message.CompletedLocatePress({
          pressedAt: 0,
          maybePoint: Option.some({ day: 3, minute: 9 * 60 + 5 }),
        }),
      ),
      expect(selector('.touch-none.pointer-events-auto')).toExist(),
      expect(dentistBlock).toHaveClass('opacity-0'),
    )
  })
})

const dentistLifted = Gesture.Lifted({
  grabbed: {
    occurrence: dentist,
    start: 3 * 1440 + 9 * 60,
    end: 3 * 1440 + 9 * 60 + 30,
  },
})

describe('swiping the month', () => {
  test('a finger swiping left on the month goes to the next month', () => {
    const december = emptyGrid('month', '2026-11-30', 35)
    scene(
      { update, view },
      given(
        modifyFields(weekShown, {
          maybePlace: () =>
            Option.some({ view: 'month' as const, date: '2026-11-26' }),
          grid: () => GridData.Success({ data: month }),
          cache: () => [month, december],
        }),
      ),
      pointerDown(selector(`#${monthDayId('2026-11-23')}`), {
        pointerType: 'touch',
        clientX: 300,
        clientY: 300,
      }),
      Subscription.emit(
        Message.MovedPointer({
          pointerId: 0,
          clientX: 280,
          clientY: 302,
          maybePoint: Option.none(),
        }),
      ),
      Subscription.emit(
        Message.ReleasedPointer({ pointerId: 0, clientX: 210, clientY: 305 }),
      ),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'month', date: '2026-12-01' },
        }),
      ),
      Command.resolve(
        LoadGrid({
          place: { view: 'month', date: '2027-01-01' },
          generation: 0,
        }),
        Message.SettledLoadGrid({
          place: { view: 'month', date: '2027-01-01' },
          generation: 0,
          result: Result.succeed(emptyGrid('month', '2026-12-28', 35)),
        }),
      ),
      expect(role('heading', { name: 'December 2026' })).toExist(),
    )
  })
})

describe('holding a day open', () => {
  test("a finger held on a day's header fills it and tints its column, then opens that day", () => {
    scene(
      { update, view },
      given(weekShown),
      pointerDown(text('Tue'), { pointerType: 'touch', clientY: 80 }),
      Subscription.emit(Message.ReachedLongPress({ pressedAt: 0 })),
      Command.resolve(TickHaptic(), Message.CompletedTickHaptic()),
      expect(selector('.origin-bottom')).toExist(),
      expect(selector('.inset-0.opacity-100')).toExist(),
      Subscription.emit(Message.ReachedHoldOpen({ pressedAt: 0 })),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'day', date: '2026-11-24' },
        }),
      ),
      Command.resolveAll(
        answer(
          { view: 'day', date: '2026-11-24' },
          emptyGrid('day', '2026-11-24', 1),
        ),
        answer(
          { view: 'day', date: '2026-11-25' },
          emptyGrid('day', '2026-11-25', 1),
        ),
        answer(
          { view: 'day', date: '2026-11-23' },
          emptyGrid('day', '2026-11-23', 1),
        ),
        [ScrollToActiveHours, Message.CompletedScrollToActiveHours()],
      ),
      expect(selector('.origin-bottom')).toBeAbsent(),
    )
  })
})

describe('a block that can be checked off', () => {
  test('a press on the middle of the block opens its event and leaves it unchecked; the box keeps to the gutter', () => {
    scene(
      { update, view },
      given(seriesShown),
      inside(
        role('list', { name: 'Events on Fri 27' }),
        click(role('button', { name: 'Pills, 08:00–08:20' })),
      ),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(
        PreviewRepeat,
        Editor.Message.SucceededPreviewRepeat({
          request: 1,
          starts: ['2026-11-27T08:00:00'],
        }),
      ),
      expect(role('form', { name: 'Edit event' })).toExist(),
      inside(
        role('list', { name: 'Events on Fri 27' }),
        expect(
          role('checkbox', { name: 'Check off Pills, Fri 27' }),
        ).not.toBeChecked(),
        expect(selector('label')).toHaveClass('pointer-coarse:w-6'),
      ),
    )
  })
})
