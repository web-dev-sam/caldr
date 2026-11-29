import { Option } from 'effect'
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

import { LocatePress, ScrollToActiveHours, TickHaptic } from './command'
import { Panel } from './editor/model'
import {
  answer,
  dentist,
  emptyGrid,
  located,
  month,
  moveTo,
  pressDentist,
  releaseAt,
  weekShown,
} from './fixture'
import { Message, OutMessage, type Press } from './message'
import { Gesture, GridData, GridScroll, type Model } from './model'
import { left, update } from './update'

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

const holdTicks = [
  message(Message.ReachedLongPress({ pressedAt: 5 })),
  Command.expectExact(TickHaptic()),
  Command.resolve(TickHaptic(), Message.CompletedTickHaptic()),
]

/** Rust's empty days of `view` at `dates`, each answering its `LoadGrid`. */
const answered = (view: 'day' | 'week', dates: ReadonlyArray<string>) =>
  Command.resolveAll(
    ...dates.map(date =>
      answer({ view, date }, emptyGrid(view, date, view === 'day' ? 1 : 7)),
    ),
  )

const monthShown: Model = modifyFields(weekShown, {
  maybePlace: () => Option.some({ view: 'month' as const, date: '2026-11-26' }),
  grid: () => GridData.Success({ data: month }),
  gridScroll: () => GridScroll.Due(),
  cache: () => [month],
})

