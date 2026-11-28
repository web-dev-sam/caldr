// Steps and values both test files share; not part of the page.

import { Option, Redacted } from 'effect'

import { type BackupPreview, type BackupStatus } from '../../backend'
import * as LatestRequest from '../../domain/latestRequest'
import { Change, type Model, NewKey, Restore, StatusData } from './model'

export const desk = {
  id: 'aa'.repeat(32),
  name: 'Desk',
  thisDevice: true,
  canBackUp: true,
}
export const pixel = {
  id: 'bb'.repeat(32),
  name: 'Pixel 8',
  thisDevice: false,
  canBackUp: true,
}

/** 2026-11-28 12:00 UTC. */
export const now = Date.parse('2026-11-28T12:00:00Z')

export const noKey: BackupStatus = {
  key: 'none',
  publicKey: null,
  backupDevice: null,
  devices: [desk, pixel],
  notice: null,
  folder: { kind: 'chosen', name: '/home/ana/Documents/caldr' },
  lastBackup: null,
  keepsCopies: false,
  lastCopy: null,
}

export const backingUp: BackupStatus = {
  ...noKey,
  key: 'saved',
  publicKey: 'age1first',
  backupDevice: desk,
  lastBackup: '2026-11-28T09:00:00Z',
}

export const notSaved: BackupStatus = { ...backingUp, key: 'notSaved' }

export const keyChanged: BackupStatus = {
  ...backingUp,
  notice: { kind: 'keyChanged' },
}

export const deviceChanged: BackupStatus = {
  ...backingUp,
  backupDevice: pixel,
  lastBackup: null,
  notice: { kind: 'deviceChanged', device: pixel },
}

/** The desk, its backup device a phone with no backup folder yet. */
export const phoneChosen: BackupStatus = {
  ...backingUp,
  backupDevice: { ...pixel, canBackUp: false },
  lastBackup: null,
}

/** A phone with no folder, the desk makes the backups. */
export const onPhone: BackupStatus = {
  ...backingUp,
  devices: [
    { ...pixel, thisDevice: true, canBackUp: false },
    { ...desk, thisDevice: false },
  ],
  backupDevice: { ...desk, thisDevice: false },
  folder: { kind: 'none' },
  lastBackup: null,
}

/** A phone with no other device: it makes the backups, but has no folder yet. */
export const phoneAlone: BackupStatus = {
  ...onPhone,
  devices: [{ ...pixel, thisDevice: true, canBackUp: false }],
  backupDevice: { ...pixel, thisDevice: true, canBackUp: false },
}

export const words = Array.from({ length: 24 }, (_, index) => `word${index}`)

/** What a new key's answer carries besides its number and status. */
export const newKey = {
  words: Redacted.make(words),
  fileText: Redacted.make('AGE-SECRET-KEY-1…'),
  publicKey: 'age1second',
}

/** The desk, keeping copies of the phone's backups; the newest came this morning. */
export const keepingCopies: BackupStatus = {
  ...deviceChanged,
  notice: null,
  keepsCopies: true,
  lastCopy: '2026-11-28T09:00:00Z',
}

/** The desk, its backup device the phone, keeping no copies. */
export const notKeepingCopies: BackupStatus = { ...deviceChanged, notice: null }

export const showing = (status: BackupStatus): Model => ({
  status: StatusData.Success({ data: status }),
  statusRequest: LatestRequest.none,
  change: Change.Idle(),
  newKey: NewKey.Idle(),
  restore: Restore.Idle(),
  restoreRequest: LatestRequest.none,
  maybeNow: Option.some(now),
})

export const preview: BackupPreview = {
  madeAt: '2026-11-27T09:15:00Z',
  types: 2,
  events: 14,
  calendarEmpty: false,
}
