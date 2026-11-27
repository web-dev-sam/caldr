import { Option } from 'effect'
import {
  Command,
  Subscription,
  click,
  expect,
  given,
  inside,
  keydown,
  label,
  pointerDown,
  role,
  scene,
  submit,
  text,
  type,
  withViewInputs,
} from 'foldkit/scene'
import { modifyFields } from 'foldkit/struct'
import { describe, test } from 'vitest'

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
  FocusPanelControl,
  FocusTitle,
  PreviewRepeat,
} from './editor/command'
import {
  dentist,
  emptyGrid,
  pillsFriday,
  pillsThursday,
  refetchedWeek,
  seriesShown,
  standup,
  wateringShown,
} from './fixture'
import { Message } from './message'
import { GridData, Toast } from './model'
import { Undo } from './series'
import { update } from './update'
import { view as pageView } from './view'
import { checkStateLooks } from './view/checkOff'

const view = withViewInputs(pageView, {
  settingsHref: '/settings',
  transferHref: '/import',
  devicesHref: '/devices',
  maybeSync: Option.none(),
})()

const refetchCommands = refetchedWeek.map(([command]) => command)

const dentistButton = role('button', { name: 'Dentist, 09:00–09:30' })
const standupButton = role('button', { name: 'Standup, 11:00–11:20' })
const pillsCheckbox = (day: string) =>
  role('checkbox', { name: `Check off Pills, ${day}` })

const focusGrid = FocusGridControl({ elementId: gridScrollerId })
const resolveFocusGrid = Command.resolve(
  FocusGridControl,
  Message.CompletedFocusGridControl(),
)
const resolveFocusFromUndo = Command.resolve(
  FocusGridFromUndo,
  Message.CompletedFocusGridControl(),
)
const resolveFocusPanel = Command.resolve(
  FocusPanelControl,
  Editor.Message.CompletedFocusPanelControl(),
)

const deletedDentist = {
  title: 'Dentist',
  undo: Undo.RestoreEvent({ eventId: dentist.eventId }),
}

describe('occurrences that can be checked off', () => {
  test('they show a checkbox: checked off ones dimmed and struck through, missed ones tinted', () => {
    scene(
      { update, view },
      given(seriesShown),
      inside(
        role('list', { name: 'Events on Wed 25' }),
        expect(pillsCheckbox('Wed 25')).toBeChecked(),
        expect(
          role('button', { name: 'Pills, 08:00–08:20, checked off' }),
        ).toExist(),
        expect(text('Pills')).toHaveClass('line-through'),
      ),
      inside(
        role('list', { name: 'Events on Thu 26' }),
        expect(pillsCheckbox('Thu 26')).not.toBeChecked(),
        expect(
          role('button', { name: 'Pills, 08:00–08:20, missed' }),
        ).toHaveClass(checkStateLooks.missed.fill),
        expect(
          role('checkbox', { name: 'Check off Standup, Thu 26' }),
        ).toBeAbsent(),
      ),
      inside(
        role('list', { name: 'Events on Fri 27' }),
        expect(pillsCheckbox('Fri 27')).not.toBeChecked(),
        expect(role('button', { name: 'Pills, 08:00–08:20' })).toExist(),
      ),
    )
  })

  test('checking one off shows it at once; a refusal puts it back and says why', () => {
    scene(
      { update, view },
      given(seriesShown),
      inside(
        role('list', { name: 'Events on Fri 27' }),
        click(pillsCheckbox('Fri 27')),
      ),
      Command.expectExact(
        SaveCheckOff({
          id: pillsFriday.eventId,
          key: pillsFriday.key,
          completed: true,
          request: 1,
        }),
      ),
      inside(
        role('list', { name: 'Events on Fri 27' }),
        expect(pillsCheckbox('Fri 27')).toBeChecked(),
        expect(
          role('button', { name: 'Pills, 08:00–08:20, checked off' }),
        ).toExist(),
      ),
      Command.resolve(
        SaveCheckOff,
        Message.FailedSaveCheckOff({
          request: 1,
          reason: 'The store is busy.',
        }),
      ),
      inside(
        role('list', { name: 'Events on Fri 27' }),
        expect(pillsCheckbox('Fri 27')).not.toBeChecked(),
      ),
      expect(role('alert')).toHaveText(
        "Couldn't check off Pills: The store is busy.",
      ),
    )
  })

  test('the day and month views show the checkbox too', () => {
    const dayGrid = {
      ...emptyGrid('day', '2026-11-26', 1),
      timed: [
        {
          occurrence: pillsThursday,
          day: 0,
          startMinute: 480,
          endMinute: 500,
          column: 0,
          columns: 1,
        },
      ],
    }
    const monthGrid = {
      ...emptyGrid('month', '2026-10-26', 42),
      timed: [
        {
          occurrence: pillsFriday,
          day: 32,
          startMinute: 480,
          endMinute: 500,
          column: 0,
          columns: 1,
        },
      ],
    }
    scene(
      { update, view },
      given(
        modifyFields(seriesShown, {
          maybePlace: () => Option.some({ view: 'day', date: '2026-11-26' }),
          grid: () => GridData.Success({ data: dayGrid }),
        }),
      ),
      expect(pillsCheckbox('Thu 26')).not.toBeChecked(),
    )
    scene(
      { update, view },
      given(
        modifyFields(seriesShown, {
          maybePlace: () => Option.some({ view: 'month', date: '2026-11-26' }),
          grid: () => GridData.Success({ data: monthGrid }),
        }),
      ),
      expect(pillsCheckbox('Fri 27')).toExist(),
      click(pillsCheckbox('Fri 27')),
      Command.expectExact(
        SaveCheckOff({
          id: pillsFriday.eventId,
          key: pillsFriday.key,
          completed: true,
          request: 1,
        }),
      ),
      Command.resolve(
        SaveCheckOff,
        Message.FailedSaveCheckOff({ request: 1, reason: 'Busy.' }),
      ),
    )
  })
})

