import { Option, Result } from 'effect'
import {
  Command,
  Subscription,
  change,
  click,
  expect,
  expectIgnored,
  focusLeave,
  given,
  keydown,
  label,
  pointerDown,
  role,
  scene,
  selector,
  submit,
  text,
  type,
  withViewInputs,
} from 'foldkit/scene'
import { modifyFields } from 'foldkit/struct'
import { describe, test } from 'vitest'

import {
  AddType,
  CheckWindowFocus,
  CountTypeEvents,
  DeleteType,
  FocusDrawerControl,
  FocusGridControl,
  FocusGridFromUndo,
  FocusRenameInput,
  FocusTypeControl,
  ListTypes,
  MoveType,
  RecolorType,
  RenameType,
  SetTypeReminder,
  UndoDelete,
  WaitForToastTimeout,
  colorButtonId,
  drawerButtonId,
  drawerCloseId,
  moveTypeButtonId,
  nameButtonId,
} from './command'
import * as Editor from './editor'
import { dentist, gridAtRest, home, work } from './fixture'
import { Message } from './message'
import {
  Adding,
  Editing,
  type Model,
  Recoloring,
  Reminding,
  Renaming,
  Screen,
  Toast,
  TypeDeleting,
  TypeMoving,
  TypesData,
} from './model'
import { Undo } from './series'
import { update } from './update'
import { view as pageView } from './view'

const view = withViewInputs(pageView, {
  settingsHref: '/settings',
  transferHref: '/import',
  devicesHref: '/devices',
  maybeSync: Option.none(),
})()

const focusGrid = Command.resolve(
  FocusGridControl,
  Message.CompletedFocusGridControl(),
)

