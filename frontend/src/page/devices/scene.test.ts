import {
  Command,
  Subscription,
  click,
  expect,
  given,
  label,
  role,
  scene,
  submit,
  text,
  type,
  withViewInputs,
  within,
} from 'foldkit/scene'
import { describe, test } from 'vitest'

import {
  Focus,
  JoinByCode,
  RenameDevice,
  StartPairing,
  StopPairing,
  UnpairDevice,
  confirmUnpairButtonId,
  nameInputId,
  pairADeviceButtonId,
  pairButtonId,
  renameButtonId,
  stopPairingButtonId,
} from './command'
import { alone, laptop, now, offer, paired, pixel, shownWith } from './fixture'
import { Message } from './message'
import { update } from './update'
import { view } from './view'

const sceneView = withViewInputs(view, { calendarHref: '/' })()

const focused = (elementId: string) =>
  Command.resolve(Focus({ elementId }), Message.CompletedFocus())

const openPairing = click(role('button', { name: 'Pair a device' }))
const codeField = label('Or enter the other device’s code')

describe('view', () => {
  test('the page names this device, says nothing is paired yet, and keeps the ways to pair closed', () => {
    scene(
      { update, view: sceneView },
      given(shownWith(alone)),
      expect(role('heading', { name: 'Devices' })).toExist(),
      expect(role('link', { name: 'Calendar' })).toHaveAttr('href', '/'),
      expect(text('Desk')).toExist(),
      expect(role('button', { name: 'Rename Desk' })).toExist(),
      expect(text('None yet.')).toExist(),
      expect(role('button', { name: 'Pair a device' })).toHaveAttr(
        'aria-expanded',
        'false',
      ),
      expect(role('button', { name: 'Show a code' })).toBeAbsent(),
      expect(codeField).toBeAbsent(),
      // A mouse opens the ways to pair, and leaves, as its button goes down; closing them (a code
      // shown stops), showing a code and renaming wait for the click, and so does leaving once
      // something is begun.
      expect(role('button', { name: 'Pair a device' })).toHaveAttr(
        'data-press',
        'down',
      ),
      expect(role('link', { name: 'Calendar' })).toHaveAttr(
        'data-press',
        'down',
      ),
      openPairing,
      expect(role('button', { name: 'Pair a device' })).toHaveAttr(
        'aria-expanded',
        'true',
      ),
      expect(role('button', { name: 'Show a code' })).toExist(),
      expect(codeField).toExist(),
      expect(role('button', { name: 'Scan a QR code' })).toBeAbsent(),
      expect(role('button', { name: 'Pair a device' })).not.toHaveAttr(
        'data-press',
      ),
      expect(role('button', { name: 'Show a code' })).not.toHaveAttr(
        'data-press',
      ),
      expect(role('button', { name: 'Rename Desk' })).not.toHaveAttr(
        'data-press',
      ),
      expect(role('link', { name: 'Calendar' })).toHaveAttr(
        'data-press',
        'down',
      ),
      type(codeField, 'ABCD'),
      expect(role('link', { name: 'Calendar' })).not.toHaveAttr('data-press'),
    )
  })

  test('Pair a device again, or Escape, puts the ways to pair away; a code shown stops', () => {
    scene(
      { update, view: sceneView },
      given(shownWith(alone)),
      openPairing,
      openPairing,
      expect(role('button', { name: 'Show a code' })).toBeAbsent(),
      openPairing,
      click(role('button', { name: 'Show a code' })),
      Command.resolve(
        StartPairing,
        Message.SucceededStartPairing({ request: 1, offer }),
      ),
      focused(stopPairingButtonId),
      openPairing,
      Command.resolve(
        StopPairing,
        Message.SucceededStopPairing({ status: alone }),
      ),
      expect(role('group', { name: 'Pairing code' })).toBeAbsent(),
      openPairing,
      Subscription.emit(Message.PressedEscape()),
      focused(pairADeviceButtonId),
      expect(role('button', { name: 'Show a code' })).toBeAbsent(),
    )
  })

  test('each paired device says whether it is connected, or when it last synced', () => {
    scene(
      { update, view: sceneView },
      given(
        shownWith({
          ...paired,
          devices: [
            pixel,
            laptop,
            {
              ...laptop,
              id: 'ef'.repeat(32),
              name: 'Old phone',
              lastSyncedAt: null,
            },
          ],
        }),
      ),
      expect(text('Pixel 8')).toExist(),
      expect(text('Connected')).toExist(),
      expect(text('Last synced 5 min ago')).toExist(),
      expect(text('Never synced')).toExist(),
    )
  })

  test('a phone offers to scan the other device’s QR code', () => {
    scene(
      { update, view: sceneView },
      given(shownWith({ ...alone, canScan: true })),
      openPairing,
      expect(role('button', { name: 'Scan a QR code' })).toExist(),
    )
  })
})

