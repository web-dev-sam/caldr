import { Array, Option, Result } from 'effect'
import { AsyncData, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type GridView } from '../../../backend'
import * as LatestRequest from '../../../domain/latestRequest'
import { LoadClock, LogNavTiming, WaitForNextMinute } from '../command'
import { type Message, OutMessage, type Shortcut } from '../message'
import {
  Gesture,
  GridData,
  type Model,
  type Place,
  ScopePrompt,
  Screen,
} from '../model'
import { today } from '../time'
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
const request = (model: Model, place: Place): UpdateReturn =>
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

/** At `/` with the clock read and the window measured: today, in the day view on a phone-narrow
 *  window and the week view elsewhere. */
const chooseHome = (model: Model): UpdateReturn => {
  if (
    Option.isSome(model.maybePlace) ||
    Screen.guards.Unmeasured(model.screen)
  ) {
    return { model }
  }
  return Option.match(AsyncData.getData(model.clock), {
    onNone: () => ({ model }),
    onSome: clock => ({
      model,
      outMessage: OutMessage.ChoseHome({
        place: {
          view: Screen.guards.Narrow(model.screen) ? 'day' : 'week',
          date: today(clock),
        },
      }),
    }),
  })
}

/** The address changed to `place`, or to `/`. */
export const changedPlace = (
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

/** The clock, the window, the grid's loads, and what moves the calendar: the arrows, Today, the view
 *  switch and the keyboard. */
export const navigationCases = (model: Model) =>
  ({
    // NOTE: the grids are laid out on the home zone's clock, so a new zone (a trip) asks for them again.
    // A failed read is tried again a minute later, so one failure does not stop the clock.
    SettledLoadClock: ({ result }) => {
      const home = chooseHome(
        modifyFields(model, { clock: AsyncData.settle(result) }),
      )
      return Result.match(result, {
        onFailure: () =>
          Update.withOutMessage(
            {
              model: home.model,
              commands: [WaitForNextMinute({ seconds: 0 })],
            },
            home.outMessage,
          ),
        onSuccess: clock => {
          const isNewZone = Option.exists(
            AsyncData.getData(model.clock),
            shown => shown.zone !== clock.zone,
          )
          const settled = isNewZone
            ? refetch(home.model)
            : { model: home.model }
          return Update.withOutMessage(
            {
              model: settled.model,
              commands: [
                WaitForNextMinute({ seconds: Number(clock.now.slice(17, 19)) }),
                ...(settled.commands ?? []),
              ],
            },
            home.outMessage,
          )
        },
      })
    },

    CompletedWaitForNextMinute: () => ({ model, commands: [LoadClock()] }),

    ChangedScreen: ({ isNarrow }) =>
      chooseHome(
        modifyFields(model, {
          screen: () => (isNarrow ? Screen.Narrow() : Screen.Wide()),
        }),
      ),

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

    CompletedScrollToMorning: () => ({ model }),

    ClickedPrevious: () => step(model, -1),

    ClickedNext: () => step(model, 1),

    ClickedToday: () => goToToday(model),

    ClickedView: ({ view }) => switchView(model, view),

    ClickedDay: ({ date }) => request(model, { view: 'day', date }),

    PressedShortcut: ({ shortcut, pressedAt }) =>
      timeNavigation(model, pressedAt, shortcutSteps[shortcut](model)),

    CompletedLogNavTiming: () => ({ model }),
  }) satisfies Partial<Cases>
