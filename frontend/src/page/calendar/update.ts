import { Array, Option, Result } from 'effect'
import { AsyncData, Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type Clock } from '../../backend'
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
  MeasureScreen,
  RecolorType,
  RenameType,
  ScrollToMorning,
  WaitForNextMinute,
  colorButtonId,
  drawerButtonId,
  drawerCloseId,
  gridScrollerId,
  nameButtonId,
  newEventButtonId,
} from './command'
import * as Editor from './editor'
import { Message, OutMessage } from './message'
import {
  Adding,
  ClockData,
  Drawer,
  Editing,
  GridData,
  type Model,
  MorningScroll,
  type Place,
  Recoloring,
  RenameTrigger,
  Renaming,
  Screen,
  TypesData,
} from './model'
import { addDays, clockTime, minuteOf, minutesPerDay, today } from './time'

export type UpdateReturn = Update.ReturnWithOutMessage<
  Model,
  Message,
  OutMessage
>

// INIT

/** Opens on `place`, or at `/` (`None`) on the place the page then chooses (`ChoseHome`). */
export const init = (
  maybePlace: Option.Option<Place>,
): Update.Return<Model, Message> => ({
  model: {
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
    gridRequest: firstGridRequest,
    morningScroll: MorningScroll.Pending(),
    drawer: Drawer.Closed(),
    editor: Editor.closed,
  },
  commands: [
    ListTypes(),
    LoadClock(),
    MeasureScreen(),
    ...Option.match(maybePlace, {
      onNone: () => [],
      onSome: place => [LoadGrid({ ...place, request: firstGridRequest })],
    }),
  ],
})

const firstGridRequest = 1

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
        : loadGrid(
            modifyFields(model, { maybePlace: () => Option.some(place) }),
            place,
          ),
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

    SettledLoadClock: ({ result }) => {
      const home = chooseHome(
        modifyFields(model, { clock: AsyncData.settle(result) }),
      )
      return Result.match(result, {
        onFailure: () => home,
        onSuccess: clock =>
          Update.withOutMessage(
            {
              model: home.model,
              commands: [
                WaitForNextMinute({ seconds: Number(clock.now.slice(17, 19)) }),
              ],
            },
            home.outMessage,
          ),
      })
    },

    CompletedWaitForNextMinute: () => ({ model, commands: [LoadClock()] }),

    CompletedMeasureScreen: ({ isNarrow }) =>
      chooseHome(
        modifyFields(model, {
          screen: () => (isNarrow ? Screen.Narrow() : Screen.Wide()),
        }),
      ),

    // NOTE: only the answer to the latest request counts; an earlier one may have been read before a
    // save, or be for a place left since.
    SettledLoadGrid: ({ request, result }) => {
      if (request !== model.gridRequest) {
        return { model }
      }
      const settled = modifyFields(model, { grid: AsyncData.settle(result) })
      return Result.isSuccess(result) &&
        MorningScroll.guards.Pending(model.morningScroll)
        ? {
            model: modifyFields(settled, {
              morningScroll: () => MorningScroll.Done(),
            }),
            commands: [ScrollToMorning()],
          }
        : { model: settled }
    },

    ClickedRetryLoadGrid: () => reloadGrid(model),

    CompletedScrollToMorning: () => ({ model }),

    ClickedPrevious: () => step(model, -1),

    ClickedNext: () => step(model, 1),

    ClickedToday: () =>
      Option.match(AsyncData.getData(model.clock), {
        onNone: () => ({ model }),
        onSome: clock =>
          request(model, {
            view: Option.match(model.maybePlace, {
              onNone: () => 'week',
              onSome: place => place.view,
            }),
            date: today(clock),
          }),
      }),

    ClickedView: ({ view }) =>
      Option.match(model.maybePlace, {
        onNone: () => ({ model }),
        onSome: place => request(model, { view, date: place.date }),
      }),

    // NOTE: on the day shown, or today when today is shown: from the next ten minutes on the clock, but
    // early enough that the draft ends by midnight.
    ClickedNewEvent: () =>
      Option.match(AsyncData.getData(model.clock), {
        onNone: () => ({ model }),
        onSome: clock => {
          const date = Option.match(model.maybePlace, {
            onNone: () => today(clock),
            onSome: place => place.date,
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
          return openDraft(model, clock, date, time, newEventButtonId)
        },
      }),

    PressedSlot: ({ date, clientY }) => ({
      model,
      commands: [LocateSlot({ date, clientY })],
    }),

    CompletedLocateSlot: ({ date, maybeMinute }) =>
      Option.match(
        Option.product(maybeMinute, AsyncData.getData(model.clock)),
        {
          onNone: () => ({ model }),
          onSome: ([minute, clock]) =>
            openDraft(model, clock, date, clockTime(minute), gridScrollerId),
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

const isSamePlace = (left: Place, right: Place): boolean =>
  left.view === right.view && left.date === right.date

/** Goes to `place`: its grid is asked for at once and the address follows (`RequestedPlace`), so a
 *  press that comes before the new address steps from the place already asked for. The place already
 *  there asks for nothing. */
const request = (model: Model, place: Place): UpdateReturn =>
  Option.exists(model.maybePlace, current => isSamePlace(current, place))
    ? { model }
    : Update.withOutMessage(
        loadGrid(
          modifyFields(model, { maybePlace: () => Option.some(place) }),
          place,
        ),
        OutMessage.RequestedPlace({ place }),
      )

/** The day or week before (`-1`) or after (`1`) the place asked for. */
const step = (model: Model, direction: -1 | 1): UpdateReturn =>
  Option.match(model.maybePlace, {
    onNone: () => ({ model }),
    onSome: place =>
      request(model, {
        view: place.view,
        date: addDays(place.date, direction * (place.view === 'day' ? 1 : 7)),
      }),
  })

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

/** Asks Rust for `place`'s grid; the grid on screen stays until the answer replaces it. */
const loadGrid = (
  model: Model,
  place: Place,
): Update.Return<Model, Message> => {
  const gridRequest = model.gridRequest + 1
  return {
    model: modifyFields(model, {
      gridRequest: () => gridRequest,
      grid: grid =>
        Option.match(AsyncData.getData(grid), {
          onNone: () => GridData.Loading(),
          onSome: data => GridData.Refreshing({ data }),
        }),
    }),
    commands: [LoadGrid({ ...place, request: gridRequest })],
  }
}

const reloadGrid = (model: Model): Update.Return<Model, Message> =>
  Option.match(model.maybePlace, {
    onNone: () => ({ model }),
    onSome: place => loadGrid(model, place),
  })

/** A draft at `date` and `time` in the home zone, of the first type in the list. `opener` is the id of
 *  the control that asked for it. */
const openDraft = (
  model: Model,
  clock: Clock,
  date: string,
  time: string,
  opener: string,
): UpdateReturn =>
  Update.foldChildInit(
    Editor.openNew(model.editor, {
      date,
      time,
      maybeTypeId: Option.map(
        Option.flatMap(AsyncData.getData(model.types), Array.head),
        type => type.id,
      ),
      zone: clock.zone,
      opener,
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
    SavedEvent: () => reloadGrid,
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
