import { Effect, Option, Stream } from 'effect'
import { afterEach, describe, expect, test } from 'vitest'

import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'

import {
  cancelScan,
  ensureLocalNetworkPermission,
  joinByCode,
  joinByInvitation,
  loadSyncStatus,
  renameDevice,
  scanPairingCode,
  startPairing,
  stopPairing,
  syncStatusChanges,
  unpairDevice,
} from './sync'

const syncStatus = {
  name: 'Desk',
  devices: [
    {
      id: 'ab'.repeat(32),
      name: 'Pixel 8',
      connected: true,
      inSync: true,
      lastSyncedAt: '2026-11-27T10:00:00Z',
    },
    {
      id: 'cd'.repeat(32),
      name: 'Laptop',
      connected: false,
      inSync: false,
      lastSyncedAt: null,
    },
  ],
  pairing: false,
  canScan: false,
}

afterEach(() => {
  clearMocks()
})

describe('sync backend', () => {
  test('sync status decodes, and each sync command sends its arguments', async () => {
    const offer = {
      code: '1234 5678',
      uri: 'caldr://pair?key=ab&secret=cd&addr=192.168.1.20:47100',
      qr: '<?xml version="1.0"?><svg></svg>',
      closesAt: '2026-11-27T10:05:00Z',
    }
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      if (command === 'start_pairing') return offer
      if (command === 'ensure_local_network_permission') return null
      return syncStatus
    })
    await expect(Effect.runPromise(loadSyncStatus)).resolves.toEqual(syncStatus)
    await expect(Effect.runPromise(startPairing)).resolves.toEqual(offer)
    await Effect.runPromise(stopPairing)
    await Effect.runPromise(joinByCode('1234 5678'))
    await Effect.runPromise(joinByInvitation(offer.uri))
    await Effect.runPromise(unpairDevice('cd'.repeat(32)))
    await Effect.runPromise(renameDevice('Study'))
    await expect(
      Effect.runPromise(ensureLocalNetworkPermission),
    ).resolves.toBeNull()
    expect(sent).toEqual([
      ['sync_status', {}],
      ['start_pairing', {}],
      ['stop_pairing', {}],
      ['join_by_code', { code: '1234 5678' }],
      ['join_by_invitation', { uri: offer.uri }],
      ['unpair', { device: 'cd'.repeat(32) }],
      ['rename_device', { name: 'Study' }],
      ['ensure_local_network_permission', {}],
    ])
  })

  test('every sync refusal reads as a sentence', async () => {
    const refusals = [
      [
        { kind: 'off', message: 'device.json does not read' },
        'Sync is off: device.json does not read.',
      ],
      [
        { kind: 'notListening' },
        "Sync couldn't open its network port: restart caldr to try again.",
      ],
      [{ kind: 'badCode' }, 'A pairing code is eight digits.'],
      [{ kind: 'badInvitation' }, "That QR code isn't a caldr pairing code."],
      [
        { kind: 'notFound' },
        "Couldn't find a device showing that code: check both are on the same network.",
      ],
      [
        { kind: 'severalShowing' },
        'More than one device on this network is showing a code like that: show a new code and try again.',
      ],
      [
        { kind: 'unreachable' },
        "Couldn't reach the other device: check both are on the same network.",
      ],
      [
        { kind: 'codeRefused' },
        'The other device refused the code: check it, or show a new one.',
      ],
      [
        { kind: 'pairingClosed' },
        'The other device stopped pairing: show a new code.',
      ],
      [
        { kind: 'wrongDevice' },
        "The device that answered isn't the one showing this QR code.",
      ],
      [
        { kind: 'differentCalendar' },
        'The two devices hold different calendars: unpair one, then pair them again.',
      ],
      [
        { kind: 'alreadyPaired' },
        'This device already syncs with other devices: unpair them first.',
      ],
      [{ kind: 'busy' }, 'The other device is busy: try again in a moment.'],
      [{ kind: 'timedOut' }, 'The other device took too long to answer.'],
      [
        { kind: 'incompatible' },
        'The other device runs another version of caldr: update both.',
      ],
      [
        { kind: 'notPaired' },
        "The other device doesn't know this one any more: pair them again.",
      ],
      [{ kind: 'noSuchDevice' }, 'That device is no longer paired.'],
      [{ kind: 'nameEmpty' }, 'Give this device a name.'],
      [
        { kind: 'nameTooLong', max: 64 },
        'A device name has at most 64 characters.',
      ],
      [
        { kind: 'connectionFailed' },
        'The connection to the other device broke off: try again.',
      ],
      [
        { kind: 'noLocalNetwork' },
        "caldr may not reach devices on this network: allow it in the phone's settings.",
      ],
    ] as const
    for (const [reason, sentence] of refusals) {
      mockIPC(() => {
        throw { kind: 'sync', reason }
      })
      await expect(
        Effect.runPromise(Effect.flip(joinByCode('1234 5678'))),
      ).resolves.toBe(sentence)
    }
  })

  test('the scanner asks for the camera, then answers what it read, or none when backed out', async () => {
    const uri = 'caldr://pair?key=ab&secret=cd&addr='
    const sent: Array<unknown> = []
    let scan: () => unknown = () => ({ content: uri, format: 'QR_CODE' })
    mockIPC((command, args) => {
      sent.push([command, args])
      return command === 'plugin:barcode-scanner|request_permissions'
        ? { camera: 'granted' }
        : scan()
    })
    await expect(Effect.runPromise(scanPairingCode)).resolves.toEqual(
      Option.some(uri),
    )
    expect(sent[1]).toEqual([
      'plugin:barcode-scanner|scan',
      { formats: ['QR_CODE'], windowed: false },
    ])
    scan = () => {
      throw 'cancelled'
    }
    await expect(Effect.runPromise(scanPairingCode)).resolves.toEqual(
      Option.none(),
    )
    mockIPC(() => ({ camera: 'denied' }))
    await expect(Effect.runPromise(Effect.flip(scanPairingCode))).resolves.toBe(
      "caldr may not use the camera: allow it in the phone's settings.",
    )
  })

  test('backing out closes the camera, and one already closed is no failure', async () => {
    const sent: Array<string> = []
    mockIPC(command => {
      sent.push(command)
      throw 'no scan running'
    })
    await expect(Effect.runPromise(cancelScan)).resolves.toBeUndefined()
    expect(sent).toEqual(['plugin:barcode-scanner|cancel'])
  })

  test('a status Rust emits arrives decoded; anything else is passed over', async () => {
    mockIPC(() => undefined, { shouldMockEvents: true })
    let isHeard = false
    const heard = Effect.runPromise(Stream.runHead(syncStatusChanges)).finally(
      () => {
        isHeard = true
      },
    )
    // The listener starts on Effect's scheduler: let it run, and say it until it is heard.
    while (!isHeard) {
      await Effect.runPromise(Effect.yieldNow)
      await emit('sync-status', { pairing: 'not a status' })
      await emit('sync-status', syncStatus)
    }
    await expect(heard).resolves.toEqual(Option.some(syncStatus))
  })
})
