import { Array, Option } from 'effect'
import { Update } from 'foldkit'

import * as LatestRequest from '../../../domain/latestRequest'
import { ListTypes, LoadClock, MeasureScreen } from '../command'
import * as Editor from '../editor'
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
  type Model,
  type Place,
  Recoloring,
  Reminding,
  Renaming,
  ScopePrompt,
  Screen,
  Toast,
  TypeDeleting,
  TypesData,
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
import { around, fetch, refetch } from './grid'
import { navigationCases, changedPlace as showPlace } from './navigation'
import { scopeCases } from './scope'
import { reloadTypes, sidebarCases } from './sidebar'
import { toastCases } from './toast'
import { typeDeleteCases } from './typeDelete'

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
    maybePlace,
    clock: ClockData.Loading(),
    screen: Screen.Unmeasured(),
    grid: Option.isSome(maybePlace) ? GridData.Loading() : GridData.Idle(),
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

// UPDATE

/** Each concern handles its own Messages, in the module named after it; then the open draft is laid
 *  out again if what it was laid out for changed. */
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
    }),
  )

// NOTE: threaded by hand, keeping the handler's OutMessage, which `Update.combine` drops.
const withDraftLayout = (handled: UpdateReturn): UpdateReturn => {
  const laidOut = askDraftLayout(handled.model)
  return Update.withOutMessage(
    Array.match([...(handled.commands ?? []), ...(laidOut.commands ?? [])], {
      onEmpty: () => ({ model: laidOut.model }),
      onNonEmpty: commands => ({ model: laidOut.model, commands }),
    }),
    handled.outMessage,
  )
}

/** The address changed (back, forward, or the page choosing its home): the place it names is shown,
 *  and the open draft laid out again for the grid now on screen. */
export const changedPlace = (
  model: Model,
  maybePlace: Option.Option<Place>,
): UpdateReturn => withDraftLayout(showPlace(model, maybePlace))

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
    ]
  >
>

/** The document changed elsewhere (an import): the types and the days around the place on screen
 *  are asked for again; an open draft and the Undo toast stay. */
// NOTE: threaded by hand: `reloadTypes` has the page's OutMessage-carrying return type, which
// `Update.combine`'s steps refuse, though it never sends one.
export const changedDocument = (model: Model): UpdateReturn => {
  const typesReloaded = reloadTypes(model)
  const gridsRefetched = refetch(typesReloaded.model)
  return withDraftLayout({
    model: gridsRefetched.model,
    commands: [
      ...(typesReloaded.commands ?? []),
      ...(gridsRefetched.commands ?? []),
    ],
  })
}
