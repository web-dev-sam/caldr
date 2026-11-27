import { Option } from 'effect'

import { type PairingOffer, type SyncStatus } from '../../backend'
import { type Model, StatusData } from './model'
import { init } from './update'

export const pixel = {
  id: 'ab'.repeat(32),
  name: 'Pixel 8',
  connected: true,
  inSync: true,
  lastSyncedAt: '2026-11-27T09:59:30Z',
}

export const laptop = {
  id: 'cd'.repeat(32),
  name: 'Laptop',
  connected: false,
  inSync: false,
  lastSyncedAt: '2026-11-27T09:55:00Z',
}

export const alone: SyncStatus = {
  name: 'Desk',
  devices: [],
  pairing: false,
  canScan: false,
}

export const paired: SyncStatus = { ...alone, devices: [pixel, laptop] }

/** 10:00 on 27 November 2026, in milliseconds since 1970. */
export const now = Date.parse('2026-11-27T10:00:00Z')

export const offer: PairingOffer = {
  code: '1234 5678',
  uri: 'caldr://pair?key=ab&secret=cd&addr=192.168.1.20:47100',
  qr: '<svg xmlns="http://www.w3.org/2000/svg"></svg>',
  closesAt: '2026-11-27T10:05:00Z',
}

/** The page with `status` read at `now`, nothing open. */
export const shownWith = (status: SyncStatus): Model => ({
  ...init().model,
  status: StatusData.Success({ data: status }),
  maybeNow: Option.some(now),
})
