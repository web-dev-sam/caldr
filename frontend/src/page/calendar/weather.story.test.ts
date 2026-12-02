import { Result } from 'effect'
import { given, message, model, story } from 'foldkit/story'
import { describe, expect, test } from 'vitest'

import { type OccurrenceWeather } from '../../backend'
import { dentist, week, weekShown } from './fixture'
import { Message } from './message'
import { GridData, type Model } from './model'
import { update } from './update'

const asked = { view: 'week', date: '2026-11-26', generation: 0 } as const

const rainy: OccurrenceWeather = {
  eventId: dentist.eventId,
  key: dentist.key,
  weather: {
    sky: 'rain',
    temperature: { low: 5, high: 5, average: 5 },
    feelsLike: { low: 2, high: 2, average: 2 },
    precipitation: { kind: 'chance', percent: 80 },
  },
  defaultPlace: null,
}

const sunny: OccurrenceWeather = {
  ...rainy,
  weather: { ...rainy.weather, sky: 'clearDay' },
}

describe('the weather of the grid on screen', () => {
  test('lands for the place and the save it was asked for', () => {
    story(
      update,
      given(weekShown),
      message(
        Message.SettledLoadWeather({ asked, result: Result.succeed([rainy]) }),
      ),
      model((shown: Model) => expect(shown.weather).toEqual([rainy])),
    )
  })

  test('an answer for another place, an earlier save or a grid still loading is dropped', () => {
    story(
      update,
      given({ ...weekShown, weather: [sunny] }),
      message(
        Message.SettledLoadWeather({
          asked: { ...asked, date: '2026-12-03' },
          result: Result.succeed([rainy]),
        }),
      ),
      message(
        Message.SettledLoadWeather({
          asked: { ...asked, generation: -1 },
          result: Result.succeed([rainy]),
        }),
      ),
      model((shown: Model) => expect(shown.weather).toEqual([sunny])),
    )
    story(
      update,
      given({
        ...weekShown,
        grid: GridData.Refreshing({ data: week }),
      }),
      message(
        Message.SettledLoadWeather({ asked, result: Result.succeed([rainy]) }),
      ),
      model((shown: Model) => expect(shown.weather).toEqual([])),
    )
  })

  test('a failed read keeps the weather shown', () => {
    story(
      update,
      given({ ...weekShown, weather: [sunny] }),
      message(
        Message.SettledLoadWeather({ asked, result: Result.fail('offline') }),
      ),
      model((shown: Model) => expect(shown.weather).toEqual([sunny])),
    )
  })
})
