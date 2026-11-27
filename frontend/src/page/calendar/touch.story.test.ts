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

import { LayOutDraft, LoadGrid, LocatePress, TickHaptic } from './command'
import * as Editor from './editor'
import { FocusTitle } from './editor/command'
import { Panel } from './editor/model'
import {
  answer,
  dentist,
  emptyGrid,
  laidOutDraft,
  located,
  month,
  moveTo,
  openFields,
  pressDentist,
  refetchedWeek,
  releaseAt,
  saveDentist,
  thursday,
  week,
  weekOf,
  weekShown,
} from './fixture'
import { Message, OutMessage, type Press } from './message'
import {
  DropNote,
  Dropped,
  Gesture,
  GridData,
  type Model,
  type Place,
} from './model'
import { update } from './update'

/** Thursday's week on screen with the weeks on either side already read. */
const weeksAround: Model = modifyFields(weekShown, {
  cache: () => [weekOf('2026-11-16'), week, weekOf('2026-11-30')],
})

const fingerId = 7

const finger = (
  pressedAt: number,
  clientX: number,
  clientY: number,
): Press => ({
  pointerId: fingerId,
  kind: 'touch',
  pressedAt,
  clientX,
  clientY,
})

const reachLongPress = (pressedAt: number) =>
  message(Message.ReachedLongPress({ pressedAt }))

/** The dentist lifted where Rust has it, Thursday 09:00–09:30. */
const dentistLifted = modifyFields(weekShown, {
  gesture: () =>
    Gesture.Lifted({
      grabbed: {
        occurrence: dentist,
        start: 3 * 1440 + 9 * 60,
        end: 3 * 1440 + 9 * 60 + 30,
      },
    }),
})

