import { Effect } from 'effect'
import { afterEach, describe, expect, test } from 'vitest'

import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'

import {
  gridWeather,
  searchWeatherPlaces,
  setPrecipitation,
  setWeatherPlace,
} from './weather'

afterEach(() => {
  clearMocks()
})

const settings = {
  closeToTray: true,
  startAtLogin: false,
  maps: 'system',
  systemMaps: 'openStreetMap',
  desktop: true,
  weatherPlace: { label: 'Berlin', latLon: { lat: 52.52, lon: 13.405 } },
  precipitation: 'amount',
}

describe('weather backend', () => {
  test("the grid's weather decodes, both kinds of precipitation", async () => {
    const answer = [
      {
        eventId: '00000000-0000-4000-8000-000000000001',
        key: '2026-12-04T13:00:00',
        weather: {
          sky: 'rain',
          temperature: { low: 4, high: 6, average: 5 },
          feelsLike: { low: 1, high: 3, average: 2 },
          precipitation: { kind: 'chance', percent: 80 },
        },
        defaultPlace: null,
      },
      {
        eventId: '00000000-0000-4000-8000-000000000002',
        key: '2026-12-05',
        weather: {
          sky: null,
          temperature: { low: 2, high: 2, average: 2 },
          feelsLike: { low: 2, high: 2, average: 2 },
          precipitation: { kind: 'amount', tenthsOfMm: 12 },
        },
        defaultPlace: 'Berlin',
      },
    ]
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return answer
    })
    await expect(
      Effect.runPromise(gridWeather('week', '2026-12-02')),
    ).resolves.toEqual(answer)
    expect(sent).toEqual([
      ['grid_weather', { view: 'week', date: '2026-12-02' }],
    ])
  })

  test('the weather settings are sent as chosen, and a place without coordinates is refused in words', async () => {
    const sent: Array<unknown> = []
    mockIPC((command, args) => {
      sent.push([command, args])
      return command === 'search_weather_places'
        ? { suggestions: [], offline: true }
        : settings
    })
    await expect(
      Effect.runPromise(setWeatherPlace(settings.weatherPlace)),
    ).resolves.toEqual(settings)
    await Effect.runPromise(setWeatherPlace(null))
    await Effect.runPromise(setPrecipitation('chance'))
    await expect(
      Effect.runPromise(searchWeatherPlaces('ber')),
    ).resolves.toEqual({ suggestions: [], offline: true })
    expect(sent).toEqual([
      ['set_weather_place', { place: settings.weatherPlace }],
      ['set_weather_place', { place: null }],
      ['set_precipitation', { shown: 'chance' }],
      ['search_weather_places', { query: 'ber' }],
    ])
    mockIPC(() => {
      throw { kind: 'placeWithoutCoordinates' }
    })
    await expect(
      Effect.runPromise(
        Effect.flip(setWeatherPlace({ label: 'Home', latLon: null })),
      ),
    ).resolves.toBe(
      'Pick the place from the suggestions: it needs a spot on the map.',
    )
  })
})
