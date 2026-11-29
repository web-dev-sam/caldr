import { Array, Option, Result } from 'effect'
import { AsyncData, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Clock, type GridView } from '../../../backend'
import * as LatestRequest from '../../../domain/latestRequest'
import { LoadClock, LogNavTiming, WaitForNextMinute } from '../command'
import { type Message, OutMessage, type Shortcut } from '../message'
import {
  ClockData,
  Gesture,
  GridData,
  GridScroll,
  type Model,
  type Place,
  ScopePrompt,
} from '../model'
import { secondOf, today } from '../time'
import { type Cases, type UpdateReturn } from './cases'
import { settleCheckOffs } from './checkOff'
import { dismissDropNote, settleDrop } from './drop'
import { newEvent } from './editor'
import { dropElsewhereCheck, settleElsewhere } from './elsewhere'
import {
  around,
  awaitingGrid,
  fetchGrids,
  isSameDay,
  isSamePlace,
  isShown,
  refetch,
  remember,
  show,
  stepPlace,
} from './grid'

/** Shows `place`: from the cache at once when it was read before, else as soon as Rust answers. Its
 *  neighbours are asked for behind it. A gesture under way stops, and so does a question about one;
 *  a drop's refusal goes.
 */
const goTo = (model: Model, place: Place): Update.Return<Model, Message> =>
  Update.combine(
    modifyFields(model, {
      maybePlace: () => Option.some(place),
      grid: awaitingGrid,
      maybeNavTiming: () => Option.none(),
      gesture: () => Gesture.Idle(),
      dropNote: dismissDropNote,
      scopePrompt: () => ScopePrompt.None(),
      maybeFailure: () => Option.none(),
    }),
    [show, fetchGrids(around(place))],
  )

/** Goes to `place` and the address follows (`RequestedPlace`), so a press that comes before the new
 *  address steps from the place already asked for. The place already there asks for nothing. */
export const request = (model: Model, place: Place): UpdateReturn =>
  Option.exists(model.maybePlace, current => isSamePlace(current, place))
    ? { model }
    : Update.withOutMessage(
        goTo(model, place),
        OutMessage.RequestedPlace({ place }),
      )

/** The day, week or month before (`-1`) or after (`1`) the place asked for. */
export const step = (model: Model, direction: -1 | 1): UpdateReturn =>
  Option.match(model.maybePlace, {
    onNone: () => ({ model }),
    onSome: place => request(model, stepPlace(place, direction)),
  })

const switchView = (model: Model, view: GridView): UpdateReturn =>
  Option.match(model.maybePlace, {
    onNone: () => ({ model }),
    onSome: place => request(model, { view, date: place.date }),
  })

/** Today, in the view shown. When today is in the days on screen nothing moves: the place becomes
 *  today without a step in the history (`ReplacedPlace`), so the view switch then lands on it. */
const goToToday = (model: Model): UpdateReturn =>
  Option.match(AsyncData.getData(model.clock), {
    onNone: () => ({ model }),
    onSome: clock => {
      const place: Place = {
        view: Option.match(model.maybePlace, {
          onNone: () => 'week',
          onSome: current => current.view,
        }),
        date: today(clock),
      }
      if (
        !isShown(model, place) ||
        Option.exists(model.maybePlace, current => isSameDay(current, place))
      ) {
        return request(model, place)
      }
      return {
        model: modifyFields(model, { maybePlace: () => Option.some(place) }),
        outMessage: OutMessage.ReplacedPlace({ place }),
      }
    },
  })

const shortcutSteps: Readonly<
  Record<Shortcut, (model: Model) => UpdateReturn>
> = {
  previous: model => step(model, -1),
  next: model => step(model, 1),
  today: goToToday,
  day: model => switchView(model, 'day'),
  week: model => switchView(model, 'week'),
  month: model => switchView(model, 'month'),
  newEvent,
}

/** Dev builds time a key press that moves the calendar, until its grid has painted (`LogNavTiming`). */
const timeNavigation = (
  before: Model,
  pressedAt: number,
  pressed: UpdateReturn,
): UpdateReturn => {
  const { maybePlace } = pressed.model
  if (
    !import.meta.env.DEV ||
    Option.makeEquivalence(isSameDay)(before.maybePlace, maybePlace)
  ) {
    return pressed
  }
  return Option.match(maybePlace, {
    onNone: () => pressed,
    onSome: place => {
      const timed = logTimingIfShown(
        modifyFields(pressed.model, {
          maybeNavTiming: () =>
            Option.some({
              pressedAt,
              place,
              isCacheHit: isShown(pressed.model, place),
            }),
        }),
      )
      return Update.withOutMessage(
        {
          model: timed.model,
          commands: [...(pressed.commands ?? []), ...(timed.commands ?? [])],
        },
        pressed.outMessage,
      )
    },
  })
}

/** Dev builds: logs the timed key press once its place's grid is on screen. A release build has the
 *  condition as `false`, so the log and its Command fall out of the bundle. */
const logTimingIfShown = (model: Model): Update.Return<Model, Message> =>
  import.meta.env.DEV
    ? Option.match(
        Option.filter(model.maybeNavTiming, timing =>
          isShown(model, timing.place),
        ),
        {
          onNone: () => ({ model }),
          onSome: timing => ({
            model: modifyFields(model, {
              maybeNavTiming: () => Option.none(),
            }),
            commands: [LogNavTiming(timing)],
          }),
        },
      )
    : { model }

