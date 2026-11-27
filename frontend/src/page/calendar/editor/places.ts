import { Array, Option } from 'effect'
import { Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as LatestRequest from '../../../domain/latestRequest'
import { type Cases, type PanelReturn } from './cases'
import { FocusLocation, SearchPlaces, WaitForPlacePause } from './command'
import { edit } from './fields'
import { type Model, type Open, PlaceList } from './model'
import { whenOpen } from './panel'

/** Puts the suggestions away; an answer still on its way is dropped. */
export const hidePlaces = (model: Model): PanelReturn =>
  whenOpen(model, open => ({
    model: modifyFields(model, {
      lastPlaceRequest: LatestRequest.next,
      panel: () => modifyFields(open, { places: () => PlaceList.Hidden() }),
    }),
  }))

/** Takes the highlight off the suggestions shown and asks for new ones once typing rests. */
const waitForPlaces = (model: Model): PanelReturn =>
  whenOpen(model, open => {
    const request = LatestRequest.next(model.lastPlaceRequest)
    return {
      model: modifyFields(model, {
        lastPlaceRequest: () => request,
        panel: () =>
          modifyFields(open, {
            places: places =>
              PlaceList.guards.Shown(places)
                ? modifyFields(places, {
                    maybeHighlighted: () => Option.none(),
                  })
                : places,
          }),
      }),
      commands: [WaitForPlacePause({ request })],
    }
  })

/** The location as typed: no longer a picked place, so where it was goes. The suggestions shown stay
 *  until the new ones arrive, none highlighted, and Rust is asked once typing rests. */
const typeLocation = (model: Model, value: string): PanelReturn =>
  whenOpen(model, () =>
    Update.combine(model, [
      stepModel =>
        edit(stepModel, {
          location: () => value,
          maybeLatLon: () => Option.none(),
        }),
      waitForPlaces,
    ]),
  )

/** Asks Rust at once for the suggestions to what is typed. */
const askPlaces = (model: Model, open: Open): PanelReturn => {
  const request = LatestRequest.next(model.lastPlaceRequest)
  return {
    model: modifyFields(model, { lastPlaceRequest: () => request }),
    commands: [SearchPlaces({ query: open.fields.location, request })],
  }
}

/** Shows the suggestions Rust gave, if they answer the latest request. */
const showPlaces = (
  model: Model,
  request: number,
  places: PlaceList,
): PanelReturn =>
  LatestRequest.isLatest(model.lastPlaceRequest, request)
    ? whenOpen(model, open => ({
        model: modifyFields(model, {
          panel: () => modifyFields(open, { places: () => places }),
        }),
      }))
    : { model }

/** Moves the highlight: down from the field onto the first suggestion and on to the last, up back to
 *  the field. Down with no suggestions shown asks for them. */
const moveHighlight = (model: Model, direction: 'down' | 'up'): PanelReturn =>
  whenOpen(model, open =>
    PlaceList.match(open.places, {
      Hidden: () => (direction === 'down' ? askPlaces(model, open) : { model }),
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
                panel: () =>
                  modifyFields(open, {
                    places: () =>
                      modifyFields(shown, {
                        maybeHighlighted: () => maybeHighlighted,
                      }),
                  }),
              }),
            }
          },
        }),
    }),
  )

/** Takes suggestion `index` as the location, where it is with it, and puts the list away with focus
 *  back in the field. */
const choosePlace = (model: Model, index: number): PanelReturn =>
  whenOpen(model, open =>
    PlaceList.guards.Shown(open.places)
      ? Option.match(Array.get(open.places.suggestions, index), {
          onNone: () => ({ model }),
          onSome: ({ place }) =>
            Update.combine(model, [
              stepModel =>
                edit(stepModel, {
                  location: () => place.label,
                  maybeLatLon: () => Option.fromNullishOr(place.latLon),
                }),
              hidePlaces,
              stepModel => ({ model: stepModel, commands: [FocusLocation()] }),
            ]),
        })
      : { model },
  )

/** The location field and the places Rust suggests for it. */
export const placeCases = (model: Model) =>
  ({
    UpdatedLocation: ({ value }) => typeLocation(model, value),
    PressedPlaceArrow: ({ direction }) => moveHighlight(model, direction),
    SelectedPlace: ({ index }) => choosePlace(model, index),
    LeftLocation: () => hidePlaces(model),
    CompletedWaitForPlacePause: ({ request }) =>
      whenOpen(model, open =>
        LatestRequest.isLatest(model.lastPlaceRequest, request)
          ? {
              model,
              commands: [
                SearchPlaces({ query: open.fields.location, request }),
              ],
            }
          : { model },
      ),
    SucceededSearchPlaces: ({ request, suggestions }) =>
      showPlaces(
        model,
        request,
        Array.isReadonlyArrayEmpty(suggestions.suggestions) &&
          !suggestions.offline
          ? PlaceList.Hidden()
          : PlaceList.Shown({
              suggestions: suggestions.suggestions,
              maybeHighlighted: Option.none(),
              maybeNote: Option.liftPredicate(
                'Search is offline.',
                () => suggestions.offline,
              ),
            }),
      ),
    FailedSearchPlaces: ({ request, reason }) =>
      showPlaces(
        model,
        request,
        PlaceList.Shown({
          suggestions: [],
          maybeHighlighted: Option.none(),
          maybeNote: Option.some(reason),
        }),
      ),
    CompletedFocusLocation: () => ({ model }),
  }) satisfies Partial<Cases>
