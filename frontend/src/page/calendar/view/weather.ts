import { Match } from 'effect'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import {
  Cloud,
  CloudFog,
  CloudHail,
  CloudLightning,
  CloudMoon,
  CloudRain,
  CloudSnow,
  CloudSun,
  type IconNode,
  Moon,
  Snowflake,
  Sun,
  Wind,
} from 'lucide'

import { icon } from '@/lib/icons'

import { type Precipitation, type Sky, type Weather } from '../../../backend'

// VIEW

const skies: Readonly<Record<Sky, Readonly<{ icon: IconNode; name: string }>>> =
  {
    clearDay: { icon: Sun, name: 'Clear' },
    clearNight: { icon: Moon, name: 'Clear' },
    partlyCloudyDay: { icon: CloudSun, name: 'Partly cloudy' },
    partlyCloudyNight: { icon: CloudMoon, name: 'Partly cloudy' },
    cloudy: { icon: Cloud, name: 'Cloudy' },
    fog: { icon: CloudFog, name: 'Fog' },
    wind: { icon: Wind, name: 'Windy' },
    rain: { icon: CloudRain, name: 'Rain' },
    sleet: { icon: CloudSnow, name: 'Sleet' },
    snow: { icon: Snowflake, name: 'Snow' },
    hail: { icon: CloudHail, name: 'Hail' },
    thunderstorm: { icon: CloudLightning, name: 'Thunderstorm' },
  }

/** The sky's icon; nothing for a forecast without a sky. */
export const skyIconView = <M>(
  weather: Weather,
  className: string,
  h: HtmlBuilder<M>,
): Html =>
  weather.sky === null ? h.empty : icon(h, skies[weather.sky].icon, className)

/** "Rain", or nothing for a forecast without a sky. */
export const skyName = (weather: Weather): string =>
  weather.sky === null ? '' : skies[weather.sky].name

/** "5 °C", or "3-8 °C" over hours that differ; "-3–1 °C" with an en dash where a value is below zero,
 *  so the range never reads as a minus. */
export const degreesText = ({ low, high }: Weather['temperature']): string =>
  low === high
    ? `${low} °C`
    : `${low}${low < 0 || high < 0 ? '–' : '-'}${high} °C`

/** "80%" for a chance, "1.2 mm" for an amount. */
export const precipitationText = (precipitation: Precipitation): string =>
  Match.value(precipitation).pipe(
    Match.discriminatorsExhaustive('kind')({
      chance: ({ percent }) => `${percent}%`,
      amount: ({ tenthsOfMm }) => `${(tenthsOfMm / 10).toFixed(1)} mm`,
    }),
  )

/** The weather in a few words, for a screen reader's name of an event: "rain, 5°". */
export const weatherLabel = (weather: Weather): string =>
  [skyName(weather).toLowerCase(), degreesText(weather.temperature)]
    .filter(part => part !== '')
    .join(', ')
