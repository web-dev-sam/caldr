import { Effect } from 'effect'
import { afterEach, describe, expect, test } from 'vitest'

import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'

import {
  loadBackupStatus,
  makeBackupKey,
  openBackup,
  restoreBackup,
  setBackupDevice,
  setKeepCopies,
} from './backup'

const status = {
  key: 'notSaved',
  publicKey: 'age1key',
  backupDevice: {
    id: 'aa'.repeat(32),
    name: 'Desk',
    thisDevice: true,
    canBackUp: true,
  },
  devices: [
    { id: 'aa'.repeat(32), name: 'Desk', thisDevice: true, canBackUp: true },
  ],
  notice: { kind: 'keyChanged' },
  folder: { kind: 'chosen', name: '/home/ana/Documents/caldr' },
  lastBackup: '2026-11-28T09:00:00Z',
  keepsCopies: false,
  lastCopy: null,
}

afterEach(() => {
  clearMocks()
})

const failure = <A>(effect: Effect.Effect<A, string>) =>
  Effect.runPromise(Effect.flip(effect))

describe('backup backend', () => {
  test('the status and a new key decode, and commands send their arguments', async () => {
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      if (command === 'make_backup_key') {
        return {
          words: ['abandon'],
          fileText: 'AGE-SECRET-KEY-1',
          publicKey: 'age1key',
          status,
        }
      }
      if (command === 'open_backup') {
        return { madeAt: null, types: 1, events: 2, calendarEmpty: true }
      }
      if (command === 'restore_backup') {
        return { types: 0, events: 1 }
      }
      return status
    })
    expect(await Effect.runPromise(loadBackupStatus)).toEqual(status)
    expect((await Effect.runPromise(makeBackupKey)).words).toEqual(['abandon'])
    await Effect.runPromise(setBackupDevice('bb'))
    await Effect.runPromise(setKeepCopies(true))
    expect(await Effect.runPromise(openBackup('/b.age', 'words'))).toEqual({
      madeAt: null,
      types: 1,
      events: 2,
      calendarEmpty: true,
    })
    await Effect.runPromise(restoreBackup('/b.age', 'words', 'startFrom'))
    expect(sent).toContainEqual(['set_backup_device', { id: 'bb' }])
    expect(sent).toContainEqual(['set_keep_copies', { on: true }])
    expect(sent).toContainEqual([
      'restore_backup',
      { path: '/b.age', key: 'words', mode: 'startFrom' },
    ])
  })

  test('refusals read as sentences: wrong words, a wrong key, a file too large, not empty', async () => {
    const answers = [
      { kind: 'unknownWord', position: 7 },
      { kind: 'wordCount', expected: 24, found: 23 },
      { kind: 'wrongKey' },
      { kind: 'tooLarge' },
      { kind: 'damaged' },
      { kind: 'notEmpty' },
    ]
    let next = 0
    mockIPC(() => {
      const reason = answers[next]
      next += 1
      throw { kind: 'backup', reason }
    })
    const open = () => failure(openBackup('/b.age', 'words'))
    expect(await open()).toBe("Word 7 isn't one of the key's words.")
    expect(await open()).toBe('The key is 24 words; that was 23.')
    expect(await open()).toBe("That's not the key for this backup.")
    expect(await open()).toBe('That file is larger than any caldr backup.')
    expect(await open()).toBe('The backup file is damaged.')
    expect(await failure(restoreBackup('/b.age', 'words', 'startFrom'))).toBe(
      'Only an empty calendar can start from a backup.',
    )
  })
})
