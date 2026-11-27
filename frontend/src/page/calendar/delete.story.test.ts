import { Option } from 'effect'
import { Command, given, message, model, story } from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'
import { describe, expect, test } from 'vitest'

import {
  DeleteOnGrid,
  FocusGridControl,
  FocusGridFromUndo,
  SaveCheckOff,
  UndoDelete,
  WaitForToastTimeout,
  gridScrollerId,
} from './command'
import * as Editor from './editor'
import { FocusTitle, PreviewRepeat } from './editor/command'
import { Panel } from './editor/model'
import {
  answer,
  deletedDentist,
  dentist,
  dentistBlockId,
  focusFirstScope,
  focusGrid,
  pillsFriday,
  refetchCommands,
  refetchedWeek,
  resolveFocusFromUndo,
  resolveFocusGrid,
  seriesShown,
  seriesWeek,
  standup,
  standupBlockId,
  thursday,
  watering,
  weekOf,
} from './fixture'
import { Message } from './message'
import { type Model, ScopePrompt, Toast } from './model'
import { Undo } from './series'
import { update } from './update'

/** Opens Thursday's standup in the panel, its repeat previewed. */
const openStandup = [
  message(
    Message.ClickedEvent({ occurrence: standup, elementId: standupBlockId }),
  ),
  Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
  Command.resolve(
    PreviewRepeat,
    Editor.Message.SucceededPreviewRepeat({
      request: 1,
      starts: ['2026-11-26T11:00:00', '2026-11-27T11:00:00'],
    }),
  ),
] as const

/** The grids asked for again after the `generation`th save: Thursday's week and the weeks around. */
const refetchedAt = (generation: number) =>
  [
    answer(thursday, seriesWeek, generation),
    answer(
      { view: 'week', date: '2026-12-03' },
      weekOf('2026-11-30'),
      generation,
    ),
    answer(
      { view: 'week', date: '2026-11-19' },
      weekOf('2026-11-16'),
      generation,
    ),
  ] as const

/** A delete of the dentist that went through, its toast showing. */
const dentistDeleted: Model = modifyFields(seriesShown, {
  toast: () => Toast.Deleted({ id: 1, deleted: deletedDentist }),
  lastToastRequest: () => 1,
})