describe('pairing a new device', () => {
  test('the code shows large with its QR code and countdown, until Stop', () => {
    scene(
      { update, view: sceneView },
      given(shownWith(alone)),
      openPairing,
      click(role('button', { name: 'Show a code' })),
      Command.expectExact(StartPairing({ request: 1 })),
      expect(role('button', { name: 'Show a code' })).toBeDisabled(),
      Command.resolve(
        StartPairing,
        Message.SucceededStartPairing({ request: 1, offer }),
      ),
      focused(stopPairingButtonId),
      expect(
        within(role('group', { name: 'Pairing code' }), text('1234 5678')),
      ).toExist(),
      expect(
        role('img', { name: 'QR code of this pairing, for a phone to scan' }),
      ).toExist(),
      expect(text('Closes in 5:00')).toExist(),
      click(role('button', { name: 'Stop' })),
      Command.expectExact(StopPairing(), Focus({ elementId: pairButtonId })),
      Command.resolve(
        StopPairing,
        Message.SucceededStopPairing({ status: alone }),
      ),
      focused(pairButtonId),
      expect(role('group', { name: 'Pairing code' })).toBeAbsent(),
      expect(role('button', { name: 'Show a code' })).toExist(),
    )
  })

  test('the countdown follows the clock; a device pairing closes the code and is named', () => {
    scene(
      { update, view: sceneView },
      given(shownWith(alone)),
      openPairing,
      click(role('button', { name: 'Show a code' })),
      Command.resolve(
        StartPairing,
        Message.SucceededStartPairing({ request: 1, offer }),
      ),
      focused(stopPairingButtonId),
      Subscription.emit(Message.Ticked({ now: now + 55_000 })),
      expect(text('Closes in 4:05')).toExist(),
      Subscription.emit(
        Message.ChangedSyncStatus({ status: { ...alone, devices: [pixel] } }),
      ),
      focused(pairButtonId),
      expect(role('group', { name: 'Pairing code' })).toBeAbsent(),
      expect(role('status')).toHaveText('Paired with Pixel 8.'),
      expect(text('Connected')).toExist(),
    )
  })

  test('Escape closes the code; one left to its time says it closed', () => {
    scene(
      { update, view: sceneView },
      given(shownWith(alone)),
      openPairing,
      click(role('button', { name: 'Show a code' })),
      Command.resolve(
        StartPairing,
        Message.SucceededStartPairing({ request: 1, offer }),
      ),
      focused(stopPairingButtonId),
      Subscription.emit(Message.PressedEscape()),
      Command.resolve(
        StopPairing,
        Message.SucceededStopPairing({ status: alone }),
      ),
      focused(pairButtonId),
      expect(role('group', { name: 'Pairing code' })).toBeAbsent(),
      click(role('button', { name: 'Show a code' })),
      Command.resolve(
        StartPairing,
        Message.SucceededStartPairing({ request: 3, offer }),
      ),
      focused(stopPairingButtonId),
      Subscription.emit(Message.Ticked({ now: now + 5 * 60_000 })),
      focused(pairButtonId),
      expect(role('status')).toHaveText(
        'The code closed. Show a new one to pair.',
      ),
    )
  })
})

