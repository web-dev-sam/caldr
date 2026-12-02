import { Option } from 'effect'
import {
  Command,
  click,
  expect,
  given,
  role,
  scene,
  text,
  withViewInputs,
  within,
} from 'foldkit/scene'
import { describe, test } from 'vitest'

import { type OccurrenceWeather } from '../../backend'
import * as Editor from './editor'
import { FocusTitle } from './editor/command'
import { dentist, holiday, weekShown } from './fixture'
import { type Model } from './model'
import { update } from './update'
import { view as pageView } from './view'

const view = withViewInputs(pageView, {
  settingsHref: '/settings',
  transferHref: '/import',
  devicesHref: '/devices',
  maybeSync: Option.none(),
})()

const rainyDentist: OccurrenceWeather = {
  eventId: dentist.eventId,
  key: dentist.key,
  weather: {
    sky: 'rain',
    temperature: { low: 4, high: 6, average: 5 },
    feelsLike: { low: -1, high: 3, average: 0 },
    precipitation: { kind: 'chance', percent: 80 },
  },
  defaultPlace: null,
}

const withWeather = (...weather: ReadonlyArray<OccurrenceWeather>): Model => ({
  ...weekShown,
  weather,
})

const weatherSection = role('region', { name: 'Weather' })

describe('the weather', () => {
  test("an event's name says its weather, and its icon sits in the gutter", () => {
    scene(
      { update, view },
      given(
        withWeather(rainyDentist, {
          ...rainyDentist,
          eventId: holiday.eventId,
          key: holiday.key,
          weather: { ...rainyDentist.weather, sky: 'snow' },
        }),
      ),
      expect(
        role('button', { name: 'Dentist, 09:00–09:30, rain, 4-6 °C' }),
      ).toHaveClass('pl-6'),
      expect(
        within(
          role('button', { name: 'Holiday, all day, snow, 4-6 °C' }),
          text('5'),
        ),
      ).toExist(),
    )
  })

  test('a block too short for the temperature under its icon shows the icon alone', () => {
    scene(
      { update, view },
      given(withWeather(rainyDentist)),
      expect(text('5')).not.toExist(),
    )
  })

  test('an event without weather keeps its name and no gutter', () => {
    scene(
      { update, view },
      given(weekShown),
      expect(role('button', { name: 'Dentist, 09:00–09:30' })).not.toHaveClass(
        'pl-6',
      ),
    )
  })

  test('the panel shows the forecast above the location, and names the default place it is for', () => {
    scene(
      { update, view },
      given(withWeather({ ...rainyDentist, defaultPlace: 'Berlin' })),
      click(role('button', { name: 'Dentist, 09:00–09:30, rain, 4-6 °C' })),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      expect(weatherSection).toExist(),
      expect(within(weatherSection, text('Rain'))).toExist(),
      expect(within(weatherSection, text('4-6 °C'))).toExist(),
      expect(within(weatherSection, text('-1–3 °C'))).toExist(),
      expect(within(weatherSection, text('80%'))).toExist(),
      expect(within(weatherSection, text('at Berlin'))).toExist(),
    )
  })

  test('the panel shows an amount in millimetres when the settings choose it', () => {
    scene(
      { update, view },
      given(
        withWeather({
          ...rainyDentist,
          weather: {
            ...rainyDentist.weather,
            precipitation: { kind: 'amount', tenthsOfMm: 12 },
          },
        }),
      ),
      click(role('button', { name: 'Dentist, 09:00–09:30, rain, 4-6 °C' })),
      Command.resolve(FocusTitle, Editor.Message.CompletedFocusTitle()),
      expect(within(weatherSection, text('1.2 mm'))).toExist(),
    )
  })
})