const withTypes = (types: typeof TypesData.schema.Type): Model => ({
  types,
  newName: '',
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

const empty = withTypes(TypesData.Success({ data: [] }))
const loaded = withTypes(TypesData.Success({ data: [home, work] }))
const narrow = modifyFields(loaded, { screen: () => Screen.Narrow() })

const sidebar = role('complementary', { name: 'Calendars' })

describe('view', () => {
  test('an empty sidebar says so and offers the field to add one', () => {
    scene(
      { update, view },
      given(empty),
      expect(role('heading', { name: 'Calendars' })).toExist(),
      expect(text('No calendars yet.')).toExist(),
      expect(label('New calendar name')).toHaveAttr(
        'placeholder',
        'New calendar',
      ),
    )
  })

  test('each type shows its name and colour', () => {
    scene(
      { update, view },
      given(loaded),
      expect(role('button', { name: 'Rename Work' })).toHaveText('Work'),
      expect(
        role('button', { name: 'Colour and reminder of Work' }),
      ).toHaveAttr('aria-description', 'Blue, no reminder'),
    )
  })

  test('a list that failed to load explains why and can be tried again', () => {
    scene(
      { update, view },
      given(withTypes(TypesData.Failure({ error: 'unreachable' }))),
      expect(role('alert')).toHaveText('unreachable'),
      click(role('button', { name: 'Try again' })),
      Command.expectExact(ListTypes()),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([work]) }),
      ),
      expect(role('listitem')).toHaveText('Work'),
    )
  })

  test('a stale list stays readable beside its error', () => {
    scene(
      { update, view },
      given(withTypes(TypesData.Stale({ error: 'unreachable', data: [work] }))),
      expect(role('listitem')).toHaveText('Work'),
      expect(role('alert')).toHaveText('unreachable'),
      click(role('button', { name: 'Try again' })),
      Command.expectExact(ListTypes()),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([work]) }),
      ),
      expect(role('alert')).not.toExist(),
    )
  })

  test('a type added with Enter appears in the list', () => {
    scene(
      { update, view },
      given(empty),
      type(label('New calendar name'), 'Work'),
      submit(role('form', { name: 'Add a calendar' })),
      Command.expectExact(AddType({ name: 'Work' })),
      Command.resolve(AddType, Message.SucceededAddType()),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([work]) }),
      ),
      expect(role('listitem')).toHaveText('Work'),
      expect(label('New calendar name')).toHaveValue(''),
    )
  })

  test("Rust's refusal of a new name is shown by the field", () => {
    scene(
      { update, view },
      given(empty),
      click(role('button', { name: 'Add calendar' })),
      Command.resolve(
        AddType,
        Message.FailedAddType({ reason: 'Give the calendar a name.' }),
      ),
      expect(role('alert')).toHaveText('Give the calendar a name.'),
      expect(label('New calendar name')).toHaveAttr('aria-invalid', 'true'),
    )
  })

  test('a type is renamed in place', () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Rename Work' })),
      Command.resolve(FocusRenameInput, Message.CompletedFocusRenameInput()),
      expect(label('Name of Work')).toHaveValue('Work'),
      type(label('Name of Work'), 'Job'),
      submit(role('form', { name: 'Rename Work' })),
      Command.expectExact(
        RenameType({ id: work.id, name: 'Job' }),
        FocusTypeControl({ elementId: nameButtonId(work.id) }),
      ),
      expect(label('Name of Work')).not.toExist(),
      expect(role('button', { name: 'Rename Job' })).toExist(),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      Command.resolve(RenameType, Message.SucceededRenameType({ id: work.id })),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({
          result: Result.succeed([home, { ...work, name: 'Job' }]),
        }),
      ),
      expect(role('button', { name: 'Rename Job' })).toExist(),
    )
  })

  test("Rust's refusal of a rename reopens the field with the reason", () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Rename Work' })),
      Command.resolve(FocusRenameInput, Message.CompletedFocusRenameInput()),
      type(label('Name of Work'), ' '),
      submit(role('form', { name: 'Rename Work' })),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      Command.resolve(
        RenameType,
        Message.FailedRenameType({
          id: work.id,
          reason: 'Give the calendar a name.',
        }),
      ),
      Command.resolve(FocusRenameInput, Message.CompletedFocusRenameInput()),
      expect(role('alert')).toHaveText('Give the calendar a name.'),
      expect(label('Name of Work')).toHaveValue(' '),
      expect(label('Name of Work')).toHaveAttr('aria-invalid', 'true'),
    )
  })

  test('a refused rename sent by leaving the field shows under the type', () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Rename Work' })),
      Command.resolve(FocusRenameInput, Message.CompletedFocusRenameInput()),
      type(label('Name of Work'), ' '),
      focusLeave(role('form', { name: 'Rename Work' })),
      Command.resolve(
        CheckWindowFocus,
        Message.CompletedCheckWindowFocus({ hasFocus: true }),
      ),
      Command.expectExact(RenameType({ id: work.id, name: ' ' })),
      Command.resolve(
        RenameType,
        Message.FailedRenameType({
          id: work.id,
          reason: 'Give the calendar a name.',
        }),
      ),
      expect(role('alert')).toHaveText('Give the calendar a name.'),
      expect(role('button', { name: 'Rename Work' })).toExist(),
    )
  })

  test('the Cancel button leaves the name as it was', () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Rename Work' })),
      Command.resolve(FocusRenameInput, Message.CompletedFocusRenameInput()),
      type(label('Name of Work'), 'Job'),
      pointerDown(role('button', { name: 'Cancel rename' })),
      Command.expectExact(
        FocusTypeControl({ elementId: nameButtonId(work.id) }),
      ),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      expect(label('Name of Work')).not.toExist(),
      expect(role('button', { name: 'Rename Work' })).toExist(),
    )
  })

  test('a finger on Cancel waits for the click, so the name button never lands under it', () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Rename Work' })),
      Command.resolve(FocusRenameInput, Message.CompletedFocusRenameInput()),
      type(label('Name of Work'), 'Job'),
      pointerDown(role('button', { name: 'Cancel rename' }), {
        pointerType: 'touch',
      }),
      expectIgnored(),
      expect(label('Name of Work')).toExist(),
      click(role('button', { name: 'Cancel rename' })),
      Command.expectExact(
        FocusTypeControl({ elementId: nameButtonId(work.id) }),
      ),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      expect(label('Name of Work')).not.toExist(),
      expect(role('button', { name: 'Rename Work' })).toExist(),
    )
  })

  test('Escape in the sidebar closes the palette that is open', () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Colour and reminder of Work' })),
      expect(role('group', { name: 'Colour of Work' })).toExist(),
      keydown(sidebar, 'Escape'),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      expect(role('group', { name: 'Colour of Work' })).not.toExist(),
    )
  })

  test('Escape leaves the name as it was', () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Rename Work' })),
      Command.resolve(FocusRenameInput, Message.CompletedFocusRenameInput()),
      type(label('Name of Work'), 'Job'),
      keydown(sidebar, 'Escape'),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      expect(role('button', { name: 'Rename Work' })).toExist(),
    )
  })

  test('a type is recoloured from the palette', () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Colour and reminder of Work' })),
      expect(
        role('button', { name: 'Colour and reminder of Work' }),
      ).toHaveAttr('aria-expanded', 'true'),
      expect(role('button', { name: 'Blue' })).toHaveAttr(
        'aria-current',
        'true',
      ),
      click(role('button', { name: 'Teal' })),
      Command.expectExact(
        RecolorType({ id: work.id, color: 'teal' }),
        FocusTypeControl({ elementId: colorButtonId(work.id) }),
      ),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      Command.resolve(RecolorType, Message.SucceededRecolorType()),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({
          result: Result.succeed([home, { ...work, color: 'teal' }]),
        }),
      ),
      expect(role('group', { name: 'Colour of Work' })).not.toExist(),
      expect(
        role('button', { name: 'Colour and reminder of Work' }),
      ).toHaveAttr('aria-description', 'Teal, no reminder'),
    )
  })

  test("Rust's refusal of a recolour shows under that type", () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Colour and reminder of Work' })),
      click(role('button', { name: 'Red' })),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      Command.resolve(
        RecolorType,
        Message.FailedRecolorType({
          id: work.id,
          reason: 'That calendar no longer exists.',
        }),
      ),
      expect(role('alert')).toHaveText('That calendar no longer exists.'),
    )
  })

  test('a default reminder is picked under the palette, shows while saving, and stays after reopening', () => {
    const colourButton = role('button', { name: 'Colour and reminder of Work' })
    scene(
      { update, view },
      given(loaded),
      click(colourButton),
      expect(label('Reminder')).toHaveValue('none'),
      change(label('Reminder'), '10'),
      Command.expectExact(
        SetTypeReminder({
          id: work.id,
          defaultReminder: { kind: 'at', minutesBefore: 10 },
          request: 1,
        }),
      ),
      expect(label('Reminder')).toHaveValue('10'),
      Command.resolve(
        SetTypeReminder,
        Message.SucceededSetTypeReminder({ id: work.id, request: 1 }),
      ),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({
          result: Result.succeed([
            home,
            { ...work, defaultReminder: { minutesBefore: 10 } },
          ]),
        }),
      ),
      expect(label('Reminder')).toHaveValue('10'),
      keydown(sidebar, 'Escape'),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      expect(label('Reminder')).not.toExist(),
      expect(colourButton).toHaveAttr(
        'aria-description',
        'Blue, 10 min before',
      ),
      click(colourButton),
      expect(label('Reminder')).toHaveValue('10'),
    )
  })

  test('the default reminder is removed with No reminder', () => {
    scene(
      { update, view },
      given(
        withTypes(
          TypesData.Success({
            data: [home, { ...work, defaultReminder: { minutesBefore: 45 } }],
          }),
        ),
      ),
      click(role('button', { name: 'Colour and reminder of Work' })),
      expect(role('option', { name: '45 min before' })).toExist(),
      expect(label('Reminder')).toHaveValue('45'),
      change(label('Reminder'), 'none'),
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
      expect(label('Reminder')).toHaveValue('none'),
    )
  })

  test("Rust's refusal of a default reminder shows under that type, tied to the picker", () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Colour and reminder of Work' })),
      change(label('Reminder'), '1440'),
      Command.resolve(
        SetTypeReminder,
        Message.FailedSetTypeReminder({
          id: work.id,
          request: 1,
          reason: 'A reminder comes at most 28 days before the event.',
        }),
      ),
      expect(role('alert')).toHaveText(
        'A reminder comes at most 28 days before the event.',
      ),
      expect(label('Reminder')).toHaveAttr(
        'aria-describedby',
        `type-reminder-refusal-${work.id}`,
      ),
    )
  })

  test('on a narrow window the types open in a drawer and close with Escape, a tap beside it, or its button', () => {
    const typesButton = role('button', { name: 'Calendars' })
    const openDrawer = [
      click(typesButton),
      Command.expectExact(FocusDrawerControl({ elementId: drawerCloseId })),
      Command.resolve(
        FocusDrawerControl,
        Message.CompletedFocusDrawerControl(),
      ),
      expect(typesButton).toHaveAttr('aria-expanded', 'true'),
      expect(sidebar).toHaveClass('fixed'),
    ] as const
    const drawerClosed = [
      Command.expectExact(FocusDrawerControl({ elementId: drawerButtonId })),
      Command.resolve(
        FocusDrawerControl,
        Message.CompletedFocusDrawerControl(),
      ),
      expect(typesButton).toHaveAttr('aria-expanded', 'false'),
      expect(sidebar).toHaveClass('hidden'),
    ] as const
    scene(
      { update, view },
      given(narrow),
      expect(typesButton).toHaveAttr('aria-controls', 'types-drawer'),
      expect(sidebar).toHaveClass('hidden'),
      ...openDrawer,
      keydown(sidebar, 'Escape'),
      ...drawerClosed,
      ...openDrawer,
      click(selector('#types-drawer-backdrop')),
      ...drawerClosed,
      ...openDrawer,
      click(role('button', { name: 'Close calendars' })),
      ...drawerClosed,
    )
  })

  test('the open drawer leaves the rest of the page inert until it closes, and a window widened under it closes it', () => {
    const typesButton = role('button', { name: 'Calendars' })
    const page = role('main')
    const editorSlot = selector('#editor-slot')
    const backdrop = selector('#types-drawer-backdrop')
    const openDrawer = [
      click(typesButton),
      Command.resolve(
        FocusDrawerControl,
        Message.CompletedFocusDrawerControl(),
      ),
      expect(sidebar).toHaveClass('fixed'),
      expect(sidebar).toHaveAttr('tabIndex', '-1'),
      expect(backdrop).toExist(),
      expect(page).toHaveAttr('inert', 'true'),
      expect(editorSlot).toHaveAttr('inert', 'true'),
    ] as const
    const pageLive = [
      expect(sidebar).not.toHaveClass('fixed'),
      expect(backdrop).toBeAbsent(),
      expect(page).toHaveAttr('inert', 'false'),
      expect(editorSlot).toHaveAttr('inert', 'false'),
    ] as const
    const besideTheGrid = [
      Command.expectNone(),
      ...pageLive,
      expect(sidebar).toHaveClass('flex'),
      expect(typesButton).toHaveClass('hidden'),
    ] as const
    scene(
      { update, view },
      given(loaded),
      expect(typesButton).toHaveClass('hidden'),
      Subscription.emit(Message.ChangedScreen({ screen: Screen.Narrow() })),
      expect(typesButton).not.toHaveClass('hidden'),
      expect(page).toHaveAttr('inert', 'false'),
      ...openDrawer,
      keydown(sidebar, 'Escape'),
      Command.expectExact(FocusDrawerControl({ elementId: drawerButtonId })),
      Command.resolve(
        FocusDrawerControl,
        Message.CompletedFocusDrawerControl(),
      ),
      ...pageLive,
      expect(sidebar).toHaveClass('hidden'),
      ...openDrawer,
      Subscription.emit(Message.ChangedScreen({ screen: Screen.Medium() })),
      ...besideTheGrid,
    )
  })

  test('beside the open panel a medium window keeps the types in a drawer, until the window is wide', () => {
    const typesButton = role('button', { name: 'Calendars' })
    const withPanel = modifyFields(loaded, {
      screen: () => Screen.Medium(),
      editor: editor =>
        Editor.openExisting(
          editor,
          dentist,
          'Europe/Amsterdam',
          'event-dentist',
          false,
        ).model,
    })
    scene(
      { update, view },
      given(withPanel),
      expect(sidebar).toHaveClass('hidden'),
      click(typesButton),
      Command.resolve(
        FocusDrawerControl,
        Message.CompletedFocusDrawerControl(),
      ),
      expect(sidebar).toHaveClass('fixed'),
      expect(role('main')).toHaveAttr('inert', 'true'),
      Subscription.emit(Message.ChangedScreen({ screen: Screen.Wide() })),
      Command.expectNone(),
      expect(sidebar).toHaveClass('flex'),
      expect(sidebar).not.toHaveClass('fixed'),
      expect(selector('#types-drawer-backdrop')).toBeAbsent(),
      expect(role('main')).toHaveAttr('inert', 'false'),
      expect(typesButton).toHaveClass('hidden'),
    )
  })
})

