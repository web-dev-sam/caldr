import { Option } from 'effect'
import { describe, expect, test } from 'vitest'

import { type Repeat } from '../../../backend'
import {
  type RepeatFields,
  effectiveMonthlyOn,
  endOf,
  noRepeat,
  repeatFieldsOf,
  repeatOf,
  shownWeekdays,
  toggleWeekday,
} from './repeat'

const monthly = (
  fields: Partial<Extract<Repeat, { kind: 'rule' }>>,
): Repeat => ({
  kind: 'rule',
  freq: 'month',
  interval: 1,
  byWeekday: [],
  byMonthDay: [],
  byMonth: [],
  bySetPos: [],
  weekStart: 'monday',
  ...fields,
})

describe('the repeat fields', () => {
  test('a saved rule, cycle or repeat after checking off opens as it was and makes the same repeat', () => {
    const repeats: ReadonlyArray<Repeat> = [
      monthly({
        freq: 'week',
        byWeekday: [{ ordinal: null, weekday: 'monday' }],
      }),
      monthly({ byWeekday: [{ ordinal: 4, weekday: 'thursday' }] }),
      monthly({ byWeekday: [{ ordinal: -1, weekday: 'thursday' }] }),
      { kind: 'cycle', pattern: [true, true, false] },
      { kind: 'afterCompleted', days: 3 },
    ]
    for (const repeat of repeats) {
      const fields = repeatFieldsOf(repeat, { kind: 'never' }, '2026-11-26')
      expect(fields.hasUnshownParts).toBe(false)
      expect(repeatOf(fields, '2026-11-26')).toEqual(repeat)
    }
  })

  test("a monthly rule naming its start's day says no more than one naming none", () => {
    const fields = repeatFieldsOf(
      monthly({ byMonthDay: [26] }),
      { kind: 'never' },
      '2026-11-26',
    )
    expect(fields.hasUnshownParts).toBe(false)
  })

  test('a week start on Sunday matters only to a rule every 2 or more weeks', () => {
    const weekly = (interval: number) =>
      repeatFieldsOf(
        monthly({ freq: 'week', interval, weekStart: 'sunday' }),
        { kind: 'never' },
        '2026-11-26',
      ).hasUnshownParts
    expect(weekly(1)).toBe(false)
    expect(weekly(2)).toBe(true)
  })

  test('a rule with parts the fields cannot show says so', () => {
    const fields = repeatFieldsOf(
      monthly({ freq: 'year', byMonth: [3, 9] }),
      { kind: 'count', count: 4 },
      '2026-11-26',
    )
    expect(fields.hasUnshownParts).toBe(true)
    expect(endOf(fields)).toEqual({ kind: 'count', count: 4 })
  })

  test('the last weekday is offered only in the last seven days of a month', () => {
    expect(effectiveMonthlyOn('lastWeekday', '2026-11-26')).toBe('lastWeekday')
    expect(effectiveMonthlyOn('lastWeekday', '2026-11-19')).toBe('day')
    expect(effectiveMonthlyOn('nthWeekday', '2026-11-30')).toBe('day')
  })

  test("weekdays start from the start's own, and turning the last off goes back to it", () => {
    expect(toggleWeekday(noRepeat, '2026-11-26', 'monday')).toEqual(
      Option.some(['monday', 'thursday']),
    )
    expect(
      toggleWeekday(
        { ...noRepeat, maybeWeekdays: Option.some(['thursday']) },
        '2026-11-26',
        'thursday',
      ),
    ).toEqual(Option.none())
  })

  test('a rule every 1 week opens as Weekly with its days, one every 2 weeks as Every', () => {
    const moTuEvery = (interval: number) =>
      monthly({
        freq: 'week',
        interval,
        byWeekday: [
          { ordinal: null, weekday: 'monday' },
          { ordinal: null, weekday: 'tuesday' },
        ],
      })
    const moTu = moTuEvery(1)
    // NOTE: 1 November 2026 is a Sunday: the series does not start on one of its days.
    const weekly = repeatFieldsOf(moTu, { kind: 'never' }, '2026-11-01')
    expect(weekly.mode).toBe('weekly')
    expect(weekly.hasUnshownParts).toBe(false)
    expect(shownWeekdays(weekly, '2026-11-01')).toEqual(['monday', 'tuesday'])
    expect(repeatOf(weekly, '2026-11-01')).toEqual(moTu)
    expect(repeatOf({ ...weekly, mode: 'every' }, '2026-11-01')).toEqual(moTu)
    expect(
      repeatFieldsOf(moTuEvery(2), { kind: 'never' }, '2026-11-01').mode,
    ).toBe('every')
  })

  test("Weekly is every 1 week on the days picked, whatever Every's fields hold", () => {
    const fields: RepeatFields = {
      ...noRepeat,
      mode: 'weekly',
      interval: '3',
      freq: 'month',
      maybeWeekdays: Option.some(['monday', 'tuesday']),
    }
    expect(repeatOf(fields, '2026-11-26')).toEqual(
      monthly({
        freq: 'week',
        byWeekday: [
          { ordinal: null, weekday: 'monday' },
          { ordinal: null, weekday: 'tuesday' },
        ],
      }),
    )
    expect(
      repeatOf({ ...fields, maybeWeekdays: Option.none() }, '2026-11-26'),
    ).toEqual(monthly({ freq: 'week' }))
  })
})