describe('deleting from the grid', () => {
  test('Backspace deletes a one-off at once; a toast says so until its time is up', () => {
    story(
      update,
      given(seriesShown),
      message(
        Message.PressedEventDelete({
          occurrence: dentist,
          elementId: dentistBlockId,
        }),
      ),
      Command.expectExact(
        DeleteOnGrid({ occurrence: dentist, maybeScope: Option.none() }),
      ),
      Command.resolve(
        DeleteOnGrid,
        Message.SucceededDeleteOnGrid({ deleted: deletedDentist }),
      ),
      Command.expectExact(
        ...refetchCommands,
        WaitForToastTimeout({ toast: 1 }),
        focusGrid,
      ),
      model(model => {
        expect(model.toast).toEqual(
          Toast.Deleted({ id: 1, deleted: deletedDentist }),
        )
      }),
      resolveFocusGrid,
      Command.resolveAll(...refetchedWeek),
      Command.resolve(
        WaitForToastTimeout,
        Message.CompletedWaitForToastTimeout({ toast: 1 }),
      ),
      Command.expectExact(FocusGridFromUndo({ elementId: gridScrollerId })),
      resolveFocusFromUndo,
      model(model => {
        expect(model.toast).toEqual(Toast.None())
      }),
    )
  })

  test('Undo in the toast takes the delete back and reads the grids again', () => {
    story(
      update,
      given(dentistDeleted),
      message(Message.ClickedUndo()),
      Command.expectExact(
        UndoDelete({ undo: Undo.RestoreEvent({ eventId: dentist.eventId }) }),
        focusGrid,
      ),
      model(model => {
        expect(model.toast).toEqual(Toast.None())
      }),
      resolveFocusGrid,
      Command.resolve(
        UndoDelete,
        Message.SucceededUndoDelete({
          undo: Undo.RestoreEvent({ eventId: dentist.eventId }),
        }),
      ),
      Command.expectExact(...refetchedAt(1).map(([command]) => command)),
      Command.resolveAll(...refetchedAt(1)),
    )
  })

  test('Backspace on an occurrence of a series asks first, and the answer deletes those', () => {
    for (const scope of ['this', 'following', 'all'] as const) {
      story(
        update,
        given(seriesShown),
        message(
          Message.PressedEventDelete({
            occurrence: standup,
            elementId: standupBlockId,
          }),
        ),
        Command.expectExact(focusFirstScope),
        model(model => {
          expect(model.scopePrompt).toEqual(
            ScopePrompt.Deleting({
              occurrence: standup,
              elementId: standupBlockId,
              scopes: ['this', 'following', 'all'],
            }),
          )
        }),
        resolveFocusGrid,
        message(Message.SelectedScope({ scope })),
        Command.expectExact(
          DeleteOnGrid({ occurrence: standup, maybeScope: Option.some(scope) }),
        ),
        model(model => {
          expect(model.scopePrompt).toEqual(ScopePrompt.None())
        }),
        Command.resolve(
          DeleteOnGrid,
          Message.FailedDeleteOnGrid({ reason: 'Busy.' }),
        ),
        Command.expectExact(focusGrid),
        model(model => {
          expect(model.maybeFailure).toEqual(
            Option.some("Couldn't delete the event: Busy."),
          )
        }),
        resolveFocusGrid,
      )
    }
  })

  test('Escape on the question gives focus back to the occurrence and deletes nothing', () => {
    story(
      update,
      given(seriesShown),
      message(
        Message.PressedEventDelete({
          occurrence: standup,
          elementId: standupBlockId,
        }),
      ),
      resolveFocusGrid,
      message(Message.PressedScopeEscape()),
      Command.expectExact(FocusGridControl({ elementId: standupBlockId })),
      resolveFocusGrid,
      model(model => {
        expect(model.scopePrompt).toEqual(ScopePrompt.None())
      }),
    )
  })

  test('each scope is undone its own way', () => {
    const undos = [
      Undo.RestoreOccurrence({ eventId: standup.eventId, key: standup.key }),
      Undo.RestoreEnd({
        eventId: standup.eventId,
        from: standup.key,
        end: standup.repeatEnd,
      }),
      Undo.RestoreEvent({ eventId: standup.eventId }),
    ]
    for (const undo of undos) {
      story(
        update,
        given(
          modifyFields(seriesShown, {
            toast: () =>
              Toast.Deleted({ id: 3, deleted: { title: 'Standup', undo } }),
          }),
        ),
        message(Message.PressedUndoShortcut()),
        Command.expectExact(
          UndoDelete({ undo }),
          FocusGridFromUndo({ elementId: gridScrollerId }),
        ),
        resolveFocusFromUndo,
        Command.resolve(
          UndoDelete,
          Message.FailedUndoDelete({ reason: 'Busy.' }),
        ),
        model(model => {
          expect(model.maybeFailure).toEqual(
            Option.some("Couldn't undo: Busy."),
          )
        }),
      )
    }
  })

  test('the toast goes when its time is up; a timer of an earlier toast leaves a later one alone', () => {
    story(
      update,
      given(dentistDeleted),
      message(Message.CompletedWaitForToastTimeout({ toast: 0 })),
      model(model => {
        expect(model.toast).toEqual(
          Toast.Deleted({ id: 1, deleted: deletedDentist }),
        )
      }),
      message(Message.CompletedWaitForToastTimeout({ toast: 1 })),
      Command.expectExact(FocusGridFromUndo({ elementId: gridScrollerId })),
      model(model => {
        expect(model.toast).toEqual(Toast.None())
      }),
      resolveFocusFromUndo,
      message(Message.PressedUndoShortcut()),
      Command.expectNone(),
    )
  })

  test('a failure shows beside a live Undo and leaves it there', () => {
    story(
      update,
      given(dentistDeleted),
      message(Message.ToggledCheckOff({ occurrence: pillsFriday })),
      Command.resolve(
        SaveCheckOff,
        Message.FailedSaveCheckOff({ request: 1, reason: 'Busy.' }),
      ),
      model(model => {
        expect(model.toast).toEqual(
          Toast.Deleted({ id: 1, deleted: deletedDentist }),
        )
        expect(model.maybeFailure).toEqual(
          Option.some("Couldn't check off Pills: Busy."),
        )
      }),
    )
  })

  test('the plants watered after each check-off are never asked about "this and following"', () => {
    story(
      update,
      given(seriesShown),
      message(
        Message.PressedEventDelete({
          occurrence: watering,
          elementId: 'watering-block',
        }),
      ),
      Command.expectExact(focusFirstScope),
      model(model => {
        expect(model.scopePrompt).toEqual(
          ScopePrompt.Deleting({
            occurrence: watering,
            elementId: 'watering-block',
            scopes: ['this', 'all'],
          }),
        )
      }),
      resolveFocusGrid,
    )
  })

  test('deleting one occurrence leaves a panel open on another of the series', () => {
    const other = { ...standup, key: '2026-11-27T11:00:00' }
    story(
      update,
      given(seriesShown),
      ...openStandup,
      message(
        Message.SucceededDeleteOnGrid({
          deleted: {
            title: 'Standup',
            undo: Undo.RestoreOccurrence({
              eventId: other.eventId,
              key: other.key,
            }),
          },
        }),
      ),
      model(model => {
        expect(Panel.guards.Open(model.editor.panel)).toBe(true)
      }),
      resolveFocusGrid,
      Command.resolveAll(...refetchedWeek),
      Command.resolve(
        WaitForToastTimeout,
        Message.CompletedWaitForToastTimeout({ toast: 1 }),
      ),
      resolveFocusFromUndo,
    )
  })
})
