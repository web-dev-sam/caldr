import { Array, Option, Result } from 'effect'
import { AsyncData, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Clock, type GridView, type TimeGrid } from '../../backend'
import {
  AddType,
  CheckWindowFocus,
  FocusDrawerControl,
  FocusRenameInput,
  FocusTypeControl,
  ListTypes,
  LoadClock,
  LoadGrid,
  LocateSlot,
  LogNavTiming,
  MeasureScreen,
  RecolorType,
  RenameType,
  ScrollToMorning,
  WaitForNextMinute,
  colorButtonId,
  drawerButtonId,
  drawerCloseId,
  gridScrollerId,
  monthGridId,
  nameButtonId,
  newEventButtonId,
} from './command'
import * as Editor from './editor'
import { Message, OutMessage, type Shortcut } from './message'
import {
  Adding,
  ClockData,
  Drawer,
  Editing,
  GridData,
  type Model,
  type Place,
  Recoloring,
  RenameTrigger,
  Renaming,
  Screen,
  TypesData,
} from './model'
import {
  addDays,
  addMonths,
  clockTime,
  minuteOf,
  minutesPerDay,
  monthOf,
  shownMonth,
  today,
} from './time'

export type UpdateReturn = Update.ReturnWithOutMessage<
  Model,
  Message,
  OutMessage
>

// INIT

