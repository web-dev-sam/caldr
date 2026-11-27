import { Effect } from 'effect'
import { afterEach, describe, expect, test } from 'vitest'

import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'

import {
  addEvent,
  addType,
  deleteEvent,
  listTypes,
  nowAndZone,
  occurrences,
  openLink,
  openPlace,
  palette,
  recolorType,
  renameType,
  restoreEvent,
  searchPlaces,
  updateEvent,
} from './backend'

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

  test('the clock and the home zone decode as Rust sends them', async () => {
    const clock = { now: '2026-11-26T10:04:30.5', zone: 'Europe/Amsterdam' }
    mockIPC(command => (command === 'now_and_zone' ? clock : undefined))
    await expect(Effect.runPromise(nowAndZone)).resolves.toEqual(clock)
  })

  test('a week is asked for by view and date and decodes with its blocks', async () => {
    const occurrence = {
      eventId: '00000000-0000-4000-8000-0000000000e1',
      typeId: work.id,
      title: 'Dentist',
      when: {
        kind: 'timed',
        start: '2026-11-26T09:00:00',
        zone: 'Europe/Amsterdam',
        duration: 30,
      },
      location: null,
      description: '',
      start: '2026-11-26T09:00:00',
      end: '2026-11-26T09:30:00',
    }
    const grid = {
      view: 'week',
      days: ['2026-11-23'],
      previous: '2026-11-19',
      next: '2026-12-03',
      allDayRows: 0,
      allDay: [],
      timed: [
        {
          occurrence,
          day: 3,
          startMinute: 540,
          endMinute: 570,
          column: 0,
          columns: 1,
        },
      ],
    }
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return grid
    })
    await expect(
      Effect.runPromise(occurrences('week', '2026-11-26')),
    ).resolves.toEqual(grid)
    expect(sent).toEqual([
      ['occurrences', { view: 'week', date: '2026-11-26' }],
    ])
  })

  test('an edit sends null for every field it leaves as it is', async () => {
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return command === 'update_event'
        ? {
            id: '00000000-0000-4000-8000-0000000000e1',
            typeId: work.id,
            title: 'Lunch',
            when: { kind: 'allDay', start: '2026-11-26', days: 1 },
            location: null,
            description: '',
            deletedAt: null,
          }
        : null
    })
    const patch = {
      typeId: null,
      title: 'Lunch',
      when: null,
      location: null,
      description: null,
    }
    await Effect.runPromise(updateEvent('e1', patch))
    await Effect.runPromise(deleteEvent('e1'))
    await Effect.runPromise(restoreEvent('e1'))
    expect(sent).toEqual([
      ['update_event', { id: 'e1', patch }],
      ['delete_event', { id: 'e1' }],
      ['restore_event', { id: 'e1' }],
    ])
  })

  test("Rust's event refusals read as sentences", async () => {
    const refusal = (reason: unknown) =>
      mockIPC(() => {
        throw { kind: 'invalidEvent', reason }
      })
    const input = {
      typeId: null,
      title: '',
      when: { kind: 'allDay' as const, date: '2026-11-26', days: 0 },
      location: '',
      description: '',
    }
    const sentences: Array<string> = []
    for (const reason of [
      { kind: 'emptyTitle' },
      { kind: 'noType' },
      { kind: 'noDays' },
      { kind: 'tooLong', days: 366 },
      { kind: 'unknownZone', zone: 'Mars/Olympus' },
      { kind: 'badDate' },
      { kind: 'badTime' },
    ]) {
      refusal(reason)
      sentences.push(await Effect.runPromise(Effect.flip(addEvent(input))))
    }
    expect(sentences).toEqual([
      'Give the event a title.',
      'Add a type first: every event belongs to one.',
      'An all-day event lasts at least one day.',
      'An event lasts at most 366 days.',
      "This device doesn't know the time zone Mars/Olympus.",
      'Write the date as YYYY-MM-DD.',
      'Write the time as HH:MM, 00:00 to 23:59.',
    ])
  })

  test('an event that is gone reads as a sentence', async () => {
    mockIPC(() => {
      throw { kind: 'noSuchEvent' }
    })
    await expect(
      Effect.runPromise(Effect.flip(deleteEvent('e1'))),
    ).resolves.toBe('That event no longer exists.')
  })

  test('suggestions decode with and without coordinates, and the offline flag', async () => {
    const answer = {
      suggestions: [
        { place: { label: 'Home' }, source: 'past' },
        {
          place: {
            label: 'Dam 1, Amsterdam, Netherlands',
            latLon: { lat: 52.3731, lon: 4.8932 },
          },
          source: 'search',
        },
      ],
      offline: false,
    }
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return answer
    })
    await expect(Effect.runPromise(searchPlaces('dam'))).resolves.toEqual(
      answer,
    )
    expect(sent).toEqual([['search_places', { query: 'dam' }]])
  })

  test('a place opens as it came, and a refusal reads as a sentence', async () => {
    const place = { label: 'Dam', latLon: { lat: 52.3731, lon: 4.8932 } }
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return null
    })
    await Effect.runPromise(openPlace(place))
    expect(sent).toEqual([['open_place', { place }]])
    mockIPC(() => {
      throw { kind: 'couldNotOpenMaps' }
    })
    await expect(
      Effect.runPromise(Effect.flip(openPlace(place))),
    ).resolves.toBe("Couldn't open the map.")
  })

  test('a link is sent as written, and a refused one reads as a sentence', async () => {
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return null
    })
    await Effect.runPromise(openLink('https://example.org'))
    expect(sent).toEqual([['open_link', { url: 'https://example.org' }]])
    mockIPC(() => {
      throw { kind: 'notALink' }
    })
    await expect(
      Effect.runPromise(Effect.flip(openLink('file:///etc/passwd'))),
    ).resolves.toBe('caldr opens only web and email links.')
  })
})
