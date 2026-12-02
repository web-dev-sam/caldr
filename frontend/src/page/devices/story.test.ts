import { Option, Result } from 'effect'
import { Command, given, message, model, story } from 'foldkit/story'
import { describe, expect, test } from 'vitest'

import { type SyncStatus } from '../../backend'
import {
  CancelScan,
  Focus,
  JoinByCode,
  JoinByInvitation,
  LoadSyncStatus,
  RenameDevice,
  ScanPairingCode,
  StartPairing,
  StopPairing,
  UnpairDevice,
  confirmUnpairButtonId,
  nameInputId,
  pairADeviceButtonId,
  pairButtonId,
  renameButtonId,
  stopPairingButtonId,
  unpairButtonId,
} from './command'
import { alone, laptop, now, offer, paired, pixel, shownWith } from './fixture'
import { Message } from './message'
import { Join, Offer, Rename, StatusData, Unpair } from './model'
import { indicatorOf } from './status'
import { init, left, update } from './update'

const focused = (elementId: string) =>
  Command.resolve(Focus({ elementId }), Message.CompletedFocus())

const offering = [
  message(Message.ClickedPairNewDevice()),
  Command.expectExact(StartPairing({ request: 1 })),
  Command.resolve(
    StartPairing,
    Message.SucceededStartPairing({ request: 1, offer }),
  ),
  focused(stopPairingButtonId),
] as const

describe('sync status', () => {
  test('the app asks Rust for sync’s status as it starts, and follows its changes', () => {
    const start = init()
    expect(start.commands?.map(command => command.name)).toEqual([
      'LoadSyncStatus',
    ])
    story(
      update,
      given(start.model),
      message(Message.SettledLoadSyncStatus({ result: Result.succeed(alone) })),
      model(model => {
        expect(model.status).toEqual(StatusData.Success({ data: alone }))
      }),
      message(Message.ChangedSyncStatus({ status: paired })),
      model(model => {
        expect(model.status).toEqual(StatusData.Success({ data: paired }))
      }),
    )
  })

  test('a status that does not load can be asked for again', () => {
    story(
      update,
      given(init().model),
      message(
        Message.SettledLoadSyncStatus({
          result: Result.fail('Sync is off: device.json does not read.'),
        }),
      ),
      model(model => {
        expect(model.status).toEqual(
          StatusData.Failure({
            error: 'Sync is off: device.json does not read.',
          }),
        )
      }),
      message(Message.ClickedRetryLoadSyncStatus()),
      Command.expectExact(LoadSyncStatus()),
      Command.resolve(
        LoadSyncStatus,
        Message.SettledLoadSyncStatus({ result: Result.succeed(alone) }),
      ),
    )
  })
})

describe('the top bar indicator', () => {
  test('nothing while no device is paired', () => {
    expect(indicatorOf(shownWith(alone))).toEqual(Option.none())
  })

  test('synced while a device is connected, naming each device and its last sync', () => {
    expect(indicatorOf(shownWith(paired))).toEqual(
      Option.some({
        state: 'synced',
        label: 'Synced',
        detail: 'Pixel 8: Connected\nLaptop: Last synced 5 min ago',
        maybeAgo: Option.some('just now'),
      }),
    )
  })

  test('not connected while none is; never synced when it never did', () => {
    const away = {
      ...paired,
      devices: [
        { ...pixel, connected: false },
        { ...laptop, lastSyncedAt: null },
      ],
    }
    expect(indicatorOf(shownWith(away))).toEqual(
      Option.some({
        state: 'notConnected',
        label: 'Not connected',
        detail: 'Pixel 8: Last synced just now\nLaptop: Never synced',
        maybeAgo: Option.some('just now'),
      }),
    )
  })

  test('at a glance, the newest sync of any device, in the largest whole unit', () => {
    const agoAt = (status: SyncStatus, at: number) =>
      Option.flatMap(
        indicatorOf({ ...shownWith(status), maybeNow: Option.some(at) }),
        ({ maybeAgo }) => maybeAgo,
      )
    const away = {
      ...paired,
      devices: [{ ...pixel, connected: false }, laptop],
    }
    const minute = 60_000
    expect(agoAt(away, now + 13 * minute)).toEqual(Option.some('13m ago'))
    expect(agoAt(away, now + 13 * 60 * minute)).toEqual(Option.some('13h ago'))
    expect(agoAt(away, now + 13 * 24 * 60 * minute)).toEqual(
      Option.some('13d ago'),
    )
    expect(agoAt(away, now + 500 * 24 * 60 * minute)).toEqual(
      Option.some('500d ago'),
    )
    expect(
      agoAt({ ...paired, devices: [{ ...laptop, connected: true }] }, now),
    ).toEqual(Option.some('5m ago'))
    expect(
      agoAt({ ...paired, devices: [{ ...laptop, lastSyncedAt: null }] }, now),
    ).toEqual(Option.none())
  })

  test('syncing while a connected device has not caught up, as Rust says', () => {
    const offline = { ...paired, devices: [{ ...laptop }] }
    const connected = {
      ...paired,
      devices: [{ ...laptop, connected: true }],
    }
    const caughtUp = {
      ...paired,
      devices: [{ ...laptop, connected: true, inSync: true }],
    }
    story(
      update,
      given(shownWith(offline)),
      message(Message.ChangedSyncStatus({ status: connected })),
      model(model => {
        expect(Option.map(indicatorOf(model), ({ state }) => state)).toEqual(
          Option.some('syncing'),
        )
      }),
      message(Message.ChangedSyncStatus({ status: caughtUp })),
      model(model => {
        expect(Option.map(indicatorOf(model), ({ state }) => state)).toEqual(
          Option.some('synced'),
        )
      }),
    )
  })

  test('the clock moves "last synced" on', () => {
    story(
      update,
      given(shownWith(paired)),
      message(Message.Ticked({ now: now + 3 * 60 * 60_000 })),
      model(model => {
        expect(Option.map(indicatorOf(model), ({ detail }) => detail)).toEqual(
          Option.some('Pixel 8: Connected\nLaptop: Last synced 3 h ago'),
        )
      }),
    )
  })
})

