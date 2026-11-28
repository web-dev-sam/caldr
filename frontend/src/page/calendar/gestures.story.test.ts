import { Option } from 'effect'
import { Command, given, message, model, story } from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'
import { describe, expect, test } from 'vitest'

import { LayOutDraft, SaveDrop, gridScrollerId } from './command'
import * as Editor from './editor'
import { FocusTitle, UpdateEvent } from './editor/command'
import { Panel } from './editor/model'
import {
  dentist,
  laidOutDraft,
  located,
  moveTo,
  openFields,
  pressDentist,
  refetchedWeek,
  releaseAt,
  saveDentist,
  weekShown,
} from './fixture'
import { Message, type Press } from './message'
import { DropNote, Dropped, Gesture } from './model'
import { draggingPointer } from './pointer'
import { dateOf, timeOf } from './time'
import { update } from './update'

const mouseId = 1

const mouse = (pressedAt: number, clientX: number, clientY: number): Press => ({
  pointerId: mouseId,
  kind: 'mouse',
  pressedAt,
  clientX,
  clientY,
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
      Command.resolve(LayOutDraft, laidOutDraft(1)),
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

  test('a mouse dragging out a new event follows at once, back through its press pixel too', () => {
    story(
      update,
      given(weekShown),
      message(Message.PressedSlot({ press: mouse(5, 600, 400), day: 4 })),
      located(5, 4, 14 * 60 + 14),
      moveTo(mouseId, 600, 405, 4, 14 * 60 + 33),
      model(model => {
        expect(model.gesture).toMatchObject({
          start: 14 * 60 + 10,
          end: 14 * 60 + 40,
        })
        expect(draggingPointer(model.gesture)).toEqual(
          Option.some({ x: 600, y: 405 }),
        )
      }),
      moveTo(mouseId, 600, 400, 4, 14 * 60 + 14),
      moveTo(mouseId, 601, 401, 4, 14 * 60 + 15),
      model(model => {
        expect(model.gesture).toMatchObject({
          start: 14 * 60 + 10,
          end: 14 * 60 + 20,
        })
        expect(draggingPointer(model.gesture)).toEqual(
          Option.some({ x: 601, y: 401 }),
        )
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
      // No layout is asked for while the drag goes on: only once the draft is let go.
      Command.expectNone(),
      releaseAt(mouseId, 600, 450),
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
              duration: 60,
            },
          },
          request: 1,
        }),
      ),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(LayOutDraft, laidOutDraft(1)),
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
      Command.resolve(LayOutDraft, laidOutDraft(1)),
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
      message(Message.CancelledGesture()),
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
      message(Message.CancelledGesture()),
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
          date: dateOf(start),
          time: timeOf(start),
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