describe('holding a day or a week open', () => {
  test('in the week view a long press on an empty slot starts opening its day, with a tick; held on, the day opens', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedSlot({ press: finger(5, 600, 400), day: 4 })),
      located(5, 4, 14 * 60 + 14),
      moveTo(fingerId, 603, 404, 4, 14 * 60 + 19),
      ...holdTicks,
      model(model => {
        expect(model.gesture).toEqual(
          Gesture.Opening({
            pointerId: fingerId,
            pressedAt: 5,
            origin: { x: 600, y: 400 },
            place: { view: 'day', date: '2026-11-27' },
          }),
        )
      }),
      message(Message.ReachedHoldOpen({ pressedAt: 5 })),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'day', date: '2026-11-27' },
        }),
      ),
      model(model => {
        expect(model.maybePlace).toEqual(
          Option.some({ view: 'day', date: '2026-11-27' }),
        )
        expect(model.gesture).toEqual(Gesture.Idle())
        expect(Panel.guards.Closed(model.editor.panel)).toBe(true)
      }),
      answered('day', ['2026-11-27', '2026-11-28', '2026-11-26']),
    )
  })

  test("a finger on a day's header holds that day open, with no point on the grid to find", () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedDayHeader({ press: finger(5, 300, 80), day: 1 })),
      Command.expectNone(),
      ...holdTicks,
      message(Message.ReachedHoldOpen({ pressedAt: 5 })),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'day', date: '2026-11-24' },
        }),
      ),
      answered('day', ['2026-11-24', '2026-11-25', '2026-11-23']),
    )
  })

  test('lifting the finger before the hold ends opens nothing and makes nothing; a late end is ignored', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedSlot({ press: finger(5, 600, 400), day: 4 })),
      located(5, 4, 14 * 60 + 14),
      ...holdTicks,
      releaseAt(fingerId, 600, 400),
      Command.expectNone(),
      message(Message.ReachedHoldOpen({ pressedAt: 5 })),
      expectNoOutMessage(),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
        expect(Panel.guards.Closed(model.editor.panel)).toBe(true)
      }),
    )
  })

  test('moving the finger past the slop stops the hold; within it the hold goes on', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedDayHeader({ press: finger(5, 300, 80), day: 1 })),
      ...holdTicks,
      moveTo(fingerId, 304, 84, 1, 0),
      model(model => {
        expect(Gesture.guards.Opening(model.gesture)).toBe(true)
      }),
      moveTo(fingerId, 300, 100, 1, 0),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
      }),
      message(Message.ReachedHoldOpen({ pressedAt: 5 })),
      expectNoOutMessage(),
    )
  })

  test('in the week view a long press on an event still lifts it, ready to drag', () => {
    story(
      update,
      given(weekShown),
      pressDentist(finger(5, 450, 300)),
      Command.expectExact(
        LocatePress({ pressedAt: 5, clientX: 450, clientY: 300 }),
      ),
      located(5, 3, 9 * 60 + 5),
      ...holdTicks,
      model(model => {
        expect(model.gesture).toMatchObject({ _tag: 'Dragging', kind: 'touch' })
      }),
    )
  })

  test('on the month a long press starts opening its week, which opens once held on', () => {
    story(
      update,
      given(monthShown),
      message(
        Message.PressedMonth({
          press: finger(5, 300, 300),
          week: '2026-11-16',
        }),
      ),
      Command.expectNone(),
      ...holdTicks,
      model(model => {
        expect(model.gesture).toMatchObject({
          _tag: 'Opening',
          place: { view: 'week', date: '2026-11-16' },
        })
      }),
      message(Message.ReachedHoldOpen({ pressedAt: 5 })),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'week', date: '2026-11-16' },
        }),
      ),
      answered('week', ['2026-11-16', '2026-11-23', '2026-11-09']),
      Command.resolve(
        ScrollToActiveHours,
        Message.CompletedScrollToActiveHours(),
      ),
    )
  })

  test('a mouse pressing the month or a day header starts nothing', () => {
    story(
      update,
      given(monthShown),
      message(
        Message.PressedMonth({
          press: { ...finger(5, 300, 300), kind: 'mouse' },
          week: '2026-11-16',
        }),
      ),
      message(
        Message.PressedDayHeader({
          press: { ...finger(6, 300, 80), kind: 'mouse' },
          day: 1,
        }),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
      }),
    )
  })

  const openingTuesday = [
    message(Message.PressedDayHeader({ press: finger(5, 300, 80), day: 1 })),
    ...holdTicks,
  ]

  test('the browser taking the finger to scroll, or Escape, stops the hold', () => {
    story(
      update,
      given(weekShown),
      ...openingTuesday,
      message(Message.CancelledPointer({ pointerId: fingerId })),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
      }),
      message(Message.ReachedHoldOpen({ pressedAt: 5 })),
      expectNoOutMessage(),
      ...openingTuesday,
      message(Message.CancelledGesture()),
      message(Message.ReachedHoldOpen({ pressedAt: 5 })),
      expectNoOutMessage(),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
      }),
    )
  })

  test('a second finger stops the hold', () => {
    story(
      update,
      given(weekShown),
      ...openingTuesday,
      message(
        Message.PressedSlot({
          press: { ...finger(8, 600, 400), pointerId: 8 },
          day: 4,
        }),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
      }),
      message(Message.ReachedHoldOpen({ pressedAt: 5 })),
      expectNoOutMessage(),
    )
  })

  test('leaving the calendar mid-hold stops it, so it opens nothing later', () => {
    const opening = modifyFields(weekShown, {
      gesture: () =>
        Gesture.Opening({
          pointerId: fingerId,
          pressedAt: 5,
          origin: { x: 300, y: 80 },
          place: { view: 'day', date: '2026-11-24' },
        }),
    })
    story(
      update,
      given(left(opening)),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
      }),
      message(Message.ReachedHoldOpen({ pressedAt: 5 })),
      expectNoOutMessage(),
    )
  })

  test('the finger that puts a lifted event down may still hold a day open, but its tap makes nothing', () => {
    const lifted = modifyFields(weekShown, {
      gesture: () =>
        Gesture.Lifted({
          grabbed: {
            occurrence: dentist,
            start: 3 * 1440 + 9 * 60,
            end: 3 * 1440 + 9 * 60 + 30,
          },
        }),
    })
    story(
      update,
      given(lifted),
      message(Message.PressedSlot({ press: finger(5, 600, 400), day: 4 })),
      Command.expectNone(),
      ...holdTicks,
      message(Message.ReachedHoldOpen({ pressedAt: 5 })),
      expectOutMessage(
        OutMessage.RequestedPlace({
          place: { view: 'day', date: '2026-11-27' },
        }),
      ),
      answered('day', ['2026-11-27', '2026-11-28', '2026-11-26']),
    )
    story(
      update,
      given(lifted),
      message(Message.PressedSlot({ press: finger(5, 600, 400), day: 4 })),
      releaseAt(fingerId, 600, 400),
      Command.expectNone(),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
        expect(Panel.guards.Closed(model.editor.panel)).toBe(true)
      }),
    )
  })
})
