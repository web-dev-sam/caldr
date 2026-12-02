import { Array, Option } from 'effect'
import { Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Place, type PrecipitationShown } from '../../backend'
import * as LatestRequest from '../../domain/latestRequest'
import {
  FocusWeatherPlace,
  SearchWeatherPlaces,
  SetPrecipitation,
  SetWeatherPlace,
  WaitForWeatherPause,
} from './command'
import { Message } from './message'
import {
  type Model,
  PrecipitationChange,
  SettingsData,
  WeatherPlaceChange,
  WeatherPlaces,
} from './model'

type UpdateReturn = Update.Return<Model, Message>

/** A handler for each Message, as `Message.match` takes them; the weather's are handled here and put
 *  together with the rest in `update`. */
export type Cases = {
  readonly [Tag in Message['_tag']]: (
    message: Extract<Message, { readonly _tag: Tag }>,
  ) => UpdateReturn
}

/** Puts the suggestions away; an answer still on its way is dropped. */
const hidePlaces = (model: Model): Model =>
  modifyFields(model, {
    lastWeatherRequest: LatestRequest.next,
    weatherPlaces: () => WeatherPlaces.Hidden(),
  })

/** The field as typed: the suggestions shown stay until the new ones arrive, none highlighted, and
 *  Rust is asked once typing rests. */
const typeQuery = (model: Model, value: string): UpdateReturn => {
  const request = LatestRequest.next(model.lastWeatherRequest)
  return {
    model: modifyFields(model, {
      weatherQuery: () => value,
      lastWeatherRequest: () => request,
      weatherPlaces: places =>
        WeatherPlaces.guards.Shown(places)
          ? modifyFields(places, { maybeHighlighted: () => Option.none() })
          : places,
    }),
    commands: [WaitForWeatherPause({ request })],
  }
}

/** Asks Rust at once for the suggestions to what is typed. */
const askPlaces = (model: Model): UpdateReturn => {
  const request = LatestRequest.next(model.lastWeatherRequest)
  return {
    model: modifyFields(model, { lastWeatherRequest: () => request }),
    commands: [SearchWeatherPlaces({ query: model.weatherQuery, request })],
  }
}

/** Shows the suggestions Rust gave, if they answer the latest request. */
const showPlaces = (
  model: Model,
  request: number,
  places: WeatherPlaces,
): UpdateReturn =>
  LatestRequest.isLatest(model.lastWeatherRequest, request)
    ? { model: modifyFields(model, { weatherPlaces: () => places }) }
    : { model }

/** Moves the highlight: down from the field onto the first suggestion and on to the last, up back to
 *  the field. Down with no suggestions shown asks for them. */
const moveHighlight = (model: Model, direction: 'down' | 'up'): UpdateReturn =>
  WeatherPlaces.match(model.weatherPlaces, {
    Hidden: () => (direction === 'down' ? askPlaces(model) : { model }),
    Shown: shown =>
      Array.match(shown.suggestions, {
        onEmpty: () => ({ model }),
        onNonEmpty: suggestions => {
          const maybeHighlighted: Option.Option<number> =
            direction === 'down'
              ? Option.some(
                  Option.match(shown.maybeHighlighted, {
                    onNone: () => 0,
                    onSome: index =>
                      Math.min(index + 1, suggestions.length - 1),
                  }),
                )
              : Option.flatMap(shown.maybeHighlighted, index =>
                  Option.liftPredicate(index - 1, previous => previous >= 0),
                )
          return {
            model: modifyFields(model, {
              weatherPlaces: () =>
                modifyFields(shown, {
                  maybeHighlighted: () => maybeHighlighted,
                }),
            }),
          }
        },
      }),
  })

/** Sets suggestion `index` as the weather place: the list goes away, the field empties and keeps the
 *  focus. */
const choosePlace = (model: Model, index: number): UpdateReturn =>
  WeatherPlaces.guards.Shown(model.weatherPlaces)
    ? Option.match(Array.get(model.weatherPlaces.suggestions, index), {
        onNone: () => ({ model }),
        onSome: ({ place }) =>
          Update.combine(model, [
            stepModel => ({
              model: modifyFields(hidePlaces(stepModel), {
                weatherQuery: () => '',
              }),
            }),
            stepModel => changePlace(stepModel, place),
            stepModel => ({
              model: stepModel,
              commands: [FocusWeatherPlace()],
            }),
          ]),
      })
    : { model }

/** The place goes to Rust, or waits for the answer to the one already sent. */
const changePlace = (model: Model, place: Place | null): UpdateReturn => {
  const change = model.weatherPlaceChange
  return WeatherPlaceChange.guards.Saving(change)
    ? {
        model: modifyFields(model, {
          weatherPlaceChange: () =>
            WeatherPlaceChange.Saving({
              place: change.place,
              maybeNext: Option.some(place),
            }),
        }),
      }
    : savePlace(model, place)
}

