import { Effect } from 'effect'
import { afterEach, describe, expect, test } from 'vitest'

import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'

import {
  addEvent,
  addType,
  chooseImportFile,
  completeOccurrence,
  deleteEvent,
  deleteOccurrence,
  editOccurrence,
  exportTo,
  findOccurrence,
  importFile,
  listTypes,
  loadActiveHours,
  loadHiddenTypes,
  loadSettings,
  nowAndZone,
  occurrences,
  occurrencesWithDraft,
  openLink,
  openPlace,
  palette,
  previewRepeat,
  recolorType,
  renameType,
  restoreEvent,
  restoreOccurrence,
  searchPlaces,
  setActiveHours,
  setCloseToTray,
  setMaps,
  setStartAtLogin,
  setTypeDefaultReminder,
  setTypeHidden,
  uncompleteOccurrence,
  updateEvent,
} from './calendar'

const work = {
  id: '00000000-0000-4000-8000-000000000001',
  name: 'Work',
  color: 'blue',
}

afterEach(() => {
  clearMocks()
})

describe('calendar backend', () => {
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

  test('a rename, a recolour or a default reminder sends only its own field', async () => {
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return command === 'update_type'
        ? { ...work, defaultReminder: { minutesBefore: 15 } }
        : work
    })
    await Effect.runPromise(renameType(work.id, 'Job'))
    await Effect.runPromise(recolorType(work.id, 'teal'))
    await expect(
      Effect.runPromise(
        setTypeDefaultReminder(work.id, { kind: 'at', minutesBefore: 15 }),
      ),
    ).resolves.toEqual({ ...work, defaultReminder: { minutesBefore: 15 } })
    await Effect.runPromise(setTypeDefaultReminder(work.id, { kind: 'none' }))
    expect(sent).toEqual([
      [
        'update_type',
        { id: work.id, name: 'Job', color: null, defaultReminder: null },
      ],
      [
        'update_type',
        { id: work.id, name: null, color: 'teal', defaultReminder: null },
      ],
      [
        'update_type',
        {
          id: work.id,
          name: null,
          color: null,
          defaultReminder: { kind: 'at', minutesBefore: 15 },
        },
      ],
      [
        'update_type',
        {
          id: work.id,
          name: null,
          color: null,
          defaultReminder: { kind: 'none' },
        },
      ],
    ])
  })

  test('a refused reminder reads as a sentence, on a type or an event', async () => {
    mockIPC(() => {
      throw { kind: 'invalidReminder', reason: { kind: 'tooEarly', days: 28 } }
    })
    await expect(
      Effect.runPromise(
        Effect.flip(
          setTypeDefaultReminder(work.id, { kind: 'at', minutesBefore: 1e6 }),
        ),
      ),
    ).resolves.toBe('A reminder comes at most 28 days before the event.')
    mockIPC(() => {
      throw {
        kind: 'invalidEvent',
        reason: {
          kind: 'invalidReminder',
          reason: { kind: 'tooEarly', days: 28 },
        },
      }
    })
    await expect(
      Effect.runPromise(
        Effect.flip(
          updateEvent('e1', {
            typeId: null,
            title: null,
            when: null,
            location: null,
            description: null,
            reminder: { kind: 'at', minutesBefore: 1e6 },
          }),
        ),
      ),
    ).resolves.toBe('A reminder comes at most 28 days before the event.')
    mockIPC(() => {
      throw {
        kind: 'invalidEvent',
        reason: { kind: 'invalidReminder', reason: { kind: 'notWhole' } },
      }
    })
    await expect(
      Effect.runPromise(
        Effect.flip(
          updateEvent('e1', {
            typeId: null,
            title: null,
            when: null,
            location: null,
            description: null,
            reminder: { kind: 'before', amount: 'soon', unit: 'hours' },
          }),
        ),
      ),
    ).resolves.toBe(
      'Type how long before the reminder comes as a whole number.',
    )
  })

  test("Rust's name refusal reads as a sentence", async () => {
    mockIPC(() => {
      throw { kind: 'invalidName', reason: { kind: 'tooLong', max: 80 } }
    })
    await expect(
      Effect.runPromise(Effect.flip(addType('x'.repeat(81)))),
    ).resolves.toBe('A calendar name has at most 80 characters.')
  })

  test('a type that is gone reads as a sentence', async () => {
    mockIPC(() => {
      throw { kind: 'noSuchType' }
    })
    await expect(
      Effect.runPromise(Effect.flip(recolorType(work.id, 'red'))),
    ).resolves.toBe('That calendar no longer exists.')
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
      series: true,
      key: '2026-11-26T09:00:00',
      repeat: {
        kind: 'rule',
        freq: 'week',
        interval: 1,
        byWeekday: [{ ordinal: null, weekday: 'thursday' }],
        byMonthDay: [],
        byMonth: [],
        bySetPos: [],
        weekStart: 'monday',
      },
      repeatEnd: { kind: 'until', date: '2027-03-01' },
      seriesStart: '2026-11-01T08:00:00',
      completable: true,
      completed: false,
      missed: true,
      location: null,
      description: '',
      reminder: { kind: 'at', minutesBefore: 15 },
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
      draft: [],
      activeHours: { startMinute: 480, endMinute: 1260 },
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
      ['occurrences', { view: 'week', date: '2026-11-26', draft: null }],
    ])
  })

  test('a week with a draft sends its when as typed and decodes its pieces', async () => {
    const draft = {
      kind: 'timed',
      date: '2026-11-26',
      time: '09:00',
      zone: 'Europe/Amsterdam',
      duration: 20,
    } as const
    const grid = {
      view: 'week',
      days: ['2026-11-23'],
      previous: '2026-11-19',
      next: '2026-12-03',
      allDayRows: 0,
      allDay: [],
      timed: [],
      draft: [
        { day: 3, startMinute: 540, endMinute: 560, column: 0, columns: 1 },
      ],
      activeHours: { startMinute: 480, endMinute: 1260 },
    }
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return grid
    })
    await expect(
      Effect.runPromise(occurrencesWithDraft('week', '2026-11-26', draft)),
    ).resolves.toEqual(grid)
    expect(sent).toEqual([
      ['occurrences', { view: 'week', date: '2026-11-26', draft }],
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
            repeat: { kind: 'afterCompleted', days: 3 },
            end: { kind: 'never' },
            completable: true,
            location: null,
            description: '',
            deletedAt: null,
            reminder: { kind: 'typeDefault' },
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
      'Add a calendar first: every event belongs to one.',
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

  test('an occurrence is checked off, changed and deleted by its key and scope', async () => {
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return null
    })
    const key = '2026-11-26T09:00:00'
    const patch = {
      typeId: null,
      title: 'Long run',
      when: null,
      location: null,
      description: null,
    }
    await Effect.runPromise(completeOccurrence('e1', key))
    await Effect.runPromise(uncompleteOccurrence('e1', key))
    await Effect.runPromise(editOccurrence('e1', key, 'following', patch))
    await Effect.runPromise(deleteOccurrence('e1', key, 'this'))
    await Effect.runPromise(restoreOccurrence('e1', key))
    expect(sent).toEqual([
      ['complete_occurrence', { id: 'e1', key }],
      ['uncomplete_occurrence', { id: 'e1', key }],
      ['edit_occurrence', { id: 'e1', key, scope: 'following', patch }],
      ['delete_occurrence', { id: 'e1', key, scope: 'this' }],
      ['restore_occurrence', { id: 'e1', key }],
    ])
  })

  test('one occurrence is asked for by its key, and comes back deleted, gone or where it is', async () => {
    const sent: Array<unknown> = []
    const answers: Array<unknown> = [{ kind: 'deleted' }, { kind: 'gone' }]
    mockIPC((command, args) => {
      sent.push([command, args])
      return answers.shift()
    })
    const key = '2026-11-26T09:00:00'
    await expect(Effect.runPromise(findOccurrence('e1', key))).resolves.toEqual(
      { kind: 'deleted' },
    )
    await expect(Effect.runPromise(findOccurrence('e1', key))).resolves.toEqual(
      { kind: 'gone' },
    )
    expect(sent).toEqual([
      ['find_occurrence', { id: 'e1', key }],
      ['find_occurrence', { id: 'e1', key }],
    ])
  })

  test("a repeat's preview is its next dates, or Rust's refusal as a sentence", async () => {
    const dates = ['2026-11-26T18:30:00', '2026-12-01T18:30:00']
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return dates
    })
    const cycle = { kind: 'cycle' as const, pattern: [true, true, false] }
    await expect(
      Effect.runPromise(
        previewRepeat(
          cycle,
          { kind: 'never' },
          { date: '2026-11-26', time: '18:30' },
          '2026-11-27T18:30:00',
          null,
        ),
      ),
    ).resolves.toEqual(dates)
    expect(sent).toEqual([
      [
        'preview_repeat',
        {
          repeat: cycle,
          end: { kind: 'never' },
          firstDate: '2026-11-26',
          firstTime: '18:30',
          from: '2026-11-27T18:30:00',
          lastCompletion: null,
        },
      ],
    ])
    mockIPC(() => {
      throw {
        kind: 'invalidEvent',
        reason: {
          kind: 'invalidRepeat',
          reason: { kind: 'cycleLength', min: 2, max: 60 },
        },
      }
    })
    await expect(
      Effect.runPromise(
        Effect.flip(
          previewRepeat(
            { kind: 'cycle', pattern: [true] },
            { kind: 'never' },
            { date: '2026-11-26', time: '18:30' },
            null,
            null,
          ),
        ),
      ),
    ).resolves.toBe('A pattern is 2 to 60 days long.')
  })

  test("Rust's series refusals read as sentences", async () => {
    const sentences: Array<string> = []
    for (const reason of [
      { kind: 'invalidRepeat', reason: { kind: 'noInterval' } },
      { kind: 'invalidRepeat', reason: { kind: 'noCount' } },
      { kind: 'invalidRepeat', reason: { kind: 'endAfterCompleted' } },
      {
        kind: 'invalidRepeat',
        reason: { kind: 'ordinalOutOfRange', max: 5 },
      },
      { kind: 'noSuchOccurrence' },
      { kind: 'notCompletable' },
      { kind: 'repeatForOne' },
      { kind: 'moveNeedsNewDays' },
    ]) {
      mockIPC(() => {
        throw { kind: 'invalidEvent', reason }
      })
      sentences.push(
        await Effect.runPromise(
          Effect.flip(completeOccurrence('e1', '2026-11-26T09:00:00')),
        ),
      )
    }
    expect(sentences).toEqual([
      'Repeat every 1 or more days, weeks, months or years.',
      'End after at least 1 time.',
      "A repeat after checking off doesn't end.",
      'A weekday counts from 1 to 5, or back from the end.',
      'That occurrence is no longer part of the series.',
      "This event can't be checked off: make it completable first.",
      'A change to the repeat, its end or checking off applies to this and following, or to all.',
      'Moving the whole series to another day needs new repeat days.',
    ])
  })

  test("this device's settings decode, and a refused change reads as a sentence", async () => {
    const settings = {
      closeToTray: true,
      startAtLogin: false,
      maps: 'google',
      systemMaps: 'openStreetMap',
      desktop: true,
      weatherPlace: null,
      precipitation: 'chance',
    }
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return settings
    })
    await expect(Effect.runPromise(loadSettings)).resolves.toEqual(settings)
    await expect(Effect.runPromise(setCloseToTray(true))).resolves.toEqual(
      settings,
    )
    await Effect.runPromise(setStartAtLogin(false))
    await Effect.runPromise(setMaps('google'))
    expect(sent).toEqual([
      ['settings', {}],
      ['set_close_to_tray', { on: true }],
      ['set_start_at_login', { on: false }],
      ['set_maps', { maps: 'google' }],
    ])
    mockIPC(() => {
      throw { kind: 'couldNotChangeStartAtLogin' }
    })
    await expect(
      Effect.runPromise(Effect.flip(setStartAtLogin(true))),
    ).resolves.toBe("Couldn't change start at login.")
    mockIPC(() => {
      throw {
        kind: 'couldNotSaveSetting',
        message: 'cannot write device.json: read-only file system',
      }
    })
    await expect(
      Effect.runPromise(Effect.flip(setCloseToTray(false))),
    ).resolves.toBe(
      "Couldn't save the setting: cannot write device.json: read-only file system",
    )
  })

  test('the active hours decode, are sent as typed, and a refusal reads as a sentence', async () => {
    const hours = { startMinute: 390, endMinute: 1335 }
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return hours
    })
    await expect(Effect.runPromise(loadActiveHours)).resolves.toEqual(hours)
    await expect(
      Effect.runPromise(setActiveHours('6:30', '22:15')),
    ).resolves.toEqual(hours)
    expect(sent).toEqual([
      ['active_hours', {}],
      ['set_active_hours', { start: '6:30', end: '22:15' }],
    ])
    for (const [kind, sentence] of [
      ['badTime', 'Write each time as HH:MM, 00:00 to 23:59.'],
      [
        'offQuarter',
        'Active hours start and end on a quarter hour, like 07:45.',
      ],
      [
        'endNotAfterStart',
        'Active hours end after they start, on the same day.',
      ],
    ] as const) {
      mockIPC(() => {
        throw { kind: 'invalidActiveHours', reason: { kind } }
      })
      await expect(
        Effect.runPromise(Effect.flip(setActiveHours('21:00', '08:00'))),
      ).resolves.toBe(sentence)
    }
  })

  test('the hidden types decode, and hiding one sends its id', async () => {
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return [work.id]
    })
    await expect(Effect.runPromise(loadHiddenTypes)).resolves.toEqual([work.id])
    await expect(
      Effect.runPromise(setTypeHidden(work.id, true)),
    ).resolves.toEqual([work.id])
    expect(sent).toEqual([
      ['hidden_types', {}],
      ['set_type_hidden', { id: work.id, hidden: true }],
    ])
  })

  test('a picked file is imported by its path, and the report decodes', async () => {
    const report = {
      fileName: 'you@gmail.com.zip',
      calendars: [
        {
          kind: work,
          added: 5,
          updated: 0,
          unchanged: 1,
          notes: [
            { event: 'Yoga', line: 78, what: 'VALARM', why: 'not imported' },
            { event: null, line: null, what: 'METHOD', why: 'not imported' },
          ],
        },
      ],
      unreadable: [{ name: 'broken', reason: 'line 2: …' }],
    }
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return command === 'choose_import_file'
        ? 'content://downloads/1'
        : command === 'import_file'
          ? report
          : null
    })
    await expect(Effect.runPromise(chooseImportFile)).resolves.toBe(
      'content://downloads/1',
    )
    await expect(
      Effect.runPromise(importFile('content://downloads/1')),
    ).resolves.toEqual(report)
    await expect(Effect.runPromise(exportTo(null))).resolves.toBeNull()
    await Effect.runPromise(exportTo(work.id))
    expect(sent).toEqual([
      ['choose_import_file', {}],
      ['import_file', { path: 'content://downloads/1' }],
      ['export_to', { target: null }],
      ['export_to', { target: work.id }],
    ])
  })

  test('a file caldr cannot import or save reads as a sentence', async () => {
    const refusals = [
      [{ kind: 'couldNotReadFile' }, "Couldn't read that file."],
      [
        { kind: 'notACalendarFile' },
        "Couldn't read that file: it is not a calendar file.",
      ],
      [
        {
          kind: 'unreadableCalendarFile',
          reason: 'line 3: BEGIN:VEVENT is never closed',
        },
        "Couldn't read that file: line 3: BEGIN:VEVENT is never closed.",
      ],
    ] as const
    for (const [error, sentence] of refusals) {
      mockIPC(() => {
        throw error
      })
      await expect(
        Effect.runPromise(Effect.flip(importFile('/tmp/x.ics'))),
      ).resolves.toBe(sentence)
    }
    mockIPC(() => {
      throw { kind: 'couldNotWriteFile' }
    })
    await expect(Effect.runPromise(Effect.flip(exportTo(null)))).resolves.toBe(
      "Couldn't save the file.",
    )
  })
})