describe('touch', () => {
  test('a long press on an empty slot makes a 20-minute draft there, with a tick', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedSlot({ press: finger(5, 600, 400), day: 4 })),
      Command.expectExact(
        LocatePress({ pressedAt: 5, clientX: 600, clientY: 400 }),
      ),
      located(5, 4, 14 * 60 + 14),
      moveTo(fingerId, 603, 404, 4, 14 * 60 + 19),
      reachLongPress(5),
      Command.expectExact(
        TickHaptic(),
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
      Command.resolve(TickHaptic(), Message.CompletedTickHaptic()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(LayOutDraft, laidOutDraft(1)),
      model(model => {
        expect(openFields(model)).toMatchObject({
          date: '2026-11-27',
          time: '14:10',
          duration: '20',
        })
      }),
      releaseAt(fingerId, 603, 404),
      Command.expectNone(),
    )
  })

  test('a finger that moves before the long press scrolls instead, and a tap creates nothing', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedSlot({ press: finger(5, 600, 400), day: 4 })),
      located(5, 4, 14 * 60 + 14),
      moveTo(fingerId, 600, 420, 4, 14 * 60 + 40),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
      }),
      message(Message.CancelledPointer({ pointerId: fingerId })),
      reachLongPress(5),
      Command.expectNone(),
      message(Message.PressedSlot({ press: finger(9, 600, 400), day: 4 })),
      located(9, 4, 14 * 60 + 14),
      releaseAt(fingerId, 600, 400),
      reachLongPress(9),
      Command.expectNone(),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
        expect(Panel.guards.Closed(model.editor.panel)).toBe(true)
      }),
    )
  })

  test('a long press lifts an event; dragging it ticks on every step and saves; it stays lifted until a tap elsewhere', () => {
    story(
      update,
      given(weekShown),
      pressDentist(finger(5, 450, 300)),
      located(5, 3, 9 * 60 + 5),
      reachLongPress(5),
      Command.resolve(TickHaptic(), Message.CompletedTickHaptic()),
      model(model => {
        expect(model.gesture).toMatchObject({
          _tag: 'Dragging',
          kind: 'touch',
        })
      }),
      moveTo(fingerId, 450, 310, 3, 9 * 60 + 16),
      Command.expectExact(TickHaptic()),
      Command.resolve(TickHaptic(), Message.CompletedTickHaptic()),
      moveTo(fingerId, 450, 311, 3, 9 * 60 + 17),
      Command.expectNone(),
      moveTo(fingerId, 450, 320, 3, 9 * 60 + 26),
      Command.expectExact(TickHaptic()),
      Command.resolve(TickHaptic(), Message.CompletedTickHaptic()),
      releaseAt(fingerId, 450, 320),
      Command.expectExact(saveDentist('2026-11-26', '09:20', 30)),
      model(model => {
        expect(model.gesture).toEqual(
          Gesture.Lifted({
            grabbed: {
              occurrence: dentist,
              start: 3 * 1440 + 9 * 60 + 20,
              end: 3 * 1440 + 9 * 60 + 50,
            },
          }),
        )
      }),
      Command.resolve(
        saveDentist('2026-11-26', '09:20', 30),
        Message.SucceededSaveDrop({ request: 1 }),
      ),
      Command.resolveAll(...refetchedWeek),
      message(
        Message.ClickedEvent({
          occurrence: dentist,
          elementId: `event-${dentist.eventId}-3`,
        }),
      ),
      model(model => {
        expect(Gesture.guards.Lifted(model.gesture)).toBe(true)
        expect(Panel.guards.Closed(model.editor.panel)).toBe(true)
      }),
      message(Message.PressedSlot({ press: finger(20, 100, 600), day: 0 })),
      located(20, 0, 18 * 60),
      releaseAt(fingerId, 100, 600),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
      }),
    )
  })

  test('a long press by the edge lifts the event but does not scroll it away before the finger moves', () => {
    story(
      update,
      given(weekShown),
      pressDentist(finger(5, 450, 110)),
      located(5, 3, 9 * 60 + 5),
      reachLongPress(5),
      Command.resolve(TickHaptic(), Message.CompletedTickHaptic()),
      message(
        Message.AutoScrolledGrid({
          maybePoint: Option.some({ day: 3, minute: 8 * 60 + 30 }),
        }),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.gesture).toMatchObject({
          _tag: 'Dragging',
          start: 3 * 1440 + 9 * 60,
          end: 3 * 1440 + 9 * 60 + 30,
        })
      }),
      releaseAt(fingerId, 450, 110),
      Command.expectNone(),
    )
  })

  test('a drop whose save was overtaken by a later save still lands with the next grid read', () => {
    const overtaken = modifyFields(weekShown, {
      generation: () => 2,
      lastDropRequest: () => 2,
      drops: () => [
        Dropped.Saved({
          generation: 1,
          occurrence: dentist,
          start: '2026-11-26T09:20:00',
          end: '2026-11-26T09:50:00',
        }),
      ],
    })
    story(
      update,
      given(overtaken),
      message(
        Message.SettledLoadGrid({
          place: thursday,
          generation: 2,
          result: Result.succeed(week),
        }),
      ),
      model(model => {
        expect(model.drops).toEqual([])
        expect(model.dropNote).toEqual(
          DropNote.Landed({
            occurrence: dentist,
            start: '2026-11-26T09:20:00',
            end: '2026-11-26T09:50:00',
          }),
        )
      }),
    )
  })

  test('a tap outside the grid puts a lifted event down too', () => {
    story(
      update,
      given(dentistLifted),
      releaseAt(fingerId, 20, 20),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
      }),
    )
  })

  test('a lifted event drags at once from where it rests, and resizes by its handle; a refusal puts it back down', () => {
    story(
      update,
      given(dentistLifted),
      pressDentist(finger(5, 450, 330), 'edge'),
      Command.expectExact(
        LocatePress({ pressedAt: 5, clientX: 450, clientY: 330 }),
      ),
      located(5, 3, 9 * 60 + 30),
      moveTo(fingerId, 450, 380, 3, 10 * 60 + 2),
      Command.resolve(TickHaptic(), Message.CompletedTickHaptic()),
      releaseAt(fingerId, 450, 380),
      Command.expectExact(saveDentist('2026-11-26', '09:00', 60)),
      Command.resolve(
        saveDentist('2026-11-26', '09:00', 60),
        Message.FailedSaveDrop({ request: 1, reason: 'The store is busy.' }),
      ),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
        expect(model.dropNote).toEqual(
          DropNote.Refused({ reason: 'The store is busy.' }),
        )
      }),
    )
  })

  test('a second finger is left alone while one is down', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedSlot({ press: finger(5, 600, 400), day: 4 })),
      located(5, 4, 14 * 60 + 14),
      message(
        Message.PressedSlot({
          press: { ...finger(6, 300, 400), pointerId: 8 },
          day: 1,
        }),
      ),
      Command.expectNone(),
      reachLongPress(5),
      Command.resolve(TickHaptic(), Message.CompletedTickHaptic()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(LayOutDraft, laidOutDraft(1)),
      model(model => {
        expect(openFields(model).date).toBe('2026-11-27')
      }),
    )
  })
})

