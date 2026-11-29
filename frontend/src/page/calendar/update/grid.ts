import { Array, Option } from 'effect'
import { AsyncData, type Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type TimeGrid } from '../../../backend'
import * as LatestRequest from '../../../domain/latestRequest'
import {
  LoadGrid,
  ScrollToActiveHours,
  gridScrollerId,
  monthGridId,
} from '../command'
import { type Message } from '../message'
import { GridData, GridScroll, type Model, type Place } from '../model'
import { addDays, addMonths, monthOf, shownMonth } from '../time'

/** The same place in the address: the same day, or in the month view the same month. */
export const isSamePlace = (left: Place, right: Place): boolean =>
  left.view === right.view &&
  (left.view === 'month'
    ? monthOf(left.date) === monthOf(right.date)
    : left.date === right.date)

/** The same view on the same day. */
export const isSameDay = (left: Place, right: Place): boolean =>
  left.view === right.view && left.date === right.date

/** Whether `grid` is the one `place` shows: of its view, and holding its day (or its month). */
const covers = (grid: TimeGrid, place: Place): boolean =>
  grid.view === place.view &&
  (place.view === 'month'
    ? shownMonth(grid) === monthOf(place.date)
    : grid.days.includes(place.date))

const findGrid = (
  cache: ReadonlyArray<TimeGrid>,
  place: Place,
): Option.Option<TimeGrid> => Array.findLast(cache, grid => covers(grid, place))

/** Whether the grid on screen is `place`'s, read and current. */
export const isShown = (model: Model, place: Place): boolean =>
  AsyncData.isSuccess(model.grid) && covers(model.grid.data, place)

/** Enough for the place on screen and its neighbours, after a switch of view and back. */
const cacheSize = 12

/** Keeps `grid`, in place of an older read of the same days. */
export const remember = (
  cache: ReadonlyArray<TimeGrid>,
  grid: TimeGrid,
): ReadonlyArray<TimeGrid> => [
  ...Array.takeRight(
    Array.filter(
      cache,
      cached => cached.view !== grid.view || cached.days[0] !== grid.days[0],
    ),
    cacheSize - 1,
  ),
  grid,
]

/** The place one day, week or month before (`-1`) or after (`1`) `place`; a month lands on its 1st,
 *  as Rust's arrows do. */
export const stepPlace = (place: Place, direction: -1 | 1): Place => ({
  view: place.view,
  date:
    place.view === 'month'
      ? addMonths(place.date, direction)
      : addDays(place.date, direction * (place.view === 'day' ? 1 : 7)),
})

/** `place` and the places on either side of it, next first: the arrows' likely way. */
export const around = (place: Place): ReadonlyArray<Place> => [
  place,
  stepPlace(place, 1),
  stepPlace(place, -1),
]

/** While a place's grid loads, the grid before it stays on screen. */
export const awaitingGrid = (grid: Model['grid']): Model['grid'] =>
  Option.match(AsyncData.getData(grid), {
    onNone: () => GridData.Loading(),
    onSome: data => GridData.Refreshing({ data }),
  })

/** Asks Rust for the grids of `places` that are neither read nor asked for already. */
export const fetchGrids =
  (places: ReadonlyArray<Place>): Update.Step<Model, Message> =>
  model => {
    const missing = Array.filter(
      places,
      place =>
        Option.isNone(findGrid(model.cache, place)) &&
        !Array.some(model.pendingGrids, asked => isSamePlace(asked, place)),
    )
    return {
      model: modifyFields(model, {
        pendingGrids: pending => [...pending, ...missing],
      }),
      commands: Array.map(missing, place =>
        LoadGrid({ place, generation: model.generation }),
      ),
    }
  }

/** Puts the grid of the place asked for on screen, once it is read. The time grid opens scrolled to
 *  the active hours when it appears (at first, from the month, back from another page); after that
 *  the scroll is the person's. */
export const show = (model: Model): Update.Return<Model, Message> =>
  Option.match(
    Option.flatMap(model.maybePlace, place => findGrid(model.cache, place)),
    {
      onNone: () => ({ model }),
      onSome: grid => {
        const shown = modifyFields(model, {
          grid: () => GridData.Success({ data: grid }),
        })
        if (grid.view === 'month') {
          return {
            model: GridScroll.guards.Away(model.gridScroll)
              ? shown
              : modifyFields(shown, { gridScroll: () => GridScroll.Due() }),
          }
        }
        return GridScroll.guards.Due(model.gridScroll)
          ? {
              model: modifyFields(shown, {
                gridScroll: () => GridScroll.Kept(),
              }),
              commands: [
                ScrollToActiveHours({
                  startMinute: grid.activeHours.startMinute,
                }),
              ],
            }
          : { model: shown }
      },
    },
  )

/** Asks for the place on screen and its neighbours again: a save may have changed any of them. The
 *  grid on screen stays until the fresh one replaces it; answers already on their way are dropped. */
export const refetch = (model: Model): Update.Return<Model, Message> => {
  const cleared = modifyFields(model, {
    generation: LatestRequest.next,
    cache: () => [],
    pendingGrids: () => [],
  })
  return Option.match(model.maybePlace, {
    onNone: () => ({ model: cleared }),
    onSome: place =>
      fetchGrids(around(place))(modifyFields(cleared, { grid: awaitingGrid })),
  })
}

/** The grid on screen, where focus goes once the event it was on is gone. */
export const gridElementId = (model: Model): string =>
  Option.exists(AsyncData.getData(model.grid), grid => grid.view === 'month')
    ? monthGridId
    : gridScrollerId

export const shownDays = (model: Model): number =>
  Option.match(AsyncData.getData(model.grid), {
    onNone: () => 1,
    onSome: grid => grid.days.length,
  })

export const shownFirstDay = (model: Model): Option.Option<string> =>
  Option.flatMap(AsyncData.getData(model.grid), grid => Array.head(grid.days))
