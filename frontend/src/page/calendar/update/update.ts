import { Option } from 'effect'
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
  TypesData,
} from '../model'
import { type UpdateReturn } from './cases'
import { checkOffCases } from './checkOff'
import { dropCases } from './drop'
import { editorCases } from './editor'
import { gestureCases } from './gestures'
import { around, fetch, refetch } from './grid'
import { navigationCases } from './navigation'
import { scopeCases } from './scope'
import { reloadTypes, sidebarCases } from './sidebar'
import { toastCases } from './toast'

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
    drops: [],
    dropNote: DropNote.None(),
    lastDropRequest: LatestRequest.none,
    scopePrompt: ScopePrompt.None(),
    toast: Toast.None(),
    maybeFailure: Option.none(),
    lastToastRequest: LatestRequest.none,
    checkOffs: [],
    lastCheckOffRequest: LatestRequest.none,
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

/** Each concern handles its own Messages, in the module named after it. */
export const update = (model: Model, message: Message) =>
  Message.match<UpdateReturn>(message, {
    ...sidebarCases(model),
    ...navigationCases(model),
    ...editorCases(model),
    ...gestureCases(model),
    ...dropCases(model),
    ...checkOffCases(model),
    ...scopeCases(model),
    ...toastCases(model),
  })

type _HandledOnce = ExpectNone<
  HandledTwice<
    [
      ReturnType<typeof sidebarCases>,
      ReturnType<typeof navigationCases>,
      ReturnType<typeof editorCases>,
      ReturnType<typeof gestureCases>,
      ReturnType<typeof dropCases>,
      ReturnType<typeof checkOffCases>,
      ReturnType<typeof scopeCases>,
      ReturnType<typeof toastCases>,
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
  return {
    model: gridsRefetched.model,
    commands: [
      ...(typesReloaded.commands ?? []),
      ...(gridsRefetched.commands ?? []),
    ],
  }
}
