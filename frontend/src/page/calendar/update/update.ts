import { Array, Option } from 'effect'
import { Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as LatestRequest from '../../../domain/latestRequest'
import { ListTypes, LoadClock, LoadHiddenTypes } from '../command'
import * as Editor from '../editor'
import { cancel } from '../gesture'
import { type ExpectNone, type HandledTwice } from '../handledOnce'
import { Message } from '../message'
import {
  Adding,
  ClockData,
  Drawer,
  DropNote,
  Editing,
  Gesture,
  GridData,
  GridScroll,
  type Model,
  type Place,
  Recoloring,
  Reminding,
  Renaming,
  ScopePrompt,
  Screen,
  Toast,
  TypeDeleting,
  TypeMoving,
  TypesData,
  isSidebarBeside,
  noDraftLayout,
} from '../model'
import { backCases } from './back'
import { type UpdateReturn } from './cases'
import { checkOffCases } from './checkOff'
import { askDraftLayout, draftLayoutCases } from './draftLayout'
import { dropCases } from './drop'
import { editorCases } from './editor'
import { elsewhereCases } from './elsewhere'
import { gestureCases } from './gestures'
import { around, fetchGrids, refetch } from './grid'
import { navigationCases, showPlace } from './navigation'
import { scopeCases } from './scope'
import { reloadTypes, sidebarCases } from './sidebar'
import { toastCases } from './toast'
import { typeDeleteCases } from './typeDelete'
import { visibilityCases } from './visibility'
import { weatherCases } from './weather'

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
    reminding: Reminding.Idle(),
    reminderRequests: {},
    typeDeleting: TypeDeleting.Idle(),
    typeMoving: TypeMoving.Idle(),
    hiddenTypes: [],
    hiddenRequest: LatestRequest.none,
    maybeHideRefusal: Option.none(),
    maybePlace,
    clock: ClockData.Loading(),
    clockRequest: LatestRequest.none,
    screen: Screen.Unmeasured(),
    grid: Option.isSome(maybePlace) ? GridData.Loading() : GridData.Idle(),
    gridScroll: GridScroll.Due(),
    cache: [],
    pendingGrids: [],
    generation: LatestRequest.none,
    maybeNavTiming: Option.none(),
    drawer: Drawer.Closed(),
    editor: Editor.closed,
    gesture: Gesture.Idle(),
    draftLayout: noDraftLayout,
    drops: [],
    dropNote: DropNote.None(),
    lastDropRequest: LatestRequest.none,
    scopePrompt: ScopePrompt.None(),
    toast: Toast.None(),
    maybeFailure: Option.none(),
    lastToastRequest: LatestRequest.none,
    checkOffs: [],
    lastCheckOffRequest: LatestRequest.none,
    maybeElsewhereCheck: Option.none(),
    keyboardInset: 0,
    maybeMonthLines: Option.none(),
    weather: [],
  }
  return Update.combine(model, [
    stepModel => ({
      model: stepModel,
      commands: [
        ListTypes(),
        LoadHiddenTypes({ request: LatestRequest.none }),
        LoadClock({ request: LatestRequest.none }),
      ],
    }),
    ...Array.fromOption(
      Option.map(maybePlace, place => fetchGrids(around(place))),
    ),
  ])
}

// UPDATE

/** Each concern handles its own Messages, in the module named after it; then a drawer the sidebar
 *  no longer needs is put away, and the open draft is laid out again if what it was laid out for
 *  changed. */
export const update = (model: Model, message: Message): UpdateReturn =>
  withDraftLayout(
    Message.match<UpdateReturn>(message, {
      ...sidebarCases(model),
      ...navigationCases(model),
      ...editorCases(model),
      ...gestureCases(model),
      ...draftLayoutCases(model),
      ...dropCases(model),
      ...checkOffCases(model),
      ...scopeCases(model),
      ...toastCases(model),
      ...elsewhereCases(model),
      ...backCases(model),
      ...typeDeleteCases(model),
      ...visibilityCases(model),
      ...weatherCases(model),
    }),
  )

// NOTE: threaded by hand, keeping the handler's OutMessage, which `Update.combine` drops.
const withDraftLayout = (handled: UpdateReturn): UpdateReturn => {
  const laidOut = askDraftLayout(withDrawerFitted(handled.model))
  return Update.withOutMessage(
    {
      model: laidOut.model,
      commands: [...(handled.commands ?? []), ...(laidOut.commands ?? [])],
    },
    handled.outMessage,
  )
}

// NOTE: a drawer left open as the window widens, or as the panel beside it closes, is put away once
// the sidebar fits beside the grid; left open, it would lie over the page and keep it inert. No focus
// is moved, since the top bar's Types button is hidden there: focus in the sidebar stays put, and
// focus on the drawer's close button, which goes, falls to the body. Below that line (on a narrow
// window, or, beside the open panel, a medium one) the drawer stays open and still overlays.
const withDrawerFitted = (model: Model): Model =>
  Drawer.guards.Open(model.drawer) && isSidebarBeside(model)
    ? modifyFields(model, { drawer: () => Drawer.Closed() })
    : model

/** The address changed (back, forward, the page choosing its home, or the calendar shown again from
 *  another page): the place it names is shown, and the open draft laid out again for the grid now on
 *  screen. Back from another page, the days are read again, since a setting there (the active hours)
 *  may have changed them, and the time grid opens at the active hours. */
export const changedPlace = (
  model: Model,
  maybePlace: Option.Option<Place>,
): UpdateReturn => {
  if (!GridScroll.guards.Away(model.gridScroll)) {
    return withDraftLayout(showPlace(model, maybePlace))
  }
  const reread = refetch(
    modifyFields(model, { gridScroll: () => GridScroll.Due() }),
  )
  const shown = showPlace(reread.model, maybePlace)
  // NOTE: threaded by hand, keeping `showPlace`'s OutMessage, which `Update.combine` drops.
  return withDraftLayout(
    Update.withOutMessage(
      {
        model: shown.model,
        commands: [...(reread.commands ?? []), ...(shown.commands ?? [])],
      },
      shown.outMessage,
    ),
  )
}

type _HandledOnce = ExpectNone<
  HandledTwice<
    [
      ReturnType<typeof sidebarCases>,
      ReturnType<typeof navigationCases>,
      ReturnType<typeof editorCases>,
      ReturnType<typeof gestureCases>,
      ReturnType<typeof draftLayoutCases>,
      ReturnType<typeof dropCases>,
      ReturnType<typeof checkOffCases>,
      ReturnType<typeof scopeCases>,
      ReturnType<typeof toastCases>,
      ReturnType<typeof elsewhereCases>,
      ReturnType<typeof backCases>,
      ReturnType<typeof typeDeleteCases>,
      ReturnType<typeof visibilityCases>,
      ReturnType<typeof weatherCases>,
    ]
  >
>

/** The document changed elsewhere (an import): the types and the days around the place on screen
 *  are asked for again; an open draft and the Undo toast stay. */
export const changedDocument = (model: Model): UpdateReturn =>
  withDraftLayout(Update.combine(model, [reloadTypes, refetch]))

/** The calendar's page was left for another (settings, import and export, devices): an open drawer is
 *  put away, so the calendar comes back with its page in reach, not under the drawer it was left
 *  through, and a gesture under way stops (a hold left mid-way opens nothing later). Nothing to
 *  focus: the calendar is not on screen. Its grid is built afresh when it comes back, so it opens at
 *  the active hours then. */
export const left = (model: Model): Model =>
  modifyFields(model, {
    drawer: () => Drawer.Closed(),
    gesture: cancel,
    gridScroll: () => GridScroll.Away(),
  })
