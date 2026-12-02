import { Duration, Effect, Schema } from 'effect'
import { Command } from 'foldkit'
import * as Dom from 'foldkit/dom'

import {
  MapsChoice,
  Place,
  PrecipitationShown,
  loadActiveHours,
  loadBackupStatus,
  loadSettings,
  searchWeatherPlaces,
  setActiveHours,
  setCloseToTray,
  setMaps,
  setPrecipitation,
  setStartAtLogin,
  setWeatherPlace,
} from '../../backend'
import { Message } from './message'
import { TypedHours } from './model'

// COMMAND

/** The active hours fields, which the mouse wheel and the flick columns set too. */
export const activeStartId = 'active-hours-start'
export const activeEndId = 'active-hours-end'

export const LoadSettings = Command.define('LoadSettings', {
  messages: [Message.SettledLoadSettings],
  execute: loadSettings.pipe(
    Effect.result,
    Effect.map(result => Message.SettledLoadSettings({ result })),
  ),
})

export const LoadBackupStatus = Command.define('LoadBackupStatus', {
  messages: [Message.SettledLoadBackupStatus],
  execute: loadBackupStatus.pipe(
    Effect.result,
    Effect.map(result => Message.SettledLoadBackupStatus({ result })),
  ),
})

export const LoadActiveHours = Command.define('LoadActiveHours', {
  messages: [Message.SettledLoadActiveHours],
  execute: loadActiveHours.pipe(
    Effect.result,
    Effect.map(result => Message.SettledLoadActiveHours({ result })),
  ),
})

export const SetActiveHours = Command.define('SetActiveHours', {
  args: { hours: TypedHours },
  messages: [Message.SucceededSetActiveHours, Message.FailedSetActiveHours],
  execute: ({ hours }) =>
    setActiveHours(hours.start, hours.end).pipe(
      Effect.map(kept => Message.SucceededSetActiveHours({ hours: kept })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSetActiveHours({ reason })),
      ),
    ),
})

export const SetCloseToTray = Command.define('SetCloseToTray', {
  args: { isOn: Schema.Boolean },
  messages: [Message.SucceededSetCloseToTray, Message.FailedSetCloseToTray],
  execute: ({ isOn }) =>
    setCloseToTray(isOn).pipe(
      Effect.map(settings => Message.SucceededSetCloseToTray({ settings })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSetCloseToTray({ reason })),
      ),
    ),
})

export const SetStartAtLogin = Command.define('SetStartAtLogin', {
  args: { isOn: Schema.Boolean },
  messages: [Message.SucceededSetStartAtLogin, Message.FailedSetStartAtLogin],
  execute: ({ isOn }) =>
    setStartAtLogin(isOn).pipe(
      Effect.map(settings => Message.SucceededSetStartAtLogin({ settings })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSetStartAtLogin({ reason })),
      ),
    ),
})

export const SetMaps = Command.define('SetMaps', {
  args: { maps: MapsChoice },
  messages: [Message.SucceededSetMaps, Message.FailedSetMaps],
  execute: ({ maps }) =>
    setMaps(maps).pipe(
      Effect.map(settings => Message.SucceededSetMaps({ settings })),
      Effect.catch(reason => Effect.succeed(Message.FailedSetMaps({ reason }))),
    ),
})

/** The weather place field, where focus goes back after a suggestion is clicked. */
export const weatherPlaceInputId = 'weather-place'

/** How long typing in the weather place field rests before Rust is asked for suggestions. */
const weatherPause = Duration.millis(250)

/** Waits for the weather place field to rest; the update asks for suggestions only if `request` is
 *  still the latest change. */
export const WaitForWeatherPause = Command.define('WaitForWeatherPause', {
  args: { request: Schema.Number },
  messages: [Message.CompletedWaitForWeatherPause],
  execute: ({ request }) =>
    Effect.sleep(weatherPause).pipe(
      Effect.as(Message.CompletedWaitForWeatherPause({ request })),
    ),
})

/** Suggestions for the weather place: past places, and search results once Rust searches. */
export const SearchWeatherPlaces = Command.define('SearchWeatherPlaces', {
  args: { query: Schema.String, request: Schema.Number },
  messages: [
    Message.SucceededSearchWeatherPlaces,
    Message.FailedSearchWeatherPlaces,
  ],
  execute: ({ query, request }) =>
    searchWeatherPlaces(query).pipe(
      Effect.map(suggestions =>
        Message.SucceededSearchWeatherPlaces({ request, suggestions }),
      ),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSearchWeatherPlaces({ request, reason })),
      ),
    ),
})

/** Back to the weather place field after a suggestion was clicked. */
export const FocusWeatherPlace = Command.define('FocusWeatherPlace', {
  messages: [Message.CompletedFocusWeatherPlace],
  execute: Dom.focus(`#${weatherPlaceInputId}`).pipe(
    Effect.ignore,
    Effect.as(Message.CompletedFocusWeatherPlace()),
  ),
})

export const SetWeatherPlace = Command.define('SetWeatherPlace', {
  args: { place: Schema.NullOr(Place) },
  messages: [Message.SucceededSetWeatherPlace, Message.FailedSetWeatherPlace],
  execute: ({ place }) =>
    setWeatherPlace(place).pipe(
      Effect.map(settings => Message.SucceededSetWeatherPlace({ settings })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSetWeatherPlace({ reason })),
      ),
    ),
})

export const SetPrecipitation = Command.define('SetPrecipitation', {
  args: { shown: PrecipitationShown },
  messages: [Message.SucceededSetPrecipitation, Message.FailedSetPrecipitation],
  execute: ({ shown }) =>
    setPrecipitation(shown).pipe(
      Effect.map(settings => Message.SucceededSetPrecipitation({ settings })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSetPrecipitation({ reason })),
      ),
    ),
})
