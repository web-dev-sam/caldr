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
  LoadGrid,
  LocatePress,
  SaveDrop,
  TickHaptic,
  gridScrollerId,
} from './command'
import * as Editor from './editor'
import { FocusTitle, UpdateEvent } from './editor/command'
import { Panel } from './editor/model'
import {
  answer,
  dentist,
  emptyGrid,
  month,
  refetchedWeek,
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

const mouseId = 1
const fingerId = 7

const mouse = (pressedAt: number, clientX: number, clientY: number): Press => ({
  pointerId: mouseId,
  kind: 'mouse',
  pressedAt,
  clientX,
  clientY,
})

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

/** The press made at `pressedAt` landed `minute` minutes into day column `day`. */
const located = (pressedAt: number, day: number, minute: number) =>
  Command.resolve(
    LocatePress,
    Message.CompletedLocatePress({
      pressedAt,
      maybePoint: Option.some({ day, minute }),
    }),
  )

const moveTo = (
  pointerId: number,
  clientX: number,
  clientY: number,
  day: number,
  minute: number,
) =>
  message(
    Message.MovedPointer({
      pointerId,
      clientX,
      clientY,
      maybePoint: Option.some({ day, minute }),
    }),
  )

const releaseAt = (pointerId: number, clientX: number, clientY: number) =>
  message(Message.ReleasedPointer({ pointerId, clientX, clientY }))

const openFields = (model: Model) =>
  Panel.match(model.editor.panel, {
    Closed: () => {
      throw new Error('the panel is closed')
    },
    Open: open => open.fields,
  })

const pressDentist = (pressed: Press, part: 'body' | 'edge' = 'body') =>
  message(Message.PressedEvent({ press: pressed, occurrence: dentist, part }))

/** The dentist (Thursday 09:00 for 30 minutes) saved at `date` `time`, `duration` minutes long. */
const saveDentist = (
  date: string,
  time: string,
  duration: number,
  request = 1,
) =>
  SaveDrop({
    id: dentist.eventId,
    key: dentist.key,
    maybeScope: Option.none(),
    patch: {
      typeId: null,
      title: null,
      when: { kind: 'timed', date, time, zone: 'Europe/Amsterdam', duration },
      location: null,
      description: null,
    },
    request,
  })

describe('creating with a mouse', () => {
  test('a press that moves less than the drag threshold is a click: a 20-minute draft', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedSlot({ press: mouse(5, 600, 400), day: 4 })),
      located(5, 4, 14 * 60 + 14),
      moveTo(mouseId, 602, 403, 4, 14 * 60 + 18),
      model(model => {
        expect(Gesture.guards.Pressing(model.gesture)).toBe(true)
      }),
      releaseAt(mouseId, 602, 403),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      model(model => {
        expect(openFields(model)).toMatchObject({
          date: '2026-11-27',
          time: '14:10',
          duration: '20',
        })
        expect(model.gesture).toEqual(Gesture.Idle())
      }),
    )
  })

  test('dragging down from a slot sets the start and the end, snapped to 10 minutes, and opens the panel', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedSlot({ press: mouse(5, 600, 400), day: 4 })),
      located(5, 4, 14 * 60 + 14),
      moveTo(mouseId, 600, 450, 4, 15 * 60 + 2),
      model(model => {
        expect(model.gesture).toMatchObject({
          _tag: 'Creating',
          day: 4,
          start: 14 * 60 + 10,
          end: 15 * 60 + 10,
        })
      }),
      releaseAt(mouseId, 600, 450),
      Command.expectExact(FocusTitle()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      model(model => {
        expect(openFields(model)).toMatchObject({
          date: '2026-11-27',
          time: '14:10',
          duration: '60',
        })
        expect(
          Panel.guards.Open(model.editor.panel) &&
            model.editor.panel.opener === gridScrollerId,
        ).toBe(true)
      }),
    )
  })

  test('dragging up keeps the pressed slot; a short drag still makes 10 minutes', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedSlot({ press: mouse(5, 600, 400), day: 4 })),
      located(5, 4, 14 * 60 + 14),
      moveTo(mouseId, 600, 360, 4, 13 * 60 + 25),
      model(model => {
        expect(model.gesture).toMatchObject({
          start: 13 * 60 + 20,
          end: 14 * 60 + 20,
        })
      }),
      moveTo(mouseId, 600, 406, 4, 14 * 60 + 15),
      model(model => {
        expect(model.gesture).toMatchObject({
          start: 14 * 60 + 10,
          end: 14 * 60 + 20,
        })
      }),
      releaseAt(mouseId, 600, 406),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      model(model => {
        expect(openFields(model)).toMatchObject({
          time: '14:10',
          duration: '10',
        })
      }),
    )
  })

  test('the grid scrolling under a still pointer stretches the new event', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedSlot({ press: mouse(5, 600, 400), day: 4 })),
      located(5, 4, 14 * 60 + 14),
      moveTo(mouseId, 600, 690, 4, 16 * 60),
      message(
        Message.AutoScrolledGrid({
          maybePoint: Option.some({ day: 4, minute: 16 * 60 + 25 }),
        }),
      ),
      model(model => {
        expect(model.gesture).toMatchObject({
          start: 14 * 60 + 10,
          end: 16 * 60 + 30,
        })
      }),
      message(Message.PressedGestureEscape()),
      Command.expectNone(),
    )
  })

  test('Escape during a drag drops the new event; the release then does nothing', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedSlot({ press: mouse(5, 600, 400), day: 4 })),
      located(5, 4, 14 * 60 + 14),
      moveTo(mouseId, 600, 450, 4, 15 * 60),
      message(Message.PressedGestureEscape()),
      releaseAt(mouseId, 600, 450),
      Command.expectNone(),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
        expect(Panel.guards.Closed(model.editor.panel)).toBe(true)
      }),
    )
  })
})

