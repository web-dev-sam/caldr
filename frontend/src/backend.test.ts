import { Effect } from 'effect'
import { afterEach, describe, expect, test } from 'vitest'

import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'

import { addType, listTypes, palette, recolorType, renameType } from './backend'

const work = {
  id: '00000000-0000-4000-8000-000000000001',
  name: 'Work',
  color: 'blue',
}

afterEach(() => {
  clearMocks()
})

describe('backend', () => {
  test('a listed type decodes into the model shape', async () => {
    mockIPC(command => (command === 'list_types' ? [work] : undefined))
    await expect(Effect.runPromise(listTypes)).resolves.toEqual([work])
  })

  test('the palette is the ten colours Rust offers, in its order', () => {
    expect(palette).toEqual([
      'slate',
      'red',
      'orange',
      'amber',
      'green',
      'teal',
      'blue',
      'indigo',
      'purple',
      'pink',
    ])
  })

  test('a rename sends only the name, a recolour only the colour', async () => {
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return work
    })
    await Effect.runPromise(renameType(work.id, 'Job'))
    await Effect.runPromise(recolorType(work.id, 'teal'))
    expect(sent).toEqual([
      ['update_type', { id: work.id, name: 'Job', color: null }],
      ['update_type', { id: work.id, name: null, color: 'teal' }],
    ])
  })

  test("Rust's name refusal reads as a sentence", async () => {
    mockIPC(() => {
      throw { kind: 'invalidName', reason: { kind: 'tooLong', max: 80 } }
    })
    await expect(
      Effect.runPromise(Effect.flip(addType('x'.repeat(81)))),
    ).resolves.toBe('A type name has at most 80 characters.')
  })

  test('a type that is gone reads as a sentence', async () => {
    mockIPC(() => {
      throw { kind: 'noSuchType' }
    })
    await expect(
      Effect.runPromise(Effect.flip(recolorType(work.id, 'red'))),
    ).resolves.toBe('That type no longer exists.')
  })

  test('an answer of the wrong shape is a failure, not a model value', async () => {
    mockIPC(() => [{ id: 1 }])
    await expect(Effect.runPromise(Effect.flip(listTypes))).resolves.toMatch(
      /unexpected shape/,
    )
  })
})