describe('deleting with Backspace and undoing it', () => {
  test('Backspace on a one-off deletes it at once and a toast offers Undo until its time is up', () => {
    scene(
      { update, view },
      given(seriesShown),
      keydown(dentistButton, 'Backspace'),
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
      resolveFocusGrid,
      Command.resolveAll(...refetchedWeek),
      expect(text('Deleted Dentist')).toExist(),
      expect(role('button', { name: 'Undo' })).toHaveAttr(
        'aria-keyshortcuts',
        'Control+Z Meta+Z',
      ),
      Command.resolve(
        WaitForToastTimeout,
        Message.CompletedWaitForToastTimeout({ toast: 1 }),
      ),
      Command.expectExact(FocusGridFromUndo({ elementId: gridScrollerId })),
      resolveFocusFromUndo,
      expect(text('Deleted Dentist')).toBeAbsent(),
    )
  })

  test('Undo, or Ctrl+Z, takes the delete back', () => {
    const deleted = modifyFields(seriesShown, {
      toast: () => Toast.Deleted({ id: 1, deleted: deletedDentist }),
      lastToastRequest: () => 1,
    })
    scene(
      { update, view },
      given(deleted),
      click(role('button', { name: 'Undo' })),
      Command.expectExact(UndoDelete({ undo: deletedDentist.undo }), focusGrid),
      expect(text('Deleted Dentist')).toBeAbsent(),
      resolveFocusGrid,
      Command.resolve(
        UndoDelete,
        Message.SucceededUndoDelete({ undo: deletedDentist.undo }),
      ),
      Command.resolveAll(...refetchedWeek),
    )
    scene(
      { update, view },
      given(deleted),
      Subscription.emit(Message.PressedUndoShortcut()),
      Command.expectExact(
        UndoDelete({ undo: deletedDentist.undo }),
        FocusGridFromUndo({ elementId: gridScrollerId }),
      ),
      resolveFocusFromUndo,
      Command.resolve(
        UndoDelete,
        Message.FailedUndoDelete({ reason: 'The store is busy.' }),
      ),
      expect(role('alert')).toHaveText("Couldn't undo: The store is busy."),
    )
  })

  test('Backspace on an occurrence of a series asks which, inline, and deletes those', () => {
    scene(
      { update, view },
      given(seriesShown),
      keydown(standupButton, 'Backspace'),
      Command.expectExact(FocusGridControl({ elementId: 'grid-scope-this' })),
      resolveFocusGrid,
      inside(
        role('group', { name: 'Standup repeats. Delete:' }),
        expect(role('button', { name: 'Only this' })).toExist(),
        expect(role('button', { name: 'All' })).toExist(),
        expect(role('button', { name: 'Cancel' })).toExist(),
        click(role('button', { name: 'This and following' })),
      ),
      Command.expectExact(
        DeleteOnGrid({
          occurrence: standup,
          maybeScope: Option.some('following'),
        }),
      ),
      expect(role('group', { name: 'Standup repeats. Delete:' })).toBeAbsent(),
      Command.resolve(
        DeleteOnGrid,
        Message.SucceededDeleteOnGrid({
          deleted: {
            title: 'Standup',
            undo: Undo.RestoreEnd({
              eventId: standup.eventId,
              from: standup.key,
              end: standup.repeatEnd,
            }),
          },
        }),
      ),
      resolveFocusGrid,
      Command.resolveAll(...refetchedWeek),
      expect(text('Deleted Standup')).toExist(),
      Command.resolve(
        WaitForToastTimeout,
        Message.CompletedWaitForToastTimeout({ toast: 1 }),
      ),
      resolveFocusFromUndo,
    )
  })

  test('Cancel puts the question away and focus goes back to the occurrence', () => {
    scene(
      { update, view },
      given(seriesShown),
      keydown(standupButton, 'Backspace'),
      resolveFocusGrid,
      click(role('button', { name: 'Cancel' })),
      Command.expectExact(
        FocusGridControl({
          elementId: `event-${standup.eventId}-20261126110000-3`,
        }),
      ),
      resolveFocusGrid,
      expect(role('group', { name: 'Standup repeats. Delete:' })).toBeAbsent(),
    )
  })

  test('the plants watered after each check-off offer no "This and following", and stay checkable', () => {
    const wateringButton = role('button', {
      name: 'Water plants, 18:00–18:15',
    })
    scene(
      { update, view },
      given(wateringShown),
      keydown(wateringButton, 'Delete'),
      resolveFocusGrid,
      inside(
        role('group', { name: 'Water plants repeats. Delete:' }),
        expect(role('button', { name: 'Only this' })).toExist(),
        expect(role('button', { name: 'This and following' })).toBeAbsent(),
        expect(role('button', { name: 'All' })).toExist(),
      ),
    )
    scene(
      { update, view },
      given(wateringShown),
      click(wateringButton),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(
        PreviewRepeat,
        Editor.Message.SucceededPreviewRepeat({
          request: 1,
          starts: ['2026-11-27T18:00:00'],
        }),
      ),
      expect(role('radio', { name: 'After completed' })).toBeChecked(),
      expect(label('Days after checking off')).toHaveValue('3'),
      expect(text('Fri 27 Nov, 18:00')).toExist(),
      expect(text('Then 3 days after each check-off.')).toExist(),
      expect(role('checkbox', { name: 'Can be checked off' })).toBeChecked(),
      expect(role('checkbox', { name: 'Can be checked off' })).toBeDisabled(),
      click(role('button', { name: 'Delete' })),
      resolveFocusPanel,
      expect(role('button', { name: 'This and following' })).toBeAbsent(),
      expect(role('button', { name: 'Only this' })).toExist(),
    )
  })
})

