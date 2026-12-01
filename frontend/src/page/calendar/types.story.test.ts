import { Option, Result } from 'effect'
import { Command as FoldkitCommand } from 'foldkit'
import { Command, given, message, model, story } from 'foldkit/story'
import { modifyFields } from 'foldkit/struct'
import { describe, expect, test } from 'vitest'

import {
  AddType,
  CheckWindowFocus,
  FocusDrawerControl,
  FocusRenameInput,
  FocusTypeControl,
  ListTypes,
  MoveType,
  RecolorType,
  RenameType,
  SetTypeReminder,
  colorButtonId,
  drawerButtonId,
  drawerCloseId,
  nameButtonId,
} from './command'
import * as Editor from './editor'
import { FocusOpener } from './editor/command'
import { dentist, gridAtRest, home, work } from './fixture'
import { Message } from './message'
import {
  Adding,
  Drawer,
  Editing,
  type Model,
  Recoloring,
  Reminding,
  RenameTrigger,
  Renaming,
  Screen,
  TypeDeleting,
  TypeMoving,
  TypesData,
} from './model'
import { init, update } from './update'

const loaded = (newName = ''): Model => ({
  types: TypesData.Success({ data: [home, work] }),
  newName,
  adding: Adding.Idle(),
  editing: Editing.Nothing(),
  renaming: Renaming.Idle(),
  recoloring: Recoloring.Idle(),
  reminding: Reminding.Idle(),
  reminderRequests: {},
  typeDeleting: TypeDeleting.Idle(),
  typeMoving: TypeMoving.Idle(),
  ...gridAtRest,
})

/** `loaded` on a phone-narrow window, where the types are a drawer. */
const narrow = (): Model =>
  modifyFields(loaded(), { screen: () => Screen.Narrow() })

const renamingWork = (value: string): Model =>
  modifyFields(loaded(), {
    editing: () => Editing.Name({ id: work.id, original: work.name, value }),
  })