describe('pairing a new device', () => {
  test('a code shows until a device pairs with it, which names the device and gives focus back', () => {
    story(
      update,
      given(shownWith(alone)),
      ...offering,
      model(model => {
        expect(model.offer).toEqual(Offer.Shown({ offer, known: [] }))
      }),
      message(
        Message.ChangedSyncStatus({
          status: { ...alone, pairing: true, devices: [pixel] },
        }),
      ),
      message(
        Message.ChangedSyncStatus({
          status: { ...alone, pairing: false, devices: [pixel] },
        }),
      ),
      model(model => {
        expect(model.offer).toEqual(Offer.Paired({ name: 'Pixel 8' }))
      }),
      Command.expectExact(Focus({ elementId: pairButtonId })),
      Command.resolve(Focus, Message.CompletedFocus()),
    )
  })

  test('the code closes when its time is up, giving focus back to the way to show one', () => {
    story(
      update,
      given(shownWith(alone)),
      ...offering,
      message(Message.Ticked({ now: Date.parse(offer.closesAt) - 1000 })),
      model(model => {
        expect(model.offer).toEqual(Offer.Shown({ offer, known: [] }))
      }),
      message(Message.Ticked({ now: Date.parse(offer.closesAt) })),
      model(model => {
        expect(model.offer).toEqual(Offer.Expired())
      }),
      Command.expectExact(Focus({ elementId: pairButtonId })),
      Command.resolve(Focus, Message.CompletedFocus()),
    )
  })

  test('Stop, or Escape, closes the code and gives focus back to the way to show one', () => {
    story(
      update,
      given(shownWith(alone)),
      ...offering,
      message(Message.ClickedStopPairing()),
      Command.expectExact(StopPairing(), Focus({ elementId: pairButtonId })),
      Command.resolve(
        StopPairing,
        Message.SucceededStopPairing({ status: alone }),
      ),
      focused(pairButtonId),
      model(model => {
        expect(model.offer).toEqual(Offer.Closed())
      }),
      ...offering.slice(0, 1),
      Command.expectExact(StartPairing({ request: 3 })),
      Command.resolve(
        StartPairing,
        Message.SucceededStartPairing({ request: 3, offer }),
      ),
      focused(stopPairingButtonId),
      message(Message.PressedEscape()),
      Command.expectExact(StopPairing(), Focus({ elementId: pairButtonId })),
      Command.resolve(
        StopPairing,
        Message.SucceededStopPairing({ status: alone }),
      ),
      focused(pairButtonId),
      model(model => {
        expect(model.offer).toEqual(Offer.Closed())
      }),
    )
  })

  // NOTE: the start's answer arrives after the stop sent since (`lastOfferRequest` 2).
  test('a code Rust opens after it was stopped is closed again', () => {
    story(
      update,
      given({ ...shownWith(alone), lastOfferRequest: 2 }),
      message(Message.SucceededStartPairing({ request: 1, offer })),
      Command.expectExact(StopPairing()),
      Command.resolve(
        StopPairing,
        Message.SucceededStopPairing({ status: alone }),
      ),
      model(model => {
        expect(model.offer).toEqual(Offer.Closed())
      }),
    )
  })

  test('a refusal to stop the code is said', () => {
    story(
      update,
      given(shownWith(alone)),
      ...offering,
      message(Message.ClickedStopPairing()),
      Command.resolve(
        StopPairing,
        Message.FailedStopPairing({ reason: 'Sync is not running.' }),
      ),
      focused(pairButtonId),
      model(model => {
        expect(model.offer).toEqual(
          Offer.Failed({ reason: 'Sync is not running.' }),
        )
      }),
    )
  })

  test('a refusal to show a code is said', () => {
    story(
      update,
      given(shownWith(alone)),
      message(Message.ClickedPairNewDevice()),
      Command.resolve(
        StartPairing,
        Message.FailedStartPairing({
          request: 1,
          reason:
            "Sync couldn't open its network port: restart caldr to try again.",
        }),
      ),
      model(model => {
        expect(model.offer).toEqual(
          Offer.Failed({
            reason:
              "Sync couldn't open its network port: restart caldr to try again.",
          }),
        )
      }),
    )
  })
})