describe('dragging an occurrence of a series', () => {
  test('it waits where it was dropped and asks; Escape takes it back', () => {
    scene(
      { update, view },
      given(seriesShown),
      pointerDown(standupButton, { clientY: 400 }),
      Command.resolve(
        LocatePress,
        Message.CompletedLocatePress({
          pressedAt: 0,
          maybePoint: Option.some({ day: 3, minute: 11 * 60 + 5 }),
        }),
      ),
      Subscription.emit(
        Message.MovedPointer({
          pointerId: 0,
          clientX: 0,
          clientY: 450,
          maybePoint: Option.some({ day: 4, minute: 12 * 60 + 5 }),
        }),
      ),
      Subscription.emit(
        Message.ReleasedPointer({ pointerId: 0, clientX: 0, clientY: 450 }),
      ),
      Command.expectExact(FocusGridControl({ elementId: 'grid-scope-this' })),
      resolveFocusGrid,
      expect(text('Standup · 12:00')).toExist(),
      expect(role('group', { name: 'Standup repeats. Move:' })).toExist(),
      Subscription.emit(Message.PressedScopeEscape()),
      Command.expectExact(focusGrid),
      resolveFocusGrid,
      expect(role('group', { name: 'Standup repeats. Move:' })).toBeAbsent(),
      expect(text('Standup · 12:00')).toBeAbsent(),
    )
  })

  test('Only this saves the move for that occurrence', () => {
    scene(
      { update, view },
      given(seriesShown),
      pointerDown(standupButton, { clientY: 400 }),
      Command.resolve(
        LocatePress,
        Message.CompletedLocatePress({
          pressedAt: 0,
          maybePoint: Option.some({ day: 3, minute: 11 * 60 + 5 }),
        }),
      ),
      Subscription.emit(
        Message.MovedPointer({
          pointerId: 0,
          clientX: 0,
          clientY: 450,
          maybePoint: Option.some({ day: 4, minute: 12 * 60 + 5 }),
        }),
      ),
      Subscription.emit(
        Message.ReleasedPointer({ pointerId: 0, clientX: 0, clientY: 450 }),
      ),
      resolveFocusGrid,
      click(role('button', { name: 'Only this' })),
      Command.expectExact(
        SaveDrop({
          id: standup.eventId,
          key: standup.key,
          maybeScope: Option.some('this'),
          patch: {
            typeId: null,
            title: null,
            when: {
              kind: 'timed',
              date: '2026-11-27',
              time: '12:00',
              zone: 'Europe/Amsterdam',
              duration: 20,
            },
            location: null,
            description: null,
          },
          request: 1,
        }),
        focusGrid,
      ),
      resolveFocusGrid,
      Command.resolve(SaveDrop, Message.SucceededSaveDrop({ request: 1 })),
      Command.resolveAll(...refetchedWeek),
    )
  })
})

