import { Option } from 'effect'
import { Command, given, message, model, story } from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'
import { describe, expect, test } from 'vitest'

import {
  DeleteOnGrid,
  FocusGridControl,
  FocusGridFromUndo,
  LocatePress,
  SaveCheckOff,
  SaveDrop,
  UndoDelete,
  WaitForToastTimeout,
  gridScrollerId,
} from './command'
import * as Editor from './editor'
import {
  DeleteEvent,
  EditOccurrence,
  FocusPanelControl,
  FocusTitle,
  PreviewRepeat,
  WaitForPreviewPause,
} from './editor/command'
import { Panel, Saving } from './editor/model'
import {
  answer,
  dentist,
  pillsFriday,
  pillsThursday,
  pillsWednesday,
  refetchedWeek,
  seriesShown,
  seriesWeek,
  standup,
  thursday,
  watering,
  weekOf,
} from './fixture'
import { Message, type Press } from './message'
import {
  CheckOff,
  Dropped,
  type Model,
  ScopePrompt,
  Toast,
  isShownCompleted,
} from './model'
import { Undo } from './series'
import { update } from './update'

const refetchCommands = refetchedWeek.map(([command]) => command)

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

const focusGrid = FocusGridControl({ elementId: gridScrollerId })
const focusFirstScope = FocusGridControl({ elementId: 'grid-scope-this' })
const resolveFocusGrid = Command.resolve(
  FocusGridControl,
  Message.CompletedFocusGridControl(),
)
const resolveFocusFromUndo = Command.resolve(
  FocusGridFromUndo,
  Message.CompletedFocusGridControl(),
)

const editorMessage = (message: Editor.Message) =>
  Message.GotEditorMessage({ message })

const standupBlockId = `event-${standup.eventId}-20261126110000-3`
const dentistBlockId = `event-${dentist.eventId}-3`

const deletedDentist = {
  title: 'Dentist',
  undo: Undo.RestoreEvent({ eventId: dentist.eventId }),
}

/** A delete of the dentist that went through, its toast showing. */
const dentistDeleted: Model = modifyFields(seriesShown, {
  toast: () => Toast.Deleted({ id: 1, deleted: deletedDentist }),
  lastToast: () => 1,
})

describe('checking off', () => {
  test('checking an occurrence off shows it checked at once and stays so until a fresh grid has it', () => {
    story(
      update,
      given(seriesShown),
      message(Message.ToggledCheckOff({ occurrence: pillsFriday })),
      Command.expectExact(
        SaveCheckOff({
          id: pillsFriday.eventId,
          key: pillsFriday.key,
          completed: true,
          request: 1,
        }),
      ),
      model(model => {
        expect(isShownCompleted(model.checkOffs, pillsFriday)).toBe(true)
        expect(isShownCompleted(model.checkOffs, pillsThursday)).toBe(false)
      }),
      Command.resolve(
        SaveCheckOff,
        Message.SucceededSaveCheckOff({ request: 1 }),
      ),
      Command.expectExact(...refetchCommands),
      model(model => {
        expect(model.checkOffs).toEqual([
          CheckOff.Saved({
            generation: 1,
            occurrence: pillsFriday,
            completed: true,
          }),
        ])
      }),
      Command.resolveAll(...refetchedWeek),
      model(model => {
        expect(model.checkOffs).toEqual([])
      }),
    )
  })

  test('a checked-off occurrence unchecks, and a missed one can still be checked off', () => {
    story(
      update,
      given(seriesShown),
      message(Message.ToggledCheckOff({ occurrence: pillsWednesday })),
      Command.expectExact(
        SaveCheckOff({
          id: pillsWednesday.eventId,
          key: pillsWednesday.key,
          completed: false,
          request: 1,
        }),
      ),
      model(model => {
        expect(isShownCompleted(model.checkOffs, pillsWednesday)).toBe(false)
      }),
      Command.resolve(
        SaveCheckOff,
        Message.FailedSaveCheckOff({ request: 1, reason: 'Busy.' }),
      ),
      model(model => {
        expect(isShownCompleted(model.checkOffs, pillsWednesday)).toBe(true)
      }),
      message(Message.ToggledCheckOff({ occurrence: pillsThursday })),
      Command.expectExact(
        SaveCheckOff({
          id: pillsThursday.eventId,
          key: pillsThursday.key,
          completed: true,
          request: 2,
        }),
      ),
      model(model => {
        expect(isShownCompleted(model.checkOffs, pillsThursday)).toBe(true)
      }),
      Command.resolve(
        SaveCheckOff,
        Message.SucceededSaveCheckOff({ request: 2 }),
      ),
      Command.resolveAll(...refetchedWeek),
      model(model => {
        expect(model.checkOffs).toEqual([])
      }),
    )
  })

  test("a refused check-off goes back, and Rust's reason shows", () => {
    story(
      update,
      given(seriesShown),
      message(Message.ToggledCheckOff({ occurrence: pillsFriday })),
      Command.resolve(
        SaveCheckOff,
        Message.FailedSaveCheckOff({
          request: 1,
          reason: 'That occurrence is no longer part of the series.',
        }),
      ),
      model(model => {
        expect(model.checkOffs).toEqual([])
        expect(model.maybeFailure).toEqual(
          Option.some(
            "Couldn't check off Pills: That occurrence is no longer part of the series.",
          ),
        )
      }),
    )
  })
})