describe('deleting a type', () => {
  const openSettings = [
    click(role('button', { name: 'Colour and reminder of Work' })),
    click(role('button', { name: 'Delete calendar…' })),
    Command.expectExact(CountTypeEvents({ id: work.id })),
    Command.resolve(
      CountTypeEvents,
      Message.SucceededCountTypeEvents({ id: work.id, events: 3 }),
    ),
    Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
  ] as const

  test('asks first, naming its events; Cancel keeps it', () => {
    scene(
      { update, view },
      given(loaded),
      ...openSettings,
      expect(text('Delete Work and its 3 events?')).toExist(),
      click(role('button', { name: 'Cancel' })),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      expect(text('Delete Work and its 3 events?')).toBeAbsent(),
      expect(role('button', { name: 'Delete calendar…' })).toExist(),
    )
  })

  test('Delete sends it, lists the types again and offers Undo', () => {
    scene(
      { update, view },
      given(loaded),
      ...openSettings,
      click(role('button', { name: 'Delete' })),
      Command.expectExact(DeleteType({ id: work.id, name: 'Work' })),
      Command.resolve(
        DeleteType,
        Message.SucceededDeleteType({ id: work.id, name: 'Work' }),
      ),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([home]) }),
      ),
      focusGrid,
      expect(role('button', { name: 'Rename Work' })).toBeAbsent(),
      expect(text('Deleted Work')).toExist(),
      expect(role('button', { name: 'Undo' })).toExist(),
      Command.resolve(
        WaitForToastTimeout,
        Message.CompletedWaitForToastTimeout({ toast: 1 }),
      ),
      Command.resolve(FocusGridFromUndo, Message.CompletedFocusGridControl()),
    )
  })

  test('Undo brings it back into the list', () => {
    scene(
      { update, view },
      given({
        ...withTypes(TypesData.Success({ data: [home] })),
        toast: Toast.Deleted({
          id: 1,
          deleted: {
            title: 'Work',
            undo: Undo.RestoreType({ typeId: work.id }),
          },
        }),
        lastToastRequest: 1,
      }),
      click(role('button', { name: 'Undo' })),
      focusGrid,
      Command.resolve(
        UndoDelete,
        Message.SucceededUndoDelete({
          undo: Undo.RestoreType({ typeId: work.id }),
        }),
      ),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([home, work]) }),
      ),
      expect(role('button', { name: 'Rename Work' })).toExist(),
    )
  })

  test("Rust's refusal of the last type shows under the button", () => {
    scene(
      { update, view },
      given(loaded),
      ...openSettings,
      click(role('button', { name: 'Delete' })),
      Command.resolve(
        DeleteType,
        Message.FailedDeleteType({
          id: work.id,
          reason: "The last calendar can't be deleted: every event needs one.",
        }),
      ),
      expect(role('alert')).toHaveText(
        "The last calendar can't be deleted: every event needs one.",
      ),
    )
  })
})

