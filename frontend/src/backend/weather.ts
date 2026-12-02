/** The weather: the DWD's forecast for the events on screen, and this device's weather settings. */
import { Schema } from 'effect'

import { commands } from '../generated/bindings'
import {
  OccurrenceWeatherSchema,
  PlaceSuggestionsSchema,
  PrecipitationShownSchema,
  SkySchema,
  WeatherSchema,
} from '../generated/schemas'
import { type GridView, type Place, Settings } from './calendar'
import { call } from './call'

/** The sky as the forecast pictures it. */
export const Sky = SkySchema
export type Sky = typeof Sky.Type

/** The weather over an occurrence's hours: the worst sky, whole °C from lowest to highest (the same
 *  for one hour) of the temperature and of what it feels like, and precipitation as this device shows
 *  it: the highest chance in percent, or the total in tenths of a millimetre; `null` when the
 *  forecast gives none. */
export const Weather = WeatherSchema
export type Weather = typeof Weather.Type
export type Precipitation = NonNullable<Weather['precipitation']>

/** One occurrence's weather, named as the occurrence is. `defaultPlace` is the label of this
 *  device's default place when the forecast is for it, the event having no place with coordinates. */
export const OccurrenceWeather = OccurrenceWeatherSchema
export type OccurrenceWeather = typeof OccurrenceWeather.Type

/** Whether precipitation shows as a chance or an amount. */
export const PrecipitationShown = PrecipitationShownSchema
export type PrecipitationShown = typeof PrecipitationShown.Type

/** The weather of the occurrences shown in the day, week or month around `date` (`YYYY-MM-DD`)
 *  that have any: not over, within the forecast's ten days, at a place with coordinates or the
 *  default place. Rust asks the forecast online; an answer can take seconds, and a place it could not
 *  reach is left out. */
export const gridWeather = (view: GridView, date: string) =>
  call(Schema.Array(OccurrenceWeather), () => commands.gridWeather(view, date))

/** Suggestions for the weather's default place, only places with coordinates. Ask once typing has
 *  paused for 250 ms, as for the location field. */
export const searchWeatherPlaces = (query: string) =>
  call(PlaceSuggestionsSchema, () => commands.searchWeatherPlaces(query))

/** Sets the weather's default place, one picked from the suggestions, or clears it (`null`); Rust
 *  refuses a place without coordinates. Answers every setting. */
export const setWeatherPlace = (place: Place | null) =>
  call(Settings, () => commands.setWeatherPlace(place))

/** Chooses how the event panel shows precipitation. Answers every setting. */
export const setPrecipitation = (shown: PrecipitationShown) =>
  call(Settings, () => commands.setPrecipitation(shown))