describe('joining with a code', () => {
  test('the code goes to Rust as typed, and the device joined is named', () => {
    story(
      update,
      given(shownWith(alone)),
      message(Message.UpdatedCode({ value: '1234 5678' })),
      message(Message.SubmittedJoin()),
      Command.expectExact(JoinByCode({ code: '1234 5678' })),
      model(model => {
        expect(model.join).toEqual(Join.Joining({ known: [] }))
      }),
      Command.resolve(
        JoinByCode,
        Message.SucceededJoin({ status: { ...alone, devices: [laptop] } }),
      ),
      model(model => {
        expect(model.join).toEqual(Join.Joined({ name: 'Laptop' }))
        expect(model.code).toBe('')
      }),
    )
  })

  test('Rust’s refusal is said until the code is typed again', () => {
    const refusal =
      'This device already syncs with other devices: unpair them first.'
    story(
      update,
      given(shownWith(paired)),
      message(Message.UpdatedCode({ value: '12345678' })),
      message(Message.SubmittedJoin()),
      Command.resolve(JoinByCode, Message.FailedJoin({ reason: refusal })),
      model(model => {
        expect(model.join).toEqual(Join.Failed({ reason: refusal }))
      }),
      message(Message.UpdatedCode({ value: '1234567' })),
      model(model => {
        expect(model.join).toEqual(Join.Idle())
      }),
    )
  })

  test('a phone scans the other device’s QR code and joins with it', () => {
    story(
      update,
      given(shownWith({ ...alone, canScan: true })),
      message(Message.ClickedScanCode()),
      Command.expectExact(ScanPairingCode()),
      Command.resolve(
        ScanPairingCode,
        Message.SucceededScanPairingCode({ maybeUri: Option.some(offer.uri) }),
      ),
      Command.expectExact(JoinByInvitation({ uri: offer.uri })),
      Command.resolve(
        JoinByInvitation,
        Message.SucceededJoin({ status: { ...alone, devices: [laptop] } }),
      ),
      model(model => {
        expect(model.join).toEqual(Join.Joined({ name: 'Laptop' }))
      }),
    )
  })

  test('a camera that fails says why', () => {
    story(
      update,
      given(shownWith({ ...alone, canScan: true })),
      message(Message.ClickedScanCode()),
      Command.resolve(
        ScanPairingCode,
        Message.FailedScanPairingCode({
          reason: 'caldr may not use the camera.',
        }),
      ),
      model(model => {
        expect(model.join).toEqual(
          Join.Failed({ reason: 'caldr may not use the camera.' }),
        )
      }),
    )
  })

  test('a QR code Rust refuses to join with is said', () => {
    const refusal =
      'That code is no longer open. Show a new one on the other device.'
    story(
      update,
      given(shownWith({ ...alone, canScan: true })),
      message(Message.ClickedScanCode()),
      Command.resolve(
        ScanPairingCode,
        Message.SucceededScanPairingCode({ maybeUri: Option.some(offer.uri) }),
      ),
      Command.resolve(
        JoinByInvitation,
        Message.FailedJoin({ reason: refusal }),
      ),
      model(model => {
        expect(model.join).toEqual(Join.Failed({ reason: refusal }))
      }),
    )
  })

  test('Escape closes the camera, and a scan backed out of joins nothing', () => {
    story(
      update,
      given({
        ...shownWith({ ...alone, canScan: true }),
        join: Join.Scanning({ known: [] }),
      }),
      message(Message.PressedEscape()),
      Command.expectExact(CancelScan()),
      Command.resolve(CancelScan, Message.CompletedCancelScan()),
      message(Message.SucceededScanPairingCode({ maybeUri: Option.none() })),
      model(model => {
        expect(model.join).toEqual(Join.Idle())
      }),
    )
  })
})