describe('moving a type', () => {
  test('Move up moves it in the list Rust sends back, and focus stays on the button', () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Colour and reminder of Work' })),
      expect(role('button', { name: 'Move down' })).toHaveAttr(
        'aria-disabled',
        'true',
      ),
      click(role('button', { name: 'Move up' })),
      Command.expectExact(MoveType({ id: work.id, step: 'up' })),
      Command.resolve(
        MoveType,
        Message.SucceededMoveType({ id: work.id, step: 'up' }),
      ),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([work, home]) }),
      ),
      Command.expectExact(
        FocusTypeControl({ elementId: moveTypeButtonId(work.id, 'up') }),
      ),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      expect(role('button', { name: 'Move up' })).toHaveAttr(
        'aria-disabled',
        'true',
      ),
      expect(role('button', { name: 'Move down' })).not.toHaveAttr(
        'aria-disabled',
        'true',
      ),
    )
  })

  test('a lone calendar offers no move', () => {
    scene(
      { update, view },
      given(withTypes(TypesData.Success({ data: [work] }))),
      click(role('button', { name: 'Colour and reminder of Work' })),
      expect(role('button', { name: 'Move up' })).toBeAbsent(),
      expect(role('button', { name: 'Move down' })).toBeAbsent(),
    )
  })

  test("Rust's refusal of a move shows under the buttons", () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Colour and reminder of Home' })),
      click(role('button', { name: 'Move down' })),
      Command.resolve(
        MoveType,
        Message.FailedMoveType({
          id: home.id,
          reason: 'That calendar no longer exists.',
        }),
      ),
      expect(role('alert')).toHaveText('That calendar no longer exists.'),
      expect(role('button', { name: 'Move down' })).toHaveAttr(
        'aria-describedby',
        `type-move-refusal-${home.id}`,
      ),
    )
  })
})
