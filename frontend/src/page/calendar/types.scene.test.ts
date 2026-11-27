import { Result } from 'effect'
import {
  Command,
  click,
  expect,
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
import { describe, test } from 'vitest'

import {
  AddType,
  CheckWindowFocus,
  FocusDrawerControl,
  FocusRenameInput,
  FocusTypeControl,
  ListTypes,
  RecolorType,
  RenameType,
  colorButtonId,
  drawerButtonId,
  drawerCloseId,
  nameButtonId,
} from './command'
import { gridAtRest, home, work } from './fixture'
import { Message } from './message'
import {
  Adding,
  Editing,
  type Model,
  Recoloring,
  Renaming,
  TypesData,
} from './model'
import { update } from './update'
import { view as pageView } from './view'

const view = withViewInputs(pageView, {
  settingsHref: '/settings',
  transferHref: '/import',
})()

const withTypes = (types: typeof TypesData.schema.Type): Model => ({
  types,
  newName: '',
  adding: Adding.Idle(),
  editing: Editing.Nothing(),
  renaming: Renaming.Idle(),
  recoloring: Recoloring.Idle(),
  ...gridAtRest,
})

const empty = withTypes(TypesData.Success({ data: [] }))
const loaded = withTypes(TypesData.Success({ data: [home, work] }))

const sidebar = role('complementary', { name: 'Types' })

describe('view', () => {
  test('an empty sidebar says so and offers the field to add one', () => {
    scene(
      { update, view },
      given(empty),
      expect(role('heading', { name: 'Types' })).toExist(),
      expect(text('No types yet.')).toExist(),
      expect(label('New type name')).toHaveAttr('placeholder', 'New type'),
    )
  })

  test('each type shows its name and colour', () => {
    scene(
      { update, view },
      given(loaded),
      expect(role('button', { name: 'Rename Work' })).toHaveText('Work'),
      expect(role('button', { name: 'Change colour of Work' })).toHaveAttr(
        'aria-description',
        'Blue',
      ),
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
      type(label('New type name'), 'Work'),
      submit(role('form', { name: 'Add a type' })),
      Command.expectExact(AddType({ name: 'Work' })),
      Command.resolve(AddType, Message.SucceededAddType()),
      Command.resolve(
        ListTypes,
        Message.SettledListTypes({ result: Result.succeed([work]) }),
      ),
      expect(role('listitem')).toHaveText('Work'),
      expect(label('New type name')).toHaveValue(''),
    )
  })

  test("Rust's refusal of a new name is shown by the field", () => {
    scene(
      { update, view },
      given(empty),
      click(role('button', { name: 'Add type' })),
      Command.resolve(
        AddType,
        Message.FailedAddType({ reason: 'Give the type a name.' }),
      ),
      expect(role('alert')).toHaveText('Give the type a name.'),
      expect(label('New type name')).toHaveAttr('aria-invalid', 'true'),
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
          reason: 'Give the type a name.',
        }),
      ),
      Command.resolve(FocusRenameInput, Message.CompletedFocusRenameInput()),
      expect(role('alert')).toHaveText('Give the type a name.'),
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
          reason: 'Give the type a name.',
        }),
      ),
      expect(role('alert')).toHaveText('Give the type a name.'),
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

  test('Escape in the sidebar closes the palette that is open', () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Change colour of Work' })),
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
      click(role('button', { name: 'Change colour of Work' })),
      expect(role('button', { name: 'Change colour of Work' })).toHaveAttr(
        'aria-expanded',
        'true',
      ),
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
      expect(role('button', { name: 'Change colour of Work' })).toHaveAttr(
        'aria-description',
        'Teal',
      ),
    )
  })

  test("Rust's refusal of a recolour shows under that type", () => {
    scene(
      { update, view },
      given(loaded),
      click(role('button', { name: 'Change colour of Work' })),
      click(role('button', { name: 'Red' })),
      Command.resolve(FocusTypeControl, Message.CompletedFocusTypeControl()),
      Command.resolve(
        RecolorType,
        Message.FailedRecolorType({
          id: work.id,
          reason: 'That type no longer exists.',
        }),
      ),
      expect(role('alert')).toHaveText('That type no longer exists.'),
    )
  })

  test('on a narrow window the types open in a drawer and close with Escape, a tap beside it, or its button', () => {
    const typesButton = role('button', { name: 'Types' })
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
      given(loaded),
      expect(typesButton).toHaveAttr('aria-controls', 'types-drawer'),
      expect(sidebar).toHaveClass('hidden'),
      ...openDrawer,
      keydown(sidebar, 'Escape'),
      ...drawerClosed,
      ...openDrawer,
      click(selector('#types-drawer-backdrop')),
      ...drawerClosed,
      ...openDrawer,
      click(role('button', { name: 'Close types' })),
      ...drawerClosed,
    )
  })
})