describe('this device and its paired devices', () => {
  test('renaming opens the name in a field and saves what is typed', () => {
    story(
      update,
      given(shownWith(alone)),
      message(Message.ClickedRename()),
      focused(nameInputId),
      model(model => {
        expect(model.rename).toEqual(Rename.Editing({ name: 'Desk' }))
      }),
      message(Message.UpdatedName({ value: '' })),
      message(Message.SubmittedRename()),
      Command.expectExact(RenameDevice({ name: '' })),
      Command.resolve(
        RenameDevice,
        Message.FailedRename({ reason: 'Give this device a name.' }),
      ),
      model(model => {
        expect(model.rename).toEqual(
          Rename.Failed({ name: '', reason: 'Give this device a name.' }),
        )
      }),
      message(Message.UpdatedName({ value: 'Study' })),
      message(Message.SubmittedRename()),
      Command.resolve(
        RenameDevice,
        Message.SucceededRename({ status: { ...alone, name: 'Study' } }),
      ),
      focused(renameButtonId),
      model(model => {
        expect(model.rename).toEqual(Rename.Idle())
      }),
    )
  })

  test('Escape puts the rename field away', () => {
    story(
      update,
      given(shownWith(alone)),
      message(Message.ClickedRename()),
      focused(nameInputId),
      message(Message.PressedEscape()),
      focused(renameButtonId),
      model(model => {
        expect(model.rename).toEqual(Rename.Idle())
      }),
    )
  })

  test('unpairing asks first, then unpairs', () => {
    story(
      update,
      given(shownWith(paired)),
      message(Message.ClickedUnpair({ id: laptop.id })),
      focused(confirmUnpairButtonId),
      model(model => {
        expect(model.unpair).toEqual(Unpair.Confirming({ id: laptop.id }))
      }),
      message(Message.ClickedConfirmUnpair()),
      Command.expectExact(UnpairDevice({ id: laptop.id })),
      Command.resolve(
        UnpairDevice,
        Message.SucceededUnpair({ status: { ...alone, devices: [pixel] } }),
      ),
      focused(pairADeviceButtonId),
      model(model => {
        expect(model.unpair).toEqual(Unpair.None())
      }),
    )
  })

  test('a refused unpair is said, and Unpair tries again', () => {
    story(
      update,
      given({
        ...shownWith(paired),
        unpair: Unpair.Confirming({ id: laptop.id }),
      }),
      message(Message.ClickedConfirmUnpair()),
      Command.resolve(
        UnpairDevice,
        Message.FailedUnpair({ reason: 'That device is no longer paired.' }),
      ),
      model(model => {
        expect(model.unpair).toEqual(
          Unpair.Failed({
            id: laptop.id,
            reason: 'That device is no longer paired.',
          }),
        )
      }),
      message(Message.ClickedConfirmUnpair()),
      Command.expectExact(UnpairDevice({ id: laptop.id })),
      Command.resolve(
        UnpairDevice,
        Message.SucceededUnpair({ status: { ...alone, devices: [pixel] } }),
      ),
      focused(pairADeviceButtonId),
    )
  })

  test('Cancel, or Escape, keeps the device and gives focus back to its Unpair', () => {
    story(
      update,
      given(shownWith(paired)),
      message(Message.ClickedUnpair({ id: laptop.id })),
      focused(confirmUnpairButtonId),
      message(Message.ClickedCancelUnpair()),
      focused(unpairButtonId(laptop.id)),
      message(Message.ClickedUnpair({ id: laptop.id })),
      focused(confirmUnpairButtonId),
      message(Message.PressedEscape()),
      focused(unpairButtonId(laptop.id)),
      model(model => {
        expect(model.unpair).toEqual(Unpair.None())
      }),
    )
  })
})

describe('leaving the page', () => {
  test('stops a code shown, closes the camera and forgets what the page said', () => {
    const leaving = left({
      ...shownWith({ ...alone, canScan: true }),
      offer: Offer.Shown({ offer, known: [] }),
      join: Join.Scanning({ known: [] }),
      code: '1234',
    })
    expect(leaving.commands?.map(command => command.name)).toEqual([
      'StopPairing',
      'CancelScan',
    ])
    expect(leaving.model).toMatchObject({
      offer: Offer.Closed(),
      join: Join.Idle(),
      code: '',
    })
  })
})