/** Opens on `place`, or at `/` (`None`) on the place the page then chooses (`ChoseHome`). */
export const init = (
  maybePlace: Option.Option<Place>,
): Update.Return<Model, Message> => {
  const model: Model = {
    types: TypesData.Loading(),
    newName: '',
    adding: Adding.Idle(),
    editing: Editing.Nothing(),
    renaming: Renaming.Idle(),
    recoloring: Recoloring.Idle(),
    maybePlace,
    clock: ClockData.Loading(),
    screen: Screen.Unmeasured(),
    grid: Option.isSome(maybePlace) ? GridData.Loading() : GridData.Idle(),
    cache: [],
    pendingGrids: [],
    generation: 0,
    maybeNavTiming: Option.none(),
    drawer: Drawer.Closed(),
    editor: Editor.closed,
  }
  return Update.combine(model, [
    opened => ({
      model: opened,
      commands: [ListTypes(), LoadClock(), MeasureScreen()],
    }),
    ...Option.match(maybePlace, {
      onNone: () => [],
      onSome: place => [fetch(around(place))],
    }),
  ])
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

// UPDATE

export const update = (model: Model, message: Message) =>
  Message.match<UpdateReturn>(message, {
    ClickedRetryListTypes: () => reloadTypes(model),

    // NOTE: a saved rename shows its typed name until a list that carries it arrives.
    SettledListTypes: ({ result }) => ({
      model: modifyFields(model, {
        types: AsyncData.settle(result),
        renaming: renaming =>
          Result.isSuccess(result) && Renaming.guards.Saved(renaming)
            ? Renaming.Idle()
            : renaming,
      }),
    }),

    // NOTE: the list stays Loading or Refreshing through the cancel; only its request is replaced.
    CompletedCancelListTypes: () => ({
      model: modifyFields(model, {
        types: types =>
          Option.getOrElse(AsyncData.revalidateOrLoad(types), () => types),
      }),
      commands: [ListTypes()],
    }),

    UpdatedNewName: ({ value }) => ({
      model: modifyFields(model, {
        newName: () => value,
        adding: adding =>
          Adding.guards.Failed(adding) ? Adding.Idle() : adding,
      }),
    }),

    SubmittedNewType: () =>
      Adding.guards.Saving(model.adding)
        ? { model }
        : {
            model: modifyFields(model, { adding: () => Adding.Saving() }),
            commands: [AddType({ name: model.newName })],
          },

    // NOTE: list order and the new type's colour are Rust rules, so the new type arrives in a fresh list.
    SucceededAddType: () =>
      reloadTypes(
        modifyFields(model, {
          newName: () => '',
          adding: () => Adding.Idle(),
        }),
      ),

    FailedAddType: ({ reason }) => ({
      model: modifyFields(model, { adding: () => Adding.Failed({ reason }) }),
    }),

    ClickedTypeName: ({ id, name }) => ({
      model: modifyFields(model, {
        editing: () => Editing.Name({ id, original: name, value: name }),
        renaming: clearRefusal,
      }),
      commands: [FocusRenameInput({ id })],
    }),

    CompletedFocusRenameInput: () => ({ model }),

    UpdatedRename: ({ value }) => ({
      model: modifyFields(model, {
        editing: editing =>
          Editing.guards.Name(editing)
            ? modifyFields(editing, { value: () => value })
            : editing,
        renaming: clearRefusal,
      }),
    }),

    SubmittedRename: () => commitRename(model, RenameTrigger.Submitted()),

    // NOTE: leaving the field keeps what was typed, as Enter would, unless the whole window lost focus.
    LeftRenameField: () =>
      Editing.guards.Name(model.editing)
        ? { model, commands: [CheckWindowFocus()] }
        : { model },

    CompletedCheckWindowFocus: ({ hasFocus }) =>
      hasFocus ? commitRename(model, RenameTrigger.Blurred()) : { model },

    ClickedCancelRename: () => cancelRename(model),

    // NOTE: the new name may move the type in Rust's order, so the list is asked for again.
    SucceededRenameType: ({ id }) =>
      reloadTypes(
        modifyFields(model, {
          renaming: renaming =>
            Renaming.guards.Saving(renaming) && renaming.id === id
              ? Renaming.Saved({ id, name: renaming.name })
              : renaming,
        }),
      ),

    FailedRenameType: ({ id, reason }) =>
      reopenRefusedRename(model, id, reason),

    ClickedTypeColor: ({ id }) => ({
      model: modifyFields(model, {
        editing: editing =>
          Editing.guards.Color(editing) && editing.id === id
            ? Editing.Nothing()
            : Editing.Color({ id }),
        recoloring: () => Recoloring.Idle(),
      }),
    }),

    ClickedSwatch: ({ id, color }) => ({
      model: modifyFields(model, {
        editing: () => Editing.Nothing(),
        recoloring: () => Recoloring.Idle(),
      }),
      commands: [
        RecolorType({ id, color }),
        FocusTypeControl({ elementId: colorButtonId(id) }),
      ],
    }),

    CompletedFocusTypeControl: () => ({ model }),

    SucceededRecolorType: () => reloadTypes(model),

    FailedRecolorType: ({ id, reason }) => ({
      model: modifyFields(model, {
        recoloring: () => Recoloring.Failed({ id, reason }),
      }),
    }),

    PressedSidebarEscape: () =>
      Editing.match(model.editing, {
        Name: () => cancelRename(model),
        Color: ({ id }) => ({
          model: modifyFields(model, { editing: () => Editing.Nothing() }),
          commands: [FocusTypeControl({ elementId: colorButtonId(id) })],
        }),
        Nothing: () => closeDrawer(model),
      }),

    ClickedOpenDrawer: () => ({
      model: modifyFields(model, { drawer: () => Drawer.Open() }),
      commands: [FocusDrawerControl({ elementId: drawerCloseId })],
    }),

    ClickedCloseDrawer: () => closeDrawer(model),

    ClickedDrawerBackdrop: () => closeDrawer(model),

    CompletedFocusDrawerControl: () => ({ model }),

    // NOTE: the grids are laid out on the home zone's clock, so a new zone (a trip) asks for them again.
    SettledLoadClock: ({ result }) => {
      const home = chooseHome(
        modifyFields(model, { clock: AsyncData.settle(result) }),
      )
      return Result.match(result, {
        onFailure: () => home,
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

    CompletedMeasureScreen: ({ isNarrow }) =>
      chooseHome(
        modifyFields(model, {
          screen: () => (isNarrow ? Screen.Narrow() : Screen.Wide()),
        }),
      ),

    // NOTE: an answer asked for before the latest save may be stale, so it is dropped; the save asked
    // again. One for a place left since still fills the cache.
    SettledLoadGrid: ({ place, generation, result }) => {
      if (generation !== model.generation) {
        return { model }
      }
      const settled = modifyFields(model, {
        pendingGrids: pending =>
          Array.filter(pending, asked => !isSamePlace(asked, place)),
      })
      return Result.match(result, {
        onFailure: error => ({
          model: Option.exists(
            model.maybePlace,
            current => isSamePlace(current, place) && !isShown(model, current),
          )
            ? modifyFields(settled, { grid: () => GridData.Failure({ error }) })
            : settled,
        }),
        onSuccess: grid =>
          Update.combine(
            modifyFields(settled, { cache: cache => remember(cache, grid) }),
            [show, logTimingIfShown],
          ),
      })
    },

    ClickedRetryLoadGrid: () =>
      Option.match(model.maybePlace, {
        onNone: () => ({ model }),
        onSome: place =>
          fetch(around(place))(modifyFields(model, { grid: awaitingGrid })),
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

    ClickedNewEvent: () => newEvent(model),

    PressedSlot: ({ date, clientY }) => ({
      model,
      commands: [LocateSlot({ date, clientY })],
    }),

    // NOTE: a day in the month names no time, so the draft is all-day, as noting something for a day
    // is; the panel's all-day switch makes it timed, at 09:00.
    PressedDay: ({ date }) =>
      Option.match(AsyncData.getData(model.clock), {
        onNone: () => ({ model }),
        onSome: clock =>
          openDraft(model, clock, {
            kind: 'allDay',
            date,
            time: morningTime,
            opener: monthGridId,
          }),
      }),

    CompletedLocateSlot: ({ date, maybeMinute }) =>
      Option.match(
        Option.product(maybeMinute, AsyncData.getData(model.clock)),
        {
          onNone: () => ({ model }),
          onSome: ([minute, clock]) =>
            openDraft(model, clock, {
              kind: 'timed',
              date,
              time: clockTime(minute),
              opener: gridScrollerId,
            }),
        },
      ),

    ClickedEvent: ({ occurrence, elementId }) =>
      Option.match(AsyncData.getData(model.clock), {
        onNone: () => ({ model }),
        onSome: clock =>
          Update.foldChildInit(
            Editor.openExisting(
              model.editor,
              occurrence,
              clock.zone,
              elementId,
            ),
            {
              toParentModel: nextEditor =>
                modifyFields(model, { editor: () => nextEditor }),
              toParentMessage: message => Message.GotEditorMessage({ message }),
            },
          ),
      }),

    GotEditorMessage: ({ message }) => foldEditor(model, message),
  })

const morningTime = '09:00'

/** The same place in the address: the same day, or in the month view the same month. */
const isSamePlace = (left: Place, right: Place): boolean =>
  left.view === right.view &&
  (left.view === 'month'
    ? monthOf(left.date) === monthOf(right.date)
    : left.date === right.date)

/** The same view on the same day. */
const isSameDay = (left: Place, right: Place): boolean =>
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
const isShown = (model: Model, place: Place): boolean =>
  AsyncData.isSuccess(model.grid) && covers(model.grid.data, place)

/** Enough for the place on screen and its neighbours, after a switch of view and back. */
const cacheSize = 12

/** Keeps `grid`, in place of an older read of the same days. */
const remember = (
  cache: ReadonlyArray<TimeGrid>,
  grid: TimeGrid,
): ReadonlyArray<TimeGrid> => [
  ...Array.filter(
    cache,
    cached => cached.view !== grid.view || cached.days[0] !== grid.days[0],
  ).slice(1 - cacheSize),
  grid,
]

/** The place one day, week or month before (`-1`) or after (`1`) `place`; a month lands on its 1st,
 *  as Rust's arrows do. */
const stepPlace = (place: Place, direction: -1 | 1): Place => ({
  view: place.view,
  date:
    place.view === 'month'
      ? addMonths(place.date, direction)
      : addDays(place.date, direction * (place.view === 'day' ? 1 : 7)),
})

/** `place` and the places on either side of it, next first: the arrows' likely way. */
const around = (place: Place): ReadonlyArray<Place> => [
  place,
  stepPlace(place, 1),
  stepPlace(place, -1),
]

/** While a place's grid loads, the grid before it stays on screen. */
const awaitingGrid = (grid: Model['grid']): Model['grid'] =>
  Option.match(AsyncData.getData(grid), {
    onNone: () => GridData.Loading(),
    onSome: data => GridData.Refreshing({ data }),
  })

/** Asks Rust for the grids of `places` that are neither read nor asked for already. */
const fetch =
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
 *  the morning when it appears (at first, or from the month); after that the scroll is the person's. */
const show = (model: Model): Update.Return<Model, Message> =>
  Option.match(
    Option.flatMap(model.maybePlace, place => findGrid(model.cache, place)),
    {
      onNone: () => ({ model }),
      onSome: grid => {
        const wasTimeGrid = Option.exists(
          AsyncData.getData(model.grid),
          shown => shown.view !== 'month',
        )
        return {
          model: modifyFields(model, {
            grid: () => GridData.Success({ data: grid }),
          }),
          commands:
            grid.view !== 'month' && !wasTimeGrid ? [ScrollToMorning()] : [],
        }
      },
    },
  )

/** Shows `place`: from the cache at once when it was read before, else as soon as Rust answers. Its
 *  neighbours are asked for behind it. */
const goTo = (model: Model, place: Place): Update.Return<Model, Message> =>
  Update.combine(
    modifyFields(model, {
      maybePlace: () => Option.some(place),
      grid: awaitingGrid,
      maybeNavTiming: () => Option.none(),
    }),
    [show, fetch(around(place))],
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
const step = (model: Model, direction: -1 | 1): UpdateReturn =>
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

// NOTE: on the day shown, or today when today is shown: from the next ten minutes on the clock, but
// early enough that the draft ends by midnight. In the month view: today when it is in the month shown,
// else the month's 1st.
const newEvent = (model: Model): UpdateReturn =>
  Option.match(AsyncData.getData(model.clock), {
    onNone: () => ({ model }),
    onSome: clock => {
      const date = Option.match(model.maybePlace, {
        onNone: () => today(clock),
        onSome: place =>
          place.view !== 'month'
            ? place.date
            : monthOf(place.date) === monthOf(today(clock))
              ? today(clock)
              : `${monthOf(place.date)}-01`,
      })
      const time =
        date === today(clock)
          ? clockTime(
              Math.min(
                Math.ceil(minuteOf(clock.now) / 10) * 10,
                minutesPerDay - Editor.newEventMinutes,
              ),
            )
          : morningTime
      return openDraft(model, clock, {
        kind: 'timed',
        date,
        time,
        opener: newEventButtonId,
      })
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
      return {
        ...pressed,
        model: timed.model,
        commands: [...(pressed.commands ?? []), ...(timed.commands ?? [])],
      }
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

const closeDrawer = (model: Model): UpdateReturn =>
  Drawer.guards.Open(model.drawer)
    ? {
        model: modifyFields(model, { drawer: () => Drawer.Closed() }),
        commands: [FocusDrawerControl({ elementId: drawerButtonId })],
      }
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

/** Asks for the place on screen and its neighbours again: a save may have changed any of them. The
 *  grid on screen stays until the fresh one replaces it; answers already on their way are dropped. */
const refetch = (model: Model): Update.Return<Model, Message> => {
  const cleared = modifyFields(model, {
    generation: generation => generation + 1,
    cache: () => [],
    pendingGrids: () => [],
  })
  return Option.match(model.maybePlace, {
    onNone: () => ({ model: cleared }),
    onSome: place =>
      fetch(around(place))(modifyFields(cleared, { grid: awaitingGrid })),
  })
}

/** A draft on `date` in the home zone, of the first type in the list. `opener` is the id of the
 *  control that asked for it. */
const openDraft = (
  model: Model,
  clock: Clock,
  draft: Readonly<{
    kind: Editor.Kind
    date: string
    time: string
    opener: string
  }>,
): UpdateReturn =>
  Update.foldChildInit(
    Editor.openNew(model.editor, {
      ...draft,
      maybeTypeId: Option.map(
        Option.flatMap(AsyncData.getData(model.types), Array.head),
        type => type.id,
      ),
      zone: clock.zone,
    }),
    {
      toParentModel: nextEditor =>
        modifyFields(model, { editor: () => nextEditor }),
      toParentMessage: message => Message.GotEditorMessage({ message }),
    },
  )

const foldEditor = Update.foldChild({
  update: Editor.update,
  read: (model: Model) => Option.some(model.editor),
  write: (model, nextEditor) =>
    modifyFields(model, { editor: () => nextEditor }),
  toParentMessage: message => Message.GotEditorMessage({ message }),
  foldOutMessage: Editor.OutMessage.match<Update.Step<Model, Message>>({
    SavedEvent: () => refetch,
  }),
})

const clearRefusal = (renaming: typeof Renaming.Type): typeof Renaming.Type =>
  Renaming.guards.Failed(renaming) ? Renaming.Idle() : renaming

/** Puts the field away unsaved (Escape or the Cancel button) and gives focus back to the type's name. */
const cancelRename = (model: Model): UpdateReturn =>
  Editing.guards.Name(model.editing)
    ? {
        model: modifyFields(model, {
          editing: () => Editing.Nothing(),
          renaming: clearRefusal,
        }),
        commands: [
          FocusTypeControl({ elementId: nameButtonId(model.editing.id) }),
        ],
      }
    : { model }

/** Closes the field and sends the typed name to Rust. An untouched name, or one Rust has just refused
 *  and that was not changed since, is not sent. Enter gives focus back to the type's name. */
const commitRename = (
  model: Model,
  trigger: typeof RenameTrigger.Type,
): UpdateReturn => {
  const { editing, renaming } = model
  if (!Editing.guards.Name(editing)) {
    return { model }
  }
  const isSubmitted = RenameTrigger.guards.Submitted(trigger)
  const isRefusedUnchanged =
    Renaming.guards.Failed(renaming) && renaming.id === editing.id
  if (isRefusedUnchanged && isSubmitted) {
    return { model }
  }
  const focusName = isSubmitted
    ? [FocusTypeControl({ elementId: nameButtonId(editing.id) })]
    : []
  if (isRefusedUnchanged || editing.value === editing.original) {
    return {
      model: modifyFields(model, { editing: () => Editing.Nothing() }),
      commands: focusName,
    }
  }
  return {
    model: modifyFields(model, {
      editing: () => Editing.Nothing(),
      renaming: () =>
        Renaming.Saving({
          id: editing.id,
          original: editing.original,
          name: editing.value,
          trigger,
        }),
    }),
    commands: [
      RenameType({ id: editing.id, name: editing.value }),
      ...focusName,
    ],
  }
}

/** Shows Rust's refusal under the type. A rename sent with Enter reopens its field with what was typed,
 *  unless another edit has started since. */
const reopenRefusedRename = (
  model: Model,
  id: string,
  reason: string,
): UpdateReturn => {
  const { renaming, editing } = model
  const refused = modifyFields(model, {
    renaming: () => Renaming.Failed({ id, reason }),
  })
  if (
    !Renaming.guards.Saving(renaming) ||
    renaming.id !== id ||
    !RenameTrigger.guards.Submitted(renaming.trigger) ||
    !Editing.guards.Nothing(editing)
  ) {
    return { model: refused }
  }
  return {
    model: modifyFields(refused, {
      editing: () =>
        Editing.Name({ id, original: renaming.original, value: renaming.name }),
    }),
    commands: [FocusRenameInput({ id })],
  }
}

/** Asks Rust for the list again. A request already out may have read the document before the change
 *  that prompts this one, so it is cancelled and asked again (see `CompletedCancelListTypes`). */
const reloadTypes = (model: Model): UpdateReturn =>
  Option.match(AsyncData.revalidateOrLoad(model.types), {
    onNone: () => ({
      model,
      commands: [
        ListTypes.Interrupt(outcome =>
          Message.CompletedCancelListTypes({ outcome }),
        ),
      ],
    }),
    onSome: types => ({
      model: modifyFields(model, { types: () => types }),
      commands: [ListTypes()],
    }),
  })