describe('the panel', () => {
  test('saving an occurrence of a series asks which in the panel; a change to checking off leaves out Only this', () => {
    const panel = role('form', { name: 'Edit event' })
    const question = role('group', {
      name: 'This event repeats. Save the changes for:',
    })
    scene(
      { update, view },
      given(seriesShown),
      click(standupButton),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      Command.resolve(
        PreviewRepeat,
        Editor.Message.SucceededPreviewRepeat({
          request: 1,
          starts: ['2026-11-26T11:00:00', '2026-11-27T11:00:00'],
        }),
      ),
      expect(role('radio', { name: 'Every' })).toBeChecked(),
      expect(label('Last date')).toHaveValue('2027-03-01'),
      expect(
        role('checkbox', { name: 'Can be checked off' }),
      ).not.toBeChecked(),
      type(label('Title'), 'Sync'),
      submit(panel),
      resolveFocusPanel,
      inside(
        question,
        expect(role('button', { name: 'Only this' })).toExist(),
        expect(role('button', { name: 'This and following' })).toExist(),
        expect(role('button', { name: 'All' })).toExist(),
      ),
      expect(role('button', { name: 'Save' })).toBeAbsent(),
      click(role('checkbox', { name: 'Can be checked off' })),
      expect(question).toBeAbsent(),
      submit(panel),
      resolveFocusPanel,
      inside(
        question,
        expect(role('button', { name: 'Only this' })).toBeAbsent(),
        expect(role('button', { name: 'This and following' })).toExist(),
      ),
    )
  })

  test('Delete in the panel deletes a one-off at once and offers Undo', () => {
    scene(
      { update, view },
      given(seriesShown),
      click(dentistButton),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      click(role('button', { name: 'Delete' })),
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
      resolveFocusGrid,
      Command.resolveAll(...refetchedWeek),
      expect(role('form', { name: 'Edit event' })).toBeAbsent(),
      expect(text('Deleted Dentist')).toExist(),
      Command.resolve(
        WaitForToastTimeout,
        Message.CompletedWaitForToastTimeout({ toast: 1 }),
      ),
      resolveFocusFromUndo,
    )
  })
})