describe('swiping', () => {
  const weekAfter: Place = { view: 'week', date: '2026-12-10' }

  test('a sideways swipe of more than 60 pixels goes to the next week, with no slide', () => {
    story(
      update,
      given(weeksAround),
      message(Message.PressedSlot({ press: finger(5, 400, 400), day: 2 })),
      located(5, 2, 14 * 60),
      moveTo(fingerId, 380, 402, 2, 14 * 60),
      model(model => {
        expect(model.gesture).toMatchObject({ _tag: 'Swiping' })
      }),
      releaseAt(fingerId, 330, 410),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'week', date: '2026-12-03' },
        }),
      ),
      Command.resolve(...answer(weekAfter, weekOf('2026-12-07'))),
      model(model => {
        expect(model.grid).toEqual(
          GridData.Success({ data: weekOf('2026-11-30') }),
        )
        expect(Panel.guards.Closed(model.editor.panel)).toBe(true)
      }),
    )
  })

  test('a short or mostly vertical swipe changes nothing', () => {
    story(
      update,
      given(weeksAround),
      message(Message.PressedSlot({ press: finger(5, 400, 400), day: 2 })),
      located(5, 2, 14 * 60),
      moveTo(fingerId, 420, 402, 2, 14 * 60),
      releaseAt(fingerId, 450, 402),
      expectNoOutMessage(),
      message(Message.PressedSlot({ press: finger(9, 400, 400), day: 2 })),
      located(9, 2, 14 * 60),
      moveTo(fingerId, 410, 380, 2, 13 * 60),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
      }),
      Command.expectNone(),
    )
  })

  test('the month view swipes too: right to the month before', () => {
    const november: Place = { view: 'month', date: '2026-11-26' }
    const october = emptyGrid('month', '2026-09-28', 35)
    const september = emptyGrid('month', '2026-08-31', 35)
    const monthShown = modifyFields(weekShown, {
      maybePlace: () => Option.some(november),
      grid: () => GridData.Success({ data: month }),
      cache: () => [october, month],
    })
    story(
      update,
      given(monthShown),
      message(Message.PressedMonth({ press: finger(5, 300, 300) })),
      Command.expectNone(),
      moveTo(fingerId, 320, 301, 0, 0),
      releaseAt(fingerId, 380, 305),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'month', date: '2026-10-01' },
        }),
      ),
      Command.resolve(
        LoadGrid({
          place: { view: 'month', date: '2026-09-01' },
          generation: 0,
        }),
        Message.SettledLoadGrid({
          place: { view: 'month', date: '2026-09-01' },
          generation: 0,
          result: Result.succeed(september),
        }),
      ),
      model(model => {
        expect(model.grid).toEqual(GridData.Success({ data: october }))
      }),
    )
  })

  test('a lifted event is not swiped away: a finger on it drags it to another day instead', () => {
    story(
      update,
      given(dentistLifted),
      pressDentist(finger(5, 450, 300)),
      located(5, 3, 9 * 60 + 5),
      moveTo(fingerId, 370, 302, 2, 9 * 60 + 7),
      Command.resolve(TickHaptic(), Message.CompletedTickHaptic()),
      releaseAt(fingerId, 300, 302),
      expectNoOutMessage(),
      Command.expectExact(saveDentist('2026-11-25', '09:00', 30)),
      Command.resolve(
        saveDentist('2026-11-25', '09:00', 30),
        Message.FailedSaveDrop({ request: 1, reason: 'The store is busy.' }),
      ),
    )
  })
})