describe('update', () => {
  test('the page asks Rust for the types, the hidden ones and the clock as it opens', () => {
    const opened = init(Option.none())
    expect(opened.commands?.map(command => command.name)).toEqual([
      'ListTypes',
      'LoadHiddenTypes',
      'LoadClock',
    ])
    story(
      update,
      given(opened.model),
      message(Message.SettledListTypes({ result: Result.succeed([work]) })),
      model(model => {
        expect(model.types).toEqual(TypesData.Success({ data: [work] }))
      }),
    )
  })

  test('a list that fails to load can be asked for again', () => {
    story(
      update,
      given(init(Option.none()).model),
      message(Message.SettledListTypes({ result: Result.fail('unreachable') })),
      model(model => {
        expect(model.types).toEqual(TypesData.Failure({ error: 'unreachable' }))
      }),
      message(Message.ClickedRetryListTypes()),
      Command.expectExact(ListTypes()),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([work]) }),
      ),
      model(model => {
        expect(model.types).toEqual(TypesData.Success({ data: [work] }))
      }),
    )
  })

  test('a save that lands while a list is on its way cancels it and asks again', () => {
    const cancelList = ListTypes.Interrupt(outcome =>
      Message.CompletedCancelListTypes({ outcome }),
    )
    story(
      update,
      given(
        modifyFields(loaded(), {
          types: () => TypesData.Refreshing({ data: [home, work] }),
        }),
      ),
      message(Message.SucceededAddType()),
      Command.expectExact(cancelList),
      Command.resolve(
        cancelList,
        Message.CompletedCancelListTypes({
          outcome: FoldkitCommand.Interruptible.Outcome.Interrupted(),
        }),
      ),
      Command.expectExact(ListTypes()),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([home, work]) }),
      ),
      model(model => {
        expect(model.types).toEqual(TypesData.Success({ data: [home, work] }))
      }),
    )
  })

  test('adding a type clears the field and reloads the list, keeping it on screen', () => {
    story(
      update,
      given(loaded('Training')),
      message(Message.SubmittedNewType()),
      model(model => {
        expect(model.adding).toEqual(Adding.Saving())
      }),
      Command.expectExact(AddType({ name: 'Training' })),
      Command.resolve(AddType, Message.SucceededAddType()),
      model(model => {
        expect(model.newName).toBe('')
        expect(model.adding).toEqual(Adding.Idle())
        expect(model.types).toEqual(
          TypesData.Refreshing({ data: [home, work] }),
        )
      }),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([home, work]) }),
      ),
    )
  })

  test('a second submit while one is saving sends nothing', () => {
    story(
      update,
      given(modifyFields(loaded('Work'), { adding: () => Adding.Saving() })),
      message(Message.SubmittedNewType()),
      Command.expectNone(),
    )
  })

  test('a refused new name stays shown until the name changes', () => {
    story(
      update,
      given(loaded()),
      message(Message.SubmittedNewType()),
      Command.resolve(
        AddType,
        Message.FailedAddType({ reason: 'Give the calendar a name.' }),
      ),
      model(model => {
        expect(model.adding).toEqual(
          Adding.Failed({ reason: 'Give the calendar a name.' }),
        )
      }),
      message(Message.UpdatedNewName({ value: 'W' })),
      model(model => {
        expect(model.adding).toEqual(Adding.Idle())
      }),
    )
  })

  test('a rename sent with Enter closes the field and keeps focus on the type', () => {
    story(
      update,
      given(loaded()),
      message(Message.ClickedTypeName({ id: work.id, name: work.name })),
      Command.expectExact(FocusRenameInput({ id: work.id })),
      Command.resolve(FocusRenameInput, Message.CompletedFocusRenameInput()),
      model(model => {
        expect(model.editing).toEqual(
          Editing.Name({ id: work.id, original: 'Work', value: 'Work' }),
        )
      }),
      message(Message.UpdatedRename({ value: 'Job' })),
      message(Message.SubmittedRename()),
      Command.expectExact(
        RenameType({ id: work.id, name: 'Job' }),
        FocusTypeControl({ elementId: nameButtonId(work.id) }),
      ),
      model(model => {
        expect(model.editing).toEqual(Editing.Nothing())
        expect(model.renaming).toEqual(
          Renaming.Saving({
            id: work.id,
            original: 'Work',
            name: 'Job',
            trigger: RenameTrigger.Submitted(),
          }),
        )
      }),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      Command.resolve(RenameType, Message.SucceededRenameType({ id: work.id })),
      model(model => {
        expect(model.renaming).toEqual(
          Renaming.Saved({ id: work.id, name: 'Job' }),
        )
        expect(model.types).toEqual(
          TypesData.Refreshing({ data: [home, work] }),
        )
      }),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({
          result: Result.succeed([home, { ...work, name: 'Job' }]),
        }),
      ),
      model(model => {
        expect(model.renaming).toEqual(Renaming.Idle())
      }),
    )
  })

  test('leaving the field saves what was typed; an untouched name sends nothing', () => {
    story(
      update,
      given(renamingWork('Job')),
      message(Message.LeftRenameField()),
      Command.expectExact(CheckWindowFocus()),
      Command.resolve(
        CheckWindowFocus,
        Message.CompletedCheckWindowFocus({ hasFocus: true }),
      ),
      Command.expectExact(RenameType({ id: work.id, name: 'Job' })),
      Command.resolve(RenameType, Message.SucceededRenameType({ id: work.id })),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([home, work]) }),
      ),
    )
    story(
      update,
      given(renamingWork('Work')),
      message(Message.LeftRenameField()),
      Command.resolve(
        CheckWindowFocus,
        Message.CompletedCheckWindowFocus({ hasFocus: true }),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.editing).toEqual(Editing.Nothing())
      }),
    )
  })

  test('switching to another app leaves the field open and unsaved', () => {
    story(
      update,
      given(renamingWork('Job')),
      message(Message.LeftRenameField()),
      Command.resolve(
        CheckWindowFocus,
        Message.CompletedCheckWindowFocus({ hasFocus: false }),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.editing).toEqual(
          Editing.Name({ id: work.id, original: 'Work', value: 'Job' }),
        )
      }),
    )
  })

  test('the Cancel button puts the field away unsaved', () => {
    story(
      update,
      given(renamingWork('Job')),
      message(Message.ClickedCancelRename()),
      Command.expectExact(
        FocusTypeControl({ elementId: nameButtonId(work.id) }),
      ),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      message(Message.LeftRenameField()),
      Command.expectNone(),
      model(model => {
        expect(model.editing).toEqual(Editing.Nothing())
        expect(model.renaming).toEqual(Renaming.Idle())
      }),
    )
  })

  test('another type can be edited while a rename is on its way', () => {
    story(
      update,
      given(
        modifyFields(loaded(), {
          renaming: () =>
            Renaming.Saving({
              id: work.id,
              original: 'Work',
              name: 'Job',
              trigger: RenameTrigger.Blurred(),
            }),
        }),
      ),
      message(Message.ClickedTypeColor({ id: home.id })),
      model(model => {
        expect(model.editing).toEqual(Editing.Color({ id: home.id }))
      }),
      message(Message.FailedRenameType({ id: work.id, reason: 'Nope.' })),
      Command.expectNone(),
      model(model => {
        expect(model.editing).toEqual(Editing.Color({ id: home.id }))
        expect(model.renaming).toEqual(
          Renaming.Failed({ id: work.id, reason: 'Nope.' }),
        )
      }),
    )
  })

  test('Escape puts the field away unsaved and returns focus to the name', () => {
    story(
      update,
      given(renamingWork('Job')),
      message(Message.PressedSidebarEscape()),
      Command.expectExact(
        FocusTypeControl({ elementId: nameButtonId(work.id) }),
      ),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      model(model => {
        expect(model.editing).toEqual(Editing.Nothing())
      }),
    )
  })

  test("Rust's refusal of a name sent with Enter reopens the field with the reason", () => {
    story(
      update,
      given(renamingWork(' ')),
      message(Message.SubmittedRename()),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      Command.resolve(
        RenameType,
        Message.FailedRenameType({
          id: work.id,
          reason: 'Give the calendar a name.',
        }),
      ),
      Command.expectExact(FocusRenameInput({ id: work.id })),
      Command.resolve(FocusRenameInput, Message.CompletedFocusRenameInput()),
      model(model => {
        expect(model.editing).toEqual(
          Editing.Name({ id: work.id, original: 'Work', value: ' ' }),
        )
        expect(model.renaming).toEqual(
          Renaming.Failed({ id: work.id, reason: 'Give the calendar a name.' }),
        )
      }),
      message(Message.SubmittedRename()),
      Command.expectNone(),
      message(Message.UpdatedRename({ value: 'J' })),
      model(model => {
        expect(model.renaming).toEqual(Renaming.Idle())
      }),
    )
  })

  test('a refused name left unchanged is not sent again on leaving the field', () => {
    story(
      update,
      given(
        modifyFields(renamingWork(' '), {
          renaming: () =>
            Renaming.Failed({
              id: work.id,
              reason: 'Give the calendar a name.',
            }),
        }),
      ),
      message(Message.LeftRenameField()),
      Command.resolve(
        CheckWindowFocus,
        Message.CompletedCheckWindowFocus({ hasFocus: true }),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.editing).toEqual(Editing.Nothing())
        expect(model.renaming).toEqual(
          Renaming.Failed({ id: work.id, reason: 'Give the calendar a name.' }),
        )
      }),
    )
  })

  test('choosing a swatch recolours the type, closes the palette and reloads', () => {
    story(
      update,
      given(loaded()),
      message(Message.ClickedTypeColor({ id: work.id })),
      model(model => {
        expect(model.editing).toEqual(Editing.Color({ id: work.id }))
      }),
      message(Message.ClickedSwatch({ id: work.id, color: 'teal' })),
      Command.expectExact(
        RecolorType({ id: work.id, color: 'teal' }),
        FocusTypeControl({ elementId: colorButtonId(work.id) }),
      ),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      Command.resolve(RecolorType, Message.SucceededRecolorType()),
      model(model => {
        expect(model.editing).toEqual(Editing.Nothing())
        expect(model.types).toEqual(
          TypesData.Refreshing({ data: [home, work] }),
        )
      }),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({
          result: Result.succeed([home, { ...work, color: 'teal' }]),
        }),
      ),
    )
  })

  test('the colour button toggles the palette, and Escape closes it', () => {
    story(
      update,
      given(loaded()),
      message(Message.ClickedTypeColor({ id: work.id })),
      message(Message.ClickedTypeColor({ id: work.id })),
      model(model => {
        expect(model.editing).toEqual(Editing.Nothing())
      }),
      message(Message.ClickedTypeColor({ id: home.id })),
      message(Message.PressedSidebarEscape()),
      Command.expectExact(
        FocusTypeControl({ elementId: colorButtonId(home.id) }),
      ),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      model(model => {
        expect(model.editing).toEqual(Editing.Nothing())
      }),
    )
  })

  test('on a narrow window the types open in a drawer, focused, and Escape puts away an edit before the drawer', () => {
    story(
      update,
      given(narrow()),
      message(Message.ClickedOpenDrawer()),
      Command.expectExact(FocusDrawerControl({ elementId: drawerCloseId })),
      Command.resolve(
        FocusDrawerControl,
        Message.CompletedFocusDrawerControl(),
      ),
      model(model => {
        expect(model.drawer).toEqual(Drawer.Open())
      }),
      message(Message.ClickedTypeName({ id: work.id, name: work.name })),
      Command.resolve(FocusRenameInput, Message.CompletedFocusRenameInput()),
      message(Message.PressedSidebarEscape()),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      model(model => {
        expect(model.editing).toEqual(Editing.Nothing())
        expect(model.drawer).toEqual(Drawer.Open())
      }),
      message(Message.PressedSidebarEscape()),
      Command.expectExact(FocusDrawerControl({ elementId: drawerButtonId })),
      Command.resolve(
        FocusDrawerControl,
        Message.CompletedFocusDrawerControl(),
      ),
      model(model => {
        expect(model.drawer).toEqual(Drawer.Closed())
      }),
      message(Message.PressedSidebarEscape()),
      Command.expectNone(),
    )
  })

  test("Android's Back puts away an edit, then the drawer", () => {
    story(
      update,
      given(narrow()),
      message(Message.ClickedOpenDrawer()),
      Command.resolve(
        FocusDrawerControl,
        Message.CompletedFocusDrawerControl(),
      ),
      message(Message.ClickedTypeName({ id: work.id, name: work.name })),
      Command.resolve(FocusRenameInput, Message.CompletedFocusRenameInput()),
      message(Message.PressedBack()),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      model(model => {
        expect(model.editing).toEqual(Editing.Nothing())
        expect(model.drawer).toEqual(Drawer.Open())
      }),
      message(Message.PressedBack()),
      Command.expectExact(FocusDrawerControl({ elementId: drawerButtonId })),
      Command.resolve(
        FocusDrawerControl,
        Message.CompletedFocusDrawerControl(),
      ),
      model(model => {
        expect(model.drawer).toEqual(Drawer.Closed())
      }),
    )
  })

  test('a drawer beside the open panel on a medium window is put away once the panel closes', () => {
    story(
      update,
      given(
        modifyFields(loaded(), {
          screen: () => Screen.Medium(),
          drawer: () => Drawer.Open(),
          editor: editor =>
            Editor.openExisting(
              editor,
              dentist,
              'Europe/Amsterdam',
              'event-dentist',
              false,
            ).model,
        }),
      ),
      message(
        Message.GotEditorMessage({ message: Editor.Message.PressedEscape() }),
      ),
      Command.resolve(FocusOpener, Editor.Message.CompletedFocusOpener()),
      model(model => {
        expect(Editor.Panel.guards.Closed(model.editor.panel)).toBe(true)
        expect(model.drawer).toEqual(Drawer.Closed())
      }),
    )
  })

  test("a refused recolour shows Rust's reason under that type", () => {
    story(
      update,
      given(loaded()),
      message(Message.ClickedSwatch({ id: work.id, color: 'red' })),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      Command.resolve(
        RecolorType,
        Message.FailedRecolorType({
          id: work.id,
          reason: 'That calendar no longer exists.',
        }),
      ),
      model(model => {
        expect(model.recoloring).toEqual(
          Recoloring.Failed({
            id: work.id,
            reason: 'That calendar no longer exists.',
          }),
        )
      }),
    )
  })

  test('a move whose list arrives after the settings were put away moves no focus', () => {
    story(
      update,
      given(loaded()),
      message(Message.ClickedTypeColor({ id: home.id })),
      message(Message.ClickedMoveType({ id: home.id, step: 'down' })),
      Command.expectExact(MoveType({ id: home.id, step: 'down' })),
      Command.resolve(
        MoveType,
        Message.SucceededMoveType({ id: home.id, step: 'down' }),
      ),
      message(Message.PressedSidebarEscape()),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([work, home]) }),
      ),
      model(model => {
        expect(model.typeMoving).toEqual(TypeMoving.Idle())
        expect(model.types).toEqual(TypesData.Success({ data: [work, home] }))
      }),
    )
  })

  test('a refused move is said until the settings open again', () => {
    story(
      update,
      given(loaded()),
      message(Message.ClickedTypeColor({ id: home.id })),
      message(Message.ClickedMoveType({ id: home.id, step: 'down' })),
      Command.resolve(
        MoveType,
        Message.FailedMoveType({ id: home.id, reason: 'Could not save.' }),
      ),
      model(model => {
        expect(model.typeMoving).toEqual(
          TypeMoving.Failed({ id: home.id, reason: 'Could not save.' }),
        )
      }),
      message(Message.ClickedTypeColor({ id: home.id })),
      message(Message.ClickedTypeColor({ id: home.id })),
      model(model => {
        expect(model.typeMoving).toEqual(TypeMoving.Idle())
      }),
    )
  })

  test('a default reminder picked shows at once and until a fresh list carries it', () => {
    story(
      update,
      given(loaded()),
      message(
        Message.SelectedTypeReminder({
          id: work.id,
          maybeMinutesBefore: Option.some(30),
        }),
      ),
      Command.expectExact(
        SetTypeReminder({
          id: work.id,
          defaultReminder: { kind: 'at', minutesBefore: 30 },
          request: 1,
        }),
      ),
      model(model => {
        expect(model.reminding).toEqual(
          Reminding.Saving({
            id: work.id,
            maybeMinutesBefore: Option.some(30),
          }),
        )
      }),
      Command.resolve(
        SetTypeReminder,
        Message.SucceededSetTypeReminder({ id: work.id, request: 1 }),
      ),
      model(model => {
        expect(model.reminding).toEqual(
          Reminding.Saved({ id: work.id, maybeMinutesBefore: Option.some(30) }),
        )
      }),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({
          result: Result.succeed([
            home,
            { ...work, defaultReminder: { minutesBefore: 30 } },
          ]),
        }),
      ),
      model(model => {
        expect(model.reminding).toEqual(Reminding.Idle())
      }),
    )
  })

  test('only the answer to the latest pick lands: an earlier one, saved or refused, is dropped', () => {
    story(
      update,
      given(
        modifyFields(loaded(), {
          reminderRequests: () => ({ [work.id]: 2 }),
          reminding: () =>
            Reminding.Saving({
              id: work.id,
              maybeMinutesBefore: Option.some(10),
            }),
        }),
      ),
      message(
        Message.FailedSetTypeReminder({
          id: work.id,
          request: 1,
          reason: 'stopped',
        }),
      ),
      Command.expectNone(),
      model(model => {
        expect(model.reminding).toEqual(
          Reminding.Saving({
            id: work.id,
            maybeMinutesBefore: Option.some(10),
          }),
        )
      }),
      message(Message.SucceededSetTypeReminder({ id: work.id, request: 1 })),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([home, work]) }),
      ),
      model(model => {
        expect(model.reminding).toEqual(
          Reminding.Saving({
            id: work.id,
            maybeMinutesBefore: Option.some(10),
          }),
        )
      }),
      message(Message.SucceededSetTypeReminder({ id: work.id, request: 2 })),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({
          result: Result.succeed([
            home,
            { ...work, defaultReminder: { minutesBefore: 10 } },
          ]),
        }),
      ),
      model(model => {
        expect(model.reminding).toEqual(Reminding.Idle())
      }),
    )
  })

  test('No reminder removes the default; reopening the palette clears a refusal shown', () => {
    story(
      update,
      given(
        modifyFields(loaded(), {
          reminding: () =>
            Reminding.Failed({
              id: work.id,
              reason: 'That calendar no longer exists.',
            }),
        }),
      ),
      message(Message.ClickedTypeColor({ id: work.id })),
      model(model => {
        expect(model.reminding).toEqual(Reminding.Idle())
      }),
      message(
        Message.SelectedTypeReminder({
          id: work.id,
          maybeMinutesBefore: Option.none(),
        }),
      ),
      Command.expectExact(
        SetTypeReminder({
          id: work.id,
          defaultReminder: { kind: 'none' },
          request: 1,
        }),
      ),
      Command.resolve(
        SetTypeReminder,
        Message.SucceededSetTypeReminder({ id: work.id, request: 1 }),
      ),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([home, work]) }),
      ),
    )
  })

  test("a refusal for one type still lands after another type's default was picked", () => {
    story(
      update,
      given(
        modifyFields(loaded(), {
          reminderRequests: () => ({ [work.id]: 1 }),
          reminding: () =>
            Reminding.Saving({
              id: work.id,
              maybeMinutesBefore: Option.some(5),
            }),
        }),
      ),
      message(
        Message.SelectedTypeReminder({
          id: home.id,
          maybeMinutesBefore: Option.some(15),
        }),
      ),
      Command.expectExact(
        SetTypeReminder({
          id: home.id,
          defaultReminder: { kind: 'at', minutesBefore: 15 },
          request: 1,
        }),
      ),
      Command.resolve(
        SetTypeReminder,
        Message.SucceededSetTypeReminder({ id: home.id, request: 1 }),
      ),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([home, work]) }),
      ),
      message(
        Message.FailedSetTypeReminder({
          id: work.id,
          request: 1,
          reason: 'That calendar no longer exists.',
        }),
      ),
      model(model => {
        expect(model.reminding).toEqual(
          Reminding.Failed({
            id: work.id,
            reason: 'That calendar no longer exists.',
          }),
        )
      }),
    )
  })
})