describe('moving and resizing with a mouse', () => {
  test('an event set off the 10-minute grid stays put until the pointer has gone half a step, then lands on it', () => {
    const dentistAtFive = {
      ...dentist,
      when: {
        kind: 'timed' as const,
        start: '2026-11-26T09:05:00',
        zone: 'Europe/Amsterdam',
        duration: 30,
      },
      start: '2026-11-26T09:05:00',
      end: '2026-11-26T09:35:00',
    }
    story(
      update,
      given(weekShown),
      message(
        Message.PressedEvent({
          press: mouse(5, 450, 300),
          occurrence: dentistAtFive,
          part: 'body',
        }),
      ),
      located(5, 3, 9 * 60 + 8),
      moveTo(mouseId, 450, 310, 3, 9 * 60 + 11),
      model(model => {
        expect(model.gesture).toMatchObject({ start: 3 * 1440 + 9 * 60 + 5 })
      }),
      moveTo(mouseId, 450, 312, 3, 9 * 60 + 14),
      model(model => {
        expect(model.gesture).toMatchObject({ start: 3 * 1440 + 9 * 60 + 10 })
      }),
      releaseAt(mouseId, 450, 312),
      Command.expectExact(
        SaveDrop({
          id: dentist.eventId,
          key: dentist.key,
          maybeScope: Option.none(),
          patch: {
            typeId: null,
            title: null,
            when: {
              kind: 'timed',
              date: '2026-11-26',
              time: '09:10',
              zone: 'Europe/Amsterdam',
              duration: 30,
            },
            location: null,
            description: null,
          },
          request: 1,
        }),
      ),
      Command.resolve(
        SaveDrop,
        Message.FailedSaveDrop({ request: 1, reason: 'The store is busy.' }),
      ),
    )
  })

  test('dragging an event to another day moves it there, snapped, and saves it at once', () => {
    story(
      update,
      given(weekShown),
      pressDentist(mouse(5, 450, 300)),
      located(5, 3, 9 * 60 + 5),
      moveTo(mouseId, 560, 350, 4, 10 * 60 + 7),
      model(model => {
        expect(model.gesture).toMatchObject({
          _tag: 'Dragging',
          start: 4 * 1440 + 10 * 60,
          end: 4 * 1440 + 10 * 60 + 30,
        })
      }),
      releaseAt(mouseId, 560, 350),
      Command.expectExact(saveDentist('2026-11-27', '10:00', 30)),
      model(model => {
        expect(model.gesture).toEqual(Gesture.Idle())
        expect(model.drops).toEqual([
          Dropped.Saving({
            request: 1,
            occurrence: dentist,
            start: '2026-11-27T10:00:00',
            end: '2026-11-27T10:30:00',
            when: {
              kind: 'timed',
              date: '2026-11-27',
              time: '10:00',
              zone: 'Europe/Amsterdam',
              duration: 30,
            },
            maybeScope: Option.none(),
          }),
        ])
      }),
      Command.resolve(
        saveDentist('2026-11-27', '10:00', 30),
        Message.SucceededSaveDrop({ request: 1 }),
      ),
      model(model => {
        expect(model.drops).toMatchObject([{ _tag: 'Saved', generation: 1 }])
      }),
      Command.resolveAll(...refetchedWeek),
      model(model => {
        expect(model.drops).toEqual([])
        expect(model.dropNote).toEqual(
          DropNote.Landed({
            occurrence: dentist,
            start: '2026-11-27T10:00:00',
            end: '2026-11-27T10:30:00',
          }),
        )
      }),
      message(Message.PressedSlot({ press: mouse(9, 100, 100), day: 0 })),
      located(9, 0, 60),
      model(model => {
        expect(model.dropNote).toEqual(DropNote.None())
      }),
    )
  })

  test('dragging the event open in the panel moves the panel along; a later save keeps the move', () => {
    story(
      update,
      given(weekShown),
      message(
        Message.ClickedEvent({
          occurrence: dentist,
          elementId: `event-${dentist.eventId}-3`,
        }),
      ),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      pressDentist(mouse(5, 450, 300)),
      located(5, 3, 9 * 60 + 5),
      moveTo(mouseId, 560, 350, 4, 10 * 60 + 7),
      releaseAt(mouseId, 560, 350),
      Command.resolve(
        saveDentist('2026-11-27', '10:00', 30),
        Message.SucceededSaveDrop({ request: 1 }),
      ),
      Command.resolveAll(...refetchedWeek),
      model(model => {
        expect(openFields(model)).toMatchObject({
          date: '2026-11-27',
          time: '10:00',
          duration: '30',
        })
      }),
      message(
        Message.GotEditorMessage({
          message: Editor.Message.UpdatedDuration({ value: '45' }),
        }),
      ),
      message(
        Message.GotEditorMessage({ message: Editor.Message.SubmittedEvent() }),
      ),
      Command.expectExact(
        UpdateEvent({
          id: dentist.eventId,
          patch: {
            typeId: null,
            title: null,
            when: {
              kind: 'timed',
              date: '2026-11-27',
              time: '10:00',
              zone: 'Europe/Amsterdam',
              duration: 45,
            },
            completable: null,
            location: null,
            description: null,
          },
          request: 1,
        }),
      ),
      Command.resolve(
        UpdateEvent,
        Editor.Message.FailedSaveEvent({ request: 1, reason: 'Busy.' }),
      ),
    )
  })

  test('a field edited before the drag lands keeps what was typed', () => {
    story(
      update,
      given(weekShown),
      message(
        Message.ClickedEvent({
          occurrence: dentist,
          elementId: `event-${dentist.eventId}-3`,
        }),
      ),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      message(
        Message.GotEditorMessage({
          message: Editor.Message.UpdatedTime({ value: '11:30' }),
        }),
      ),
      pressDentist(mouse(5, 450, 300)),
      located(5, 3, 9 * 60 + 5),
      moveTo(mouseId, 560, 350, 4, 10 * 60 + 7),
      releaseAt(mouseId, 560, 350),
      Command.resolve(
        saveDentist('2026-11-27', '10:00', 30),
        Message.SucceededSaveDrop({ request: 1 }),
      ),
      Command.resolveAll(...refetchedWeek),
      model(model => {
        expect(openFields(model)).toMatchObject({
          date: '2026-11-27',
          time: '11:30',
        })
      }),
    )
  })

  test('a move keeps the length Rust has, and a resize changes it by as much as the block', () => {
    // NOTE: a DST change between the event's zone and the home zone makes the block look 30 minutes
    // long for an event of 90.
    const shifted = {
      ...dentist,
      when: { ...dentist.when, duration: 90 },
    }
    const pressShifted = (pressed: Press, part: 'body' | 'edge') =>
      message(
        Message.PressedEvent({ press: pressed, occurrence: shifted, part }),
      )
    story(
      update,
      given(weekShown),
      pressShifted(mouse(5, 450, 300), 'body'),
      located(5, 3, 9 * 60 + 5),
      moveTo(mouseId, 450, 350, 3, 10 * 60 + 5),
      releaseAt(mouseId, 450, 350),
      Command.expectExact(saveDentist('2026-11-26', '10:00', 90)),
      Command.resolve(
        SaveDrop,
        Message.FailedSaveDrop({ request: 1, reason: 'Busy.' }),
      ),
      pressShifted(mouse(9, 450, 330), 'edge'),
      located(9, 3, 9 * 60 + 30),
      moveTo(mouseId, 450, 340, 3, 9 * 60 + 40),
      releaseAt(mouseId, 450, 340),
      Command.expectExact(saveDentist('2026-11-26', '09:00', 100, 2)),
      Command.resolve(
        SaveDrop,
        Message.FailedSaveDrop({ request: 2, reason: 'Busy.' }),
      ),
    )
  })

  test('a second drop of an event on its way replaces the first, and a refusal of the first still shows', () => {
    const dentistSaving = (request: number, start: string, end: string) =>
      Dropped.Saving({
        request,
        occurrence: dentist,
        start,
        end,
        when: {
          kind: 'timed',
          date: start.slice(0, 10),
          time: start.slice(11, 16),
          zone: 'Europe/Amsterdam',
          duration: 30,
        },
        maybeScope: Option.none(),
      })
    const firstOnItsWay = modifyFields(weekShown, {
      lastDropRequest: () => 1,
      drops: () => [
        dentistSaving(1, '2026-11-26T10:00:00', '2026-11-26T10:30:00'),
      ],
    })
    story(
      update,
      given(firstOnItsWay),
      pressDentist(mouse(9, 450, 300)),
      located(9, 3, 9 * 60 + 5),
      moveTo(mouseId, 560, 350, 4, 9 * 60 + 5),
      releaseAt(mouseId, 560, 350),
      model(model => {
        expect(model.drops).toEqual([
          dentistSaving(2, '2026-11-27T09:00:00', '2026-11-27T09:30:00'),
        ])
      }),
      Command.resolve(
        saveDentist('2026-11-27', '09:00', 30, 2),
        Message.FailedSaveDrop({ request: 2, reason: 'Still busy.' }),
      ),
    )
    story(
      update,
      given(
        modifyFields(firstOnItsWay, {
          lastDropRequest: () => 2,
          drops: () => [
            dentistSaving(2, '2026-11-27T09:00:00', '2026-11-27T09:30:00'),
          ],
        }),
      ),
      message(
        Message.FailedSaveDrop({ request: 1, reason: 'The store is busy.' }),
      ),
      model(model => {
        expect(model.dropNote).toEqual(
          DropNote.Refused({ reason: 'The store is busy.' }),
        )
        expect(model.drops).toMatchObject([{ _tag: 'Saving', request: 2 }])
      }),
    )
  })

  test('a pointer let go or cancelled with nothing under way keeps the model as it is', () => {
    const released = update(
      weekShown,
      Message.ReleasedPointer({ pointerId: mouseId, clientX: 5, clientY: 5 }),
    )
    const cancelled = update(
      weekShown,
      Message.CancelledPointer({ pointerId: mouseId }),
    )
    expect(released.model).toBe(weekShown)
    expect(cancelled.model).toBe(weekShown)
  })

  test('a moved event snaps to 10 minutes once the pointer has gone half a step, and dropped back it saves nothing', () => {
    story(
      update,
      given(weekShown),
      pressDentist(mouse(5, 450, 300)),
      located(5, 3, 9 * 60 + 5),
      moveTo(mouseId, 450, 310, 3, 9 * 60 + 9),
      model(model => {
        expect(model.gesture).toMatchObject({
          _tag: 'Dragging',
          start: 3 * 1440 + 9 * 60,
        })
      }),
      moveTo(mouseId, 450, 312, 3, 9 * 60 + 13),
      model(model => {
        expect(model.gesture).toMatchObject({ start: 3 * 1440 + 9 * 60 + 10 })
      }),
      moveTo(mouseId, 450, 300, 3, 9 * 60 + 5),
      releaseAt(mouseId, 450, 300),
      Command.expectNone(),
      model(model => {
        expect(model.drops).toEqual([])
      }),
    )
  })

  test('a press on the bottom edge takes the end: dragging it changes the length, keeping at least 10 minutes', () => {
    story(
      update,
      given(weekShown),
      pressDentist(mouse(5, 450, 330)),
      located(5, 3, 9 * 60 + 30),
      moveTo(mouseId, 450, 380, 4, 10 * 60 + 3),
      model(model => {
        expect(model.gesture).toMatchObject({
          start: 3 * 1440 + 9 * 60,
          end: 3 * 1440 + 10 * 60,
        })
      }),
      moveTo(mouseId, 450, 250, 3, 8 * 60),
      model(model => {
        expect(model.gesture).toMatchObject({ end: 3 * 1440 + 9 * 60 + 10 })
      }),
      moveTo(mouseId, 450, 380, 3, 10 * 60 + 3),
      releaseAt(mouseId, 450, 380),
      Command.expectExact(saveDentist('2026-11-26', '09:00', 60)),
      Command.resolve(
        saveDentist('2026-11-26', '09:00', 60),
        Message.FailedSaveDrop({ request: 1, reason: 'The store is busy.' }),
      ),
      model(model => {
        expect(model.dropNote).toEqual(
          DropNote.Refused({ reason: 'The store is busy.' }),
        )
      }),
    )
  })

  test('a click on an event opens it; the press alone moves nothing', () => {
    story(
      update,
      given(weekShown),
      pressDentist(mouse(5, 450, 300)),
      located(5, 3, 9 * 60 + 5),
      releaseAt(mouseId, 450, 300),
      Command.expectNone(),
      message(
        Message.ClickedEvent({
          occurrence: dentist,
          elementId: `event-${dentist.eventId}-3`,
        }),
      ),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      model(model => {
        expect(openFields(model).title).toBe('Dentist')
      }),
    )
  })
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
      Command.expectExact(TickHaptic(), FocusTitle()),
      Command.resolve(TickHaptic(), Message.CompletedTickHaptic()),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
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