/** Sends `place` to Rust, the only weather place request in flight. */
const savePlace = (model: Model, place: Place | null): UpdateReturn => ({
  model: modifyFields(model, {
    weatherPlaceChange: () =>
      WeatherPlaceChange.Saving({ place, maybeNext: Option.none() }),
  }),
  commands: [SetWeatherPlace({ place })],
})

/** After an answer: the place picked while it was on its way is sent, otherwise `answered` stands. */
const sendNextPlace = (
  answered: Model,
  saving: WeatherPlaceChange,
): UpdateReturn =>
  Option.match(
    WeatherPlaceChange.guards.Saving(saving) ? saving.maybeNext : Option.none(),
    {
      onNone: () => ({ model: answered }),
      onSome: next => savePlace(answered, next),
    },
  )

/** Sends `shown` to Rust, the only precipitation request in flight. */
const savePrecipitation = (
  model: Model,
  shown: PrecipitationShown,
): UpdateReturn => ({
  model: modifyFields(model, {
    precipitation: () =>
      PrecipitationChange.Saving({ shown, maybeNext: Option.none() }),
  }),
  commands: [SetPrecipitation({ shown })],
})

/** After an answer: the choice that waited for it is sent, otherwise `answered` stands. */
const sendNextPrecipitation = (
  answered: Model,
  saving: PrecipitationChange,
): UpdateReturn =>
  Option.match(
    PrecipitationChange.guards.Saving(saving)
      ? saving.maybeNext
      : Option.none(),
    {
      onNone: () => ({ model: answered }),
      onSome: next => savePrecipitation(answered, next),
    },
  )

/** The weather's default place, its suggestions, and how precipitation shows. */
export const weatherCases = (model: Model) =>
  ({
    UpdatedWeatherQuery: ({ value }) => typeQuery(model, value),

    CompletedWaitForWeatherPause: ({ request }) =>
      LatestRequest.isLatest(model.lastWeatherRequest, request)
        ? {
            model,
            commands: [
              SearchWeatherPlaces({ query: model.weatherQuery, request }),
            ],
          }
        : { model },

    SucceededSearchWeatherPlaces: ({ request, suggestions }) =>
      showPlaces(
        model,
        request,
        Array.isReadonlyArrayEmpty(suggestions.suggestions) &&
          !suggestions.offline
          ? WeatherPlaces.Hidden()
          : WeatherPlaces.Shown({
              suggestions: suggestions.suggestions,
              maybeHighlighted: Option.none(),
              maybeNote: Option.liftPredicate(
                'Search is offline: only past places.',
                () => suggestions.offline,
              ),
            }),
      ),

    FailedSearchWeatherPlaces: ({ request, reason }) =>
      showPlaces(
        model,
        request,
        WeatherPlaces.Shown({
          suggestions: [],
          maybeHighlighted: Option.none(),
          maybeNote: Option.some(reason),
        }),
      ),

    PressedWeatherArrow: ({ direction }) => moveHighlight(model, direction),
    PressedWeatherEscape: () => ({ model: hidePlaces(model) }),
    LeftWeatherPlace: () => ({ model: hidePlaces(model) }),
    SelectedWeatherPlace: ({ index }) => choosePlace(model, index),
    CompletedFocusWeatherPlace: () => ({ model }),

    ClickedClearWeatherPlace: () =>
      Update.combine(model, [
        stepModel => changePlace(stepModel, null),
        stepModel => ({ model: stepModel, commands: [FocusWeatherPlace()] }),
      ]),

    SucceededSetWeatherPlace: ({ settings }) =>
      sendNextPlace(
        modifyFields(model, {
          settings: () => SettingsData.Success({ data: settings }),
          weatherPlaceChange: () => WeatherPlaceChange.Idle(),
        }),
        model.weatherPlaceChange,
      ),

    // NOTE: a newer pick waiting replaces the refused one, so it is sent instead of showing why.
    FailedSetWeatherPlace: ({ reason }) =>
      sendNextPlace(
        modifyFields(model, {
          weatherPlaceChange: () => WeatherPlaceChange.Failed({ reason }),
        }),
        model.weatherPlaceChange,
      ),

    SelectedPrecipitation: ({ shown }) => {
      const change = model.precipitation
      return PrecipitationChange.guards.Saving(change)
        ? {
            model: modifyFields(model, {
              precipitation: () =>
                PrecipitationChange.Saving({
                  shown: change.shown,
                  maybeNext: Option.some(shown),
                }),
            }),
          }
        : savePrecipitation(model, shown)
    },

    SucceededSetPrecipitation: ({ settings }) =>
      sendNextPrecipitation(
        modifyFields(model, {
          settings: () => SettingsData.Success({ data: settings }),
          precipitation: () => PrecipitationChange.Idle(),
        }),
        model.precipitation,
      ),

    FailedSetPrecipitation: ({ reason }) =>
      sendNextPrecipitation(
        modifyFields(model, {
          precipitation: () => PrecipitationChange.Failed({ reason }),
        }),
        model.precipitation,
      ),
  }) satisfies Partial<Cases>
