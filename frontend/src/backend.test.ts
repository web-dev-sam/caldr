import { Effect } from 'effect'
import { afterEach, describe, expect, test } from 'vitest'

import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'

import { addCalendar, listCalendars } from './backend'

const work = { id: '00000000-0000-4000-8000-000000000001', name: 'Work' }

afterEach(() => {
  clearMocks()
})

describe('backend', () => {
  test('a listed calendar decodes into the model shape', async () => {
    mockIPC(command => (command === 'list_calendars' ? [work] : undefined))
    await expect(Effect.runPromise(listCalendars)).resolves.toEqual([work])
  })

  test("Rust's name refusal reads as a sentence", async () => {
    mockIPC(() => {
      throw { kind: 'invalidName', reason: { kind: 'tooLong', max: 80 } }
    })
    await expect(
      Effect.runPromise(Effect.flip(addCalendar('x'.repeat(81)))),
    ).resolves.toBe('A calendar name has at most 80 characters.')
  })

  test('an answer of the wrong shape is a failure, not a model value', async () => {
    mockIPC(() => [{ id: 1 }])
    await expect(
      Effect.runPromise(Effect.flip(listCalendars)),
    ).resolves.toMatch(/unexpected shape/)
  })
})
