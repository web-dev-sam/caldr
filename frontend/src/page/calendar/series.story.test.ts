import { Option } from 'effect'
import { Command, given, message, model, story } from 'foldkit/story'
import { describe, expect, test } from 'vitest'

import {
  LocatePress,
  SaveCheckOff,
  SaveDrop,
  WaitForToastTimeout,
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
  deletedDentist,
  dentist,
  dentistBlockId,
  focusFirstScope,
  focusGrid,
  pillsFriday,
  pillsThursday,
  pillsWednesday,
  refetchCommands,
  refetchedWeek,
  resolveFocusFromUndo,
  resolveFocusGrid,
  seriesShown,
  standup,
  standupBlockId,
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
import { update } from './update'

const editorMessage = (message: Editor.Message) =>
  Message.GotEditorMessage({ message })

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
      message(Message.SelectedScope({ scope: 'following' })),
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
        message(Message.SelectedScope({ scope })),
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
      message(editorMessage(Editor.Message.SelectedScope({ scope: 'all' }))),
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
      message(editorMessage(Editor.Message.SelectedScope({ scope: 'all' }))),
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
      message(editorMessage(Editor.Message.SelectedScope({ scope: 'all' }))),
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
      message(
        editorMessage(Editor.Message.SelectedScope({ scope: 'following' })),
      ),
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
      message(
        editorMessage(Editor.Message.SelectedScope({ scope: 'following' })),
      ),
      Command.expectExact(
        DeleteEvent({
          occurrence: standup,
          maybeScope: Option.some('following'),
          request: 1,
        }),
      ),
      Command.resolve(
        DeleteEvent,
        Editor.Message.FailedDeleteEvent({ request: 1, reason: 'Busy.' }),
      ),
      model(model => {
        expect(savingOf(model)).toEqual(Saving.Failed({ reason: 'Busy.' }))
      }),
    )
  })
})
