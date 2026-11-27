import { Effect, Option } from 'effect'
import { afterEach, describe, expect, test } from 'vitest'

import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'

import { dentist, pillsThursday } from './fixture'
import { Undo, deleteFor, undoDelete } from './series'

const savedEvent = {
  id: pillsThursday.eventId,
  typeId: pillsThursday.typeId,
  title: 'Pills',
  when: pillsThursday.when,
  repeat: pillsThursday.repeat,
  end: pillsThursday.repeatEnd,
  completable: true,
  location: null,
  description: '',
  deletedAt: null,
  reminder: { kind: 'typeDefault' },
}

/** Records the commands sent to Rust, answering `update_event` with the event and the rest with
 *  nothing. */
const recordIpc = (): Array<unknown> => {
  const sent: Array<unknown> = []
  mockIPC((command, args) => {
    sent.push([command, args])
    return command === 'update_event' ? savedEvent : null
  })
  return sent
}

afterEach(() => {
  clearMocks()
})

describe('deleting and taking it back', () => {
  test('a one-off is deleted whole, and its undo restores it', async () => {
    const sent = recordIpc()
    const deleted = await Effect.runPromise(deleteFor(dentist, Option.none()))
    expect(deleted).toEqual({
      title: 'Dentist',
      undo: Undo.RestoreEvent({ eventId: dentist.eventId }),
    })
    await Effect.runPromise(undoDelete(deleted.undo))
    expect(sent).toEqual([
      ['delete_event', { id: dentist.eventId }],
      ['restore_event', { id: dentist.eventId }],
    ])
  })

  test('only this occurrence is skipped, and its undo brings that occurrence back', async () => {
    const sent = recordIpc()
    const deleted = await Effect.runPromise(
      deleteFor(pillsThursday, Option.some('this')),
    )
    expect(deleted.undo).toEqual(
      Undo.RestoreOccurrence({
        eventId: pillsThursday.eventId,
        key: pillsThursday.key,
      }),
    )
    await Effect.runPromise(undoDelete(deleted.undo))
    expect(sent).toEqual([
      [
        'delete_occurrence',
        { id: pillsThursday.eventId, key: pillsThursday.key, scope: 'this' },
      ],
      [
        'restore_occurrence',
        { id: pillsThursday.eventId, key: pillsThursday.key },
      ],
    ])
  })

  test('this and following ends the series, and its undo gives the series its old end again', async () => {
    const sent = recordIpc()
    const deleted = await Effect.runPromise(
      deleteFor(pillsThursday, Option.some('following')),
    )
    expect(deleted.undo).toEqual(
      Undo.RestoreEnd({
        eventId: pillsThursday.eventId,
        from: pillsThursday.key,
        end: { kind: 'until', date: '2027-03-01' },
      }),
    )
    await Effect.runPromise(undoDelete(deleted.undo))
    expect(sent).toEqual([
      [
        'delete_occurrence',
        {
          id: pillsThursday.eventId,
          key: pillsThursday.key,
          scope: 'following',
        },
      ],
      ['restore_event', { id: pillsThursday.eventId }],
      [
        'update_event',
        {
          id: pillsThursday.eventId,
          patch: {
            typeId: null,
            title: null,
            when: null,
            end: { kind: 'until', date: '2027-03-01' },
            location: null,
            description: null,
          },
        },
      ],
    ])
  })

  test('all deletes the series, and its undo restores it', async () => {
    const sent = recordIpc()
    const deleted = await Effect.runPromise(
      deleteFor(pillsThursday, Option.some('all')),
    )
    expect(deleted.undo).toEqual(
      Undo.RestoreEvent({ eventId: pillsThursday.eventId }),
    )
    await Effect.runPromise(undoDelete(deleted.undo))
    expect(sent).toEqual([
      [
        'delete_occurrence',
        { id: pillsThursday.eventId, key: pillsThursday.key, scope: 'all' },
      ],
      ['restore_event', { id: pillsThursday.eventId }],
    ])
  })
})