const mouse = (pressedAt: number, clientX: number, clientY: number): Press => ({
  pointerId: 1,
  kind: 'mouse',
  pressedAt,
  clientX,
  clientY,
})

/** Drags Thursday's standup (11:00) with a mouse to Friday 12:00 and lets go. */
const dragStandupToFriday = [
  message(
    Message.PressedEvent({
      press: mouse(5, 450, 400),
      occurrence: standup,
      part: 'body',
    }),
  ),
  Command.resolve(
    LocatePress,
    Message.CompletedLocatePress({
      pressedAt: 5,
      maybePoint: Option.some({ day: 3, minute: 11 * 60 + 5 }),
    }),
  ),
  message(
    Message.MovedPointer({
      pointerId: 1,
      clientX: 560,
      clientY: 450,
      maybePoint: Option.some({ day: 4, minute: 12 * 60 + 5 }),
    }),
  ),
  message(
    Message.ReleasedPointer({ pointerId: 1, clientX: 560, clientY: 450 }),
  ),
] as const

const standupToFriday = {
  kind: 'timed',
  date: '2026-11-27',
  time: '12:00',
  zone: 'Europe/Amsterdam',
  duration: 20,
} as const

describe('which occurrences a drag is for', () => {
  test('a dragged occurrence of a series waits where it was dropped and asks; the answer saves it for those', () => {
    story(
      update,
      given(seriesShown),
      ...dragStandupToFriday,
      Command.expectExact(focusFirstScope),
      model(model => {
        expect(model.scopePrompt).toMatchObject({
          _tag: 'Moving',
          start: 4 * 1440 + 12 * 60,
          end: 4 * 1440 + 12 * 60 + 20,
        })
        expect(model.drops).toEqual([])
      }),
      resolveFocusGrid,
      message(Message.ChoseScope({ scope: 'following' })),
      Command.expectExact(
        SaveDrop({
          id: standup.eventId,
          key: standup.key,
          maybeScope: Option.some('following'),
          patch: {
            typeId: null,
            title: null,
            when: standupToFriday,
            location: null,
            description: null,
          },
          request: 1,
        }),
        focusGrid,
      ),
      model(model => {
        expect(model.scopePrompt).toEqual(ScopePrompt.None())
        expect(model.drops).toEqual([
          Dropped.Saving({
            request: 1,
            occurrence: standup,
            start: '2026-11-27T12:00:00',
            end: '2026-11-27T12:20:00',
            when: standupToFriday,
            maybeScope: Option.some('following'),
          }),
        ])
      }),
      resolveFocusGrid,
      Command.resolve(SaveDrop, Message.SucceededSaveDrop({ request: 1 })),
      Command.resolveAll(...refetchedWeek),
    )
  })

  test('only this and all save the drop for those occurrences', () => {
    for (const scope of ['this', 'all'] as const) {
      story(
        update,
        given(seriesShown),
        ...dragStandupToFriday,
        resolveFocusGrid,
        message(Message.ChoseScope({ scope })),
        Command.expectExact(
          SaveDrop({
            id: standup.eventId,
            key: standup.key,
            maybeScope: Option.some(scope),
            patch: {
              typeId: null,
              title: null,
              when: standupToFriday,
              location: null,
              description: null,
            },
            request: 1,
          }),
          focusGrid,
        ),
        resolveFocusGrid,
        Command.resolve(
          SaveDrop,
          Message.FailedSaveDrop({ request: 1, reason: 'Busy.' }),
        ),
      )
    }
  })

  test('Escape puts the question away and the occurrence goes back, unsaved', () => {
    story(
      update,
      given(seriesShown),
      ...dragStandupToFriday,
      resolveFocusGrid,
      message(Message.PressedScopeEscape()),
      Command.expectExact(focusGrid),
      model(model => {
        expect(model.scopePrompt).toEqual(ScopePrompt.None())
        expect(model.drops).toEqual([])
      }),
      resolveFocusGrid,
    )
  })

  test('a one-off is saved at once, without the question', () => {
    story(
      update,
      given(seriesShown),
      message(
        Message.PressedEvent({
          press: mouse(5, 450, 300),
          occurrence: dentist,
          part: 'body',
        }),
      ),
      Command.resolve(
        LocatePress,
        Message.CompletedLocatePress({
          pressedAt: 5,
          maybePoint: Option.some({ day: 3, minute: 9 * 60 + 5 }),
        }),
      ),
      message(
        Message.MovedPointer({
          pointerId: 1,
          clientX: 560,
          clientY: 350,
          maybePoint: Option.some({ day: 4, minute: 10 * 60 + 7 }),
        }),
      ),
      message(
        Message.ReleasedPointer({ pointerId: 1, clientX: 560, clientY: 350 }),
      ),
      model(model => {
        expect(model.scopePrompt).toEqual(ScopePrompt.None())
      }),
      Command.resolve(
        SaveDrop,
        Message.FailedSaveDrop({ request: 1, reason: 'Busy.' }),
      ),
    )
  })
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
      Command.resolve(UndoDelete, Message.SucceededUndoDelete()),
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
        message(Message.ChoseScope({ scope })),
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

const resolveFocusPanel = Command.resolve(
  FocusPanelControl,
  Editor.Message.CompletedFocusPanelControl(),
)

const savingOf = (model: Model) =>
  Panel.match(model.editor.panel, {
    Closed: () => {
      throw new Error('the panel is closed')
    },
    Open: open => open.saving,
  })

describe('which occurrences a panel save or delete is for', () => {
  test('saving a change to an occurrence of a series asks, and the answer saves it for those', () => {
    story(
      update,
      given(seriesShown),
      ...openStandup,
      message(editorMessage(Editor.Message.UpdatedTitle({ value: 'Sync' }))),
      message(editorMessage(Editor.Message.SubmittedEvent())),
      Command.expectExact(FocusPanelControl({ elementId: 'event-scope-this' })),
      model(model => {
        expect(savingOf(model)).toEqual(
          Saving.Choosing({
            action: 'save',
            scopes: ['this', 'following', 'all'],
          }),
        )
      }),
      resolveFocusPanel,
      message(editorMessage(Editor.Message.ChoseScope({ scope: 'all' }))),
      Command.expectExact(
        EditOccurrence({
          id: standup.eventId,
          key: standup.key,
          scope: 'all',
          patch: {
            typeId: null,
            title: 'Sync',
            when: null,
            completable: null,
            location: null,
            description: null,
          },
          request: 1,
        }),
      ),
      Command.resolve(
        EditOccurrence,
        Editor.Message.FailedSaveEvent({ request: 1, reason: 'Busy.' }),
      ),
    )
  })

  test('an imported rule with more than the fields show is previewed and kept as saved when left alone', () => {
    const imported = {
      ...standup,
      repeat: {
        kind: 'rule',
        freq: 'year',
        interval: 1,
        byWeekday: [],
        byMonthDay: [],
        byMonth: [3, 11],
        bySetPos: [],
        weekStart: 'sunday',
      },
      repeatEnd: { kind: 'never' },
    } as const
    story(
      update,
      given(seriesShown),
      message(
        Message.ClickedEvent({
          occurrence: imported,
          elementId: standupBlockId,
        }),
      ),
      Command.expectExact(
        FocusTitle(),
        PreviewRepeat({
          repeat: imported.repeat,
          end: imported.repeatEnd,
          firstDate: '2026-11-01',
          firstTime: '11:00',
          from: imported.key,
          request: 1,
        }),
      ),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(
        PreviewRepeat,
        Editor.Message.SucceededPreviewRepeat({ request: 1, starts: [] }),
      ),
      message(editorMessage(Editor.Message.UpdatedTitle({ value: 'Sync' }))),
      message(editorMessage(Editor.Message.SubmittedEvent())),
      resolveFocusPanel,
      message(editorMessage(Editor.Message.ChoseScope({ scope: 'all' }))),
      Command.expectExact(
        EditOccurrence({
          id: imported.eventId,
          key: imported.key,
          scope: 'all',
          patch: {
            typeId: null,
            title: 'Sync',
            when: null,
            completable: null,
            location: null,
            description: null,
          },
          request: 1,
        }),
      ),
      Command.resolve(
        EditOccurrence,
        Editor.Message.FailedSaveEvent({ request: 1, reason: 'Busy.' }),
      ),
    )
  })

  test('a change to the end alone sends the end alone, never for one occurrence', () => {
    story(
      update,
      given(seriesShown),
      ...openStandup,
      message(
        editorMessage(
          Editor.Message.UpdatedRepeatUntil({ value: '2027-04-01' }),
        ),
      ),
      Command.resolve(
        WaitForPreviewPause,
        Editor.Message.CompletedWaitForPreviewPause({ request: 2 }),
      ),
      Command.resolve(
        PreviewRepeat,
        Editor.Message.SucceededPreviewRepeat({ request: 2, starts: [] }),
      ),
      message(editorMessage(Editor.Message.SubmittedEvent())),
      Command.expectExact(
        FocusPanelControl({ elementId: 'event-scope-following' }),
      ),
      resolveFocusPanel,
      message(editorMessage(Editor.Message.ChoseScope({ scope: 'all' }))),
      Command.expectExact(
        EditOccurrence({
          id: standup.eventId,
          key: standup.key,
          scope: 'all',
          patch: {
            typeId: null,
            title: null,
            when: null,
            completable: null,
            location: null,
            description: null,
            end: { kind: 'until', date: '2027-04-01' },
          },
          request: 1,
        }),
      ),
      Command.resolve(
        EditOccurrence,
        Editor.Message.FailedSaveEvent({ request: 1, reason: 'Busy.' }),
      ),
    )
  })

  test('a change to checking off is never for one occurrence: only this is not offered', () => {
    story(
      update,
      given(seriesShown),
      ...openStandup,
      message(editorMessage(Editor.Message.ToggledCompletable())),
      message(editorMessage(Editor.Message.SubmittedEvent())),
      Command.expectExact(
        FocusPanelControl({ elementId: 'event-scope-following' }),
      ),
      model(model => {
        expect(savingOf(model)).toEqual(
          Saving.Choosing({ action: 'save', scopes: ['following', 'all'] }),
        )
      }),
      resolveFocusPanel,
      message(editorMessage(Editor.Message.ChoseScope({ scope: 'following' }))),
      Command.expectExact(
        EditOccurrence({
          id: standup.eventId,
          key: standup.key,
          scope: 'following',
          patch: {
            typeId: null,
            title: null,
            when: null,
            completable: true,
            location: null,
            description: null,
          },
          request: 1,
        }),
      ),
      Command.resolve(
        EditOccurrence,
        Editor.Message.FailedSaveEvent({ request: 1, reason: 'Busy.' }),
      ),
    )
  })

  test('Escape puts the question away, focus back on Save, and the panel stays', () => {
    story(
      update,
      given(seriesShown),
      ...openStandup,
      message(editorMessage(Editor.Message.UpdatedTitle({ value: 'Sync' }))),
      message(editorMessage(Editor.Message.SubmittedEvent())),
      resolveFocusPanel,
      message(editorMessage(Editor.Message.PressedEscape())),
      Command.expectExact(FocusPanelControl({ elementId: 'event-save' })),
      resolveFocusPanel,
      model(model => {
        expect(savingOf(model)).toEqual(Saving.Idle())
      }),
    )
  })

  test('Delete in the panel deletes a one-off at once, closes the panel and offers to undo', () => {
    story(
      update,
      given(seriesShown),
      message(
        Message.ClickedEvent({
          occurrence: dentist,
          elementId: dentistBlockId,
        }),
      ),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      message(editorMessage(Editor.Message.ClickedDelete())),
      Command.expectExact(
        DeleteEvent({
          occurrence: dentist,
          maybeScope: Option.none(),
          request: 1,
        }),
      ),
      Command.resolve(
        DeleteEvent,
        Editor.Message.SucceededDeleteEvent({
          request: 1,
          deleted: deletedDentist,
        }),
      ),
      Command.expectExact(
        ...refetchCommands,
        WaitForToastTimeout({ toast: 1 }),
        focusGrid,
      ),
      model(model => {
        expect(Panel.guards.Closed(model.editor.panel)).toBe(true)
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
      resolveFocusFromUndo,
    )
  })

  test('Delete in the panel on an occurrence of a series asks which, and Escape goes back to Delete', () => {
    story(
      update,
      given(seriesShown),
      ...openStandup,
      message(editorMessage(Editor.Message.ClickedDelete())),
      Command.expectExact(FocusPanelControl({ elementId: 'event-scope-this' })),
      model(model => {
        expect(savingOf(model)).toEqual(
          Saving.Choosing({
            action: 'delete',
            scopes: ['this', 'following', 'all'],
          }),
        )
      }),
      resolveFocusPanel,
      message(editorMessage(Editor.Message.PressedEscape())),
      Command.expectExact(FocusPanelControl({ elementId: 'event-delete' })),
      resolveFocusPanel,
      message(editorMessage(Editor.Message.ClickedDelete())),
      resolveFocusPanel,
      message(editorMessage(Editor.Message.ChoseScope({ scope: 'following' }))),
      Command.expectExact(
        DeleteEvent({
          occurrence: standup,
          maybeScope: Option.some('following'),
          request: 1,
        }),
      ),
      Command.resolve(
        DeleteEvent,
        Editor.Message.FailedSaveEvent({ request: 1, reason: 'Busy.' }),
      ),
      model(model => {
        expect(savingOf(model)).toEqual(Saving.Failed({ reason: 'Busy.' }))
      }),
    )
  })
})