/** At `/` with the clock read: today, in the week view. */
const chooseHome = (model: Model): UpdateReturn =>
  Option.isSome(model.maybePlace)
    ? { model }
    : Option.match(AsyncData.getData(model.clock), {
        onNone: () => ({ model }),
        onSome: clock => ({
          model,
          outMessage: OutMessage.ChoseHome({
            place: { view: 'week', date: today(clock) },
          }),
        }),
      })

/** The address changed to `place`, or to `/`. */
export const showPlace = (
  model: Model,
  maybePlace: Option.Option<Place>,
): UpdateReturn =>
  Option.match(maybePlace, {
    onNone: () =>
      chooseHome(modifyFields(model, { maybePlace: () => Option.none() })),
    onSome: place =>
      Option.exists(model.maybePlace, current => isSamePlace(current, place))
        ? { model }
        : goTo(model, place),
  })

/** Shows `clock`. The grids are laid out on the home zone's clock, so a new zone (a trip) asks for
 *  them again. */
const showClock = (model: Model, clock: Clock): UpdateReturn => {
  const home = chooseHome(
    modifyFields(model, { clock: () => ClockData.Success({ data: clock }) }),
  )
  const isNewZone = Option.exists(
    AsyncData.getData(model.clock),
    shown => shown.zone !== clock.zone,
  )
  return Update.withOutMessage(
    isNewZone ? refetch(home.model) : { model: home.model },
    home.outMessage,
  )
}

/** The clock, the window, the grid's loads, and what moves the calendar: the arrows, Today, the view
 *  switch and the keyboard. */
export const navigationCases = (model: Model) =>
  ({
    // NOTE: every answer arms the next minute's wait, a failed or stale one too, so the clock never
    // stops; a failed read is tried again a minute later. An answer to a read made before a zone
    // change was heard is stale: it would bring the old zone back.
    SettledLoadClock: ({ request, result }) => {
      const nextMinute = WaitForNextMinute({
        seconds: Result.match(result, {
          onFailure: () => 0,
          onSuccess: clock => secondOf(clock.now),
        }),
      })
      if (!LatestRequest.isLatest(model.clockRequest, request)) {
        return { model, commands: [nextMinute] }
      }
      return Result.match(result, {
        onFailure: () => {
          const home = chooseHome(
            modifyFields(model, { clock: AsyncData.settle(result) }),
          )
          return Update.withOutMessage(
            { model: home.model, commands: [nextMinute] },
            home.outMessage,
          )
        },
        onSuccess: clock => {
          const shown = showClock(model, clock)
          return Update.withOutMessage(
            {
              model: shown.model,
              commands: [nextMinute, ...(shown.commands ?? [])],
            },
            shown.outMessage,
          )
        },
      })
    },

    CompletedWaitForNextMinute: () => {
      const request = LatestRequest.next(model.clockRequest)
      return {
        model: modifyFields(model, { clockRequest: () => request }),
        commands: [LoadClock({ request })],
      }
    },

    // NOTE: the minute's wait already runs; this answer arms no second one. A read still on its way
    // becomes stale.
    ChangedZone: ({ clock }) =>
      showClock(
        modifyFields(model, { clockRequest: LatestRequest.next }),
        clock,
      ),

    ChangedScreen: ({ screen }) => ({
      model: modifyFields(model, { screen: () => screen }),
    }),

    MeasuredMonthLines: ({ lines }) =>
      Option.contains(model.maybeMonthLines, lines)
        ? { model }
        : {
            model: modifyFields(model, {
              maybeMonthLines: () => Option.some(lines),
            }),
          },

    // NOTE: an answer asked for before the latest save may be stale, so it is dropped; the save asked
    // again. One for a place left since still fills the cache.
    SettledLoadGrid: ({ place, generation, result }) => {
      if (!LatestRequest.isLatest(model.generation, generation)) {
        return { model }
      }
      const settled = modifyFields(model, {
        pendingGrids: pending =>
          Array.filter(pending, asked => !isSamePlace(asked, place)),
      })
      return Result.match(result, {
        onFailure: error => {
          const dropped = dropElsewhereCheck(settled, place)
          return {
            model: Option.exists(
              model.maybePlace,
              current =>
                isSamePlace(current, place) && !isShown(model, current),
            )
              ? modifyFields(dropped, {
                  grid: () => GridData.Failure({ error }),
                  // NOTE: the refusal takes the grid's place, so the grid that replaces it is
                  // built afresh and opens at the active hours again.
                  gridScroll: scroll =>
                    GridScroll.guards.Away(scroll) ? scroll : GridScroll.Due(),
                })
              : dropped,
          }
        },
        onSuccess: grid =>
          Update.combine(
            modifyFields(settled, { cache: cache => remember(cache, grid) }),
            [
              show,
              logTimingIfShown,
              settleDrop(place, generation),
              settleCheckOffs(place, generation),
              settleElsewhere(place, grid),
            ],
          ),
      })
    },

    ClickedRetryLoadGrid: () =>
      Option.match(model.maybePlace, {
        onNone: () => ({ model }),
        onSome: place =>
          fetchGrids(around(place))(
            modifyFields(model, { grid: awaitingGrid }),
          ),
      }),

    CompletedScrollToActiveHours: () => ({ model }),

    ClickedPrevious: () => step(model, -1),

    ClickedNext: () => step(model, 1),

    ClickedToday: () => goToToday(model),

    SelectedView: ({ view }) => switchView(model, view),

    ClickedDayNumber: ({ date }) => request(model, { view: 'day', date }),

    PressedShortcut: ({ shortcut, pressedAt }) =>
      timeNavigation(model, pressedAt, shortcutSteps[shortcut](model)),

    CompletedLogNavTiming: () => ({ model }),
  }) satisfies Partial<Cases>
