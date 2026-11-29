import { Option } from 'effect'
import { describe, expect, test } from 'vitest'

import { stepClockTime, stepMinuteCount } from './wheelStep'

const down = { direction: 1, isHour: false } as const
const up = { direction: -1, isHour: false } as const
const hourDown = { direction: 1, isHour: true } as const
const hourUp = { direction: -1, isHour: true } as const

describe('stepClockTime', () => {
  test('a notch moves to the next multiple of the grain that way; Shift moves an hour and keeps the minutes', () => {
    expect(stepClockTime('09:00', down, 10)).toEqual(Option.some('09:10'))
    expect(stepClockTime('09:05', down, 10)).toEqual(Option.some('09:10'))
    expect(stepClockTime('09:05', up, 10)).toEqual(Option.some('09:00'))
    expect(stepClockTime('9:50', down, 10)).toEqual(Option.some('10:00'))
    expect(stepClockTime('08:00', up, 15)).toEqual(Option.some('07:45'))
    expect(stepClockTime('09:05', hourDown, 10)).toEqual(Option.some('10:05'))
    expect(stepClockTime(' 09:05 ', hourUp, 10)).toEqual(Option.some('08:05'))
  })

  test('stops at either end of the day', () => {
    expect(stepClockTime('00:00', up, 10)).toEqual(Option.none())
    expect(stepClockTime('23:50', down, 10)).toEqual(Option.none())
    expect(stepClockTime('23:45', down, 15)).toEqual(Option.none())
    expect(stepClockTime('23:30', hourDown, 10)).toEqual(Option.none())
    expect(stepClockTime('00:30', hourUp, 10)).toEqual(Option.none())
  })

  test('text that is no time has no step', () => {
    expect(stepClockTime('', down, 10)).toEqual(Option.none())
    expect(stepClockTime('9', down, 10)).toEqual(Option.none())
    expect(stepClockTime('24:00', up, 10)).toEqual(Option.none())
    expect(stepClockTime('09:60', up, 10)).toEqual(Option.none())
  })
})

describe('stepMinuteCount', () => {
  test('a notch moves to the next 10 minutes that way; Shift adds or takes an hour', () => {
    expect(stepMinuteCount('20', down, 10)).toEqual(Option.some('30'))
    expect(stepMinuteCount('25', up, 10)).toEqual(Option.some('20'))
    expect(stepMinuteCount('25', hourDown, 10)).toEqual(Option.some('85'))
  })

  test('stops below the least it allows', () => {
    expect(stepMinuteCount('10', up, 10)).toEqual(Option.none())
    expect(stepMinuteCount('10', up, 0)).toEqual(Option.some('0'))
    expect(stepMinuteCount('50', hourUp, 0)).toEqual(Option.none())
  })

  test('text that is no whole number has no step', () => {
    expect(stepMinuteCount('', down, 0)).toEqual(Option.none())
    expect(stepMinuteCount('1.5', down, 0)).toEqual(Option.none())
  })
})