describe('joining with a code', () => {
  test('the code typed goes to Rust, and its refusal is said', () => {
    scene(
      { update, view: sceneView },
      given(shownWith(paired)),
      openPairing,
      type(codeField, '1234 5678'),
      submit(role('form', { name: 'Join with a code' })),
      Command.expectExact(JoinByCode({ code: '1234 5678' })),
      expect(role('status')).toHaveText('Joining…'),
      expect(role('button', { name: 'Join' })).toBeDisabled(),
      Command.resolve(
        JoinByCode,
        Message.FailedJoin({
          reason:
            'This device already syncs with other devices: unpair them first.',
        }),
      ),
      expect(role('alert')).toHaveText(
        'This device already syncs with other devices: unpair them first.',
      ),
    )
  })

  test('a device joined is named', () => {
    scene(
      { update, view: sceneView },
      given(shownWith(alone)),
      openPairing,
      type(codeField, '12345678'),
      submit(role('form', { name: 'Join with a code' })),
      Command.resolve(
        JoinByCode,
        Message.SucceededJoin({ status: { ...alone, devices: [laptop] } }),
      ),
      expect(role('status')).toHaveText(
        'Paired with Laptop. This device now shows its calendar.',
      ),
      expect(text('Laptop')).toExist(),
    )
  })
})

describe('this device and its paired devices', () => {
  test('Rename opens a field with the name, and Save sends what is typed', () => {
    scene(
      { update, view: sceneView },
      given(shownWith(alone)),
      click(role('button', { name: 'Rename Desk' })),
      focused(nameInputId),
      expect(label('Name')).toHaveValue('Desk'),
      type(label('Name'), 'Study'),
      submit(role('form', { name: 'Rename this device' })),
      Command.expectExact(RenameDevice({ name: 'Study' })),
      Command.resolve(
        RenameDevice,
        Message.SucceededRename({ status: { ...alone, name: 'Study' } }),
      ),
      focused(renameButtonId),
      expect(text('Study')).toExist(),
      expect(role('form', { name: 'Rename this device' })).toBeAbsent(),
    )
  })

  test('a refused name is said under the field', () => {
    scene(
      { update, view: sceneView },
      given(shownWith(alone)),
      click(role('button', { name: 'Rename Desk' })),
      focused(nameInputId),
      type(label('Name'), ''),
      submit(role('form', { name: 'Rename this device' })),
      Command.resolve(
        RenameDevice,
        Message.FailedRename({ reason: 'Give this device a name.' }),
      ),
      expect(role('alert')).toHaveText('Give this device a name.'),
      expect(label('Name')).toHaveAttr('aria-invalid', 'true'),
    )
  })

  test('Unpair asks first, saying what happens, then unpairs', () => {
    scene(
      { update, view: sceneView },
      given(shownWith(paired)),
      click(role('button', { name: 'Unpair Laptop' })),
      focused(confirmUnpairButtonId),
      expect(
        text(
          'Unpair Laptop? The two stop syncing and each keeps the calendar as it is now. To sync again, pair them again.',
        ),
      ).toExist(),
      click(
        within(
          role('group', { name: 'Unpair Laptop?' }),
          role('button', { name: 'Unpair' }),
        ),
      ),
      Command.expectExact(UnpairDevice({ id: laptop.id })),
      Command.resolve(
        UnpairDevice,
        Message.SucceededUnpair({ status: { ...alone, devices: [pixel] } }),
      ),
      focused(pairADeviceButtonId),
      expect(text('Laptop')).toBeAbsent(),
      expect(text('Pixel 8')).toExist(),
    )
  })
})
